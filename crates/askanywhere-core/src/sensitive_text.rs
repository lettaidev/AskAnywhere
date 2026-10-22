//! `SensitiveText`: wrapper for any user-authored text (selections, prompts, AI output).
//!
//! `Debug` and `Display` print only `<redacted len=N>` so user content can never leak
//! into logs, panics or error messages by formatting. Access the content explicitly
//! with [`SensitiveText::expose`]. Deliberately has no `Deref`, `AsRef<str>` or serde
//! impls, so every read of the raw text is a visible call site.

use std::fmt;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SensitiveText(String);

impl SensitiveText {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// Raw content. Never pass the result to a logger or error message.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn into_exposed(self) -> String {
        self.0
    }

    /// Appends more text (e.g. the next piece of a streamed answer).
    pub fn push_str(&mut self, text: &str) {
        self.0.push_str(text);
    }

    /// Length in bytes (UTF-8). Safe to log.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<String> for SensitiveText {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl fmt::Debug for SensitiveText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<redacted len={}>", self.0.len())
    }
}

impl fmt::Display for SensitiveText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::SensitiveText;

    const CANARY: &str = "CANARY-7f3a secret paragraph";

    #[test]
    fn debug_and_display_never_contain_content() {
        let text = SensitiveText::new(CANARY);
        for rendered in [
            format!("{text:?}"),
            format!("{text:#?}"),
            format!("{text}"),
            format!("{:?}", Some(&text)),
            format!("{:?}", vec![text.clone()]),
        ] {
            assert!(!rendered.contains("CANARY"), "leaked: {rendered}");
            assert!(
                rendered.contains("<redacted len=28>"),
                "unexpected: {rendered}"
            );
        }
    }

    #[test]
    fn expose_returns_content() {
        let text = SensitiveText::from(CANARY.to_owned());
        assert_eq!(text.expose(), CANARY);
        assert_eq!(text.len(), CANARY.len());
        assert_eq!(text.into_exposed(), CANARY);
    }
}
