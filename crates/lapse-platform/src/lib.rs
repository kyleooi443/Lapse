//! File identity, scope checks and recoverable removal. macOS only so far; empty elsewhere.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
