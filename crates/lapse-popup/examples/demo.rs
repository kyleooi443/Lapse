//! Shows one popup and prints the answer: `cargo run -p lapse-popup --example demo [file]`

#[cfg(target_os = "macos")]
fn main() {
    let file = std::env::args().nth(1).unwrap_or("Cargo.toml".into());
    let file = std::path::Path::new(&file);
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let answer = lapse_popup::ask(&lapse_popup::Prompt {
        title: &format!("Keep “{name}” for how long?"),
        detail: "It moves to the Trash after that.",
        file: Some(file),
        choices: &["1 day", "7 days", "30 days", "Never expire", "Not now"],
        escape: 4,
        timeout: std::time::Duration::from_secs(20),
    });
    println!("{answer:?}");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
