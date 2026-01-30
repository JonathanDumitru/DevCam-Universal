//! Core functionality for DevCam
//!
//! This module contains the platform-agnostic core logic:
//! - Recording orchestration
//! - Circular buffer management
//! - Clip export and stitching
//! - Settings management
//! - Health monitoring
//! - Capture pipeline integration

pub mod buffer_manager;
pub mod capture_pipeline;
pub mod clip_exporter;
pub mod health_stats;
pub mod recording_manager;
pub mod settings;
