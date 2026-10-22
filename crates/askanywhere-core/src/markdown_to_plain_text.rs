//! Answer text for pasting. Generated answers: Markdown → plain text (markers stripped,
//! structure kept as line breaks and simple list prefixes; HTML-looking text such as
//! `Dear <Name>` or `List<T>` is kept as typed). Rewrites of the user's own text: pasted as
//! written, so the user's own Markdown or markup survives.

use pulldown_cmark::{Event, Parser, Tag, TagEnd};

pub fn to_plain_text(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    // Next item number per open list (`None` = bullet list).
    let mut lists: Vec<Option<u64>> = Vec::new();
    for event in Parser::new(markdown) {
        match event {
            // A plain-text paste never renders HTML, so it is kept as literal text.
            Event::Text(text) | Event::Code(text) | Event::Html(text) | Event::InlineHtml(text) => {
                out.push_str(&text)
            }
            Event::SoftBreak | Event::HardBreak => out.push('\n'),
            Event::Start(Tag::List(first)) => {
                end_line(&mut out);
                lists.push(first);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
                if lists.is_empty() {
                    end_line(&mut out);
                    out.push('\n');
                }
            }
            Event::Start(Tag::Item) => {
                end_line(&mut out);
                out.push_str(&"  ".repeat(lists.len().saturating_sub(1)));
                match lists.last_mut() {
                    Some(Some(number)) => {
                        out.push_str(&format!("{number}. "));
                        *number += 1;
                    }
                    _ => out.push_str("- "),
                }
            }
            Event::End(TagEnd::Paragraph) => {
                // Paragraphs inside list items stay on the item's line.
                if lists.is_empty() {
                    out.push_str("\n\n");
                }
            }
            Event::End(TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::BlockQuote(_)) => {
                end_line(&mut out);
                out.push('\n');
            }
            Event::TaskListMarker(done) => out.push_str(if done { "[x] " } else { "[ ] " }),
            // Rules, emphasis, links (text kept), etc.
            _ => {}
        }
    }
    out.trim_end().to_owned()
}

/// A rewrite of the user's text, pasted as written: trimmed, and unwrapped if the model put
/// the whole answer in one code fence.
pub fn as_written(answer: &str) -> String {
    let answer = answer.trim();
    let fenced = answer
        .strip_prefix("```")
        .and_then(|rest| rest.strip_suffix("```"))
        .and_then(|inner| inner.split_once('\n'))
        .filter(|(_, body)| !body.contains("```"));
    match fenced {
        // The first line is the fence's language tag (often empty).
        Some((_, body)) => body.trim_end().to_owned(),
        None => answer.to_owned(),
    }
}

fn end_line(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::{as_written, to_plain_text};

    #[test]
    fn strips_inline_markers() {
        assert_eq!(
            to_plain_text("Hello **bold**, *it*, `code` and [link](https://x.y)."),
            "Hello bold, it, code and link."
        );
    }

    #[test]
    fn keeps_paragraphs_and_line_breaks() {
        assert_eq!(to_plain_text("One\ntwo\n\nThree"), "One\ntwo\n\nThree");
        assert_eq!(to_plain_text("# Title\n\nBody"), "Title\n\nBody");
    }

    #[test]
    fn lists_get_simple_prefixes() {
        assert_eq!(to_plain_text("- a\n- b\n\nAfter"), "- a\n- b\n\nAfter");
        assert_eq!(to_plain_text("3. a\n4. b"), "3. a\n4. b");
        assert_eq!(to_plain_text("- a\n  - b"), "- a\n  - b");
    }

    #[test]
    fn code_blocks_keep_content() {
        assert_eq!(to_plain_text("```\nlet x = 1;\n```"), "let x = 1;");
    }

    #[test]
    fn html_looking_text_is_kept() {
        assert_eq!(to_plain_text("Dear <Name>,"), "Dear <Name>,");
        assert_eq!(
            to_plain_text("Use List<String> here"),
            "Use List<String> here"
        );
        assert_eq!(
            to_plain_text("<div>block</div>\n\nok"),
            "<div>block</div>\nok"
        );
    }

    #[test]
    fn rewrites_are_pasted_as_written() {
        let own = "**Tôi** đi học & <b>x</b> \\_y\\_";
        assert_eq!(as_written(&format!("  {own}\n")), own);
        assert_eq!(as_written("```markdown\n# T\nbody\n```\n"), "# T\nbody");
        let two_fences = "```\na\n```\nb\n```\nc\n```";
        assert_eq!(as_written(two_fences), two_fences);
    }

    #[test]
    fn vietnamese_text_is_untouched() {
        assert_eq!(
            to_plain_text("Xin chào, **thế giới**!"),
            "Xin chào, thế giới!"
        );
    }
}
