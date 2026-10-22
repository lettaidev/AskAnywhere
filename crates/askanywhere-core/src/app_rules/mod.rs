//! Per-app rules: built-in presets now, user overrides later.

pub mod app_rule_resolver;
pub mod app_rule_schema;
pub mod builtin_app_presets;

pub use app_rule_resolver::resolve;
pub use app_rule_schema::{AppRule, CaptureStrategy, NewlineKey, RiskClass};
