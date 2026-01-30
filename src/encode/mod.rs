//! Video encoding module
//!
//! Provides FFmpeg-based video encoding for captured frames.

pub mod ffmpeg;

pub use ffmpeg::Encoder;
