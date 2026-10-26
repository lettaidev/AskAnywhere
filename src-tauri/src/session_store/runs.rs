//! Request runs of the open session: start (command, prompt, regenerate, follow-up), the
//! streamed pieces, and the end of a run. Pieces of older runs are dropped.

use std::sync::Arc;

use askanywhere_core::SensitiveText;
use askanywhere_core::builtin_commands::DefaultAction;
use askanywhere_core::command_catalog::CatalogCommand;
use askanywhere_core::history::HistoryEntry;
use askanywhere_core::image_prompt_builder;
use askanywhere_core::prompt_builder::{self, Task};
use askanywhere_core::providers::ChatRequest;
use askanywhere_core::session_state_table::{Effect, SessionEvent, SessionState};
use tauri::async_runtime::JoinHandle;

use super::{Session, SessionStore, transition};
use crate::app_state::RequestOptions;
use crate::session_view::SessionError;

/// What a request run is.
pub enum RunKind {
    /// A command that is on, as the catalog resolved it.
    Command(CatalogCommand),
    Prompt(SensitiveText),
    Regenerate,
    FollowUp(SensitiveText),
}

impl SessionStore {
    /// Starts a request run; returns `(run, request)`. Errors are codes naming why nothing
    /// started.
    pub fn start_run(
        &self,
        id: u64,
        kind: RunKind,
        options: &RequestOptions,
    ) -> Result<(u64, ChatRequest), &'static str> {
        let mut guard = self.inner.lock();
        let s = guard
            .as_mut()
            .filter(|s| s.id == id)
            .ok_or("sessionClosed")?;
        if s.locked() {
            return Err("notAvailable");
        }
        // The friendly name only: never the window title or URL. Never for the screen hotkey:
        // the app in front may not be what the area (or the question) is about.
        let app_name = s
            .target
            .as_ref()
            .filter(|t| {
                options.share_app_name && !t.app_name.is_empty() && !s.opened_by_screen_capture()
            })
            .map(|t| t.app_name.as_str());
        let rules = options.rules.as_str();
        // Regenerate and follow-ups keep the conversation's command.
        let command = match &kind {
            RunKind::Command(command) => Some(Some(command.id.clone())),
            RunKind::Prompt(_) => Some(None),
            RunKind::Regenerate | RunKind::FollowUp(_) => None,
        };
        // Regenerate keeps the question it answers again.
        let prompt = match &kind {
            RunKind::Command(_) => Some(None),
            RunKind::Prompt(text) | RunKind::FollowUp(text) => Some(Some(text.clone())),
            RunKind::Regenerate => None,
        };
        if let RunKind::Prompt(prompt) = &kind
            && prompt.expose().trim().is_empty()
        {
            return Err("emptyPrompt");
        }
        let image = s.screen_image().map(|image| Arc::clone(&image.upload));
        let (request, default_action, rewrite) = match (kind, image) {
            // A screen area: the image is the input; the answer is never a rewrite of text
            // in the app (Replace is off), and no app name is sent (the area may show
            // another app).
            (RunKind::Command(command), Some(image)) => {
                let request = image_prompt_builder::build(Task::Command(&command), &image, rules);
                (request, command.default_action, false)
            }
            (RunKind::Prompt(prompt), Some(image)) => {
                let request = image_prompt_builder::build(Task::Prompt(&prompt), &image, rules);
                (request, DefaultAction::Replace, false)
            }
            (RunKind::Command(command), None) => {
                let selection = s.selection.as_ref().ok_or("needsSelection")?;
                let request = prompt_builder::build(
                    Task::Command(&command),
                    Some(selection),
                    app_name,
                    rules,
                );
                // Commands that replace by default rewrite the user's own text.
                let rewrite = command.default_action == DefaultAction::Replace;
                (request, command.default_action, rewrite)
            }
            (RunKind::Prompt(prompt), None) => {
                let selection = s.selection.as_ref();
                let request =
                    prompt_builder::build(Task::Prompt(&prompt), selection, app_name, rules);
                (request, DefaultAction::Replace, false)
            }
            (RunKind::Regenerate, _) => {
                let request = s.request.clone().ok_or("nothingToRegenerate")?;
                (request, s.default_action, s.rewrite)
            }
            (RunKind::FollowUp(text), _) => {
                let mut request = s.request.clone().ok_or("nothingToFollowUp")?;
                if s.answer.is_empty() || text.expose().trim().is_empty() {
                    return Err("nothingToFollowUp");
                }
                prompt_builder::follow_up(&mut request, s.answer.clone(), text);
                (request, s.default_action, s.rewrite)
            }
        };
        if transition(s, SessionEvent::Run) != Effect::StartRequest {
            return Err("busy");
        }
        s.cancel_request();
        s.run += 1;
        s.answer = SensitiveText::default();
        s.error = None;
        s.request = Some(request.clone());
        s.default_action = default_action;
        s.rewrite = rewrite;
        if let Some(command) = command {
            s.command = command;
        }
        if let Some(prompt) = prompt {
            s.prompt = prompt;
        }
        Ok((s.run, request))
    }

    /// History entry for session `id`'s current answer (`None` if the session is gone).
    pub fn history_entry(&self, id: u64) -> Option<HistoryEntry> {
        self.with(id, |s| {
            let app = s
                .target
                .as_ref()
                .map(|t| t.app_name.clone())
                .unwrap_or_default();
            let mut entry = HistoryEntry::new(
                app,
                s.command.clone(),
                s.prompt.clone(),
                s.selection.clone(),
                s.answer.clone(),
            );
            // Marked, never stored: the image stays out of history.
            entry.screen_area = s.is_screen();
            entry
        })
    }

    /// Command of session `id`'s conversation (`None`: typed prompt, or no session).
    pub fn run_command(&self, id: u64) -> Option<String> {
        self.with(id, |s| s.command.clone()).flatten()
    }

    /// Keeps the task of run `run` so Stop/close can cancel it (or cancels it at once if the
    /// run is already over).
    pub fn attach_task(&self, id: u64, run: u64, task: JoinHandle<()>) {
        let mut guard = self.inner.lock();
        match guard.as_mut() {
            Some(s) if s.id == id && s.run == run && s.state == SessionState::Streaming => {
                s.task = Some(task);
            }
            _ => task.abort(),
        }
    }

    /// Appends a piece of run `run`'s answer. False if the piece is stale.
    pub fn append(&self, id: u64, run: u64, piece: &SensitiveText) -> bool {
        self.with_run(id, run, SessionEvent::Piece, |s| {
            s.answer.push_str(piece.expose())
        })
    }

    pub fn finish(&self, id: u64, run: u64) -> bool {
        self.with_run(id, run, SessionEvent::Finished, |s| s.task = None)
    }

    pub fn fail(&self, id: u64, run: u64, error: SessionError) -> bool {
        self.with_run(id, run, SessionEvent::Failed, |s| {
            s.task = None;
            s.error = Some(error);
        })
    }

    /// Applies an answer event of run `run`, if it is the current run and the table agrees.
    fn with_run(
        &self,
        id: u64,
        run: u64,
        event: SessionEvent,
        f: impl FnOnce(&mut Session),
    ) -> bool {
        self.with(id, |s| {
            if s.run != run {
                return false;
            }
            let acted = transition(s, event) != Effect::Ignore;
            if acted {
                f(s);
            }
            acted
        })
        .unwrap_or(false)
    }
}
