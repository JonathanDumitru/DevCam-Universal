//! Frame rate timing and control
//!
//! Provides precise frame timing for consistent capture rates.
//! Uses spin-waiting for sub-millisecond precision on the final approach.

use std::time::{Duration, Instant};
use tracing::{debug, warn};

/// Frame timing controller for consistent capture rates
///
/// The FrameTimer maintains a target frame rate and provides timing
/// control for capture loops. It tracks statistics about frame timing
/// accuracy and can adaptively adjust to maintain smooth capture.
///
/// # Example
///
/// ```ignore
/// let mut timer = FrameTimer::new(60); // 60 FPS
///
/// loop {
///     // Capture frame
///     let frame = capture.capture_frame()?;
///
///     // Process frame
///     encoder.encode_frame(&frame)?;
///
///     // Wait for next frame time
///     timer.wait_for_next_frame();
/// }
/// ```
pub struct FrameTimer {
    /// Target frames per second
    target_fps: u32,

    /// Target duration between frames
    frame_duration: Duration,

    /// When the current frame period started
    frame_start: Instant,

    /// When the timer was created/reset
    start_time: Instant,

    /// Total frames timed
    frame_count: u64,

    /// Frames that were late (missed their deadline)
    late_frames: u64,

    /// Accumulated timing drift (for drift correction)
    drift_us: i64,

    /// Whether to use spin-waiting for precision (uses more CPU)
    use_spin_wait: bool,

    /// Threshold for spin-waiting (spin for last N microseconds)
    spin_threshold_us: u64,
}

impl FrameTimer {
    /// Create a new frame timer with the specified target FPS
    pub fn new(target_fps: u32) -> Self {
        let frame_duration = Duration::from_secs_f64(1.0 / target_fps as f64);

        Self {
            target_fps,
            frame_duration,
            frame_start: Instant::now(),
            start_time: Instant::now(),
            frame_count: 0,
            late_frames: 0,
            drift_us: 0,
            use_spin_wait: true,
            spin_threshold_us: 2000, // Spin for last 2ms
        }
    }

    /// Create a timer with custom spin-wait settings
    pub fn with_spin_wait(target_fps: u32, use_spin: bool, spin_threshold_us: u64) -> Self {
        let mut timer = Self::new(target_fps);
        timer.use_spin_wait = use_spin;
        timer.spin_threshold_us = spin_threshold_us;
        timer
    }

    /// Mark the start of a new frame period
    ///
    /// Call this at the beginning of your capture loop iteration
    pub fn begin_frame(&mut self) {
        self.frame_start = Instant::now();
    }

    /// Wait until it's time for the next frame
    ///
    /// This blocks the current thread until the target frame time.
    /// Returns the actual time spent waiting.
    pub fn wait_for_next_frame(&mut self) -> Duration {
        let elapsed = self.frame_start.elapsed();

        // Calculate target time with drift correction
        let target_duration = if self.drift_us > 1000 {
            // We're running slow, try to catch up slightly
            self.frame_duration.saturating_sub(Duration::from_micros(500))
        } else if self.drift_us < -1000 {
            // We're running fast, slow down slightly
            self.frame_duration + Duration::from_micros(500)
        } else {
            self.frame_duration
        };

        if elapsed >= target_duration {
            // Already past deadline
            self.late_frames += 1;
            self.frame_count += 1;

            // Update drift
            let overtime_us = (elapsed - self.frame_duration).as_micros() as i64;
            self.drift_us += overtime_us;

            if self.late_frames % 60 == 0 {
                warn!(
                    "Frame timing: {} late frames, drift: {}us",
                    self.late_frames, self.drift_us
                );
            }

            return Duration::ZERO;
        }

        let remaining = target_duration - elapsed;
        self.sleep_precise(remaining);

        let total_elapsed = self.frame_start.elapsed();
        self.frame_count += 1;

        // Update drift tracking
        let frame_us = total_elapsed.as_micros() as i64;
        let target_us = self.frame_duration.as_micros() as i64;
        self.drift_us += frame_us - target_us;

        // Clamp drift to prevent runaway correction
        self.drift_us = self.drift_us.clamp(-100_000, 100_000);

        total_elapsed - elapsed
    }

    /// Sleep for the specified duration with precision
    ///
    /// Uses OS sleep for most of the duration, then spin-waits
    /// for the final portion to achieve sub-millisecond accuracy.
    fn sleep_precise(&self, duration: Duration) {
        if duration.is_zero() {
            return;
        }

        let target = Instant::now() + duration;

        if self.use_spin_wait {
            let spin_threshold = Duration::from_micros(self.spin_threshold_us);

            // Sleep for most of the time (if more than spin threshold remaining)
            if duration > spin_threshold {
                let sleep_duration = duration - spin_threshold;
                std::thread::sleep(sleep_duration);
            }

            // Spin-wait for precision on the final approach
            while Instant::now() < target {
                std::hint::spin_loop();
            }
        } else {
            // Just use regular sleep
            std::thread::sleep(duration);
        }
    }

    /// Get the target FPS
    pub fn target_fps(&self) -> u32 {
        self.target_fps
    }

    /// Set a new target FPS
    pub fn set_target_fps(&mut self, fps: u32) {
        self.target_fps = fps;
        self.frame_duration = Duration::from_secs_f64(1.0 / fps as f64);
        debug!("Frame timer target FPS changed to {}", fps);
    }

    /// Get total frames timed
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Get count of frames that missed their deadline
    pub fn late_frames(&self) -> u64 {
        self.late_frames
    }

    /// Get the percentage of frames that were on time
    pub fn on_time_percentage(&self) -> f64 {
        if self.frame_count == 0 {
            return 100.0;
        }
        let on_time = self.frame_count - self.late_frames;
        (on_time as f64 / self.frame_count as f64) * 100.0
    }

    /// Get the actual average FPS achieved
    pub fn actual_fps(&self) -> f64 {
        let elapsed = self.start_time.elapsed().as_secs_f64();
        if elapsed > 0.0 {
            self.frame_count as f64 / elapsed
        } else {
            0.0
        }
    }

    /// Get accumulated drift in microseconds
    pub fn drift_us(&self) -> i64 {
        self.drift_us
    }

    /// Get total elapsed time since timer start
    pub fn elapsed(&self) -> Duration {
        self.start_time.elapsed()
    }

    /// Reset all timing statistics
    pub fn reset(&mut self) {
        self.start_time = Instant::now();
        self.frame_start = Instant::now();
        self.frame_count = 0;
        self.late_frames = 0;
        self.drift_us = 0;
        debug!("Frame timer reset");
    }

    /// Enable or disable spin-waiting
    pub fn set_spin_wait(&mut self, enabled: bool) {
        self.use_spin_wait = enabled;
    }

    /// Check if it's time for the next frame (non-blocking)
    ///
    /// Returns true if the frame deadline has passed
    pub fn is_frame_due(&self) -> bool {
        self.frame_start.elapsed() >= self.frame_duration
    }

    /// Get time remaining until next frame
    pub fn time_until_next_frame(&self) -> Duration {
        let elapsed = self.frame_start.elapsed();
        self.frame_duration.saturating_sub(elapsed)
    }
}

impl Default for FrameTimer {
    fn default() -> Self {
        Self::new(60) // Default to 60 FPS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_frame_timer_creation() {
        let timer = FrameTimer::new(60);
        assert_eq!(timer.target_fps(), 60);
        assert_eq!(timer.frame_count(), 0);
        assert_eq!(timer.late_frames(), 0);
    }

    #[test]
    fn test_frame_timer_30fps() {
        let timer = FrameTimer::new(30);
        assert_eq!(timer.target_fps(), 30);
        // 30 FPS = 33.33ms per frame
        let expected_duration_us = 33_333;
        let actual_duration_us = timer.frame_duration.as_micros() as u64;
        assert!((actual_duration_us as i64 - expected_duration_us as i64).abs() < 100);
    }

    #[test]
    fn test_frame_timer_fps_change() {
        let mut timer = FrameTimer::new(60);
        assert_eq!(timer.target_fps(), 60);

        timer.set_target_fps(30);
        assert_eq!(timer.target_fps(), 30);
    }

    #[test]
    fn test_on_time_percentage() {
        let mut timer = FrameTimer::new(60);

        // Initially 100%
        assert_eq!(timer.on_time_percentage(), 100.0);

        // Simulate 100 frames, 90 on time
        timer.frame_count = 100;
        timer.late_frames = 10;
        assert!((timer.on_time_percentage() - 90.0).abs() < 0.01);
    }

    #[test]
    fn test_is_frame_due() {
        let mut timer = FrameTimer::new(1000); // 1000 FPS = 1ms per frame
        timer.begin_frame();

        // Immediately after begin, frame should not be due
        assert!(!timer.is_frame_due());

        // After sleeping for more than frame duration, should be due
        std::thread::sleep(Duration::from_millis(2));
        assert!(timer.is_frame_due());
    }

    #[test]
    fn test_frame_timer_reset() {
        let mut timer = FrameTimer::new(60);
        timer.frame_count = 100;
        timer.late_frames = 10;
        timer.drift_us = 5000;

        timer.reset();

        assert_eq!(timer.frame_count(), 0);
        assert_eq!(timer.late_frames(), 0);
        assert_eq!(timer.drift_us(), 0);
    }

    #[test]
    fn test_time_until_next_frame() {
        let mut timer = FrameTimer::new(60);
        timer.begin_frame();

        let time_remaining = timer.time_until_next_frame();
        // Should be close to full frame duration
        assert!(time_remaining.as_micros() > 10_000); // More than 10ms remaining
        assert!(time_remaining.as_micros() < 20_000); // Less than 20ms (16.67ms expected)
    }
}
