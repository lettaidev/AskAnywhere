//! Generated answers for apps that take rich text (Word, Outlook): Markdown → an HTML fragment
//! built only from an allowlist (p, br, strong, em, code, pre, ul, ol, li, blockquote, h1–h4,
//! a). The model's output is untrusted, so nothing it writes becomes markup by itself: HTML
//! it typed is kept as visible text (like the plain-text paste), images are dropped with
//! their alt text, and a link keeps its `<a>` only when its exact URL was in the user's own
//! text (selection or prompt) and is http(s) or mailto; otherwise only the link text stays.

use std::fmt::Write;

use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};

/// HTML fragment for `markdown`. `inputs` are the user's own texts.
pub fn to_sanitized_html(markdown: &str, inputs: &[&str]) -> String {
    let mut out = String::with_capacity(markdown.len() * 2);
    // Inside an image (nesting depth): everything in it is dropped with it.
    let mut in_image = 0usize;
    // Per open link: whether its `<a>` was written.
    let mut links: Vec<bool> = Vec::new();
    for event in Parser::new(markdown) {
        if in_image > 0 {
            match event {
                Event::Start(Tag::Image { .. }) => in_image += 1,
                Event::End(TagEnd::Image) => in_image -= 1,
                _ => {}
            }
            continue;
        }
        match event {
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                escape_into(&mut out, &text)
            }
            Event::Code(text) => {
                out.push_str("<code>");
                escape_into(&mut out, &text);
                out.push_str("</code>");
            }
            Event::SoftBreak => out.push('\n'),
            Event::HardBreak => out.push_str("<br>"),
            Event::Start(Tag::Image { .. }) => in_image = 1,
            Event::Start(Tag::Link { dest_url, .. }) => {
                let keep = link_allowed(&dest_url, inputs);
                if keep {
                    out.push_str("<a href=\"");
                    escape_into(&mut out, dest_url.trim());
                    out.push_str("\">");
                }
                links.push(keep);
            }
            Event::End(TagEnd::Link) => {
                if links.pop() == Some(true) {
                    out.push_str("</a>");
                }
            }
            Event::Start(tag) => out.push_str(open_tag(&tag)),
            Event::End(tag) => out.push_str(close_tag(tag)),
            // Rules, footnotes, task markers, math: not in the allowlist.
            _ => {}
        }
    }
    out
}

/// A fragment that is a single paragraph without its `<p>` wrapper, so a Replace in the
/// middle of a paragraph does not split it; anything else unchanged.
pub fn inline_single_paragraph(html: &str) -> &str {
    html.strip_prefix("<p>")
        .and_then(|rest| rest.strip_suffix("</p>"))
        .filter(|inner| !inner.contains("<p>") && !inner.contains("</p>"))
        .unwrap_or(html)
}

fn open_tag(tag: &Tag<'_>) -> &'static str {
    match tag {
        Tag::Paragraph => "<p>",
        Tag::Heading { level, .. } => match level {
            HeadingLevel::H1 => "<h1>",
            HeadingLevel::H2 => "<h2>",
            HeadingLevel::H3 => "<h3>",
            _ => "<h4>",
        },
        Tag::BlockQuote(_) => "<blockquote>",
        Tag::CodeBlock(_) => "<pre><code>",
        Tag::List(Some(_)) => "<ol>",
        Tag::List(None) => "<ul>",
        Tag::Item => "<li>",
        Tag::Emphasis => "<em>",
        Tag::Strong => "<strong>",
        _ => "",
    }
}

fn close_tag(tag: TagEnd) -> &'static str {
    match tag {
        TagEnd::Paragraph => "</p>",
        TagEnd::Heading(level) => match level {
            HeadingLevel::H1 => "</h1>",
            HeadingLevel::H2 => "</h2>",
            HeadingLevel::H3 => "</h3>",
            _ => "</h4>",
        },
        TagEnd::BlockQuote(_) => "</blockquote>",
        TagEnd::CodeBlock => "</code></pre>",
        TagEnd::List(true) => "</ol>",
        TagEnd::List(false) => "</ul>",
        TagEnd::Item => "</li>",
        TagEnd::Emphasis => "</em>",
        TagEnd::Strong => "</strong>",
        _ => "",
    }
}

/// A web or mail link whose exact URL the user wrote: the model cannot add a destination
/// the user did not already have.
fn link_allowed(url: &str, inputs: &[&str]) -> bool {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let scheme_ok = ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme) && lower.len() > scheme.len());
    scheme_ok && inputs.iter().any(|input| input.contains(url))
}

fn escape_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => {
                let _ = out.write_char(c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::to_sanitized_html;

    fn html(markdown: &str) -> String {
        to_sanitized_html(markdown, &[])
    }

    #[test]
    fn structure_and_emphasis_become_allowed_tags() {
        assert_eq!(
            html("# Title\n\nHello **bold** and *it*.\n\n- one\n- two\n\n1. first"),
            "<h1>Title</h1><p>Hello <strong>bold</strong> and <em>it</em>.</p>\
             <ul><li>one</li><li>two</li></ul><ol><li>first</li></ol>"
        );
        assert_eq!(html("##### Deep"), "<h4>Deep</h4>");
        assert_eq!(html("> quoted"), "<blockquote><p>quoted</p></blockquote>");
        assert_eq!(html("a  \nb"), "<p>a<br>b</p>");
    }

    #[test]
    fn code_is_escaped() {
        assert_eq!(html("`a<b>`"), "<p><code>a&lt;b&gt;</code></p>");
        assert_eq!(
            html("```\nif a < b && c\n```"),
            "<pre><code>if a &lt; b &amp;&amp; c\n</code></pre>"
        );
    }

    #[test]
    fn typed_html_stays_visible_text_never_markup() {
        let out =
            html("Hi <img src=x onerror=alert(1)> <span style=\"display:none\">secret</span>");
        assert!(!out.contains("<img"), "{out}");
        assert!(!out.contains("<span"), "{out}");
        assert!(out.contains("&lt;img src=x onerror=alert(1)&gt;"), "{out}");
        // Hidden text is no longer hidden: the user sees what is pasted.
        assert!(out.contains("secret"), "{out}");
        let block = html("<div onclick=\"x()\">\n<b>bold</b>\n</div>");
        assert!(!block.contains("<div") && !block.contains("<b>"), "{block}");
    }

    #[test]
    fn single_paragraph_can_be_pasted_inline() {
        use super::inline_single_paragraph;
        assert_eq!(
            inline_single_paragraph("<p>a <strong>b</strong></p>"),
            "a <strong>b</strong>"
        );
        assert_eq!(
            inline_single_paragraph("<p>a</p><p>b</p>"),
            "<p>a</p><p>b</p>"
        );
        assert_eq!(
            inline_single_paragraph("<ul><li>a</li></ul>"),
            "<ul><li>a</li></ul>"
        );
    }

    #[test]
    fn images_are_dropped_with_their_alt_text() {
        assert_eq!(
            html("See ![tracking *pixel*](https://evil.example/p.png) here"),
            "<p>See  here</p>"
        );
    }

    #[test]
    fn links_survive_only_if_the_user_wrote_the_url() {
        let selection = "Docs: https://docs.example.com/guide and more";
        let markdown =
            "Read [the guide](https://docs.example.com/guide) or [this](https://evil.example/x).";
        assert_eq!(
            to_sanitized_html(markdown, &[selection]),
            "<p>Read <a href=\"https://docs.example.com/guide\">the guide</a> or this.</p>"
        );
        // Even a URL the user wrote is text unless it is a web or mail link.
        let script = "[go](javascript:alert(1))";
        assert_eq!(
            to_sanitized_html(script, &["javascript:alert(1)"]),
            "<p>go</p>"
        );
        let quote = "[q](https://a.example/?q=\"x\")";
        assert_eq!(
            to_sanitized_html(quote, &["https://a.example/?q=\"x\""]),
            "<p><a href=\"https://a.example/?q=&quot;x&quot;\">q</a></p>"
        );
    }
}
