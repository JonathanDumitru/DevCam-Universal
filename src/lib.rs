//! DevCam - Cross-platform developer body camera
//!
//! A continuous screen recording application with retroactive clip saving.
//! Records in a rolling 15-minute buffer and allows quick saves of the last 5/10/15 minutes.

pub mod capture;
pub mod core;
pub mod encode;
pub mod platform;
pub mod ui;
pub mod util;

pub use core::buffer_manager::BufferManager;
pub use core::clip_exporter::ClipExporter;
pub use core::health_stats::HealthStats;
pub use core::recording_manager::RecordingManager;
pub use core::settings::Settings;
