//! User interface module
//!
//! Provides the system tray icon, preferences window, and clip browser.
//! The main event loop runs here, coordinating between the tray, hotkeys,
//! and the recording manager.

pub mod app;
pub mod clips_browser;
pub mod onboarding;
pub mod preferences;
pub mod tray;
pub mod video_preview;

use anyhow::Result;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

use crate::core::health_stats::RecordingState;
use crate::core::recording_manager::RecordingManager;
use crate::core::settings::Settings;
use crate::platform::battery;
use crate::platform::hotkeys::{HotkeyAction, HotkeyManager};

use tray::{MenuAction, TrayIconState, TrayManager};

/// How often to check battery status (in seconds)
const BATTERY_CHECK_INTERVAL_SECS: u64 = 30;

/// Low battery threshold percentage
const LOW_BATTERY_THRESHOLD: u8 = 20;

/// Application controller that ties UI to recording manager
pub struct AppController {
    tray: TrayManager,
    hotkeys: HotkeyManager,
    recording_manager: Arc<RecordingManager>,
    settings: Arc<RwLock<Settings>>,
    should_quit: bool,

    /// Last battery check time
    last_battery_check: Instant,

    /// Whether recording was paused due to low battery
    paused_for_battery: bool,

    /// Last known battery status for tray tooltip
    last_battery_status: Option<battery::BatteryStatus>,
}

impl AppController {
    /// Create a new application controller
    pub async fn new(settings: Settings) -> Result<Self> {
        let settings = Arc::new(RwLock::new(settings));
        let recording_manager = Arc::new(
            RecordingManager::new(settings.read().await.clone())?
        );

        let tray = TrayManager::new()?;
        let hotkeys = HotkeyManager::new()?;

        Ok(Self {
            tray,
            hotkeys,
            recording_manager,
            settings,
            should_quit: false,
            last_battery_check: Instant::now(),
            paused_for_battery: false,
            last_battery_status: None,
        })
    }

    /// Initialize the UI components
    pub fn init(&mut self) -> Result<()> {
        info!("Initializing UI components");

        // Initialize tray
        self.tray.init()?;

        // Register hotkeys
        self.hotkeys.register_all()?;

        // Initial battery check
        self.check_battery_status();

        info!("UI components initialized");
        Ok(())
    }

    /// Process a menu action from the tray
    async fn handle_menu_action(&mut self, action: MenuAction) -> Result<()> {
        match action {
            MenuAction::SaveFiveMinutes => {
                info!("Saving last 5 minutes");
                match self.recording_manager.save_clip(5).await {
                    Ok(path) => {
                        self.tray.notify_clip_saved(&path, 5)?;
                    }
                    Err(e) => {
                        error!("Failed to save clip: {}", e);
                        self.tray.notify_error(&format!("Failed to save clip: {}", e))?;
                    }
                }
            }
            MenuAction::SaveTenMinutes => {
                info!("Saving last 10 minutes");
                match self.recording_manager.save_clip(10).await {
                    Ok(path) => {
                        self.tray.notify_clip_saved(&path, 10)?;
                    }
                    Err(e) => {
                        error!("Failed to save clip: {}", e);
                        self.tray.notify_error(&format!("Failed to save clip: {}", e))?;
                    }
                }
            }
            MenuAction::SaveFifteenMinutes => {
                info!("Saving last 15 minutes");
                match self.recording_manager.save_clip(15).await {
                    Ok(path) => {
                        self.tray.notify_clip_saved(&path, 15)?;
                    }
                    Err(e) => {
                        error!("Failed to save clip: {}", e);
                        self.tray.notify_error(&format!("Failed to save clip: {}", e))?;
                    }
                }
            }
            MenuAction::ToggleRecording => {
                let state = self.recording_manager.health_stats().read().await.state();
                if state == RecordingState::Stopped {
                    info!("Starting recording");
                    self.recording_manager.start().await?;
                    self.paused_for_battery = false;
                } else {
                    info!("Stopping recording");
                    self.recording_manager.stop().await?;
                }
            }
            MenuAction::PauseResume => {
                let state = self.recording_manager.health_stats().read().await.state();
                if state == RecordingState::Paused {
                    info!("Resuming recording");
                    self.recording_manager.resume().await?;
                    self.paused_for_battery = false;
                } else if state == RecordingState::Recording {
                    info!("Pausing recording");
                    self.recording_manager.pause().await?;
                }
            }
            MenuAction::OpenPreferences => {
                info!("Opening preferences");
                // TODO: Open preferences window using egui
            }
            MenuAction::OpenClips => {
                info!("Opening clips folder");
                let clips_dir = self.settings.read().await.clips_directory.clone();
                if let Err(e) = clips_browser::open_clips_directory(&clips_dir) {
                    warn!("Failed to open clips directory: {}", e);
                }
            }
            MenuAction::Quit => {
                info!("Quit requested");
                self.should_quit = true;
            }
        }
        Ok(())
    }

    /// Process a hotkey action
    async fn handle_hotkey_action(&mut self, action: HotkeyAction) -> Result<()> {
        match action {
            HotkeyAction::SaveFiveMinutes => {
                self.handle_menu_action(MenuAction::SaveFiveMinutes).await?;
            }
            HotkeyAction::SaveTenMinutes => {
                self.handle_menu_action(MenuAction::SaveTenMinutes).await?;
            }
            HotkeyAction::SaveFifteenMinutes => {
                self.handle_menu_action(MenuAction::SaveFifteenMinutes).await?;
            }
        }
        Ok(())
    }

    /// Update tray icon based on recording state
    async fn update_tray_state(&mut self) -> Result<()> {
        let state = self.recording_manager.health_stats().read().await.state();
        let tray_state = TrayIconState::from(state);
        self.tray.set_state(tray_state)?;
        Ok(())
    }

    /// Check battery status and pause recording if low
    fn check_battery_status(&mut self) {
        match battery::get_status() {
            Ok(status) => {
                self.last_battery_status = Some(status);
                debug!("Battery: {}", status.status_string());
            }
            Err(e) => {
                debug!("Failed to get battery status: {}", e);
            }
        }
    }

    /// Handle battery-based recording control
    async fn handle_battery(&mut self) -> Result<()> {
        // Only check periodically
        if self.last_battery_check.elapsed().as_secs() < BATTERY_CHECK_INTERVAL_SECS {
            return Ok(());
        }
        self.last_battery_check = Instant::now();

        // Check if feature is enabled
        let pause_on_low_battery = self.settings.read().await.pause_on_low_battery;
        if !pause_on_low_battery {
            return Ok(());
        }

        // Get current battery status
        self.check_battery_status();

        let Some(status) = self.last_battery_status else {
            return Ok(());
        };

        let current_state = self.recording_manager.health_stats().read().await.state();

        // Check if we should pause due to low battery
        if status.is_low(LOW_BATTERY_THRESHOLD) && current_state == RecordingState::Recording {
            info!(
                "Low battery detected ({}%), pausing recording",
                status.level
            );
            self.recording_manager.pause().await?;
            self.paused_for_battery = true;

            // Notify user
            self.tray.show_notification(
                "Recording Paused",
                &format!(
                    "Battery is low ({}%). Recording paused to save power. \
                     Will resume when plugged in.",
                    status.level
                ),
            )?;
        }
        // Check if we should resume (battery was low, now charging or plugged in)
        else if self.paused_for_battery
            && current_state == RecordingState::Paused
            && (status.is_charging || !status.is_on_battery)
        {
            info!("Power restored, resuming recording");
            self.recording_manager.resume().await?;
            self.paused_for_battery = false;

            self.tray.show_notification(
                "Recording Resumed",
                "Power restored. Recording has resumed.",
            )?;
        }

        Ok(())
    }

    /// Run one iteration of the event loop
    pub async fn poll(&mut self) -> Result<bool> {
        // Check for menu events
        if let Some(action) = self.tray.poll_menu_event() {
            self.handle_menu_action(action).await?;
        }

        // Check for hotkey events
        if let Some(action) = self.hotkeys.poll_event() {
            self.handle_hotkey_action(action).await?;
        }

        // Handle battery monitoring
        if let Err(e) = self.handle_battery().await {
            warn!("Battery handling error: {}", e);
        }

        // Update tray state
        self.update_tray_state().await?;

        Ok(!self.should_quit)
    }

    /// Shutdown the controller
    pub async fn shutdown(&mut self) -> Result<()> {
        info!("Shutting down application");

        // Stop recording
        self.recording_manager.shutdown().await?;

        // Unregister hotkeys
        self.hotkeys.unregister_all()?;

        Ok(())
    }

    /// Handle system sleep event
    pub async fn handle_sleep(&mut self) -> Result<()> {
        info!("System going to sleep, pausing recording");
        let state = self.recording_manager.health_stats().read().await.state();
        if state == RecordingState::Recording {
            self.recording_manager.pause().await?;
        }
        Ok(())
    }

    /// Handle system wake event
    pub async fn handle_wake(&mut self) -> Result<()> {
        info!("System waking up, resuming recording");
        let state = self.recording_manager.health_stats().read().await.state();
        if state == RecordingState::Paused && !self.paused_for_battery {
            // Only resume if not paused due to low battery
            self.recording_manager.resume().await?;
        }
        Ok(())
    }
}

/// Run the UI event loop (blocks until quit)
pub fn run(settings: Settings) -> Result<()> {
    info!("Starting UI event loop");

    // Create tokio runtime for async operations
    let rt = tokio::runtime::Runtime::new()?;

    rt.block_on(async {
        // Create controller
        let mut controller = AppController::new(settings.clone()).await?;

        // Initialize
        controller.init()?;

        // Auto-start recording if enabled
        if settings.start_recording_on_launch {
            info!("Auto-starting recording");
            if let Err(e) = controller.recording_manager.start().await {
                warn!("Failed to auto-start recording: {}", e);
            }
        }

        // Main event loop
        info!("Entering main event loop");
        loop {
            // Poll for events
            match controller.poll().await {
                Ok(should_continue) => {
                    if !should_continue {
                        break;
                    }
                }
                Err(e) => {
                    error!("Event loop error: {}", e);
                }
            }

            // Small sleep to prevent busy-waiting
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        // Shutdown
        controller.shutdown().await?;

        Ok(())
    })
}

/// Run the UI with a tao event loop (for proper window support)
pub fn run_with_event_loop(settings: Settings) -> Result<()> {
    use tao::event::Event;
    use tao::event_loop::{ControlFlow, EventLoop};

    info!("Starting UI with tao event loop");

    // Create event loop
    let event_loop = EventLoop::new();

    // Create tokio runtime
    let rt = tokio::runtime::Runtime::new()?;

    let start_on_launch = settings.start_recording_on_launch;

    // Create controller
    let mut controller = rt.block_on(async {
        let mut ctrl = AppController::new(settings).await?;
        ctrl.init()?;

        // Auto-start recording if enabled
        if start_on_launch {
            if let Err(e) = ctrl.recording_manager.start().await {
                warn!("Failed to auto-start recording: {}", e);
            }
        }

        Ok::<_, anyhow::Error>(ctrl)
    })?;

    // Run event loop
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Poll;

        match event {
            Event::NewEvents(_) => {
                // Poll our controller
                let should_continue = rt.block_on(async {
                    controller.poll().await.unwrap_or(false)
                });

                if !should_continue {
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::Suspended => {
                // System going to sleep
                let _ = rt.block_on(controller.handle_sleep());
            }
            Event::Resumed => {
                // System waking up
                let _ = rt.block_on(controller.handle_wake());
            }
            Event::LoopDestroyed => {
                info!("Event loop destroyed, shutting down");
                let _ = rt.block_on(controller.shutdown());
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tray_icon_state_conversion() {
        assert_eq!(TrayIconState::from(RecordingState::Stopped), TrayIconState::Idle);
        assert_eq!(TrayIconState::from(RecordingState::Recording), TrayIconState::Recording);
    }

    #[test]
    fn test_battery_threshold() {
        assert_eq!(LOW_BATTERY_THRESHOLD, 20);
    }

    #[test]
    fn test_battery_check_interval() {
        assert_eq!(BATTERY_CHECK_INTERVAL_SECS, 30);
    }
}
