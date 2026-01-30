//! Capture Pipeline
//!
//! Integrates screen capture with video encoding for the recording loop.
//! Handles the capture → encode → segment rotation flow.

use anyhow::Result;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

use crate::capture::{CaptureSource, FrameTimer};
use crate::encode::ffmpeg::{Encoder, EncoderConfig};
use crate::core::settings::{Quality, Settings};

/// Commands for the capture pipeline
#[derive(Debug)]
pub enum PipelineCommand {
    /// Start capturing and encoding
    Start,
    /// Stop the pipeline
    Stop,
    /// Pause capture (encoder stays ready)
    Pause,
    /// Resume capture
    Resume,
    /// Rotate to a new segment
    RotateSegment,
    /// Shutdown the pipeline
    Shutdown,
}

/// Status of the capture pipeline
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineStatus {
    /// Pipeline is stopped
    Stopped,
    /// Pipeline is running
    Running,
    /// Pipeline is paused
    Paused,
    /// Pipeline encountered an error
    Error,
}

/// Statistics from the capture pipeline
#[derive(Debug, Clone, Default)]
pub struct PipelineStats {
    /// Frames captured
    pub frames_captured: u64,
    /// Frames encoded
    pub frames_encoded: u64,
    /// Frames dropped due to encoding backpressure
    pub frames_dropped: u64,
    /// Current actual FPS
    pub actual_fps: f64,
    /// Percentage of frames on time
    pub on_time_percentage: f64,
    /// Current segment index
    pub current_segment: u64,
    /// Total bytes written
    pub bytes_written: u64,
}

/// Configuration for the capture pipeline
#[derive(Debug, Clone)]
pub struct PipelineConfig {
    /// Target FPS
    pub target_fps: u32,
    /// Quality preset
    pub quality: Quality,
    /// Display index to capture
    pub display_index: usize,
    /// Segment duration in seconds
    pub segment_duration_secs: u64,
    /// Directory for segment files
    pub buffer_dir: PathBuf,
}

impl PipelineConfig {
    /// Create config from settings
    pub fn from_settings(settings: &Settings) -> Result<Self> {
        Ok(Self {
            target_fps: settings.target_fps,
            quality: settings.quality,
            display_index: settings.display_index,
            segment_duration_secs: settings.segment_duration_secs,
            buffer_dir: settings.buffer_directory()?,
        })
    }
}

/// Capture pipeline that orchestrates capture → encode → segment rotation
pub struct CapturePipeline {
    config: PipelineConfig,
    status: PipelineStatus,
    stats: PipelineStats,

    // Shutdown flag
    stop_flag: Arc<AtomicBool>,

    // Components (optional to allow initialization)
    capture: Option<Box<dyn CaptureSource>>,
    encoder: Option<Encoder>,
    frame_timer: FrameTimer,

    // Segment tracking
    segment_start_time: Option<Instant>,
    segment_frames: u64,
}

impl CapturePipeline {
    /// Create a new capture pipeline with the given configuration
    pub fn new(config: PipelineConfig) -> Self {
        let frame_timer = FrameTimer::new(config.target_fps);

        Self {
            config,
            status: PipelineStatus::Stopped,
            stats: PipelineStats::default(),
            stop_flag: Arc::new(AtomicBool::new(false)),
            capture: None,
            encoder: None,
            frame_timer,
            segment_start_time: None,
            segment_frames: 0,
        }
    }

    /// Create pipeline from settings
    pub fn from_settings(settings: &Settings) -> Result<Self> {
        let config = PipelineConfig::from_settings(settings)?;
        Ok(Self::new(config))
    }

    /// Initialize the pipeline (sets up capture and encoder)
    pub fn init(&mut self) -> Result<()> {
        info!("Initializing capture pipeline");

        // Create and initialize capture source
        let mut capture = crate::capture::create_capture_source()?;
        capture.init()?;

        // Select the configured display
        if self.config.display_index > 0 {
            capture.select_display(self.config.display_index)?;
        }

        // Get display dimensions for encoder config
        let display_info = capture.current_display()
            .ok_or_else(|| anyhow::anyhow!("No display selected"))?
            .clone();

        let encoder_config = EncoderConfig::from_quality(
            self.config.quality,
            display_info.width,
            display_info.height,
            self.config.target_fps,
        );

        let encoder = Encoder::new(encoder_config)?;

        self.capture = Some(capture);
        self.encoder = Some(encoder);

        info!(
            "Pipeline initialized: {}x{} @ {}fps, quality={:?}",
            display_info.width, display_info.height, self.config.target_fps, self.config.quality
        );

        Ok(())
    }

    /// Start a new segment file
    fn start_segment(&mut self, segment_path: PathBuf) -> Result<()> {
        let encoder = self.encoder.as_mut()
            .ok_or_else(|| anyhow::anyhow!("Encoder not initialized"))?;

        encoder.init(segment_path.clone())?;

        self.segment_start_time = Some(Instant::now());
        self.segment_frames = 0;
        self.stats.current_segment += 1;

        info!("Started segment {} at {:?}", self.stats.current_segment, segment_path);
        Ok(())
    }

    /// Finalize the current segment
    fn finalize_segment(&mut self) -> Result<f64> {
        let encoder = self.encoder.as_mut()
            .ok_or_else(|| anyhow::anyhow!("Encoder not initialized"))?;

        let duration = encoder.finalize()?;
        self.segment_start_time = None;

        info!(
            "Finalized segment {}: {:.2}s, {} frames",
            self.stats.current_segment, duration, self.segment_frames
        );

        Ok(duration)
    }

    /// Check if it's time to rotate to a new segment
    fn should_rotate_segment(&self) -> bool {
        if let Some(start) = self.segment_start_time {
            let elapsed = start.elapsed();
            elapsed.as_secs() >= self.config.segment_duration_secs
        } else {
            false
        }
    }

    /// Capture and encode a single frame
    pub fn process_frame(&mut self) -> Result<()> {
        // Capture
        let capture = self.capture.as_mut()
            .ok_or_else(|| anyhow::anyhow!("Capture not initialized"))?;

        let frame = match capture.capture_frame() {
            Ok(f) => f,
            Err(e) => {
                debug!("Frame capture failed: {}", e);
                self.stats.frames_dropped += 1;
                return Ok(()); // Don't treat as fatal error
            }
        };

        self.stats.frames_captured += 1;

        // Encode
        let encoder = self.encoder.as_mut()
            .ok_or_else(|| anyhow::anyhow!("Encoder not initialized"))?;

        if let Err(e) = encoder.encode_frame(&frame) {
            warn!("Frame encoding failed: {}", e);
            self.stats.frames_dropped += 1;
            return Ok(());
        }

        self.stats.frames_encoded += 1;
        self.segment_frames += 1;

        Ok(())
    }

    /// Run one iteration of the capture loop
    ///
    /// Call this repeatedly in your main loop. Returns true if the loop
    /// should continue, false if it should stop.
    pub fn run_iteration(&mut self) -> Result<bool> {
        if self.stop_flag.load(Ordering::Relaxed) {
            return Ok(false);
        }

        match self.status {
            PipelineStatus::Running => {
                // Process frame
                self.frame_timer.begin_frame();
                self.process_frame()?;

                // Wait for next frame time
                self.frame_timer.wait_for_next_frame();

                // Update stats
                self.stats.actual_fps = self.frame_timer.actual_fps();
                self.stats.on_time_percentage = self.frame_timer.on_time_percentage();

                Ok(true)
            }
            PipelineStatus::Paused => {
                // Just sleep when paused
                std::thread::sleep(Duration::from_millis(100));
                Ok(true)
            }
            PipelineStatus::Stopped | PipelineStatus::Error => {
                Ok(false)
            }
        }
    }

    /// Start the pipeline
    pub fn start(&mut self, initial_segment_path: PathBuf) -> Result<()> {
        if self.capture.is_none() {
            self.init()?;
        }

        self.start_segment(initial_segment_path)?;
        self.status = PipelineStatus::Running;
        self.stop_flag.store(false, Ordering::Relaxed);
        self.frame_timer.reset();

        info!("Capture pipeline started");
        Ok(())
    }

    /// Stop the pipeline
    pub fn stop(&mut self) -> Result<()> {
        self.stop_flag.store(true, Ordering::Relaxed);

        if self.segment_start_time.is_some() {
            self.finalize_segment()?;
        }

        self.status = PipelineStatus::Stopped;
        info!("Capture pipeline stopped");
        Ok(())
    }

    /// Pause the pipeline
    pub fn pause(&mut self) -> Result<()> {
        if self.status == PipelineStatus::Running {
            self.status = PipelineStatus::Paused;
            info!("Capture pipeline paused");
        }
        Ok(())
    }

    /// Resume the pipeline
    pub fn resume(&mut self) -> Result<()> {
        if self.status == PipelineStatus::Paused {
            self.status = PipelineStatus::Running;
            self.frame_timer.begin_frame(); // Reset frame timing
            info!("Capture pipeline resumed");
        }
        Ok(())
    }

    /// Rotate to a new segment
    pub fn rotate_segment(&mut self, new_segment_path: PathBuf) -> Result<f64> {
        let duration = self.finalize_segment()?;
        self.start_segment(new_segment_path)?;
        Ok(duration)
    }

    /// Shutdown the pipeline and release resources
    pub fn shutdown(&mut self) -> Result<()> {
        self.stop()?;

        if let Some(ref mut capture) = self.capture {
            capture.shutdown()?;
        }

        self.capture = None;
        self.encoder = None;

        info!("Capture pipeline shutdown complete");
        Ok(())
    }

    /// Get current pipeline status
    pub fn status(&self) -> PipelineStatus {
        self.status
    }

    /// Get pipeline statistics
    pub fn stats(&self) -> &PipelineStats {
        &self.stats
    }

    /// Get a clone of the stop flag for external control
    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop_flag.clone()
    }

    /// Check if segment should be rotated
    pub fn needs_segment_rotation(&self) -> bool {
        self.should_rotate_segment()
    }

    /// Get time elapsed in current segment
    pub fn segment_elapsed(&self) -> Duration {
        self.segment_start_time
            .map(|t| t.elapsed())
            .unwrap_or(Duration::ZERO)
    }
}

impl Drop for CapturePipeline {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_pipeline_config_creation() {
        let config = PipelineConfig {
            target_fps: 60,
            quality: Quality::Medium,
            display_index: 0,
            segment_duration_secs: 60,
            buffer_dir: PathBuf::from("/tmp/buffer"),
        };

        assert_eq!(config.target_fps, 60);
        assert_eq!(config.segment_duration_secs, 60);
    }

    #[test]
    fn test_pipeline_creation() {
        let config = PipelineConfig {
            target_fps: 30,
            quality: Quality::Low,
            display_index: 0,
            segment_duration_secs: 30,
            buffer_dir: PathBuf::from("/tmp/buffer"),
        };

        let pipeline = CapturePipeline::new(config);

        assert_eq!(pipeline.status(), PipelineStatus::Stopped);
        assert_eq!(pipeline.stats().frames_captured, 0);
    }

    #[test]
    fn test_pipeline_stats_default() {
        let stats = PipelineStats::default();

        assert_eq!(stats.frames_captured, 0);
        assert_eq!(stats.frames_encoded, 0);
        assert_eq!(stats.frames_dropped, 0);
        assert_eq!(stats.actual_fps, 0.0);
    }
}
