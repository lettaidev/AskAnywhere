//! Size limit for text sent to the AI: longer selections are cut (the popup warns).

use crate::SensitiveText;

/// Characters (Unicode scalar values) sent at most.
pub const MAX_INPUT_CHARS: usize = 20_000;

/// `text` cut to [`MAX_INPUT_CHARS`], and whether it was cut.
pub fn limit_input(text: SensitiveText) -> (SensitiveText, bool) {
    match text.expose().char_indices().nth(MAX_INPUT_CHARS) {
        Some((cut_at, _)) => (SensitiveText::new(&text.expose()[..cut_at]), true),
        None => (text, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_unchanged() {
        let text = SensitiveText::new("xin chào");
        assert_eq!(limit_input(text.clone()), (text, false));
    }

    #[test]
    fn long_text_is_cut_on_a_char_boundary() {
        let text = SensitiveText::new("ệ".repeat(MAX_INPUT_CHARS + 5));
        let (cut, truncated) = limit_input(text);
        assert!(truncated);
        assert_eq!(cut.expose().chars().count(), MAX_INPUT_CHARS);

        let exact = SensitiveText::new("a".repeat(MAX_INPUT_CHARS));
        assert!(!limit_input(exact).1);
    }
}
