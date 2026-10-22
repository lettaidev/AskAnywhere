//! Incremental Server-Sent Events parser: bytes in (split anywhere, even inside a UTF-8
//! character), the `data` payload of each complete event out.

use super::provider_error::ProviderError;

/// Longest line kept while waiting for its end; more means a broken or hostile server.
const MAX_LINE_BYTES: usize = 1024 * 1024;

#[derive(Default)]
pub struct SseParser {
    line: Vec<u8>,
    data: Option<String>,
}

impl SseParser {
    /// Feeds the next chunk; returns the events it completed.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<String>, ProviderError> {
        let mut events = Vec::new();
        for &byte in chunk {
            if byte != b'\n' {
                self.line.push(byte);
                if self.line.len() > MAX_LINE_BYTES {
                    return Err(ProviderError::BadResponse);
                }
                continue;
            }
            if self.line.last() == Some(&b'\r') {
                self.line.pop();
            }
            let line = std::mem::take(&mut self.line);
            let line = String::from_utf8(line).map_err(|_| ProviderError::BadResponse)?;
            if line.is_empty() {
                events.extend(self.data.take());
            } else {
                self.field(&line);
            }
        }
        Ok(events)
    }

    fn field(&mut self, line: &str) {
        // `:` starts a comment (keep-alive); fields other than `data` are not used.
        let Some(value) = line.strip_prefix("data") else {
            return;
        };
        let value = match value.strip_prefix(':') {
            Some(value) => value.strip_prefix(' ').unwrap_or(value),
            None if value.is_empty() => "",
            None => return, // e.g. `database: x` is another field
        };
        match &mut self.data {
            Some(data) => {
                data.push('\n');
                data.push_str(value);
            }
            None => self.data = Some(value.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_in_pieces(input: &[u8], piece: usize) -> Vec<String> {
        let mut parser = SseParser::default();
        input
            .chunks(piece)
            .flat_map(|chunk| parser.push(chunk).unwrap())
            .collect()
    }

    #[test]
    fn events_survive_any_split() {
        let input = "data: {\"a\":\"xin chào\"}\n\n: keep-alive\n\ndata:[DONE]\r\n\r\n".as_bytes();
        for piece in 1..input.len() {
            assert_eq!(
                parse_in_pieces(input, piece),
                ["{\"a\":\"xin chào\"}", "[DONE]"],
                "piece size {piece}"
            );
        }
    }

    #[test]
    fn multi_line_data_and_other_fields() {
        let input = b"event: message\nid: 1\ndata: one\ndata: two\nretry: 5\n\n";
        assert_eq!(parse_in_pieces(input, 64), ["one\ntwo"]);
    }

    #[test]
    fn comment_only_events_produce_nothing() {
        assert!(parse_in_pieces(b": ping\n\n: ping\n\n", 3).is_empty());
    }

    #[test]
    fn unfinished_event_is_kept_until_blank_line() {
        let mut parser = SseParser::default();
        assert!(parser.push(b"data: par").unwrap().is_empty());
        assert!(parser.push(b"tial\n").unwrap().is_empty());
        assert_eq!(parser.push(b"\n").unwrap(), ["partial"]);
    }

    #[test]
    fn invalid_utf8_is_an_error() {
        let mut parser = SseParser::default();
        assert!(parser.push(b"data: \xff\n\n").is_err());
    }
}
