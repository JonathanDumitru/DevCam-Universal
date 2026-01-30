//! Circular buffer management for video segments
//!
//! Manages a rolling buffer of video segment files, automatically
//! rotating out old segments when the buffer is full. This is the core
//! of DevCam's "always recording" functionality.
//!
//! # Buffer Structure
//!
//! The buffer maintains up to `max_segments` segment files (default 15),
//! each approximately 60 seconds long. When the buffer is full and a new
//! segment starts, the oldest segment is automatically deleted.
//!
//! ```text
//! [seg_001] [seg_002] [seg_003] ... [seg_015]
//!   oldest                           newest
//!                                    (recording)
//! ```

use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use tracing::{debug, info, warn};

use super::settings::Settings;

/// Information about a recorded segment
#[derive(Debug, Clone)]
pub struct SegmentInfo {
    /// Path to the segment file
    pub path: PathBuf,

    /// Segment index (monotonically increasing)
    pub index: u64,

    /// When the segment started recording
    pub start_time: DateTime<Utc>,

    /// Duration in seconds (approximate until finalized)
    pub duration_secs: f64,

    /// File size in bytes
    pub size_bytes: u64,

    /// Whether the segment is complete (encoder flushed)
    pub is_complete: bool,
}

impl SegmentInfo {
    /// Create a new segment info for an in-progress segment
    pub fn new(path: PathBuf, index: u64) -> Self {
        Self {
            path,
            index,
            start_time: Utc::now(),
            duration_secs: 0.0,
            size_bytes: 0,
            is_complete: false,
        }
    }

    /// Create a segment info with a specific start time (for testing)
    #[cfg(test)]
    pub fn with_start_time(path: PathBuf, index: u64, start_time: DateTime<Utc>) -> Self {
        Self {
            path,
            index,
            start_time,
            duration_secs: 0.0,
            size_bytes: 0,
            is_complete: false,
        }
    }

    /// Mark segment as complete and update metadata
    pub fn finalize(&mut self, duration_secs: f64) -> Result<()> {
        self.duration_secs = duration_secs;
        self.is_complete = true;

        if self.path.exists() {
            self.size_bytes = fs::metadata(&self.path)?.len();
        }

        Ok(())
    }

    /// Calculate the end time of this segment
    pub fn end_time(&self) -> DateTime<Utc> {
        self.start_time + Duration::milliseconds((self.duration_secs * 1000.0) as i64)
    }

    /// Check if this segment overlaps with a time range
    pub fn overlaps_range(&self, range_start: DateTime<Utc>, range_end: DateTime<Utc>) -> bool {
        // Segment overlaps if it started before range ended AND ended after range started
        self.start_time < range_end && self.end_time() > range_start
    }

    /// Check if this segment contains a specific point in time
    pub fn contains_time(&self, time: DateTime<Utc>) -> bool {
        time >= self.start_time && time <= self.end_time()
    }
}

/// Manages a circular buffer of video segments
pub struct BufferManager {
    /// Maximum number of segments to keep
    max_segments: usize,

    /// Directory for segment files
    buffer_dir: PathBuf,

    /// Queue of segment info (oldest first)
    segments: VecDeque<SegmentInfo>,

    /// Next segment index to use
    next_index: u64,

    /// Segment duration target in seconds
    segment_duration_secs: u64,
}

impl BufferManager {
    /// Create a new buffer manager
    pub fn new(settings: &Settings) -> Result<Self> {
        let buffer_dir = settings.buffer_directory()?;

        // Create buffer directory if needed
        if !buffer_dir.exists() {
            fs::create_dir_all(&buffer_dir)?;
        }

        let mut manager = Self {
            max_segments: settings.max_segments,
            buffer_dir,
            segments: VecDeque::new(),
            next_index: 0,
            segment_duration_secs: settings.segment_duration_secs,
        };

        // Scan for existing segments
        manager.scan_existing_segments()?;

        info!(
            "BufferManager initialized: {} existing segments, max {}, buffer_dir={:?}",
            manager.segments.len(),
            manager.max_segments,
            manager.buffer_dir
        );

        Ok(manager)
    }

    /// Create a buffer manager with a custom buffer directory (for testing)
    #[cfg(test)]
    pub fn with_buffer_dir(buffer_dir: PathBuf, max_segments: usize) -> Result<Self> {
        if !buffer_dir.exists() {
            fs::create_dir_all(&buffer_dir)?;
        }

        let mut manager = Self {
            max_segments,
            buffer_dir,
            segments: VecDeque::new(),
            next_index: 0,
            segment_duration_secs: 60,
        };

        manager.scan_existing_segments()?;
        Ok(manager)
    }

    /// Scan buffer directory for existing segment files
    fn scan_existing_segments(&mut self) -> Result<()> {
        if !self.buffer_dir.exists() {
            return Ok(());
        }

        let entries = fs::read_dir(&self.buffer_dir)?;

        let mut segments: Vec<SegmentInfo> = entries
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
                let index = Self::parse_segment_index(&path)?;

                let modified = metadata.modified().ok()?;
                let start_time = DateTime::<Utc>::from(modified);

                Some(SegmentInfo {
                    path,
                    index,
                    start_time,
                    duration_secs: self.segment_duration_secs as f64,
                    size_bytes: metadata.len(),
                    is_complete: true,
                })
            })
            .collect();

        // Sort by index
        segments.sort_by_key(|s| s.index);

        // Update next_index
        if let Some(last) = segments.last() {
            self.next_index = last.index + 1;
        }

        // Keep only the most recent max_segments
        while segments.len() > self.max_segments {
            let old = segments.remove(0);
            debug!("Removing old segment during scan: {:?}", old.path);
            let _ = fs::remove_file(&old.path);
        }

        self.segments = segments.into();
        Ok(())
    }

    /// Parse segment index from filename (e.g., "segment_00042.mp4" -> 42)
    fn parse_segment_index(path: &PathBuf) -> Option<u64> {
        path.file_stem()?
            .to_str()?
            .strip_prefix("segment_")?
            .parse()
            .ok()
    }

    /// Start a new segment, returns the path to write to
    pub fn start_new_segment(&mut self) -> Result<PathBuf> {
        // Remove oldest segment if at capacity
        if self.segments.len() >= self.max_segments {
            if let Some(old) = self.segments.pop_front() {
                debug!("Rotating out old segment: {:?}", old.path);
                if old.path.exists() {
                    fs::remove_file(&old.path)?;
                }
            }
        }

        // Create new segment
        let index = self.next_index;
        self.next_index += 1;

        let filename = format!("segment_{:05}.mp4", index);
        let path = self.buffer_dir.join(&filename);

        let segment = SegmentInfo::new(path.clone(), index);
        self.segments.push_back(segment);

        info!("Starting new segment: {}", filename);
        Ok(path)
    }

    /// Finalize the current (most recent) segment
    pub fn finalize_current_segment(&mut self, duration_secs: f64) -> Result<()> {
        if let Some(segment) = self.segments.back_mut() {
            segment.finalize(duration_secs)?;
            debug!(
                "Finalized segment {}: {:.2}s, {} bytes",
                segment.index, segment.duration_secs, segment.size_bytes
            );
        }
        Ok(())
    }

    /// Get segments that cover the last N seconds
    ///
    /// This is the primary method for clip export - it returns all segments
    /// that overlap with the time window [now - duration_secs, now].
    pub fn get_segments_for_duration(&self, duration_secs: u64) -> Vec<&SegmentInfo> {
        let now = Utc::now();
        let cutoff = now - Duration::seconds(duration_secs as i64);

        self.segments
            .iter()
            .filter(|s| s.is_complete && s.overlaps_range(cutoff, now))
            .collect()
    }

    /// Get segments covering a specific time range
    ///
    /// Returns segments that overlap with [start_time, end_time].
    pub fn get_segments_for_range(
        &self,
        start_time: DateTime<Utc>,
        end_time: DateTime<Utc>,
    ) -> Vec<&SegmentInfo> {
        self.segments
            .iter()
            .filter(|s| s.is_complete && s.overlaps_range(start_time, end_time))
            .collect()
    }

    /// Get all complete segments in chronological order
    pub fn get_all_complete_segments(&self) -> Vec<&SegmentInfo> {
        self.segments.iter().filter(|s| s.is_complete).collect()
    }

    /// Get the current (in-progress) segment if any
    pub fn get_current_segment(&self) -> Option<&SegmentInfo> {
        self.segments.back().filter(|s| !s.is_complete)
    }

    /// Get total buffered duration in seconds
    pub fn total_buffered_duration(&self) -> f64 {
        self.segments
            .iter()
            .filter(|s| s.is_complete)
            .map(|s| s.duration_secs)
            .sum()
    }

    /// Get total buffer size in bytes
    pub fn total_buffer_size(&self) -> u64 {
        self.segments.iter().map(|s| s.size_bytes).sum()
    }

    /// Get number of segments currently in buffer
    pub fn segment_count(&self) -> usize {
        self.segments.len()
    }

    /// Get the buffer directory path
    pub fn buffer_dir(&self) -> &PathBuf {
        &self.buffer_dir
    }

    /// Get the oldest segment's start time
    pub fn oldest_segment_time(&self) -> Option<DateTime<Utc>> {
        self.segments
            .iter()
            .filter(|s| s.is_complete)
            .map(|s| s.start_time)
            .min()
    }

    /// Get the newest segment's end time
    pub fn newest_segment_time(&self) -> Option<DateTime<Utc>> {
        self.segments
            .iter()
            .filter(|s| s.is_complete)
            .map(|s| s.end_time())
            .max()
    }

    /// Check if the buffer has enough data for a given duration
    pub fn has_duration(&self, duration_secs: u64) -> bool {
        self.total_buffered_duration() >= duration_secs as f64
    }

    /// Clear all segments (for shutdown or reset)
    pub fn clear(&mut self) -> Result<()> {
        warn!("Clearing all segments from buffer");

        for segment in self.segments.drain(..) {
            if segment.path.exists() {
                fs::remove_file(&segment.path)?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn create_test_manager(temp_dir: &TempDir, max_segments: usize) -> BufferManager {
        BufferManager::with_buffer_dir(temp_dir.path().join("buffer"), max_segments).unwrap()
    }

    #[test]
    fn test_segment_creation() {
        let temp_dir = TempDir::new().unwrap();
        let mut manager = create_test_manager(&temp_dir, 15);

        // Start first segment
        let path1 = manager.start_new_segment().unwrap();
        assert!(path1.to_string_lossy().contains("segment_00000"));
        assert_eq!(manager.segment_count(), 1);

        // Start second segment
        let path2 = manager.start_new_segment().unwrap();
        assert!(path2.to_string_lossy().contains("segment_00001"));
        assert_eq!(manager.segment_count(), 2);

        // Indices should be monotonically increasing
        assert_ne!(path1, path2);
    }

    #[test]
    fn test_segment_rotation() {
        let temp_dir = TempDir::new().unwrap();
        let mut manager = create_test_manager(&temp_dir, 3); // Small buffer

        // Fill buffer
        for i in 0..3 {
            let path = manager.start_new_segment().unwrap();
            // Create the file so rotation can delete it
            fs::write(&path, format!("segment {}", i)).unwrap();
            manager.finalize_current_segment(60.0).unwrap();
        }

        assert_eq!(manager.segment_count(), 3);

        // Start 4th segment - should rotate out first
        let path4 = manager.start_new_segment().unwrap();
        assert!(path4.to_string_lossy().contains("segment_00003"));
        assert_eq!(manager.segment_count(), 3); // Still 3

        // Oldest segment should be index 1 now (0 was rotated out)
        let oldest = manager.segments.front().unwrap();
        assert_eq!(oldest.index, 1);
    }

    #[test]
    fn test_segment_finalization() {
        let temp_dir = TempDir::new().unwrap();
        let mut manager = create_test_manager(&temp_dir, 15);

        let path = manager.start_new_segment().unwrap();

        // Create a fake segment file
        fs::write(&path, vec![0u8; 1024]).unwrap();

        // Finalize
        manager.finalize_current_segment(58.5).unwrap();

        let segment = manager.segments.back().unwrap();
        assert!(segment.is_complete);
        assert!((segment.duration_secs - 58.5).abs() < 0.001);
        assert_eq!(segment.size_bytes, 1024);
    }

    #[test]
    fn test_segment_time_overlap() {
        let now = Utc::now();
        let start = now - Duration::minutes(5);

        let mut segment = SegmentInfo::new(PathBuf::from("/tmp/test.mp4"), 0);
        segment.start_time = start;
        segment.duration_secs = 60.0;
        segment.is_complete = true;

        // Segment is from -5min to -4min

        // Range that overlaps
        assert!(segment.overlaps_range(
            now - Duration::minutes(6),
            now - Duration::minutes(4)
        ));

        // Range that doesn't overlap (too recent)
        assert!(!segment.overlaps_range(
            now - Duration::minutes(3),
            now - Duration::minutes(1)
        ));

        // Range that doesn't overlap (too old)
        assert!(!segment.overlaps_range(
            now - Duration::minutes(10),
            now - Duration::minutes(7)
        ));
    }

    #[test]
    fn test_get_segments_for_duration() {
        let temp_dir = TempDir::new().unwrap();
        let mut manager = create_test_manager(&temp_dir, 15);

        let now = Utc::now();

        // Create segments at different times
        for i in 0..5 {
            let path = manager.start_new_segment().unwrap();
            fs::write(&path, "test").unwrap();

            // Manually set start times to simulate real recording
            if let Some(seg) = manager.segments.back_mut() {
                seg.start_time = now - Duration::minutes((5 - i) as i64);
                seg.duration_secs = 60.0;
                seg.is_complete = true;
            }
        }

        // Request last 3 minutes - should get 3 segments
        let segments = manager.get_segments_for_duration(180);
        assert!(segments.len() >= 2 && segments.len() <= 4);

        // Request last 10 minutes - should get all 5
        let segments = manager.get_segments_for_duration(600);
        assert_eq!(segments.len(), 5);

        // Request last 30 seconds - should get 1 (the most recent)
        let segments = manager.get_segments_for_duration(30);
        assert!(segments.len() <= 1);
    }

    #[test]
    fn test_total_buffered_duration() {
        let temp_dir = TempDir::new().unwrap();
        let mut manager = create_test_manager(&temp_dir, 15);

        // Create 3 segments
        for _ in 0..3 {
            let path = manager.start_new_segment().unwrap();
            fs::write(&path, "test").unwrap();
            manager.finalize_current_segment(60.0).unwrap();
        }

        // Total should be ~180 seconds
        let total = manager.total_buffered_duration();
        assert!((total - 180.0).abs() < 0.001);
    }

    #[test]
    fn test_buffer_clear() {
        let temp_dir = TempDir::new().unwrap();
        let mut manager = create_test_manager(&temp_dir, 15);

        // Create segments with actual files
        for _ in 0..3 {
            let path = manager.start_new_segment().unwrap();
            fs::write(&path, "test data").unwrap();
            manager.finalize_current_segment(60.0).unwrap();
        }

        assert_eq!(manager.segment_count(), 3);

        // Clear buffer
        manager.clear().unwrap();

        assert_eq!(manager.segment_count(), 0);

        // Files should be deleted
        let files: Vec<_> = fs::read_dir(manager.buffer_dir())
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(files.len(), 0);
    }

    #[test]
    fn test_has_duration() {
        let temp_dir = TempDir::new().unwrap();
        let mut manager = create_test_manager(&temp_dir, 15);

        // Empty buffer
        assert!(!manager.has_duration(60));

        // Add 2 minutes of segments
        for _ in 0..2 {
            let path = manager.start_new_segment().unwrap();
            fs::write(&path, "test").unwrap();
            manager.finalize_current_segment(60.0).unwrap();
        }

        assert!(manager.has_duration(60));
        assert!(manager.has_duration(120));
        assert!(!manager.has_duration(180));
    }

    #[test]
    fn test_segment_contains_time() {
        let now = Utc::now();
        let start = now - Duration::seconds(60);

        let mut segment = SegmentInfo::new(PathBuf::from("/tmp/test.mp4"), 0);
        segment.start_time = start;
        segment.duration_secs = 60.0;
        segment.is_complete = true;

        // Point within segment
        assert!(segment.contains_time(start + Duration::seconds(30)));

        // Point at start
        assert!(segment.contains_time(start));

        // Point at end
        assert!(segment.contains_time(segment.end_time()));

        // Point before segment
        assert!(!segment.contains_time(start - Duration::seconds(1)));

        // Point after segment
        assert!(!segment.contains_time(now + Duration::seconds(1)));
    }
}
