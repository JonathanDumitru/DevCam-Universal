//! Video preview component
//!
//! Provides thumbnail generation and video preview for saved clips.
//! This is an optional feature - video preview requires FFmpeg.

use anyhow::Result;
use std::path::PathBuf;
use tracing::debug;

/// Generate a thumbnail for a video file
pub fn generate_thumbnail(video_path: &PathBuf, output_path: &PathBuf) -> Result<()> {
    debug!("Generating thumbnail for {:?}", video_path);

    // Use FFmpeg to extract a frame
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-i", video_path.to_str().unwrap(),
            "-ss", "00:00:01",  // 1 second into video
            "-vframes", "1",
            "-vf", "scale=320:-1",  // 320px wide, maintain aspect ratio
            "-y",
            output_path.to_str().unwrap(),
        ])
        .status()?;

    if !status.success() {
        anyhow::bail!("FFmpeg thumbnail generation failed");
    }

    Ok(())
}

/// Get video duration using FFprobe
pub fn get_video_duration(video_path: &PathBuf) -> Result<f64> {
    let output = std::process::Command::new("ffprobe")
        .args([
            "-v", "error",
            "-show_entries", "format=duration",
            "-of", "default=noprint_wrappers=1:nokey=1",
            video_path.to_str().unwrap(),
        ])
        .output()?;

    if !output.status.success() {
        anyhow::bail!("FFprobe failed to get duration");
    }

    let duration_str = String::from_utf8_lossy(&output.stdout);
    let duration: f64 = duration_str.trim().parse()?;

    Ok(duration)
}

/// Format duration as MM:SS or HH:MM:SS
pub fn format_duration(seconds: f64) -> String {
    let total_secs = seconds as u64;
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let secs = total_secs % 60;

    if hours > 0 {
        format!("{:02}:{:02}:{:02}", hours, minutes, secs)
    } else {
        format!("{:02}:{:02}", minutes, secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_duration() {
        assert_eq!(format_duration(0.0), "00:00");
        assert_eq!(format_duration(65.0), "01:05");
        assert_eq!(format_duration(3665.0), "01:01:05");
    }
}
