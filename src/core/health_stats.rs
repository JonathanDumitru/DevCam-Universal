//! Health statistics tracking
//!
//! Monitors recording health, tracks errors, and provides
//! diagnostic information.

use chrono::{DateTime, Duration, Utc};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

/// Maximum number of error entries to keep
const MAX_ERROR_HISTORY: usize = 100;

/// Recording state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingState {
    /// Not recording
    Stopped,
    /// Actively recording
    Recording,
    /// Paused (e.g., low battery)
    Paused,
    /// Error state, attempting recovery
    Recovering,
    /// Degraded quality due to system load
    Degraded,
}

impl std::fmt::Display for RecordingState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecordingState::Stopped => write!(f, "Stopped"),
            RecordingState::Recording => write!(f, "Recording"),
            RecordingState::Paused => write!(f, "Paused"),
            RecordingState::Recovering => write!(f, "Recovering"),
            RecordingState::Degraded => write!(f, "Degraded"),
        }
    }
}

/// Error entry for history
#[derive(Debug, Clone)]
pub struct ErrorEntry {
    pub timestamp: DateTime<Utc>,
    pub message: String,
    pub recovered: bool,
}

/// Health statistics for the recording system
pub struct HealthStats {
    /// When recording started (None if not recording)
    recording_started: Option<DateTime<Utc>>,

    /// Current recording state
    state: RecordingState,

    /// Total frames captured this session
    frames_captured: AtomicU64,

    /// Frames dropped due to encoder backpressure
    frames_dropped: AtomicU64,

    /// Segments successfully written
    segments_written: AtomicU64,

    /// Total bytes written this session
    bytes_written: AtomicU64,

    /// Number of recovery attempts
    recovery_attempts: AtomicU64,

    /// Error history (most recent last)
    errors: VecDeque<ErrorEntry>,

    /// Current CPU usage (0.0 - 100.0)
    cpu_usage: f32,

    /// Current disk space available (bytes)
    disk_space_available: u64,

    /// Last successful heartbeat from watchdog
    last_heartbeat: DateTime<Utc>,
}

impl Default for HealthStats {
    fn default() -> Self {
        Self::new()
    }
}

impl HealthStats {
    /// Create a new health stats tracker
    pub fn new() -> Self {
        Self {
            recording_started: None,
            state: RecordingState::Stopped,
            frames_captured: AtomicU64::new(0),
            frames_dropped: AtomicU64::new(0),
            segments_written: AtomicU64::new(0),
            bytes_written: AtomicU64::new(0),
            recovery_attempts: AtomicU64::new(0),
            errors: VecDeque::new(),
            cpu_usage: 0.0,
            disk_space_available: 0,
            last_heartbeat: Utc::now(),
        }
    }

    /// Start recording
    pub fn start_recording(&mut self) {
        self.recording_started = Some(Utc::now());
        self.state = RecordingState::Recording;
        self.last_heartbeat = Utc::now();
    }

    /// Stop recording
    pub fn stop_recording(&mut self) {
        self.recording_started = None;
        self.state = RecordingState::Stopped;
    }

    /// Set current state
    pub fn set_state(&mut self, state: RecordingState) {
        self.state = state;
    }

    /// Get current state
    pub fn state(&self) -> RecordingState {
        self.state
    }

    /// Get uptime as a duration
    pub fn uptime(&self) -> Option<Duration> {
        self.recording_started.map(|start| Utc::now() - start)
    }

    /// Get formatted uptime string
    pub fn uptime_string(&self) -> String {
        match self.uptime() {
            Some(duration) => {
                let total_secs = duration.num_seconds();
                let hours = total_secs / 3600;
                let minutes = (total_secs % 3600) / 60;
                let seconds = total_secs % 60;
                format!("{:02}:{:02}:{:02}", hours, minutes, seconds)
            }
            None => "Not recording".to_string(),
        }
    }

    /// Record a captured frame
    pub fn record_frame_captured(&self) {
        self.frames_captured.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a dropped frame
    pub fn record_frame_dropped(&self) {
        self.frames_dropped.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a completed segment
    pub fn record_segment_written(&self, bytes: u64) {
        self.segments_written.fetch_add(1, Ordering::Relaxed);
        self.bytes_written.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Record a recovery attempt
    pub fn record_recovery_attempt(&self) {
        self.recovery_attempts.fetch_add(1, Ordering::Relaxed);
    }

    /// Record an error
    pub fn record_error(&mut self, message: impl Into<String>) {
        self.errors.push_back(ErrorEntry {
            timestamp: Utc::now(),
            message: message.into(),
            recovered: false,
        });

        // Trim old errors
        while self.errors.len() > MAX_ERROR_HISTORY {
            self.errors.pop_front();
        }
    }

    /// Mark last error as recovered
    pub fn mark_last_error_recovered(&mut self) {
        if let Some(last) = self.errors.back_mut() {
            last.recovered = true;
        }
    }

    /// Update heartbeat timestamp
    pub fn heartbeat(&mut self) {
        self.last_heartbeat = Utc::now();
    }

    /// Check if watchdog has timed out (90 seconds)
    pub fn is_watchdog_timeout(&self) -> bool {
        let elapsed = Utc::now() - self.last_heartbeat;
        elapsed.num_seconds() > 90
    }

    /// Update CPU usage
    pub fn update_cpu_usage(&mut self, usage: f32) {
        self.cpu_usage = usage;
    }

    /// Update disk space
    pub fn update_disk_space(&mut self, available: u64) {
        self.disk_space_available = available;
    }

    /// Get frames captured
    pub fn frames_captured(&self) -> u64 {
        self.frames_captured.load(Ordering::Relaxed)
    }

    /// Get frames dropped
    pub fn frames_dropped(&self) -> u64 {
        self.frames_dropped.load(Ordering::Relaxed)
    }

    /// Get drop rate (0.0 - 1.0)
    pub fn drop_rate(&self) -> f64 {
        let captured = self.frames_captured() as f64;
        let dropped = self.frames_dropped() as f64;
        let total = captured + dropped;

        if total > 0.0 {
            dropped / total
        } else {
            0.0
        }
    }

    /// Get average FPS based on frames captured and uptime
    pub fn average_fps(&self) -> f64 {
        if let Some(duration) = self.uptime() {
            let secs = duration.num_seconds() as f64;
            if secs > 0.0 {
                return self.frames_captured() as f64 / secs;
            }
        }
        0.0
    }

    /// Get segments written
    pub fn segments_written(&self) -> u64 {
        self.segments_written.load(Ordering::Relaxed)
    }

    /// Get bytes written
    pub fn bytes_written(&self) -> u64 {
        self.bytes_written.load(Ordering::Relaxed)
    }

    /// Get formatted bytes written (e.g., "1.5 GB")
    pub fn bytes_written_string(&self) -> String {
        format_bytes(self.bytes_written())
    }

    /// Get recovery attempts
    pub fn recovery_attempts(&self) -> u64 {
        self.recovery_attempts.load(Ordering::Relaxed)
    }

    /// Get error count
    pub fn error_count(&self) -> usize {
        self.errors.len()
    }

    /// Get recent errors
    pub fn recent_errors(&self, count: usize) -> Vec<&ErrorEntry> {
        self.errors.iter().rev().take(count).collect()
    }

    /// Get CPU usage
    pub fn cpu_usage(&self) -> f32 {
        self.cpu_usage
    }

    /// Get disk space available
    pub fn disk_space_available(&self) -> u64 {
        self.disk_space_available
    }

    /// Get formatted disk space
    pub fn disk_space_string(&self) -> String {
        format_bytes(self.disk_space_available)
    }

    /// Reset all statistics
    pub fn reset(&mut self) {
        self.recording_started = None;
        self.state = RecordingState::Stopped;
        self.frames_captured.store(0, Ordering::Relaxed);
        self.frames_dropped.store(0, Ordering::Relaxed);
        self.segments_written.store(0, Ordering::Relaxed);
        self.bytes_written.store(0, Ordering::Relaxed);
        self.recovery_attempts.store(0, Ordering::Relaxed);
        self.errors.clear();
    }
}

/// Format bytes as human-readable string
fn format_bytes(bytes: u64) -> String {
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
    fn test_health_stats_basic() {
        let mut stats = HealthStats::new();
        assert_eq!(stats.state(), RecordingState::Stopped);

        stats.start_recording();
        assert_eq!(stats.state(), RecordingState::Recording);
        assert!(stats.uptime().is_some());

        stats.stop_recording();
        assert_eq!(stats.state(), RecordingState::Stopped);
    }

    #[test]
    fn test_frame_stats() {
        let stats = HealthStats::new();

        for _ in 0..100 {
            stats.record_frame_captured();
        }
        stats.record_frame_dropped();

        assert_eq!(stats.frames_captured(), 100);
        assert_eq!(stats.frames_dropped(), 1);
        assert!(stats.drop_rate() < 0.02); // ~1%
    }

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(500), "500 B");
        assert_eq!(format_bytes(1500), "1.46 KB");
        assert_eq!(format_bytes(1_500_000), "1.43 MB");
        assert_eq!(format_bytes(1_500_000_000), "1.40 GB");
    }
}
