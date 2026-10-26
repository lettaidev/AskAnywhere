//! AskAnywhere core: platform-agnostic logic.
//!
//! Invariant: this crate never depends on `windows` or `tauri`; platform code lives in
//! `askanywhere-platform`, app-shell code in `src-tauri`.

pub mod app_rules;
pub mod builtin_commands;
pub mod command_catalog;
pub mod history;
pub mod image_prompt_builder;
pub mod logging;
pub mod markdown_to_plain_text;
pub mod markdown_to_sanitized_html;
pub mod prompt_builder;
pub mod providers;
pub mod sensitive_image;
pub mod sensitive_text;
pub mod session_state_table;
pub mod settings;
pub mod text_limits;

pub use sensitive_image::SensitiveImage;
pub use sensitive_text::SensitiveText;
