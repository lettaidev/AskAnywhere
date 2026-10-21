//! Navigation lock: every webview may only navigate within the app origin.
//!
//! Registered as a plugin so it covers all windows, including ones created later. Blocks
//! LLM-output links, `data:`/`about:` pages and anything else outside the bundled UI.
//! External links must go through an explicit, user-confirmed opener call instead.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime, Url};

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("navigation-guard")
        .on_navigation(|webview, url| {
            let dev_url = dev_server_url(&webview.config().build);
            let allowed = is_app_origin(url, dev_url);
            if !allowed {
                // Scheme only: the URL itself may carry user or model text.
                tracing::warn!(
                    scheme = url.scheme(),
                    "blocked navigation outside app origin"
                );
            }
            allowed
        })
        .build()
}

/// The Vite dev server is an app origin only when Tauri itself runs in dev mode (`tauri dev`,
/// debug build); bundled builds never trust it.
fn dev_server_url(build: &tauri::utils::config::BuildConfig) -> Option<&Url> {
    if cfg!(debug_assertions) && tauri::is_dev() {
        build.dev_url.as_ref()
    } else {
        None
    }
}

/// The app origin is exactly the one Tauri serves bundled assets from: `http://tauri.localhost`
/// on Windows (WebView2, `useHttpsScheme: false`), `tauri://localhost` elsewhere. The dev
/// server origin is also accepted when given.
pub(crate) fn is_app_origin(url: &Url, dev_url: Option<&Url>) -> bool {
    if dev_url.is_some_and(|dev| dev.origin() == url.origin()) {
        return true;
    }
    if cfg!(windows) {
        url.scheme() == "http" && url.host_str() == Some("tauri.localhost") && url.port().is_none()
    } else {
        url.scheme() == "tauri" && url.host_str() == Some("localhost")
    }
}

#[cfg(test)]
mod tests {
    use super::is_app_origin;
    use tauri::Url;

    fn url(s: &str) -> Url {
        s.parse().unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn allows_only_the_served_app_origin() {
        for ok in [
            "http://tauri.localhost/index.html",
            "http://tauri.localhost/settings.html#x",
        ] {
            assert!(is_app_origin(&url(ok), None), "{ok}");
        }
        for other_scheme in ["https://tauri.localhost/", "tauri://localhost/index.html"] {
            assert!(!is_app_origin(&url(other_scheme), None), "{other_scheme}");
        }
    }

    #[test]
    fn blocks_external_and_lookalike_urls() {
        for bad in [
            "https://example.com/",
            "http://tauri.localhost.evil.com/",
            "http://evil.com/?tauri.localhost",
            "http://tauri.localhost:8080/",
            "http://user@evil.com/",
            "about:blank",
            "data:text/html,<script>alert(1)</script>",
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
            "http://localhost:1420/",
        ] {
            assert!(!is_app_origin(&url(bad), None), "{bad}");
        }
    }

    #[test]
    fn dev_server_allowed_only_on_exact_origin() {
        let dev = url("http://localhost:1420");
        assert!(is_app_origin(
            &url("http://localhost:1420/index.html"),
            Some(&dev)
        ));
        assert!(!is_app_origin(&url("http://localhost:1421/"), Some(&dev)));
        assert!(!is_app_origin(&url("https://localhost:1420/"), Some(&dev)));
    }
}
