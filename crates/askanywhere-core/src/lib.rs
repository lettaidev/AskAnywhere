//! AskAnywhere core: platform-agnostic logic.
//!
//! Invariant: this crate never depends on `windows` or `tauri`; platform code lives in
//! `askanywhere-platform`, app-shell code in `src-tauri`.

pub mod logging;
pub mod sensitive_text;

pub use sensitive_text::SensitiveText;
