//! The popup session's state × event table. Authoritative: the app shell asks it what an
//! event means and performs the returned [`Effect`]; anything the table does not expect is
//! ignored, so late events (an old request's pieces, a second Apply) cannot act.
//!
//! | State \ Event      | Hotkey/Close | Stop    | Blur             | Piece/Finished/Failed | Run    | Apply      | TargetFocused |
//! |--------------------|--------------|---------|------------------|-----------------------|--------|------------|---------------|
//! | Capturing          | ignore       | ignore  | ignore           | ignore                | ignore | ignore     | ignore        |
//! | Selecting          | close        | ignore  | ignore           | ignore                | ignore | ignore     | ignore        |
//! | Ready              | close        | ignore  | close if setting | ignore                | stream | ignore     | mark          |
//! | Streaming          | close+cancel | stop    | keep             | append / finish       | ignore | ignore     | mark          |
//! | Done/Failed/Stopped| close        | ignore  | keep             | ignore (stale)        | stream | → Applying | mark          |
//! | Applying           | ignore       | ignore  | ignore           | ignore                | ignore | ignore     | ignore        |
//!
//! Plus: Capturing and Selecting --CaptureFinished--> Ready; Applying --Applied--> closed,
//! --ApplyRefused--> Done. "mark" records that the user went back to the target app, so a
//! later Replace is downgraded to Copy (the selection may have changed).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Capturing,
    /// The screen-area overlay is up: the user is choosing a region (nothing is read or
    /// sent meanwhile, so the hotkey or Esc may cancel it at once).
    Selecting,
    Ready,
    Streaming,
    Done,
    Failed,
    Stopped,
    Applying,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    CaptureFinished,
    /// Main hotkey pressed while the popup is open.
    Hotkey,
    /// Esc (outside streaming), the close button or Alt+F4.
    Close,
    /// Esc while streaming, or the Stop button.
    Stop,
    Blur,
    /// A command or prompt starts a request; also Regenerate and Follow-up.
    Run,
    Piece,
    Finished,
    Failed,
    Apply,
    /// Paste refused before anything changed (target gone, clipboard busy): result stays.
    ApplyRefused,
    /// The paste ran (the popup is already hidden).
    Applied,
    /// The user brought the target app back to the front.
    TargetFocused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Ignore,
    /// Cancel any request, clear the session, hide the popup.
    Close,
    /// Cancel the request, keep the partial answer.
    StopRequest,
    /// Start a request (cancelling any previous one); the answer starts empty.
    StartRequest,
    AppendPiece,
    FinishAnswer,
    FailAnswer,
    StartApply,
    /// Back to the result after a refused paste.
    ShowResult,
    MarkInteracted,
}

/// What `event` does in `state`: the next state (`None` = session closed) and the effect.
pub fn next(
    state: SessionState,
    event: SessionEvent,
    close_on_blur: bool,
) -> (Option<SessionState>, Effect) {
    use Effect as E;
    use SessionEvent as Ev;
    use SessionState as S;

    let stay = (Some(state), E::Ignore);
    match (state, event) {
        (S::Capturing | S::Selecting, Ev::CaptureFinished) => (Some(S::Ready), E::Ignore),
        (S::Selecting, Ev::Hotkey | Ev::Close) => (None, E::Close),
        (S::Selecting, _) => stay,
        (S::Capturing | S::Applying, _) => match (state, event) {
            (S::Applying, Ev::Applied) => (None, E::Close),
            (S::Applying, Ev::ApplyRefused) => (Some(S::Done), E::ShowResult),
            _ => stay,
        },
        (_, Ev::Hotkey | Ev::Close) => (None, E::Close),
        (_, Ev::TargetFocused) => (Some(state), E::MarkInteracted),
        (S::Ready, Ev::Blur) if close_on_blur => (None, E::Close),
        (S::Ready | S::Done | S::Failed | S::Stopped, Ev::Run) => {
            (Some(S::Streaming), E::StartRequest)
        }
        (S::Streaming, Ev::Stop) => (Some(S::Stopped), E::StopRequest),
        (S::Streaming, Ev::Piece) => (Some(S::Streaming), E::AppendPiece),
        (S::Streaming, Ev::Finished) => (Some(S::Done), E::FinishAnswer),
        (S::Streaming, Ev::Failed) => (Some(S::Failed), E::FailAnswer),
        (S::Done | S::Failed | S::Stopped, Ev::Apply) => (Some(S::Applying), E::StartApply),
        _ => stay,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SessionEvent as Ev;
    use SessionState as S;

    const EVENTS: [SessionEvent; 13] = [
        Ev::CaptureFinished,
        Ev::Hotkey,
        Ev::Close,
        Ev::Stop,
        Ev::Blur,
        Ev::Run,
        Ev::Piece,
        Ev::Finished,
        Ev::Failed,
        Ev::Apply,
        Ev::ApplyRefused,
        Ev::Applied,
        Ev::TargetFocused,
    ];

    /// Every event sequence up to `depth` from `state`, checking the invariants per step.
    fn explore(state: SessionState, depth: usize, close_on_blur: bool) {
        if depth == 0 {
            return;
        }
        for event in EVENTS {
            let (after, effect) = next(state, event, close_on_blur);
            // Busy states ignore everything except their own completion events.
            if state == S::Capturing && event != Ev::CaptureFinished {
                assert_eq!((after, effect), (Some(state), Effect::Ignore), "{event:?}");
            }
            // The overlay only ends: a region (CaptureFinished) or a cancel (Hotkey/Close).
            if state == S::Selecting
                && !matches!(event, Ev::CaptureFinished | Ev::Hotkey | Ev::Close)
            {
                assert_eq!((after, effect), (Some(state), Effect::Ignore), "{event:?}");
            }
            if state == S::Applying && !matches!(event, Ev::Applied | Ev::ApplyRefused) {
                assert_eq!((after, effect), (Some(state), Effect::Ignore), "{event:?}");
            }
            // Answer events only act while streaming (others are stale).
            if matches!(event, Ev::Piece | Ev::Finished | Ev::Failed) && state != S::Streaming {
                assert_eq!(effect, Effect::Ignore, "{state:?} {event:?}");
            }
            // Only Run starts a request, only from a state with a selection/answer.
            if effect == Effect::StartRequest {
                assert_eq!(event, Ev::Run);
                assert!(!matches!(
                    state,
                    S::Capturing | S::Selecting | S::Streaming | S::Applying
                ));
            }
            // Applying is entered only from a finished, stopped or failed answer.
            if after == Some(S::Applying) && state != S::Applying {
                assert!(
                    matches!(state, S::Done | S::Failed | S::Stopped),
                    "{state:?}"
                );
            }
            // A closed session must have been closed by a close-type event.
            if after.is_none() {
                assert_eq!(effect, Effect::Close);
                assert!(
                    matches!(event, Ev::Hotkey | Ev::Close | Ev::Blur | Ev::Applied),
                    "{event:?}"
                );
            }
            if let Some(after) = after {
                explore(after, depth - 1, close_on_blur);
            }
        }
    }

    #[test]
    fn invariants_hold_for_all_event_sequences() {
        for close_on_blur in [false, true] {
            explore(S::Capturing, 5, close_on_blur);
            explore(S::Selecting, 5, close_on_blur);
        }
    }

    #[test]
    fn blur_closes_only_ready_and_only_when_enabled() {
        assert_eq!(next(S::Ready, Ev::Blur, true), (None, Effect::Close));
        assert_eq!(
            next(S::Ready, Ev::Blur, false),
            (Some(S::Ready), Effect::Ignore)
        );
        for state in [S::Streaming, S::Done, S::Failed, S::Stopped] {
            assert_eq!(next(state, Ev::Blur, true), (Some(state), Effect::Ignore));
        }
    }

    #[test]
    fn selecting_ends_with_a_region_or_a_cancel() {
        assert_eq!(
            next(S::Selecting, Ev::CaptureFinished, false),
            (Some(S::Ready), Effect::Ignore)
        );
        for cancel in [Ev::Hotkey, Ev::Close] {
            assert_eq!(next(S::Selecting, cancel, true), (None, Effect::Close));
        }
        for event in [Ev::Blur, Ev::Run, Ev::Apply, Ev::TargetFocused, Ev::Stop] {
            assert_eq!(
                next(S::Selecting, event, true),
                (Some(S::Selecting), Effect::Ignore)
            );
        }
    }

    #[test]
    fn main_flow() {
        let mut state = S::Capturing;
        for (event, effect) in [
            (Ev::CaptureFinished, Effect::Ignore),
            (Ev::Run, Effect::StartRequest),
            (Ev::Piece, Effect::AppendPiece),
            (Ev::Stop, Effect::StopRequest),
            (Ev::Piece, Effect::Ignore),
            (Ev::Run, Effect::StartRequest),
            (Ev::Finished, Effect::FinishAnswer),
            (Ev::Apply, Effect::StartApply),
            (Ev::Apply, Effect::Ignore),
            (Ev::ApplyRefused, Effect::ShowResult),
            (Ev::Apply, Effect::StartApply),
        ] {
            let (after, got) = next(state, event, false);
            assert_eq!(got, effect, "{state:?} {event:?}");
            state = after.unwrap();
        }
        assert_eq!(next(state, Ev::Applied, false), (None, Effect::Close));
    }
}
