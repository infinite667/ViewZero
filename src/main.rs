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
#[cfg(any(target_os = "linux", all(test, windows)))]
mod convert;
#[cfg(any(windows, target_os = "linux"))]
mod grab;
#[cfg(any(windows, target_os = "linux"))]
mod mp4;
#[cfg(any(windows, target_os = "linux"))]
mod exports;
#[cfg(any(windows, target_os = "linux"))]
mod addons;
#[cfg(any(windows, target_os = "linux"))]
mod sealed;
#[cfg(any(windows, target_os = "linux"))]
mod filters;
#[cfg(any(windows, target_os = "linux"))]
mod suffixes;
#[cfg(any(windows, target_os = "linux"))]
mod matching;
mod rules;
mod shield;

fn main() {
    platform::run();
}
