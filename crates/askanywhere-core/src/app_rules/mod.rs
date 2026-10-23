//! Per-app rules: built-in presets with the user's changes on top.

pub mod app_rule_resolver;
pub mod app_rule_schema;
pub mod app_rule_settings;
pub mod builtin_app_presets;

pub use app_rule_resolver::{AppRuleOverrides, app_key, pinned_commands, preset_rule, resolve};
pub use app_rule_schema::{
    AppRule, AppRuleOverride, CaptureStrategy, NewlineKey, PasteFormat, RiskClass,
};
