//! Clips browser component
//!
//! Lists saved clips and provides preview/management functionality.

use anyhow::Result;
use chrono::{DateTime, Local};
use std::path::PathBuf;
use std::fs;
use std::collections::HashMap;
use tracing::debug;

/// Information about a saved clip
#[derive(Debug, Clone)]
pub struct ClipInfo {
    /// Path to the clip file
    pub path: PathBuf,

    /// File name
    pub name: String,

    /// File size in bytes
    pub size_bytes: u64,

    /// Creation/modification time
    pub created: DateTime<Local>,

    /// Duration in seconds (if known)
    pub duration_secs: Option<f64>,

    /// Thumbnail path (if generated)
    pub thumbnail_path: Option<PathBuf>,
}

/// State for the clips browser UI
#[derive(Debug, Default)]
pub struct ClipsBrowserState {
    /// Cached list of clips
    pub clips: Vec<ClipInfo>,

    /// When the clip list was last refreshed
    pub last_refresh: Option<std::time::Instant>,

    /// Clip pending deletion (for confirmation)
    pub pending_delete: Option<PathBuf>,

    /// Currently selected clip
    pub selected_clip: Option<PathBuf>,

    /// Duration cache (path -> duration)
    duration_cache: HashMap<PathBuf, f64>,

    /// Whether we're currently loading durations
    pub loading_durations: bool,
}

impl ClipsBrowserState {
    /// Create new browser state
    pub fn new() -> Self {
        Self::default()
    }

    /// Check if refresh is needed (older than 5 seconds)
    pub fn needs_refresh(&self) -> bool {
        match self.last_refresh {
            Some(time) => time.elapsed().as_secs() > 5,
            None => true,
        }
    }

    /// Refresh the clips list
    pub fn refresh(&mut self, clips_dir: &PathBuf) {
        match list_clips(clips_dir) {
            Ok(mut clips) => {
                // Apply cached durations
                for clip in &mut clips {
                    if let Some(&duration) = self.duration_cache.get(&clip.path) {
                        clip.duration_secs = Some(duration);
                    }
                }
                self.clips = clips;
                self.last_refresh = Some(std::time::Instant::now());
            }
            Err(e) => {
                debug!("Failed to refresh clips: {}", e);
            }
        }
    }

    /// Cache a duration for a clip
    pub fn cache_duration(&mut self, path: PathBuf, duration: f64) {
        self.duration_cache.insert(path.clone(), duration);

        // Update the clip in our list if present
        for clip in &mut self.clips {
            if clip.path == path {
                clip.duration_secs = Some(duration);
                break;
            }
        }
    }

    /// Request deletion confirmation
    pub fn request_delete(&mut self, path: PathBuf) {
        self.pending_delete = Some(path);
    }

    /// Cancel pending deletion
    pub fn cancel_delete(&mut self) {
        self.pending_delete = None;
    }

    /// Confirm and execute deletion
    pub fn confirm_delete(&mut self) -> Result<()> {
        if let Some(path) = self.pending_delete.take() {
            debug!("Deleting clip: {:?}", path);
            fs::remove_file(&path)?;

            // Remove from cache and list
            self.duration_cache.remove(&path);
            self.clips.retain(|c| c.path != path);

            // Clear selection if it was the deleted clip
            if self.selected_clip.as_ref() == Some(&path) {
                self.selected_clip = None;
            }
        }
        Ok(())
    }

    /// Get total size of all clips
    pub fn total_size(&self) -> u64 {
        self.clips.iter().map(|c| c.size_bytes).sum()
    }

    /// Get count of clips
    pub fn clip_count(&self) -> usize {
        self.clips.len()
    }
}

/// List clips in the clips directory
pub fn list_clips(clips_dir: &PathBuf) -> Result<Vec<ClipInfo>> {
    if !clips_dir.exists() {
        return Ok(Vec::new());
    }

    let mut clips: Vec<ClipInfo> = fs::read_dir(clips_dir)?
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext == "mp4")
                .unwrap_or(false)
        })
        .filter_map(|e| {
            let path = e.path();
            let metadata = fs::metadata(&path).ok()?;
            let name = path.file_name()?.to_string_lossy().to_string();
            let created = metadata.modified().ok()?;

            Some(ClipInfo {
                path,
                name,
                size_bytes: metadata.len(),
                created: DateTime::from(created),
                duration_secs: None, // Will be populated from cache or async probe
                thumbnail_path: None,
            })
        })
        .collect();

    // Sort by creation time (newest first)
    clips.sort_by(|a, b| b.created.cmp(&a.created));

    debug!("Found {} clips in {:?}", clips.len(), clips_dir);
    Ok(clips)
}

/// Get video duration using FFprobe (synchronous, for background loading)
pub fn probe_video_duration(video_path: &PathBuf) -> Result<f64> {
    let output = std::process::Command::new("ffprobe")
        .args([
            "-v", "error",
            "-show_entries", "format=duration",
            "-of", "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(video_path)
        .output()?;

    if !output.status.success() {
        anyhow::bail!("FFprobe failed to get duration");
    }

    let duration_str = String::from_utf8_lossy(&output.stdout);
    let duration: f64 = duration_str.trim().parse()?;

    Ok(duration)
}

/// Format duration for display (e.g., "5:32" or "1:05:32")
pub fn format_duration(seconds: f64) -> String {
    let total_secs = seconds as u64;
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let secs = total_secs % 60;

    if hours > 0 {
        format!("{}:{:02}:{:02}", hours, minutes, secs)
    } else {
        format!("{}:{:02}", minutes, secs)
    }
}

/// Delete a clip
pub fn delete_clip(clip: &ClipInfo) -> Result<()> {
    debug!("Deleting clip: {:?}", clip.path);
    fs::remove_file(&clip.path)?;
    Ok(())
}

/// Open clip in default video player
pub fn open_clip(clip: &ClipInfo) -> Result<()> {
    debug!("Opening clip: {:?}", clip.path);

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&clip.path)
            .spawn()?;
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&clip.path)
            .spawn()?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&clip.path)
            .spawn()?;
    }

    Ok(())
}

/// Open the clips directory in file manager
pub fn open_clips_directory(clips_dir: &PathBuf) -> Result<()> {
    debug!("Opening clips directory: {:?}", clips_dir);

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(clips_dir)
            .spawn()?;
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(clips_dir)
            .spawn()?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(clips_dir)
            .spawn()?;
    }

    Ok(())
}

/// Format file size for display
pub fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_size() {
        assert_eq!(format_size(500), "500 B");
        assert_eq!(format_size(1024), "1.00 KB");
        assert_eq!(format_size(1536), "1.50 KB");
        assert_eq!(format_size(1048576), "1.00 MB");
        assert_eq!(format_size(1073741824), "1.00 GB");
    }

    #[test]
    fn test_format_duration() {
        assert_eq!(format_duration(0.0), "0:00");
        assert_eq!(format_duration(65.0), "1:05");
        assert_eq!(format_duration(3665.0), "1:01:05");
        assert_eq!(format_duration(300.0), "5:00");
    }

    #[test]
    fn test_clips_browser_state() {
        let state = ClipsBrowserState::new();
        assert!(state.needs_refresh());
        assert_eq!(state.clip_count(), 0);
        assert_eq!(state.total_size(), 0);
    }

    #[test]
    fn test_clips_browser_delete_flow() {
        let mut state = ClipsBrowserState::new();
        let path = PathBuf::from("/tmp/test.mp4");

        // Request delete
        state.request_delete(path.clone());
        assert_eq!(state.pending_delete, Some(path.clone()));

        // Cancel delete
        state.cancel_delete();
        assert_eq!(state.pending_delete, None);
    }

    #[test]
    fn test_duration_cache() {
        let mut state = ClipsBrowserState::new();
        let path = PathBuf::from("/tmp/test.mp4");

        state.cache_duration(path.clone(), 300.5);
        assert_eq!(state.duration_cache.get(&path), Some(&300.5));
    }
}
