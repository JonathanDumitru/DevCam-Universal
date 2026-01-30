//! Platform-specific functionality
//!
//! Provides abstractions for platform-specific features:
//! - Global keyboard shortcuts
//! - Launch at login
//! - Battery monitoring
//! - Platform paths

pub mod autostart;
pub mod battery;
pub mod hotkeys;
pub mod paths;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "linux")]
pub mod linux;
