//! `ffi_guard!`: mandatory wrapper for the body of every `extern "system"` callback
//! (wndproc, COM methods, WinEvent hooks).
//!
//! Unwinding across an FFI boundary aborts the process, so the body runs inside
//! `catch_unwind`; a panic is logged with its source location only (the payload may hold
//! user text) and the callback returns the given safe default instead.
//!
//! ```ignore
//! unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
//!     ffi_guard!(LRESULT(0), { handle_message(hwnd, msg, wp, lp) })
//! }
//! ```

#[macro_export]
macro_rules! ffi_guard {
    ($default:expr, $body:block) => {
        match ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| $body)) {
            ::std::result::Result::Ok(value) => value,
            ::std::result::Result::Err(_) => {
                $crate::__tracing::error!(
                    location = concat!(file!(), ":", line!()),
                    "panic caught at FFI boundary; returning safe default"
                );
                $default
            }
        }
    };
}

#[cfg(test)]
mod tests {
    extern "system" fn callback(input: i32) -> i32 {
        ffi_guard!(-1, {
            if input < 0 {
                panic!("simulated callback failure");
            }
            input * 2
        })
    }

    #[test]
    fn passes_through_value_when_body_succeeds() {
        assert_eq!(callback(21), 42);
    }

    #[test]
    fn panicking_callback_returns_default_and_process_survives() {
        assert_eq!(callback(-5), -1);
        // Still callable afterwards: nothing was poisoned or aborted.
        assert_eq!(callback(1), 2);
    }
}
