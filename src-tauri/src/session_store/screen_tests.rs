//! Screen-area sessions: selecting, the stored area, requests with the image, Copy / Insert
//! (never Replace), history, and the overlay cancelled with the session.

use std::sync::Arc;

use askanywhere_core::SensitiveText;
use askanywhere_core::app_rules::{self, AppRule};
use askanywhere_core::builtin_commands::DEFAULT_RULES;
use askanywhere_core::command_catalog;
use askanywhere_core::sensitive_image::{ImageMediaType, SensitiveImage};
use askanywhere_core::session_state_table::{Effect, SessionEvent};
use askanywhere_core::settings::Settings;
use askanywhere_platform::capture::ScreenImage;
use askanywhere_platform::paste::PasteMode;
use askanywhere_platform::platform_types::WindowHandle;
use askanywhere_platform::target_window::TargetWindow;

use crate::app_state::RequestOptions;
use crate::session_store::{ApplyAction, ApplyKind, RunKind, SessionStore};

fn options() -> RequestOptions {
    RequestOptions {
        share_app_name: true,
        rules: DEFAULT_RULES.into(),
    }
}

fn command(id: &str) -> RunKind {
    RunKind::Command(command_catalog::find_enabled(&Settings::default(), id).unwrap())
}

fn target(exe: &str) -> TargetWindow {
    TargetWindow {
        hwnd: WindowHandle::from_raw(42),
        pid: 7,
        process_start: 1,
        content_pid: 7,
        exe_name: exe.into(),
        app_name: format!("{exe} app"),
        is_terminal: false,
        focus: None,
        elevated: false,
        password_edit: false,
    }
}

fn rule(target: &TargetWindow) -> AppRule {
    let overrides = app_rules::AppRuleOverrides::new();
    app_rules::resolve(&target.exe_name, target.is_terminal, &overrides)
}

fn image() -> ScreenImage {
    let picture = |kind| Arc::new(SensitiveImage::new(kind, 2, 2, vec![1, 2, 3]));
    ScreenImage {
        upload: picture(ImageMediaType::Png),
        thumbnail: picture(ImageMediaType::Jpeg),
    }
}

/// Session 1 holding a screen area, the overlay having been in front of `target`.
fn screen(target: Option<TargetWindow>) -> SessionStore {
    let store = SessionStore::default();
    let rule = target.as_ref().map_or(AppRule::UNKNOWN, rule);
    store.begin_selecting(1, target, rule, Vec::new());
    assert!(store.store_screen_capture(1, image()));
    store
}

/// A finished answer to Explain.
fn answered(store: &SessionStore) {
    let (run, _) = store.start_run(1, command("explain"), &options()).unwrap();
    assert!(store.append(1, run, &SensitiveText::new("a chart\nof sales")));
    assert!(store.finish(1, run));
}

#[test]
fn selecting_ends_only_with_the_area_or_a_close() {
    let store = SessionStore::default();
    let notepad = target("notepad.exe");
    let request = store.begin_selecting(1, Some(notepad.clone()), rule(&notepad), Vec::new());
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["state"], "selecting");
    assert_eq!(
        store.event(1, SessionEvent::Blur, true),
        Some(Effect::Ignore)
    );
    assert!(store.start_run(1, command("explain"), &options()).is_err());
    // A late area for another session is dropped.
    assert!(!store.store_screen_capture(2, image()));
    // Closing the session cancels its overlay.
    assert_eq!(
        store.event(1, SessionEvent::Close, false),
        Some(Effect::Close)
    );
    assert!(request.is_cancelled());
}

#[test]
fn every_way_the_session_ends_cancels_the_overlay() {
    let store = SessionStore::default();
    let request = store.begin_selecting(1, None, AppRule::UNKNOWN, Vec::new());
    store.clear();
    assert!(request.is_cancelled());
    // A newer session replaces it: the old overlay goes too.
    let old = store.begin_selecting(2, None, AppRule::UNKNOWN, Vec::new());
    store.begin_selecting(3, None, AppRule::UNKNOWN, Vec::new());
    assert!(old.is_cancelled());
    assert!(!store.store_screen_capture(2, image()));
}

#[test]
fn the_view_shows_the_preview_and_never_offers_replace() {
    let store = screen(Some(target("notepad.exe")));
    answered(&store);
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["capture"], "screen");
    assert!(
        view["image"]
            .as_str()
            .unwrap()
            .starts_with("data:image/jpeg;base64,")
    );
    assert!(view["selection"].is_null());
    assert_eq!(view["pasteAllowed"], true);
    assert_eq!(view["replaceBlocked"], "screenArea");
    // Enter copies: nothing was selected in the app.
    assert_eq!(view["defaultAction"], "copy");
}

#[test]
fn requests_carry_the_image_on_the_first_turn_and_keep_it() {
    let store = screen(Some(target("notepad.exe")));
    let (run, request) = store.start_run(1, command("explain"), &options()).unwrap();
    assert!(request.messages[0].image.is_some());
    assert!(!request.system.contains("<text-"));
    assert!(
        !request.system.contains("notepad.exe app"),
        "no app name for a screen area"
    );
    assert!(store.append(1, run, &SensitiveText::new("a chart")));
    assert!(store.finish(1, run));
    let (_, again) = store.start_run(1, RunKind::Regenerate, &options()).unwrap();
    assert!(again.messages[0].image.is_some());
    let run = store.run_command(1);
    assert_eq!(run.as_deref(), Some("explain"));
    let empty = RunKind::Prompt(SensitiveText::new("  "));
    assert!(store.start_run(1, empty, &options()).is_err());
}

#[test]
fn follow_ups_add_text_turns_after_the_image() {
    let store = screen(None);
    answered(&store);
    let more = RunKind::FollowUp(SensitiveText::new("and in 2024?"));
    let (_, request) = store.start_run(1, more, &options()).unwrap();
    let images: Vec<bool> = request.messages.iter().map(|m| m.image.is_some()).collect();
    assert_eq!(images, [true, false, false]);
}

#[test]
fn replace_is_refused_insert_pastes_at_the_caret_and_copy_works() {
    let store = screen(Some(target("notepad.exe")));
    answered(&store);
    assert_eq!(
        store.begin_apply(1, ApplyAction::Replace).err(),
        Some("replaceNotForScreen")
    );
    let plan = store.begin_apply(1, ApplyAction::InsertBelow).unwrap();
    assert!(matches!(plan.kind, ApplyKind::Paste(PasteMode::Replace)));
    // The retried result keeps the image.
    let restored = SessionStore::default();
    restored.restore_result(5, plan.target, plan.result);
    assert!(restored.with(5, |s| s.is_screen()).unwrap());

    let store = screen(Some(target("notepad.exe")));
    answered(&store);
    assert!(matches!(
        store.begin_apply(1, ApplyAction::Copy).unwrap().kind,
        ApplyKind::Copy
    ));
}

#[test]
fn copy_only_without_a_paste_target() {
    let mut password = target("chrome.exe");
    password.password_edit = true;
    let mut elevated = target("notepad.exe");
    elevated.elevated = true;
    let mut console = target("WindowsTerminal.exe");
    console.is_terminal = true;
    for target in [None, Some(password), Some(elevated), Some(console)] {
        let store = screen(target);
        answered(&store);
        let view = serde_json::to_value(store.view()).unwrap();
        assert_eq!(view["pasteAllowed"], false);
        assert!(store.begin_apply(1, ApplyAction::InsertBelow).is_err());
    }
}

#[test]
fn a_spreadsheet_never_gets_several_lines_at_the_caret() {
    let store = screen(Some(target("EXCEL.EXE")));
    answered(&store);
    // The view says what apply will do.
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["insertBlocked"], "multiLineInCell");
    assert_eq!(
        store.begin_apply(1, ApplyAction::InsertBelow).err(),
        Some("multiLineInCell")
    );
}

#[test]
fn history_marks_the_screen_area_and_stores_no_input() {
    let store = screen(None);
    answered(&store);
    let entry = store.history_entry(1).unwrap();
    assert!(entry.screen_area);
    assert!(entry.input.is_none());
}

#[test]
fn a_failed_grab_still_opens_an_ask_anything_popup() {
    let store = SessionStore::default();
    let notepad = target("notepad.exe");
    store.begin_selecting(1, Some(notepad.clone()), rule(&notepad), Vec::new());
    assert!(store.store_screen_failure(1));
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["capture"], "unsupported");
    assert_eq!(view["captureDetail"], "screenUnavailable");
    assert_eq!(view["locked"], false);
    let prompt = RunKind::Prompt(SensitiveText::new("hi"));
    let (_, request) = store.start_run(1, prompt, &options()).unwrap();
    assert!(request.messages[0].image.is_none());
    assert!(!request.system.contains("notepad.exe app"), "no app name");
}
