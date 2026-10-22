//! Size limit for text sent to the AI: longer selections are cut (the popup warns).

use std::ops::RangeInclusive;

use crate::SensitiveText;

/// Characters (Unicode scalar values) sent at most, unless the user changed it.
pub const DEFAULT_MAX_INPUT_CHARS: u32 = 20_000;
/// Limits the user can choose.
pub const MAX_INPUT_CHARS_RANGE: RangeInclusive<u32> = 1_000..=100_000;

/// `text` cut to `max_chars` characters, and whether it was cut.
pub fn limit_input(text: SensitiveText, max_chars: usize) -> (SensitiveText, bool) {
    match text.expose().char_indices().nth(max_chars) {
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
        assert_eq!(limit_input(text.clone(), 1_000), (text, false));
    }

    #[test]
    fn long_text_is_cut_on_a_char_boundary() {
        let text = SensitiveText::new("ệ".repeat(1_005));
        let (cut, truncated) = limit_input(text, 1_000);
        assert!(truncated);
        assert_eq!(cut.expose().chars().count(), 1_000);

        let exact = SensitiveText::new("a".repeat(1_000));
        assert!(!limit_input(exact, 1_000).1);
    }
}
