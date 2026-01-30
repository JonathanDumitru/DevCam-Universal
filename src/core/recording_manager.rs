//! Recording orchestration
//!
//! Manages the complete recording pipeline: capture → encode → buffer.
//! Handles watchdog monitoring, auto-recovery, and adaptive quality.
//!
//! # Architecture
//!
//! ```text
//! RecordingManager
//!        │
//!        ├── CapturePipeline (capture → encode in separate thread)
//!        │
//!        ├── BufferManager (segment tracking and rotation)
//!        │
//!        ├── ClipExporter (segment stitching)
//!        │
//!        └── HealthStats (monitoring and watchdog)
//! ```

use anyhow::Result;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio::time::interval;
use tracing::{debug, error, info, warn};

use super::buffer_manager::BufferManager;
use super::capture_pipeline::{CapturePipeline, PipelineConfig};
use super::clip_exporter::ClipExporter;
use super::health_stats::{HealthStats, RecordingState};
use super::settings::{Quality, Settings};

/// Watchdog timeout in seconds
const WATCHDOG_TIMEOUT_SECS: u64 = 90;

/// Maximum recovery attempts before giving up
const MAX_RECOVERY_ATTEMPTS: u32 = 3;

/// Delay between recovery attempts (with exponential backoff)
const RECOVERY_BASE_DELAY_MS: u64 = 1000;

/// Frame drop rate threshold for quality degradation
const DROP_RATE_THRESHOLD: f64 = 0.05; // 5%

/// Commands that can be sent to the recording manager
#[derive(Debug)]
pub enum RecordingCommand {
    /// Start recording
    Start,
    /// Stop recording
    Stop,
    /// Pause recording (keeps encoder ready)
    Pause,
    /// Resume from paused state
    Resume,
    /// Save a clip of the last N minutes
    SaveClip { minutes: u32 },
    /// Force quality change
    SetQuality(Quality),
    /// Shutdown the manager
    Shutdown,
}

/// Internal state for the recording loop
struct RecordingLoopState {
    is_recording: bool,
    recovery_attempts: u32,
    current_quality: Quality,
    pipeline_handle: Option<thread::JoinHandle<()>>,
    stop_flag: Arc<AtomicBool>,
}

impl RecordingLoopState {
    fn new(initial_quality: Quality) -> Self {
        Self {
            is_recording: false,
            recovery_attempts: 0,
            current_quality: initial_quality,
            pipeline_handle: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// Recording manager orchestrates the entire recording pipeline
pub struct RecordingManager {
    settings: Arc<RwLock<Settings>>,
    buffer_manager: Arc<Mutex<BufferManager>>,
    health_stats: Arc<RwLock<HealthStats>>,
    clip_exporter: Arc<ClipExporter>,
    command_tx: mpsc::Sender<RecordingCommand>,
}

impl RecordingManager {
    /// Create a new recording manager
    pub fn new(settings: Settings) -> Result<Self> {
        let initial_quality = settings.quality;
        let settings = Arc::new(RwLock::new(settings));

        let buffer_manager = {
            let settings_guard = futures::executor::block_on(settings.read());
            Arc::new(Mutex::new(BufferManager::new(&settings_guard)?))
        };

        let health_stats = Arc::new(RwLock::new(HealthStats::new()));

        let clip_exporter = Arc::new(ClipExporter::new(
            futures::executor::block_on(settings.read()).clone(),
            buffer_manager.clone(),
        ));

        let (command_tx, command_rx) = mpsc::channel(32);

        let manager = Self {
            settings: settings.clone(),
            buffer_manager: buffer_manager.clone(),
            health_stats: health_stats.clone(),
            clip_exporter,
            command_tx,
        };

        // Spawn the recording loop
        manager.spawn_recording_loop(
            command_rx,
            settings,
            buffer_manager,
            health_stats,
            initial_quality,
        );

        Ok(manager)
    }

    /// Spawn the main recording loop as an async task
    fn spawn_recording_loop(
        &self,
        mut command_rx: mpsc::Receiver<RecordingCommand>,
        settings: Arc<RwLock<Settings>>,
        buffer_manager: Arc<Mutex<BufferManager>>,
        health_stats: Arc<RwLock<HealthStats>>,
        initial_quality: Quality,
    ) {
        tokio::spawn(async move {
            let mut state = RecordingLoopState::new(initial_quality);
            let mut watchdog_interval = interval(Duration::from_secs(1));
            let mut segment_check_interval = interval(Duration::from_secs(5));

            loop {
                tokio::select! {
                    // Handle commands
                    Some(cmd) = command_rx.recv() => {
                        match cmd {
                            RecordingCommand::Start => {
                                if !state.is_recording {
                                    match Self::start_recording(
                                        &settings,
                                        &buffer_manager,
                                        &health_stats,
                                        &mut state,
                                    ).await {
                                        Ok(()) => {
                                            info!("Recording started successfully");
                                        }
                                        Err(e) => {
                                            error!("Failed to start recording: {}", e);
                                            health_stats.write().await.record_error(
                                                format!("Start failed: {}", e)
                                            );
                                        }
                                    }
                                }
                            }
                            RecordingCommand::Stop => {
                                if state.is_recording {
                                    Self::stop_recording(&health_stats, &mut state).await;
                                    info!("Recording stopped");
                                }
                            }
                            RecordingCommand::Pause => {
                                if state.is_recording {
                                    health_stats.write().await.set_state(RecordingState::Paused);
                                    info!("Recording paused");
                                }
                            }
                            RecordingCommand::Resume => {
                                let current_state = health_stats.read().await.state();
                                if current_state == RecordingState::Paused {
                                    health_stats.write().await.set_state(RecordingState::Recording);
                                    info!("Recording resumed");
                                }
                            }
                            RecordingCommand::SaveClip { minutes } => {
                                debug!("Save clip command received: {} minutes", minutes);
                                // Actual export happens through clip_exporter
                            }
                            RecordingCommand::SetQuality(quality) => {
                                info!("Quality change requested: {:?}", quality);
                                state.current_quality = quality;
                                // Would need to restart pipeline with new quality
                            }
                            RecordingCommand::Shutdown => {
                                info!("Recording manager shutting down");
                                Self::stop_recording(&health_stats, &mut state).await;
                                break;
                            }
                        }
                    }

                    // Watchdog tick - check health
                    _ = watchdog_interval.tick() => {
                        if state.is_recording {
                            Self::watchdog_check(
                                &settings,
                                &buffer_manager,
                                &health_stats,
                                &mut state,
                            ).await;
                        }
                    }

                    // Segment rotation check
                    _ = segment_check_interval.tick() => {
                        if state.is_recording {
                            Self::check_segment_rotation(
                                &buffer_manager,
                                &health_stats,
                            ).await;
                        }
                    }
                }
            }
        });
    }

    /// Start the recording pipeline
    async fn start_recording(
        settings: &Arc<RwLock<Settings>>,
        buffer_manager: &Arc<Mutex<BufferManager>>,
        health_stats: &Arc<RwLock<HealthStats>>,
        state: &mut RecordingLoopState,
    ) -> Result<()> {
        info!("Starting recording pipeline");

        // Reset state
        state.recovery_attempts = 0;
        state.stop_flag.store(false, Ordering::SeqCst);

        // Get settings
        let settings_guard = settings.read().await;
        let pipeline_config = PipelineConfig::from_settings(&settings_guard)?;
        drop(settings_guard);

        // Start a new segment
        let segment_path = {
            let mut buffer = buffer_manager.lock().await;
            buffer.start_new_segment()?
        };

        // Update health stats
        health_stats.write().await.start_recording();

        // Spawn the capture pipeline in a separate thread
        let stop_flag = state.stop_flag.clone();
        let health_stats_clone = health_stats.clone();
        let buffer_manager_clone = buffer_manager.clone();
        let settings_clone = settings.clone();

        let handle = thread::spawn(move || {
            Self::run_capture_loop(
                pipeline_config,
                segment_path,
                stop_flag,
                health_stats_clone,
                buffer_manager_clone,
                settings_clone,
            );
        });

        state.pipeline_handle = Some(handle);
        state.is_recording = true;

        Ok(())
    }

    /// Run the capture loop (blocking, runs in separate thread)
    fn run_capture_loop(
        config: PipelineConfig,
        initial_segment: PathBuf,
        stop_flag: Arc<AtomicBool>,
        health_stats: Arc<RwLock<HealthStats>>,
        buffer_manager: Arc<Mutex<BufferManager>>,
        settings: Arc<RwLock<Settings>>,
    ) {
        // Create pipeline
        let mut pipeline = CapturePipeline::new(config.clone());

        // Start the pipeline
        if let Err(e) = pipeline.start(initial_segment) {
            error!("Failed to start pipeline: {}", e);
            return;
        }

        let segment_duration = config.segment_duration_secs;
        let mut last_heartbeat = std::time::Instant::now();

        // Main capture loop
        while !stop_flag.load(Ordering::Relaxed) {
            // Check if we need to rotate segments
            if pipeline.needs_segment_rotation() {
                // Get segment duration before rotation
                let duration = pipeline.segment_elapsed().as_secs_f64();

                // Create new segment path
                let new_segment = {
                    let rt = tokio::runtime::Handle::current();
                    match rt.block_on(async {
                        let mut buffer = buffer_manager.lock().await;
                        // Finalize current segment
                        buffer.finalize_current_segment(duration)?;
                        // Start new segment
                        buffer.start_new_segment()
                    }) {
                        Ok(path) => path,
                        Err(e) => {
                            error!("Failed to rotate segment: {}", e);
                            continue;
                        }
                    }
                };

                // Rotate in the pipeline
                match pipeline.rotate_segment(new_segment) {
                    Ok(actual_duration) => {
                        debug!("Segment rotated, duration: {:.2}s", actual_duration);

                        // Update health stats
                        let rt = tokio::runtime::Handle::current();
                        rt.block_on(async {
                            let stats = pipeline.stats();
                            health_stats.write().await.record_segment_written(
                                (stats.frames_encoded * 4 * 1920 * 1080 / 60) as u64 // Rough estimate
                            );
                        });
                    }
                    Err(e) => {
                        error!("Failed to rotate segment: {}", e);
                    }
                }
            }

            // Run one capture iteration
            match pipeline.run_iteration() {
                Ok(should_continue) => {
                    if !should_continue {
                        break;
                    }
                }
                Err(e) => {
                    error!("Pipeline iteration error: {}", e);
                    // Don't break - let watchdog handle recovery
                }
            }

            // Update heartbeat periodically
            if last_heartbeat.elapsed() > Duration::from_secs(1) {
                let rt = tokio::runtime::Handle::current();
                rt.block_on(async {
                    let mut stats = health_stats.write().await;
                    stats.heartbeat();

                    // Update frame stats
                    let pipeline_stats = pipeline.stats();
                    for _ in 0..pipeline_stats.frames_captured.saturating_sub(stats.frames_captured()) {
                        stats.record_frame_captured();
                    }
                    for _ in 0..pipeline_stats.frames_dropped.saturating_sub(stats.frames_dropped()) {
                        stats.record_frame_dropped();
                    }
                });
                last_heartbeat = std::time::Instant::now();
            }
        }

        // Cleanup
        if let Err(e) = pipeline.shutdown() {
            error!("Pipeline shutdown error: {}", e);
        }
    }

    /// Stop the recording pipeline
    async fn stop_recording(
        health_stats: &Arc<RwLock<HealthStats>>,
        state: &mut RecordingLoopState,
    ) {
        state.stop_flag.store(true, Ordering::SeqCst);
        state.is_recording = false;

        // Wait for pipeline thread to finish
        if let Some(handle) = state.pipeline_handle.take() {
            let _ = handle.join();
        }

        health_stats.write().await.stop_recording();
    }

    /// Watchdog health check
    async fn watchdog_check(
        settings: &Arc<RwLock<Settings>>,
        buffer_manager: &Arc<Mutex<BufferManager>>,
        health_stats: &Arc<RwLock<HealthStats>>,
        state: &mut RecordingLoopState,
    ) {
        let stats = health_stats.read().await;

        // Check for watchdog timeout
        if stats.is_watchdog_timeout() {
            error!("Watchdog timeout detected!");
            drop(stats);

            let mut stats = health_stats.write().await;
            stats.record_error("Watchdog timeout - pipeline unresponsive");
            stats.record_recovery_attempt();
            stats.set_state(RecordingState::Recovering);
            drop(stats);

            // Attempt recovery
            Self::attempt_recovery(settings, buffer_manager, health_stats, state).await;
            return;
        }

        // Check frame drop rate
        let drop_rate = stats.drop_rate();
        if drop_rate > DROP_RATE_THRESHOLD {
            warn!("High frame drop rate: {:.1}%", drop_rate * 100.0);

            // Consider quality degradation
            if state.current_quality != Quality::Low {
                drop(stats);
                let mut stats = health_stats.write().await;
                stats.set_state(RecordingState::Degraded);
                info!("Considering quality degradation due to high drop rate");
            }
        }
    }

    /// Attempt to recover from an error
    async fn attempt_recovery(
        settings: &Arc<RwLock<Settings>>,
        buffer_manager: &Arc<Mutex<BufferManager>>,
        health_stats: &Arc<RwLock<HealthStats>>,
        state: &mut RecordingLoopState,
    ) {
        if state.recovery_attempts >= MAX_RECOVERY_ATTEMPTS {
            error!("Max recovery attempts ({}) reached, giving up", MAX_RECOVERY_ATTEMPTS);
            health_stats.write().await.record_error("Recovery failed - max attempts reached");
            Self::stop_recording(health_stats, state).await;
            return;
        }

        state.recovery_attempts += 1;
        let delay = RECOVERY_BASE_DELAY_MS * (1 << state.recovery_attempts.min(4));

        info!(
            "Recovery attempt {}/{}, waiting {}ms",
            state.recovery_attempts, MAX_RECOVERY_ATTEMPTS, delay
        );

        // Stop current pipeline
        state.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = state.pipeline_handle.take() {
            let _ = handle.join();
        }

        // Wait before retry (exponential backoff)
        tokio::time::sleep(Duration::from_millis(delay)).await;

        // Try to restart
        match Self::start_recording(settings, buffer_manager, health_stats, state).await {
            Ok(()) => {
                info!("Recovery successful!");
                health_stats.write().await.mark_last_error_recovered();
            }
            Err(e) => {
                error!("Recovery failed: {}", e);
                health_stats.write().await.record_error(format!("Recovery failed: {}", e));
            }
        }
    }

    /// Check if segment rotation is needed
    async fn check_segment_rotation(
        buffer_manager: &Arc<Mutex<BufferManager>>,
        health_stats: &Arc<RwLock<HealthStats>>,
    ) {
        // This is a backup check - primary rotation happens in the pipeline
        let buffer = buffer_manager.lock().await;
        let segment_count = buffer.segment_count();
        let max_segments = 15; // From settings

        if segment_count > max_segments {
            debug!("Buffer has {} segments (max {}), rotation handled by pipeline",
                segment_count, max_segments);
        }
    }

    /// Send a command to the recording manager
    pub async fn send_command(&self, cmd: RecordingCommand) -> Result<()> {
        self.command_tx
            .send(cmd)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to send command: {}", e))
    }

    /// Start recording
    pub async fn start(&self) -> Result<()> {
        self.send_command(RecordingCommand::Start).await
    }

    /// Stop recording
    pub async fn stop(&self) -> Result<()> {
        self.send_command(RecordingCommand::Stop).await
    }

    /// Pause recording
    pub async fn pause(&self) -> Result<()> {
        self.send_command(RecordingCommand::Pause).await
    }

    /// Resume recording
    pub async fn resume(&self) -> Result<()> {
        self.send_command(RecordingCommand::Resume).await
    }

    /// Set quality
    pub async fn set_quality(&self, quality: Quality) -> Result<()> {
        self.send_command(RecordingCommand::SetQuality(quality)).await
    }

    /// Save a clip of the last N minutes
    pub async fn save_clip(&self, minutes: u32) -> Result<PathBuf> {
        self.clip_exporter.export_last_minutes(minutes).await
    }

    /// Get reference to health stats
    pub fn health_stats(&self) -> &Arc<RwLock<HealthStats>> {
        &self.health_stats
    }

    /// Get reference to clip exporter
    pub fn clip_exporter(&self) -> &Arc<ClipExporter> {
        &self.clip_exporter
    }

    /// Get reference to buffer manager
    pub fn buffer_manager(&self) -> &Arc<Mutex<BufferManager>> {
        &self.buffer_manager
    }

    /// Get reference to settings
    pub fn settings(&self) -> &Arc<RwLock<Settings>> {
        &self.settings
    }

    /// Shutdown the recording manager
    pub async fn shutdown(&self) -> Result<()> {
        self.send_command(RecordingCommand::Shutdown).await
    }
}

impl Drop for RecordingManager {
    fn drop(&mut self) {
        // Try to send shutdown command
        let _ = self.command_tx.try_send(RecordingCommand::Shutdown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recording_loop_state_creation() {
        let state = RecordingLoopState::new(Quality::Medium);
        assert!(!state.is_recording);
        assert_eq!(state.recovery_attempts, 0);
        assert!(state.pipeline_handle.is_none());
    }

    #[test]
    fn test_constants() {
        assert_eq!(WATCHDOG_TIMEOUT_SECS, 90);
        assert_eq!(MAX_RECOVERY_ATTEMPTS, 3);
        assert!(DROP_RATE_THRESHOLD > 0.0 && DROP_RATE_THRESHOLD < 1.0);
    }
}
