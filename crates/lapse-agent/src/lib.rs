//! The parts that a background run and the app window share.

#[cfg(any(target_os = "macos", windows))]
pub mod app;
pub mod desk;
#[cfg(any(target_os = "macos", windows))]
pub mod disk;
pub mod engine;
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
#[cfg(any(target_os = "macos", windows))]
pub mod system;
