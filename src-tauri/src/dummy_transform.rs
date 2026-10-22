//! Stand-in for the AI transform until providers exist: uppercase, plus a bold HTML copy so
//! rich-text targets show that the HTML format was pasted.

use askanywhere_core::SensitiveText;
use askanywhere_platform::paste::PastePayload;

pub fn transform(text: &SensitiveText) -> PastePayload {
    let upper = text.expose().to_uppercase();
    let html = format!("<b>{}</b>", escape_html(&upper));
    PastePayload {
        plain: SensitiveText::from(upper),
        html: Some(SensitiveText::from(html)),
    }
}

fn escape_html(text: &str) -> String {
    let mut html = String::with_capacity(text.len());
    for ch in text.replace("\r\n", "\n").chars() {
        match ch {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            '\n' => html.push_str("<br>"),
            _ => html.push(ch),
        }
    }
    html
}

#[cfg(test)]
mod tests {
    use askanywhere_core::SensitiveText;

    use super::transform;

    #[test]
    fn transform_uppercases_and_escapes_html() {
        let payload = transform(&SensitiveText::new("xin chào <b>&\r\nđ"));
        assert_eq!(payload.plain.expose(), "XIN CHÀO <B>&\r\nĐ");
        assert_eq!(
            payload.html.unwrap().expose(),
            "<b>XIN CHÀO &lt;B&gt;&amp;<br>Đ</b>"
        );
    }
}
