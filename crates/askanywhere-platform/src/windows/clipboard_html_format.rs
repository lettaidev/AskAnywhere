//! Encoding an HTML fragment as the Windows "HTML Format" (CF_HTML) clipboard payload:
//! UTF-8 with a header of byte offsets to the document and the fragment.

const PREFIX: &str = "<html><body>\r\n<!--StartFragment-->";
const SUFFIX: &str = "<!--EndFragment-->\r\n</body></html>";

/// CF_HTML bytes for `fragment` (already-escaped HTML), NUL-terminated.
pub fn cf_html(fragment: &str) -> Vec<u8> {
    // Offsets are fixed-width, so the header length does not depend on their values.
    let start_html = header(0, 0, 0, 0).len();
    let start_fragment = start_html + PREFIX.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + SUFFIX.len();
    let mut bytes = format!(
        "{}{PREFIX}{fragment}{SUFFIX}",
        header(start_html, end_html, start_fragment, end_fragment)
    )
    .into_bytes();
    bytes.push(0);
    bytes
}

fn header(
    start_html: usize,
    end_html: usize,
    start_fragment: usize,
    end_fragment: usize,
) -> String {
    format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\n\
         StartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
    )
}

#[cfg(test)]
mod tests {
    use super::cf_html;

    fn offset(text: &str, key: &str) -> usize {
        let start = text.find(key).unwrap() + key.len();
        text[start..start + 10].parse().unwrap()
    }

    #[test]
    fn offsets_point_at_fragment_and_document() {
        let fragment = "<b>XIN CHÀO</b>";
        let bytes = cf_html(fragment);
        assert_eq!(bytes.last(), Some(&0));
        let text = std::str::from_utf8(&bytes[..bytes.len() - 1]).unwrap();
        let (sf, ef) = (offset(text, "StartFragment:"), offset(text, "EndFragment:"));
        assert_eq!(&text[sf..ef], fragment);
        assert!(text[offset(text, "StartHTML:")..].starts_with("<html>"));
        assert_eq!(offset(text, "EndHTML:"), text.len());
    }
}
