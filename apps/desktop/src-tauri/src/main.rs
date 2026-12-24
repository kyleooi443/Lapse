//! The Lapse window. It shows and changes what the background part saved, and quits when closed.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(target_os = "macos", windows))]
mod commands;

#[cfg(any(target_os = "macos", windows))]
fn main() {
    commands::start();
}

#[cfg(not(any(target_os = "macos", windows)))]
fn main() {
    eprintln!("lapse: runs on macOS and Windows only");
    std::process::exit(1);
}
