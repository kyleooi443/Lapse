//! The Lapse window. It shows and changes what the background part saved, and quits when closed.

#[cfg(target_os = "macos")]
mod commands;

#[cfg(target_os = "macos")]
fn main() {
    commands::start();
}

/// Windows needs its own `App` first: see `lapse-agent`. The commands and screens are shared.
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("lapse: this prototype only runs on macOS so far");
    std::process::exit(1);
}
