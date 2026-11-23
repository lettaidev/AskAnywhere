//! Launch screen: a small "AskAnywhere is running" window shown when the user starts the app
//! (or starts it again while it runs), since the app itself has no window until the hotkey is
//! pressed. Not shown on a Windows-startup launch (`AUTOSTART_FLAG`) or when the first-run
//! guide opens (a second launch then brings the guide to the front instead). Closes itself
//! after `SHOW_FOR`, or on a click. Never takes focus, so the user's app stays in front. Its page gets the language, theme and hotkey in the URL
//! fragment; its capability grants only closing itself.

use std::ffi::OsString;
use std::time::Duration;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime, Url, WebviewUrl, WebviewWindowBuilder};

use crate::app_state::AppServices;
use crate::hotkey_manager::HotkeyManager;
use crate::hotkey_text;
use crate::onboarding_window::{self, ONBOARDING_LABEL};
use crate::tool_window;

pub const LAUNCH_LABEL: &str = "launch";

/// Added to the Windows startup (Run) entry, so a login start stays silent.
pub const AUTOSTART_FLAG: &str = "--autostart";

const SHOW_FOR: Duration = Duration::from_secs(3);
const SIZE: (f64, f64) = (360.0, 200.0);

/// Number of the latest show: a close timer only closes the window of its own show, so a
/// second launch restarts the countdown. Held across lookup + build + timer start, so two
/// shows at once (a quick double launch while WebView2 starts) never build two windows, and
/// across a timer's compare-and-close. Never taken on the main thread: building a window
/// waits on it.
static LATEST_SHOW: Mutex<u64> = Mutex::new(0);

/// Whether the process was started by the Windows startup entry.
pub fn is_autostart<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    args.into_iter().any(|arg| arg.into() == AUTOSTART_FLAG)
}

/// Shows the launch screen, or restarts its countdown if it is already up. Never call on the
/// main thread (building a webview there deadlocks on Windows).
pub fn show<R: Runtime>(app: &AppHandle<R>) {
    let mut latest = LATEST_SHOW.lock();
    // Already up (second launch): keep it as it is, only the countdown restarts.
    if app.get_webview_window(LAUNCH_LABEL).is_none() {
        let page = format!("launch.html#{}", fragment(app));
        let built = WebviewWindowBuilder::new(app, LAUNCH_LABEL, WebviewUrl::App(page.into()))
            .title("AskAnywhere")
            .inner_size(SIZE.0, SIZE.1)
            .center()
            .decorations(false)
            .shadow(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .focused(false)
            .build();
        match built {
            Ok(window) => {
                tool_window::disable_browser_shortcuts(&window);
                tracing::info!("launch screen shown");
            }
            Err(e) => {
                tracing::warn!(error = %e, "launch screen not created");
                return;
            }
        }
    }
    *latest += 1;
    let generation = *latest;
    let app = app.clone();
    let timer = std::thread::Builder::new()
        .name("launch-screen-timer".into())
        .spawn(move || {
            std::thread::sleep(SHOW_FOR);
            let latest = LATEST_SHOW.lock();
            if *latest == generation {
                close(&app);
            }
        });
    if let Err(e) = timer {
        // Still closes on a click.
        tracing::warn!(error = %e, "launch screen timer not started");
    }
}

/// Starting the app again while it runs: brings the first-run guide to the front when it is
/// open (it already shows the app runs), else shows the launch screen. Never on the main
/// thread.
pub fn second_launch<R: Runtime>(app: &AppHandle<R>) {
    if app.get_webview_window(ONBOARDING_LABEL).is_some() {
        onboarding_window::open(app);
    } else {
        show(app);
    }
}

/// The page's click (async: closing a webview from the main thread's command handler
/// would wait on itself).
#[tauri::command]
pub async fn close_launch_screen<R: Runtime>(app: AppHandle<R>) {
    close(&app);
}

fn close<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(LAUNCH_LABEL)
        && let Err(e) = window.close()
    {
        tracing::warn!(error = %e, "launch screen not closed");
    }
}

/// What the page shows, as `lang=…&theme=…[&hotkey=…]`.
fn fragment<R: Runtime>(app: &AppHandle<R>) -> String {
    let settings = app.state::<AppServices>().settings().map(|s| s.get());
    let hotkeys = app.state::<HotkeyManager>();
    // Promise the hotkey only while pressing it actually opens the popup.
    let hotkey = (hotkeys.is_registered() && !hotkeys.is_paused())
        .then(|| hotkey_text::format(&hotkeys.main()));
    fragment_text(
        settings.as_ref().map(|s| s.language),
        settings.as_ref().map(|s| s.theme),
        hotkey.as_deref(),
    )
}

/// Form-encoded page parameters; missing settings mean "system".
fn fragment_text(
    language: Option<impl Serialize>,
    theme: Option<impl Serialize>,
    hotkey: Option<&str>,
) -> String {
    let name = |value: Option<serde_json::Value>| {
        value
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "system".to_owned())
    };
    let language = name(language.and_then(|l| serde_json::to_value(l).ok()));
    let theme = name(theme.and_then(|t| serde_json::to_value(t).ok()));
    let mut url = Url::parse("app:launch").expect("static URL");
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("lang", &language)
            .append_pair("theme", &theme);
        if let Some(hotkey) = hotkey {
            pairs.append_pair("hotkey", hotkey);
        }
    }
    url.query().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use askanywhere_core::settings::{UiLanguage, UiTheme};

    #[test]
    fn autostart_flag_is_found_anywhere_in_the_arguments() {
        assert!(is_autostart(["askanywhere.exe", "--autostart"]));
        assert!(is_autostart(["askanywhere.exe", "--other", "--autostart"]));
    }

    #[test]
    fn other_launches_are_not_autostart() {
        assert!(!is_autostart(["askanywhere.exe"]));
        assert!(!is_autostart(["askanywhere.exe", "--uninstall-cleanup"]));
        assert!(!is_autostart([
            "askanywhere.exe",
            "--autostart-x",
            "autostart"
        ]));
        assert!(!is_autostart(Vec::<OsString>::new()));
    }

    #[test]
    fn fragment_carries_language_theme_and_encoded_hotkey() {
        let text = fragment_text(
            Some(UiLanguage::Vi),
            Some(UiTheme::Dark),
            Some("Ctrl+Alt+Space"),
        );
        assert_eq!(text, "lang=vi&theme=dark&hotkey=Ctrl%2BAlt%2BSpace");
    }

    #[test]
    fn fragment_without_settings_or_hotkey_falls_back_to_system() {
        let text = fragment_text(None::<UiLanguage>, None::<UiTheme>, None);
        assert_eq!(text, "lang=system&theme=system");
    }
}
