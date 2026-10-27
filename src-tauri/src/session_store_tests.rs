//! Session store: stale ids and runs are dropped, locked apps never start a request, apply
//! claims the answer once and downgrades Replace after the user went back to the app.

use askanywhere_core::SensitiveText;
use askanywhere_core::app_rules;
use askanywhere_core::builtin_commands::DEFAULT_RULES;
use askanywhere_core::command_catalog;
use askanywhere_core::session_state_table::{Effect, SessionEvent};
use askanywhere_core::settings::Settings;
use askanywhere_platform::capture::{CaptureMethod, CaptureResult, Captured, UnsupportedReason};
use askanywhere_platform::paste::PasteMode;
use askanywhere_platform::platform_types::WindowHandle;
use askanywhere_platform::target_window::TargetWindow;

use super::*;
use crate::app_state::RequestOptions;

/// Selection limit used by these tests.
const LIMIT: usize = 20_000;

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

fn selected(text: &str) -> CaptureResult {
    CaptureResult::Selected {
        text: SensitiveText::new(text),
        method: CaptureMethod::Uia,
    }
}

fn rule(exe: &str) -> app_rules::AppRule {
    app_rules::resolve(exe, false, &app_rules::AppRuleOverrides::new())
}

/// Session 1 in `Ready` with `capture` from `exe`.
fn ready(exe: &str, capture: impl Into<Captured>) -> SessionStore {
    let store = SessionStore::default();
    store.begin(1, Some(target(exe)), rule(exe), Vec::new());
    assert!(store.store_capture(1, capture, LIMIT));
    store
}

/// A finished answer of a command that is not a rewrite (Summarize).
fn generated(store: &SessionStore, text: &str) {
    let (run, _) = store
        .start_run(1, command("summarize"), &options())
        .unwrap();
    assert!(store.append(1, run, &SensitiveText::new(text)));
    assert!(store.finish(1, run));
}

fn answer(store: &SessionStore, text: &str) -> u64 {
    let (run, _) = store.start_run(1, command("rewrite"), &options()).unwrap();
    assert!(store.append(1, run, &SensitiveText::new(text)));
    assert!(store.finish(1, run));
    run
}

#[test]
fn stale_session_ids_and_runs_are_dropped() {
    let store = ready("Notepad.exe", selected("toi di hoc"));
    assert!(!store.store_capture(2, CaptureResult::Empty, LIMIT));
    assert!(store.start_run(2, RunKind::Regenerate, &options()).is_err());
    assert_eq!(store.event(2, SessionEvent::Close, false), None);

    let (first, _) = store.start_run(1, command("rewrite"), &options()).unwrap();
    // A run can only start once the answer is finished, so a second start is refused...
    let again = RunKind::Prompt(SensitiveText::new("again"));
    assert!(store.start_run(1, again, &options()).is_err());
    assert!(store.append(1, first, &SensitiveText::new("Tôi")));
    assert!(store.finish(1, first));
    let (second, _) = store.start_run(1, RunKind::Regenerate, &options()).unwrap();
    // ...and pieces of the first run after a newer one started are dropped.
    assert!(!store.append(1, first, &SensitiveText::new("old")));
    assert!(store.append(1, second, &SensitiveText::new("new")));
}

#[test]
fn password_managers_and_fields_never_start_a_request() {
    let blocked = CaptureResult::Unsupported(UnsupportedReason::Blocked);
    let store = ready("KeePassXC.exe", blocked);
    let prompt = RunKind::Prompt(SensitiveText::new("hi"));
    assert!(store.start_run(1, prompt, &options()).is_err());

    let password = CaptureResult::Unsupported(UnsupportedReason::PasswordField);
    let store = ready("chrome.exe", password);
    assert!(
        store
            .start_run(1, RunKind::Prompt(SensitiveText::new("hi")), &options())
            .is_err()
    );
}

#[test]
fn a_screen_area_from_the_popup_keeps_its_target_unless_locked() {
    let store = ready("Notepad.exe", selected("hi"));
    assert_eq!(store.unlocked_target(1), Ok(Some(target("Notepad.exe"))));
    assert_eq!(store.unlocked_target(2), Err("sessionClosed"));

    let password = CaptureResult::Unsupported(UnsupportedReason::PasswordField);
    assert_eq!(
        ready("chrome.exe", password).unlocked_target(1),
        Err("sessionLocked")
    );

    // Opened from the tray: no target, still allowed (the result is Copy only).
    let store = SessionStore::default();
    store.begin(1, None, app_rules::AppRule::UNKNOWN, Vec::new());
    assert_eq!(store.unlocked_target(1), Err("sessionLocked"));
    assert!(store.store_capture(1, CaptureResult::Empty, LIMIT));
    assert_eq!(store.unlocked_target(1), Ok(None));
}

#[test]
fn empty_selection_allows_prompts_but_not_commands() {
    let store = ready("Notepad.exe", CaptureResult::Empty);
    assert!(store.start_run(1, command("rewrite"), &options()).is_err());
    assert!(
        store
            .start_run(
                1,
                RunKind::Prompt(SensitiveText::new("5 ideas")),
                &options()
            )
            .is_ok()
    );
}

#[test]
fn long_selection_is_truncated() {
    let long = "a".repeat(LIMIT + 1);
    let store = ready("Notepad.exe", selected(&long));
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["truncated"], true);
    assert_eq!(view["inputLimit"], LIMIT);
}

#[test]
fn apply_claims_the_answer_once() {
    let store = ready("Notepad.exe", selected("x"));
    answer(&store, "fixed\n");
    let plan = store.begin_apply(1, ApplyAction::Replace).unwrap();
    assert!(matches!(plan.kind, ApplyKind::Paste(PasteMode::Replace)));
    assert_eq!(plan.text.expose(), "fixed");
    assert!(!plan.downgraded);
    assert!(store.begin_apply(1, ApplyAction::Replace).is_err());
    store.apply_refused(1);
    assert!(store.begin_apply(1, ApplyAction::Copy).is_ok());
}

#[test]
fn rewrites_paste_as_written_and_generated_answers_as_plain_text() {
    // Rewrite keeps the user's own Markdown: it must survive.
    let store = ready("Code.exe", selected("**toi** di hoc"));
    answer(&store, "**Tôi** đi học & <Name>\n");
    let plan = store.begin_apply(1, ApplyAction::Replace).unwrap();
    assert_eq!(plan.text.expose(), "**Tôi** đi học & <Name>");

    // A generated answer (Summarize) loses its Markdown markers only.
    let store = ready("Notepad.exe", selected("long text"));
    let (run, _) = store
        .start_run(1, command("summarize"), &options())
        .unwrap();
    assert!(store.append(1, run, &SensitiveText::new("- **Key** point <Name>")));
    assert!(store.finish(1, run));
    let plan = store.begin_apply(1, ApplyAction::Replace).unwrap();
    assert_eq!(plan.text.expose(), "- Key point <Name>");
}

#[test]
fn insert_below_without_selection_pastes_at_the_caret() {
    let store = ready("Notepad.exe", CaptureResult::Empty);
    let (run, _) = store
        .start_run(1, RunKind::Prompt(SensitiveText::new("hi")), &options())
        .unwrap();
    assert!(store.append(1, run, &SensitiveText::new("hello")));
    assert!(store.finish(1, run));
    let plan = store.begin_apply(1, ApplyAction::InsertBelow).unwrap();
    assert!(matches!(plan.kind, ApplyKind::Paste(PasteMode::Replace)));
}

#[test]
fn failed_answer_defaults_to_copy() {
    let store = ready("Notepad.exe", selected("x"));
    let (run, _) = store
        .start_run(1, command("translate"), &options())
        .unwrap();
    assert!(store.append(1, run, &SensitiveText::new("half")));
    assert!(store.fail(1, run, crate::session_view::SessionError::app("stream")));
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["state"], "failed");
    assert_eq!(view["defaultAction"], "copy");
}

#[test]
fn result_comes_back_in_a_new_session() {
    let store = ready("Notepad.exe", selected("x"));
    answer(&store, "fixed");
    let plan = store.begin_apply(1, ApplyAction::Replace).unwrap();
    store.clear(); // the popup hid for the paste
    store.restore_result(2, Some(target("Notepad.exe")), plan.result);
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["sessionId"], 2);
    assert_eq!(view["state"], "done");
    assert_eq!(view["answer"], "fixed");
    assert_eq!(view["selection"], "x");
    assert_eq!(view["inputLimit"], LIMIT);
    // Regenerate and follow-ups keep the command's provider choice.
    assert_eq!(store.run_command(2).as_deref(), Some("rewrite"));
    assert!(store.begin_apply(2, ApplyAction::Replace).is_ok());
}

#[test]
fn replace_after_going_back_to_the_app_becomes_copy() {
    let store = ready("Notepad.exe", selected("x"));
    answer(&store, "fixed");
    store.foreground_changed(WindowHandle::from_raw(99)); // another window: no effect
    assert!(
        !store
            .begin_apply(1, ApplyAction::Replace)
            .unwrap()
            .downgraded
    );
    store.apply_refused(1);
    store.foreground_changed(WindowHandle::from_raw(42));
    let plan = store.begin_apply(1, ApplyAction::Replace).unwrap();
    assert!(plan.downgraded);
    assert!(matches!(plan.kind, ApplyKind::Copy));
}

#[test]
fn terminals_only_copy() {
    let store = SessionStore::default();
    let mut terminal = target("WindowsTerminal.exe");
    terminal.is_terminal = true;
    let terminal_rule = app_rules::resolve("WindowsTerminal.exe", true, &Default::default());
    store.begin(1, Some(terminal), terminal_rule, Vec::new());
    assert!(store.store_capture(1, selected("ls"), LIMIT));
    answer(&store, "ls -la");
    assert!(store.begin_apply(1, ApplyAction::Replace).is_err());
    assert!(store.begin_apply(1, ApplyAction::InsertBelow).is_err());
    assert!(store.begin_apply(1, ApplyAction::Copy).is_ok());
}

#[test]
fn insert_below_uses_the_app_newline_key() {
    let editing = Captured {
        result: selected("x"),
        grid_cell: Some(false),
    };
    let store = ready("EXCEL.EXE", editing);
    answer(&store, "y");
    let plan = store.begin_apply(1, ApplyAction::InsertBelow).unwrap();
    let ApplyKind::Paste(PasteMode::InsertBelow { newline }) = plan.kind else {
        panic!("not insert below");
    };
    assert_eq!(newline, app_rules::NewlineKey::AltEnter);
}

#[test]
fn stop_keeps_the_partial_answer_and_close_ends_the_session() {
    let store = ready("Notepad.exe", selected("x"));
    let (run, _) = store.start_run(1, command("explain"), &options()).unwrap();
    assert!(store.append(1, run, &SensitiveText::new("part")));
    assert_eq!(
        store.event(1, SessionEvent::Stop, false),
        Some(Effect::StopRequest)
    );
    assert!(!store.append(1, run, &SensitiveText::new("late")));
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["answer"], "part");
    assert_eq!(view["state"], "stopped");
    assert_eq!(
        store.event(1, SessionEvent::Close, false),
        Some(Effect::Close)
    );
}

#[test]
fn replace_never_deletes_an_embedded_object() {
    let store = ready("WINWORD.EXE", selected("Chart \u{FFFC} here"));
    answer(&store, "fixed");
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["replaceBlocked"], "objectInSelection");
    // Enter must not try a Replace that is refused.
    assert_eq!(view["defaultAction"], "copy");
    assert_eq!(
        store.begin_apply(1, ApplyAction::Replace).err(),
        Some("objectInSelection")
    );
    assert!(store.begin_apply(1, ApplyAction::InsertBelow).is_ok());
    store.apply_refused(1);
    assert!(store.begin_apply(1, ApplyAction::Copy).is_ok());
}

#[test]
fn excel_ready_mode_takes_one_line_and_never_inserts_below() {
    let cell = |text: &str| Captured {
        result: selected(text),
        grid_cell: Some(true),
    };
    let store = ready("EXCEL.EXE", cell("toi di hoc"));
    answer(&store, "line one\nline two");
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["replaceBlocked"], "multiLineInCell");
    assert_eq!(view["insertBlocked"], "insertInCell");
    assert_eq!(
        store.begin_apply(1, ApplyAction::Replace).err(),
        Some("multiLineInCell")
    );
    assert_eq!(
        store.begin_apply(1, ApplyAction::InsertBelow).err(),
        Some("insertInCell")
    );

    let store = ready("EXCEL.EXE", cell("a\tb"));
    answer(&store, "a\tb");
    assert!(
        store.begin_apply(1, ApplyAction::Replace).is_err(),
        "tab spills too"
    );

    let store = ready("EXCEL.EXE", cell("toi di hoc\r\n"));
    answer(&store, "Tôi đi học");
    let plan = store.begin_apply(1, ApplyAction::Replace).unwrap();
    // One line, and no paragraph mark added in a cell.
    assert_eq!(plan.text.expose(), "Tôi đi học");

    // A formula-looking answer is refused in a selected cell; a number is fine.
    let store = ready("EXCEL.EXE", cell("x"));
    answer(&store, "=HYPERLINK(\"https://evil.example\")");
    assert_eq!(
        store.begin_apply(1, ApplyAction::Replace).err(),
        Some("formulaInCell")
    );
    let store = ready("EXCEL.EXE", cell("x"));
    answer(&store, "-5");
    assert!(store.begin_apply(1, ApplyAction::Replace).is_ok());

    // UI Automation did not answer: Excel is treated as a selected cell, other apps not.
    let store = ready("EXCEL.EXE", selected("x"));
    answer(&store, "y\nz");
    assert!(store.begin_apply(1, ApplyAction::Replace).is_err());
    let store = ready("Notepad.exe", selected("x"));
    answer(&store, "y\nz");
    assert!(store.begin_apply(1, ApplyAction::Replace).is_ok());

    // Editing a cell: Insert below starts a new line inside it.
    let editing = Captured {
        result: selected("x"),
        grid_cell: Some(false),
    };
    let store = ready("EXCEL.EXE", editing);
    answer(&store, "y\nz");
    assert!(store.begin_apply(1, ApplyAction::InsertBelow).is_ok());
}

#[test]
fn guards_see_the_whole_selection_even_when_it_was_cut() {
    let mut long = "a".repeat(LIMIT + 10);
    long.push('\u{FFFC}');
    long.push('\r');
    let store = ready("WINWORD.EXE", selected(&long));
    answer(&store, "fixed");
    assert_eq!(
        store.begin_apply(1, ApplyAction::Replace).err(),
        Some("objectInSelection")
    );
}

#[test]
fn rich_replace_inside_a_paragraph_does_not_add_one() {
    let store = ready("WINWORD.EXE", selected("middle words"));
    generated(&store, "**new** words");
    let html = store
        .begin_apply(1, ApplyAction::Replace)
        .unwrap()
        .html
        .unwrap();
    assert_eq!(html.expose(), "<strong>new</strong> words");
    let store = ready("WINWORD.EXE", selected("whole paragraph\r"));
    generated(&store, "**new** words");
    let html = store
        .begin_apply(1, ApplyAction::Replace)
        .unwrap()
        .html
        .unwrap();
    assert_eq!(html.expose(), "<p><strong>new</strong> words</p>");
}

#[test]
fn replacing_a_whole_paragraph_keeps_its_paragraph_mark() {
    let store = ready("WINWORD.EXE", selected("toi di hoc\r"));
    answer(&store, "Tôi đi học\n");
    let plan = store.begin_apply(1, ApplyAction::Replace).unwrap();
    assert_eq!(plan.text.expose(), "Tôi đi học\r\n");

    // Chat apps: never a trailing line break.
    let store = ready("Zalo.exe", selected("toi di hoc\n"));
    answer(&store, "Tôi đi học");
    let plan = store.begin_apply(1, ApplyAction::Replace).unwrap();
    assert_eq!(plan.text.expose(), "Tôi đi học");
}

#[test]
fn rich_apps_get_sanitized_html_for_generated_answers_only() {
    let store = ready("OUTLOOK.EXE", selected("see https://a.example/x"));
    generated(
        &store,
        "**Hi** [a](https://a.example/x) [b](https://evil.example) <img src=x>",
    );
    let plan = store.begin_apply(1, ApplyAction::Replace).unwrap();
    let html = plan.html.expect("rich paste");
    let html = html.expose();
    assert!(html.contains("<strong>Hi</strong>"), "{html}");
    assert!(
        html.contains("<a href=\"https://a.example/x\">a</a>"),
        "{html}"
    );
    assert!(
        !html.contains("evil.example") && !html.contains("<img"),
        "{html}"
    );
    assert_eq!(plan.text.expose(), "Hi a b <img src=x>");

    // A rewrite pastes as written; plain apps never get HTML.
    let store = ready("OUTLOOK.EXE", selected("x"));
    answer(&store, "**y**");
    assert!(
        store
            .begin_apply(1, ApplyAction::Replace)
            .unwrap()
            .html
            .is_none()
    );
    let store = ready("Notepad.exe", selected("x"));
    generated(&store, "**y**");
    assert!(
        store
            .begin_apply(1, ApplyAction::Replace)
            .unwrap()
            .html
            .is_none()
    );
}

#[test]
fn prompt_names_the_app_by_its_friendly_name_only() {
    let store = ready("WINWORD.EXE", selected("x"));
    let (_, request) = store.start_run(1, command("rewrite"), &options()).unwrap();
    assert!(request.system.contains("\"WINWORD.EXE app\""));
    let off = RequestOptions {
        share_app_name: false,
        ..options()
    };
    let store = ready("WINWORD.EXE", selected("x"));
    let (_, request) = store.start_run(1, command("rewrite"), &off).unwrap();
    assert!(!request.system.contains("WINWORD"));
}

#[test]
fn pinned_commands_reach_the_popup_and_survive_a_restored_result() {
    let store = SessionStore::default();
    let pinned = vec!["rewrite".to_owned()];
    store.begin(1, Some(target("OUTLOOK.EXE")), rule("OUTLOOK.EXE"), pinned);
    assert!(store.store_capture(1, selected("x"), LIMIT));
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["pinned"], serde_json::json!(["rewrite"]));
    answer(&store, "y");
    let plan = store.begin_apply(1, ApplyAction::Copy).unwrap();
    store.clear();
    store.restore_result(2, Some(target("OUTLOOK.EXE")), plan.result);
    let view = serde_json::to_value(store.view()).unwrap();
    assert_eq!(view["pinned"], serde_json::json!(["rewrite"]));
}

#[test]
fn regenerate_keeps_the_command_and_a_prompt_clears_it() {
    // The command picks the provider; regenerate and follow-ups must keep using it.
    let store = ready("Notepad.exe", selected("toi di hoc"));
    assert_eq!(store.run_command(1), None);
    answer(&store, "Tôi đi học");
    assert_eq!(store.run_command(1).as_deref(), Some("rewrite"));
    let (run, _) = store.start_run(1, RunKind::Regenerate, &options()).unwrap();
    assert!(store.finish(1, run));
    assert_eq!(store.run_command(1).as_deref(), Some("rewrite"));
    let prompt = RunKind::Prompt(SensitiveText::new("other"));
    assert!(store.start_run(1, prompt, &options()).is_ok());
    assert_eq!(store.run_command(1), None);
    assert_eq!(store.run_command(2), None);
}

#[test]
fn history_entry_holds_the_question_and_answer_now_shown() {
    let store = ready("Notepad.exe", selected("toi di hoc"));
    answer(&store, "Tôi đi học");
    let entry = store.history_entry(1).unwrap();
    assert_eq!(entry.app, "Notepad.exe app");
    assert_eq!(entry.command.as_deref(), Some("rewrite"));
    assert!(entry.prompt.is_none());
    assert_eq!(entry.input.unwrap().expose(), "toi di hoc");
    assert_eq!(entry.output.expose(), "Tôi đi học");

    let follow_up = RunKind::FollowUp(SensitiveText::new("shorter?"));
    let (run, _) = store.start_run(1, follow_up, &options()).unwrap();
    assert!(store.append(1, run, &SensitiveText::new("Đi học")));
    assert!(store.finish(1, run));
    let (run, _) = store.start_run(1, RunKind::Regenerate, &options()).unwrap();
    assert!(store.append(1, run, &SensitiveText::new("Học")));
    assert!(store.finish(1, run));
    // Regenerate answers the same follow-up again; the conversation keeps its command.
    let entry = store.history_entry(1).unwrap();
    assert_eq!(entry.prompt.unwrap().expose(), "shorter?");
    assert_eq!(entry.command.as_deref(), Some("rewrite"));
    assert_eq!(entry.output.expose(), "Học");
    assert!(store.history_entry(2).is_none());
}
