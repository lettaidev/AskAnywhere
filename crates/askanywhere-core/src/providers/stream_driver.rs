//! Sending a request and reading the answer, the same for every API format: the
//! first-token and idle timeouts, the SSE byte stream, the "thinking" signal and how an
//! answer ends. Protocols plug in through [`Exchange`]. Dropping a returned stream drops the
//! response body, which cancels the HTTP request.

use std::collections::VecDeque;
use std::time::Duration;

use futures_util::stream::{self, BoxStream, StreamExt};
use reqwest::{RequestBuilder, Url};
use secrecy::SecretString;
use tokio::time::{Instant, timeout_at};

use super::sse_stream_parser::SseParser;
use super::{ChatRequest, ProviderError, StreamEvent, Timeouts};
use crate::SensitiveText;

/// Longest error body read for its message, and how long we wait for it.
const MAX_ERROR_BODY: usize = 64 * 1024;
const ERROR_BODY_WAIT: Duration = Duration::from_secs(5);
/// Longest non-streamed reply or model list.
const MAX_BODY: usize = 8 * 1024 * 1024;

/// One API format's side of an exchange.
#[derive(Clone, Copy)]
pub(super) struct Exchange {
    pub chat_url: fn(&Url) -> Url,
    pub models_url: fn(&Url) -> Url,
    /// `(model, request, stream, max_tokens)` → JSON body.
    pub body: fn(&str, &ChatRequest, bool, u32) -> serde_json::Value,
    pub authorize: fn(RequestBuilder, Option<&SecretString>) -> RequestBuilder,
    /// One SSE `data` payload.
    pub parse_event: fn(&str) -> Result<Chunk, ProviderError>,
    /// A whole non-streamed reply.
    pub parse_reply: fn(&[u8]) -> Result<Chunk, ProviderError>,
}

/// What one stream event (or a whole reply) says.
#[derive(Default)]
pub(super) struct Chunk {
    pub text: Option<SensitiveText>,
    /// Reasoning content (not shown, but the model is working).
    pub thinking: bool,
    pub end: Option<End>,
}

impl Chunk {
    /// Real progress (text, reasoning, an end): ends the first-token wait. Announcements
    /// servers send at once (`message_start`, a role-only delta) and keep-alives do not, so
    /// the provider's first-token timeout (long for local models) really applies.
    fn progress(&self) -> bool {
        self.text.is_some() || self.thinking || self.end.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    /// The model finished its answer (more events, like usage, may still follow).
    Complete,
    /// Stopped at the output token limit.
    CutOff,
    /// Refused or filtered.
    Blocked,
    /// The stream's own end marker (`[DONE]`, `message_stop`).
    Closed,
}

type Piece = Result<StreamEvent, ProviderError>;

/// Streams the answer of `http` (a streaming request).
pub(super) fn stream(
    http: RequestBuilder,
    timeouts: Timeouts,
    parse: fn(&str) -> Result<Chunk, ProviderError>,
) -> BoxStream<'static, Piece> {
    let deadline = Instant::now() + timeouts.first_token;
    let start = async move {
        let response = send(http, deadline).await?;
        Ok(Answer {
            body: response.bytes_stream().boxed(),
            parser: SseParser::default(),
            parse,
            events: VecDeque::new(),
            pending: VecDeque::new(),
            deadline,
            idle: timeouts.idle,
            progress: false,
            finished: false,
            said_thinking: false,
            said_text: false,
            stopped: false,
        })
    };
    stream::once(start)
        .flat_map(|started| match started {
            Ok(answer) => stream::unfold(Some(answer), next_piece).left_stream(),
            Err(e) => stream::iter([Err(e)]).right_stream(),
        })
        .boxed()
}

/// The answer of `http` (a non-streaming request) as a stream of one text piece.
pub(super) fn reply(
    http: RequestBuilder,
    timeouts: Timeouts,
    parse: fn(&[u8]) -> Result<Chunk, ProviderError>,
) -> BoxStream<'static, Piece> {
    let deadline = Instant::now() + timeouts.first_token + timeouts.idle;
    let read = async move { parse(&fetch(http, deadline).await?) };
    stream::once(read)
        .flat_map(|chunk| {
            let mut pieces = Vec::new();
            match chunk {
                Ok(chunk) => {
                    pieces.extend(chunk.text.map(|text| Ok(StreamEvent::Text(text))));
                    pieces.extend(end_error(chunk.end).map(Err));
                }
                Err(e) => pieces.push(Err(e)),
            }
            stream::iter(pieces)
        })
        .boxed()
}

/// Sends `http` and reads the whole successful body before `deadline`.
pub(super) async fn fetch(
    http: RequestBuilder,
    deadline: Instant,
) -> Result<Vec<u8>, ProviderError> {
    let response = send(http, deadline).await?;
    let mut body = Vec::new();
    let mut chunks = response.bytes_stream();
    loop {
        match timeout_at(deadline, chunks.next()).await {
            Err(_) => return Err(ProviderError::Timeout),
            Ok(None) => return Ok(body),
            Ok(Some(Err(e))) => return Err(ProviderError::from_reqwest(&e)),
            Ok(Some(Ok(chunk))) => body.extend_from_slice(&chunk),
        }
        if body.len() > MAX_BODY {
            return Err(ProviderError::BadResponse);
        }
    }
}

/// Sends `http`; a non-success status becomes `Http` with the provider's message.
async fn send(http: RequestBuilder, deadline: Instant) -> Result<reqwest::Response, ProviderError> {
    let response = match timeout_at(deadline, http.send()).await {
        Err(_) => return Err(ProviderError::Timeout),
        Ok(Err(e)) => return Err(ProviderError::from_reqwest(&e)),
        Ok(Ok(response)) => response,
    };
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let mut body = Vec::new();
    let mut chunks = response.bytes_stream();
    let wait = Instant::now() + ERROR_BODY_WAIT;
    while let Ok(Some(Ok(chunk))) = timeout_at(wait, chunks.next()).await {
        body.extend_from_slice(&chunk);
        if body.len() >= MAX_ERROR_BODY {
            break;
        }
    }
    Err(ProviderError::http(status.as_u16(), &body))
}

fn end_error(end: Option<End>) -> Option<ProviderError> {
    match end {
        Some(End::CutOff) => Some(ProviderError::CutOff),
        Some(End::Blocked) => Some(ProviderError::ContentBlocked),
        _ => None,
    }
}

struct Answer {
    body: BoxStream<'static, reqwest::Result<bytes::Bytes>>,
    parser: SseParser,
    parse: fn(&str) -> Result<Chunk, ProviderError>,
    /// Complete SSE payloads not handled yet.
    events: VecDeque<String>,
    /// Pieces ready to hand out.
    pending: VecDeque<Piece>,
    /// First-token deadline (until the first real progress).
    deadline: Instant,
    idle: Duration,
    progress: bool,
    /// The model said it finished: the answer is complete even without an end marker.
    finished: bool,
    said_thinking: bool,
    said_text: bool,
    /// Nothing more after `pending` (end marker, or an error queued).
    stopped: bool,
}

impl Answer {
    fn fail(&mut self, error: ProviderError) {
        self.pending.push_back(Err(error));
        self.stopped = true;
    }

    fn handle(&mut self, data: &str) {
        let chunk = match (self.parse)(data) {
            Ok(chunk) => chunk,
            Err(e) => return self.fail(e),
        };
        self.progress |= chunk.progress();
        if chunk.thinking && !self.said_thinking && !self.said_text {
            self.said_thinking = true;
            self.pending.push_back(Ok(StreamEvent::Thinking));
        }
        if let Some(text) = chunk.text {
            self.said_text = true;
            self.pending.push_back(Ok(StreamEvent::Text(text)));
        }
        match chunk.end {
            Some(End::Complete) => self.finished = true,
            Some(End::Closed) => self.stopped = true,
            end => {
                if let Some(error) = end_error(end) {
                    self.fail(error);
                }
            }
        }
    }
}

/// Next piece. The stream ends at the end marker, at the end of the body (an error unless
/// the model said it finished: the answer was cut off), or after the first error.
async fn next_piece(state: Option<Answer>) -> Option<(Piece, Option<Answer>)> {
    let mut answer = state?;
    loop {
        if let Some(piece) = answer.pending.pop_front() {
            return Some((piece, Some(answer)));
        }
        if answer.stopped {
            return None;
        }
        if let Some(data) = answer.events.pop_front() {
            answer.handle(&data);
            continue;
        }
        let wait_until = if answer.progress {
            Instant::now() + answer.idle
        } else {
            answer.deadline
        };
        match timeout_at(wait_until, answer.body.next()).await {
            Err(_) => answer.fail(ProviderError::Timeout),
            Ok(None) if answer.finished => answer.stopped = true,
            Ok(None) => answer.fail(ProviderError::Stream),
            Ok(Some(Err(e))) => answer.fail(ProviderError::from_reqwest(&e)),
            Ok(Some(Ok(bytes))) => match answer.parser.push(&bytes) {
                Ok(events) => answer.events.extend(events),
                Err(e) => answer.fail(e),
            },
        }
    }
}
