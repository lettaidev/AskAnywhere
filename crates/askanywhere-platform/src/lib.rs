//! AskAnywhere platform layer. All OS-specific code lives here, behind traits/types that
//! `askanywhere-core` and the app shell consume.

pub mod ffi_guard;
pub mod platform_types;

#[cfg(windows)]
pub mod windows;

/// Re-exported so `ffi_guard!` resolves `tracing` from any calling crate.
#[doc(hidden)]
pub use tracing as __tracing;
