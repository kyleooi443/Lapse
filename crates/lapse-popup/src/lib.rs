//! A small native popup that asks one question, and the system's folder picker, on macOS and
//! Windows. Empty elsewhere.
#![cfg(any(target_os = "macos", windows))]

use std::path::Path;
use std::time::Duration;

#[cfg_attr(target_os = "macos", path = "folders_macos.rs")]
#[cfg_attr(windows, path = "folders_windows.rs")]
mod folders;
pub use folders::*;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

pub struct Prompt<'a> {
    pub title: &'a str,
    pub detail: &'a str,
    /// Shows this file's icon.
    pub file: Option<&'a Path>,
    /// Button labels, in order.
    pub choices: &'a [&'a str],
    /// The choice that Escape picks.
    pub escape: usize,
    /// Closes by itself after this long.
    pub timeout: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Choice(usize),
    TimedOut,
}
