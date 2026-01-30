//! FFmpeg-based video encoding
//!
//! Provides H.264 video encoding for captured frames using FFmpeg.
//! Supports both library bindings (when the `ffmpeg` feature is enabled)
//! and subprocess-based encoding as a fallback.
//!
//! # Encoding Pipeline
//!
//! ```text
//! CapturedFrame (BGRA) → Color Convert (YUV420P) → H.264 Encode → MP4 Container
//! ```

use anyhow::{Context, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tracing::{debug, error, info, warn};

use crate::capture::CapturedFrame;
use crate::core::settings::Quality;

/// Video encoder configuration
#[derive(Debug, Clone)]
pub struct EncoderConfig {
    /// Output width in pixels
    pub width: u32,

    /// Output height in pixels
    pub height: u32,

    /// Target frame rate
    pub fps: u32,

    /// Bitrate in kbps
    pub bitrate_kbps: u32,

    /// H.264 preset (ultrafast, veryfast, fast, medium, slow)
    pub preset: String,

    /// Constant Rate Factor (quality: lower = better, 18-28 typical)
    pub crf: u32,

    /// Pixel format of input frames
    pub input_pixel_format: PixelFormat,
}

/// Pixel formats for input frames
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// Blue-Green-Red-Alpha (Windows DXGI default)
    Bgra,
    /// Red-Green-Blue-Alpha
    Rgba,
    /// Red-Green-Blue (no alpha)
    Rgb24,
}

impl PixelFormat {
    /// Get FFmpeg pixel format string
    pub fn ffmpeg_name(&self) -> &'static str {
        match self {
            PixelFormat::Bgra => "bgra",
            PixelFormat::Rgba => "rgba",
            PixelFormat::Rgb24 => "rgb24",
        }
    }

    /// Get bytes per pixel
    pub fn bytes_per_pixel(&self) -> usize {
        match self {
            PixelFormat::Bgra | PixelFormat::Rgba => 4,
            PixelFormat::Rgb24 => 3,
        }
    }
}

impl Default for PixelFormat {
    fn default() -> Self {
        PixelFormat::Bgra
    }
}

impl EncoderConfig {
    /// Create config from quality preset and capture dimensions
    pub fn from_quality(quality: Quality, width: u32, height: u32, fps: u32) -> Self {
        let scale = quality.scale_factor();
        // Ensure dimensions are even (required for H.264)
        let scaled_width = ((width as f32 * scale) as u32 / 2) * 2;
        let scaled_height = ((height as f32 * scale) as u32 / 2) * 2;

        Self {
            width: scaled_width,
            height: scaled_height,
            fps,
            bitrate_kbps: quality.bitrate_kbps(),
            preset: match quality {
                Quality::Low => "ultrafast".to_string(),
                Quality::Medium => "veryfast".to_string(),
                Quality::High => "fast".to_string(),
                Quality::Ultra => "medium".to_string(),
            },
            crf: match quality {
                Quality::Low => 28,
                Quality::Medium => 23,
                Quality::High => 20,
                Quality::Ultra => 18,
            },
            input_pixel_format: PixelFormat::default(),
        }
    }

    /// Create a low-latency config for real-time encoding
    pub fn realtime(width: u32, height: u32, fps: u32) -> Self {
        Self {
            width: (width / 2) * 2,
            height: (height / 2) * 2,
            fps,
            bitrate_kbps: 5000,
            preset: "ultrafast".to_string(),
            crf: 23,
            input_pixel_format: PixelFormat::default(),
        }
    }

    /// Validate configuration
    pub fn validate(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            anyhow::bail!("Invalid dimensions: {}x{}", self.width, self.height);
        }
        if self.width % 2 != 0 || self.height % 2 != 0 {
            anyhow::bail!(
                "Dimensions must be even for H.264: {}x{}",
                self.width,
                self.height
            );
        }
        if self.fps == 0 || self.fps > 120 {
            anyhow::bail!("Invalid FPS: {}", self.fps);
        }
        if self.crf > 51 {
            anyhow::bail!("CRF must be 0-51, got {}", self.crf);
        }
        Ok(())
    }
}

/// Encoder state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncoderState {
    /// Encoder created but not started
    Idle,
    /// Encoder is actively encoding frames
    Encoding,
    /// Encoder is finalizing the output file
    Finalizing,
    /// Encoder encountered an error
    Error,
}

/// FFmpeg-based video encoder using subprocess
///
/// This implementation pipes raw frames to FFmpeg via stdin, which provides
/// good compatibility across platforms without requiring FFmpeg libraries.
pub struct Encoder {
    config: EncoderConfig,
    output_path: Option<PathBuf>,
    state: EncoderState,
    frames_encoded: AtomicU64,
    start_time: Option<std::time::Instant>,

    /// FFmpeg child process (when using subprocess mode)
    ffmpeg_process: Option<Child>,

    /// Flag to track if we should abort
    abort_flag: Arc<AtomicBool>,
}

impl Encoder {
    /// Create a new encoder with the given configuration
    pub fn new(config: EncoderConfig) -> Result<Self> {
        config.validate()?;

        Ok(Self {
            config,
            output_path: None,
            state: EncoderState::Idle,
            frames_encoded: AtomicU64::new(0),
            start_time: None,
            ffmpeg_process: None,
            abort_flag: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Initialize encoder and start writing to output file
    pub fn init(&mut self, output_path: PathBuf) -> Result<()> {
        if self.state == EncoderState::Encoding {
            anyhow::bail!("Encoder already initialized");
        }

        info!(
            "Initializing encoder: {}x{} @ {}fps, crf={}, preset={}",
            self.config.width,
            self.config.height,
            self.config.fps,
            self.config.crf,
            self.config.preset
        );

        // Ensure parent directory exists
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Start FFmpeg subprocess
        let process = self.start_ffmpeg_process(&output_path)?;
        self.ffmpeg_process = Some(process);

        self.output_path = Some(output_path);
        self.state = EncoderState::Encoding;
        self.start_time = Some(std::time::Instant::now());
        self.frames_encoded.store(0, Ordering::Relaxed);
        self.abort_flag.store(false, Ordering::Relaxed);

        Ok(())
    }

    /// Start FFmpeg as a subprocess for encoding
    fn start_ffmpeg_process(&self, output_path: &Path) -> Result<Child> {
        let input_format = self.config.input_pixel_format.ffmpeg_name();

        // Build FFmpeg command
        // ffmpeg -f rawvideo -pix_fmt bgra -s WxH -r FPS -i - \
        //        -c:v libx264 -preset PRESET -crf CRF -pix_fmt yuv420p output.mp4
        let child = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "warning",
                // Input format
                "-f",
                "rawvideo",
                "-pix_fmt",
                input_format,
                "-s",
                &format!("{}x{}", self.config.width, self.config.height),
                "-r",
                &self.config.fps.to_string(),
                "-i",
                "-", // Read from stdin
                // Output encoding
                "-c:v",
                "libx264",
                "-preset",
                &self.config.preset,
                "-crf",
                &self.config.crf.to_string(),
                "-pix_fmt",
                "yuv420p",
                // For streaming/seeking
                "-movflags",
                "+faststart",
                // Overwrite output
                "-y",
                output_path.to_str().unwrap(),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .context("Failed to start FFmpeg process. Is FFmpeg installed?")?;

        debug!("Started FFmpeg process with PID {:?}", child.id());
        Ok(child)
    }

    /// Encode a single frame
    pub fn encode_frame(&mut self, frame: &CapturedFrame) -> Result<()> {
        if self.state != EncoderState::Encoding {
            anyhow::bail!("Encoder not in encoding state");
        }

        if self.abort_flag.load(Ordering::Relaxed) {
            anyhow::bail!("Encoding was aborted");
        }

        // Validate frame dimensions
        let expected_size = (self.config.width * self.config.height) as usize
            * self.config.input_pixel_format.bytes_per_pixel();
        if frame.data.len() != expected_size {
            warn!(
                "Frame size mismatch: expected {} bytes, got {}",
                expected_size,
                frame.data.len()
            );
            // Try to continue anyway if size is close
            if frame.data.len() < expected_size / 2 {
                anyhow::bail!("Frame too small");
            }
        }

        // Write frame to FFmpeg stdin
        if let Some(ref mut process) = self.ffmpeg_process {
            if let Some(ref mut stdin) = process.stdin {
                stdin
                    .write_all(&frame.data[..expected_size.min(frame.data.len())])
                    .context("Failed to write frame to FFmpeg")?;
            } else {
                anyhow::bail!("FFmpeg stdin not available");
            }
        } else {
            anyhow::bail!("FFmpeg process not running");
        }

        let count = self.frames_encoded.fetch_add(1, Ordering::Relaxed) + 1;

        if count % 60 == 0 {
            let elapsed = self.start_time.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
            let video_time = count as f64 / self.config.fps as f64;
            debug!(
                "Encoded {} frames ({:.1}s video in {:.1}s real, {:.1}x speed)",
                count,
                video_time,
                elapsed,
                if elapsed > 0.0 { video_time / elapsed } else { 0.0 }
            );
        }

        Ok(())
    }

    /// Flush encoder and finalize output file
    ///
    /// Returns the duration of the encoded video in seconds.
    pub fn finalize(&mut self) -> Result<f64> {
        if self.state != EncoderState::Encoding {
            // Already finalized or never started
            return Ok(0.0);
        }

        self.state = EncoderState::Finalizing;
        let frames = self.frames_encoded.load(Ordering::Relaxed);
        info!("Finalizing encoder, {} frames encoded", frames);

        // Close FFmpeg stdin to signal EOF, then wait for process
        if let Some(mut process) = self.ffmpeg_process.take() {
            // Drop stdin to close the pipe
            drop(process.stdin.take());

            // Wait for FFmpeg to finish
            let status = process.wait().context("Failed to wait for FFmpeg")?;

            if !status.success() {
                // Try to get error output
                if let Some(mut stderr) = process.stderr.take() {
                    let mut error_output = String::new();
                    use std::io::Read;
                    let _ = stderr.read_to_string(&mut error_output);
                    if !error_output.is_empty() {
                        error!("FFmpeg error: {}", error_output);
                    }
                }
                self.state = EncoderState::Error;
                anyhow::bail!("FFmpeg exited with status: {}", status);
            }
        }

        let duration_secs = frames as f64 / self.config.fps as f64;

        self.state = EncoderState::Idle;
        self.output_path = None;

        info!(
            "Encoding complete: {:.2}s video, {} frames",
            duration_secs, frames
        );

        Ok(duration_secs)
    }

    /// Abort encoding and clean up
    pub fn abort(&mut self) -> Result<()> {
        warn!("Aborting encoding");
        self.abort_flag.store(true, Ordering::Relaxed);

        if let Some(mut process) = self.ffmpeg_process.take() {
            let _ = process.kill();
            let _ = process.wait();
        }

        // Try to remove partial output file
        if let Some(ref path) = self.output_path {
            let _ = std::fs::remove_file(path);
        }

        self.state = EncoderState::Idle;
        self.output_path = None;

        Ok(())
    }

    /// Get number of frames encoded
    pub fn frames_encoded(&self) -> u64 {
        self.frames_encoded.load(Ordering::Relaxed)
    }

    /// Get output path
    pub fn output_path(&self) -> Option<&PathBuf> {
        self.output_path.as_ref()
    }

    /// Get current encoder state
    pub fn state(&self) -> EncoderState {
        self.state
    }

    /// Get encoder configuration
    pub fn config(&self) -> &EncoderConfig {
        &self.config
    }

    /// Check if FFmpeg is available on this system
    pub fn ffmpeg_available() -> bool {
        Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// Get FFmpeg version string
    pub fn ffmpeg_version() -> Option<String> {
        Command::new("ffmpeg")
            .arg("-version")
            .output()
            .ok()
            .and_then(|output| {
                String::from_utf8(output.stdout)
                    .ok()
                    .and_then(|s| s.lines().next().map(|l| l.to_string()))
            })
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if self.state == EncoderState::Encoding {
            warn!("Encoder dropped while encoding - aborting");
            let _ = self.abort();
        }
    }
}

/// Concatenate multiple video segments into a single output file
///
/// This uses FFmpeg's concat demuxer which is efficient for segments
/// encoded with the same codec and parameters.
pub async fn concat_segments(segment_paths: &[PathBuf], output_path: &PathBuf) -> Result<()> {
    if segment_paths.is_empty() {
        anyhow::bail!("No segments to concatenate");
    }

    if segment_paths.len() == 1 {
        // Single segment - just copy
        info!("Single segment, copying to output");
        tokio::fs::copy(&segment_paths[0], output_path)
            .await
            .context("Failed to copy single segment")?;
        return Ok(());
    }

    info!(
        "Concatenating {} segments to {:?}",
        segment_paths.len(),
        output_path
    );

    // Create concat list file
    let concat_list_path = create_concat_list(segment_paths).await?;

    // Run FFmpeg concat
    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "warning",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            concat_list_path.to_str().unwrap(),
            "-c",
            "copy", // Stream copy, no re-encoding
            "-movflags",
            "+faststart",
            "-y",
            output_path.to_str().unwrap(),
        ])
        .status()
        .await
        .context("Failed to run FFmpeg for concatenation")?;

    // Clean up concat list
    let _ = tokio::fs::remove_file(&concat_list_path).await;

    if !status.success() {
        anyhow::bail!("FFmpeg concat failed with status: {}", status);
    }

    info!("Concatenation complete: {:?}", output_path);
    Ok(())
}

/// Create a temporary file listing segments for FFmpeg concat demuxer
async fn create_concat_list(segment_paths: &[PathBuf]) -> Result<PathBuf> {
    let temp_dir = std::env::temp_dir();
    let list_path = temp_dir.join(format!("devcam_concat_{}.txt", std::process::id()));

    let mut content = String::new();
    for path in segment_paths {
        // FFmpeg concat format: file 'path'
        // Escape single quotes in path
        let escaped = path.to_string_lossy().replace("'", "'\\''");
        content.push_str(&format!("file '{}'\n", escaped));
    }

    tokio::fs::write(&list_path, &content)
        .await
        .context("Failed to write concat list")?;

    debug!("Created concat list at {:?} with {} entries", list_path, segment_paths.len());
    Ok(list_path)
}

/// Check if a video file is valid (can be read by FFprobe)
pub async fn validate_video(path: &Path) -> Result<bool> {
    let output = tokio::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            path.to_str().unwrap(),
        ])
        .output()
        .await
        .context("Failed to run FFprobe")?;

    Ok(output.status.success() && !output.stdout.is_empty())
}

/// Get video duration in seconds using FFprobe
pub async fn get_video_duration(path: &Path) -> Result<f64> {
    let output = tokio::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            path.to_str().unwrap(),
        ])
        .output()
        .await
        .context("Failed to run FFprobe")?;

    if !output.status.success() {
        anyhow::bail!("FFprobe failed");
    }

    let duration_str = String::from_utf8_lossy(&output.stdout);
    duration_str
        .trim()
        .parse()
        .context("Failed to parse duration")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encoder_config_from_quality() {
        let config = EncoderConfig::from_quality(Quality::Medium, 1920, 1080, 60);

        assert_eq!(config.fps, 60);
        assert!(config.width <= 1920);
        assert!(config.height <= 1080);
        assert!(config.width % 2 == 0);
        assert!(config.height % 2 == 0);
    }

    #[test]
    fn test_encoder_config_validation() {
        // Valid config
        let config = EncoderConfig::realtime(1920, 1080, 60);
        assert!(config.validate().is_ok());

        // Invalid: odd dimensions
        let mut bad_config = config.clone();
        bad_config.width = 1921;
        assert!(bad_config.validate().is_err());

        // Invalid: zero dimensions
        let mut bad_config = config.clone();
        bad_config.width = 0;
        assert!(bad_config.validate().is_err());

        // Invalid: CRF too high
        let mut bad_config = config.clone();
        bad_config.crf = 52;
        assert!(bad_config.validate().is_err());
    }

    #[test]
    fn test_pixel_format() {
        assert_eq!(PixelFormat::Bgra.bytes_per_pixel(), 4);
        assert_eq!(PixelFormat::Rgba.bytes_per_pixel(), 4);
        assert_eq!(PixelFormat::Rgb24.bytes_per_pixel(), 3);

        assert_eq!(PixelFormat::Bgra.ffmpeg_name(), "bgra");
    }

    #[test]
    fn test_encoder_creation() {
        let config = EncoderConfig::realtime(1280, 720, 30);
        let encoder = Encoder::new(config);
        assert!(encoder.is_ok());

        let encoder = encoder.unwrap();
        assert_eq!(encoder.state(), EncoderState::Idle);
        assert_eq!(encoder.frames_encoded(), 0);
    }

    #[test]
    fn test_ffmpeg_available_check() {
        // This test just verifies the check doesn't panic
        let _available = Encoder::ffmpeg_available();
    }

    #[test]
    fn test_dimensions_rounded_to_even() {
        // Odd input dimensions should be rounded down to even
        let config = EncoderConfig::from_quality(Quality::High, 1921, 1081, 60);
        assert_eq!(config.width % 2, 0);
        assert_eq!(config.height % 2, 0);
    }
}
