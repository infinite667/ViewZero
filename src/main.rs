#![cfg_attr(windows, windows_subsystem = "windows")]

mod browser;
#[cfg(windows)]
#[path = "win.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod platform;
mod rules;
mod shield;

fn main() {
    platform::run();
}
