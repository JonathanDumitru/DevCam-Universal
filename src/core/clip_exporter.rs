//! Clip export functionality
//!
//! Handles stitching segments together and exporting clips
//! to the user's clips directory.

use anyhow::Result;
use chrono::Utc;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, info, warn};

use super::buffer_manager::{BufferManager, SegmentInfo};
use super::settings::Settings;

/// Progress callback for export operations
pub type ProgressCallback = Box<dyn Fn(f32) + Send + Sync>;

/// Export status
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportStatus {
    /// No export in progress
    Idle,
    /// Currently exporting
    InProgress,
    /// Export completed successfully
    Completed,
    /// Export failed
    Failed,
}

/// Manages clip export operations
pub struct ClipExporter {
    settings: Settings,
    buffer_manager: Arc<Mutex<BufferManager>>,
    status: Arc<Mutex<ExportStatus>>,
    progress: Arc<Mutex<f32>>,
}

impl ClipExporter {
    /// Create a new clip exporter
    pub fn new(settings: Settings, buffer_manager: Arc<Mutex<BufferManager>>) -> Self {
        Self {
            settings,
            buffer_manager,
            status: Arc::new(Mutex::new(ExportStatus::Idle)),
            progress: Arc::new(Mutex::new(0.0)),
        }
    }

    /// Export the last N minutes as a clip
    pub async fn export_last_minutes(&self, minutes: u32) -> Result<PathBuf> {
        let duration_secs = minutes as u64 * 60;
        self.export_duration(duration_secs).await
    }

    /// Export the last N seconds as a clip
    pub async fn export_duration(&self, duration_secs: u64) -> Result<PathBuf> {
        // Check if already exporting
        {
            let mut status = self.status.lock().await;
            if *status == ExportStatus::InProgress {
                anyhow::bail!("Export already in progress");
            }
            *status = ExportStatus::InProgress;
        }

        // Reset progress
        *self.progress.lock().await = 0.0;

        let result = self.do_export(duration_secs).await;

        // Update status
        {
            let mut status = self.status.lock().await;
            *status = if result.is_ok() {
                ExportStatus::Completed
            } else {
                ExportStatus::Failed
            };
        }

        result
    }

    /// Internal export implementation
    async fn do_export(&self, duration_secs: u64) -> Result<PathBuf> {
        // Get segments to export
        let segments: Vec<SegmentInfo> = {
            let buffer = self.buffer_manager.lock().await;
            buffer
                .get_segments_for_duration(duration_secs)
                .into_iter()
                .cloned()
                .collect()
        };

        if segments.is_empty() {
            anyhow::bail!("No segments available to export");
        }

        info!(
            "Exporting {} segments covering {} seconds",
            segments.len(),
            duration_secs
        );

        // Generate output filename
        let output_path = self.generate_output_path(duration_secs)?;

        // Ensure clips directory exists
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Stitch segments using FFmpeg
        self.stitch_segments(&segments, &output_path).await?;

        *self.progress.lock().await = 1.0;

        info!("Export complete: {:?}", output_path);
        Ok(output_path)
    }

    /// Generate output path for a clip
    fn generate_output_path(&self, duration_secs: u64) -> Result<PathBuf> {
        let timestamp = Utc::now().format("%Y%m%d_%H%M%S");
        let duration_mins = duration_secs / 60;
        let filename = format!("DevCam_{}_{duration_mins}min.mp4", timestamp);

        Ok(self.settings.clips_directory.join(filename))
    }

    /// Stitch multiple segments into a single output file
    async fn stitch_segments(&self, segments: &[SegmentInfo], output_path: &PathBuf) -> Result<()> {
        if segments.is_empty() {
            anyhow::bail!("No segments to stitch");
        }

        debug!("Stitching {} segments with FFmpeg", segments.len());

        // Collect segment paths for concat
        let segment_paths: Vec<PathBuf> = segments.iter().map(|s| s.path.clone()).collect();

        // Use FFmpeg concat (handles single segment case internally)
        crate::encode::ffmpeg::concat_segments(&segment_paths, output_path).await?;

        Ok(())
    }

    /// Get current export status
    pub async fn status(&self) -> ExportStatus {
        *self.status.lock().await
    }

    /// Get current export progress (0.0 - 1.0)
    pub async fn progress(&self) -> f32 {
        *self.progress.lock().await
    }

    /// Export a custom time range (for advanced window)
    pub async fn export_time_range(
        &self,
        start_secs_ago: u64,
        end_secs_ago: u64,
    ) -> Result<PathBuf> {
        if start_secs_ago <= end_secs_ago {
            anyhow::bail!("Start time must be before end time (further in the past)");
        }

        let duration = start_secs_ago - end_secs_ago;

        // For now, just export the duration - more precise trimming would require
        // FFmpeg seek operations
        warn!("Custom time range export using approximate duration: {}s", duration);
        self.export_duration(duration).await
    }
}
