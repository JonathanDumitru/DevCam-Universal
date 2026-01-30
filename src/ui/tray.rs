//! System tray icon and menu
//!
//! Provides the menubar/system tray interface using tray-icon and tao crates.
//! The tray shows recording status with colored icons and provides quick
//! access to save clips, preferences, and quit.

use anyhow::{Context, Result};
use std::sync::mpsc::{self, Receiver, Sender};
use tracing::{debug, info};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    TrayIcon, TrayIconBuilder,
};

use crate::core::health_stats::RecordingState;

/// Size of tray icon in pixels
const ICON_SIZE: u32 = 32;

/// Tray icon state indicator
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayIconState {
    /// Not recording (gray/idle)
    Idle,
    /// Green - actively recording
    Recording,
    /// Yellow - paused
    Paused,
    /// Red - error state
    Error,
    /// Orange - degraded quality
    Degraded,
}

impl From<RecordingState> for TrayIconState {
    fn from(state: RecordingState) -> Self {
        match state {
            RecordingState::Stopped => TrayIconState::Idle,
            RecordingState::Recording => TrayIconState::Recording,
            RecordingState::Paused => TrayIconState::Paused,
            RecordingState::Recovering => TrayIconState::Error,
            RecordingState::Degraded => TrayIconState::Degraded,
        }
    }
}

impl TrayIconState {
    /// Get the color for this state (as RGB)
    fn color(&self) -> (u8, u8, u8) {
        match self {
            TrayIconState::Idle => (128, 128, 128),     // Gray
            TrayIconState::Recording => (76, 175, 80),  // Green
            TrayIconState::Paused => (255, 193, 7),     // Yellow/Amber
            TrayIconState::Error => (244, 67, 54),      // Red
            TrayIconState::Degraded => (255, 152, 0),   // Orange
        }
    }

    /// Get status text for this state
    fn status_text(&self) -> &'static str {
        match self {
            TrayIconState::Idle => "Idle",
            TrayIconState::Recording => "Recording",
            TrayIconState::Paused => "Paused",
            TrayIconState::Error => "Error",
            TrayIconState::Degraded => "Degraded",
        }
    }
}

/// Menu item identifiers
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuAction {
    /// Save last 5 minutes
    SaveFiveMinutes,
    /// Save last 10 minutes
    SaveTenMinutes,
    /// Save last 15 minutes
    SaveFifteenMinutes,
    /// Toggle recording (start/stop)
    ToggleRecording,
    /// Pause/resume recording
    PauseResume,
    /// Open preferences window
    OpenPreferences,
    /// Open clips folder
    OpenClips,
    /// Quit the application
    Quit,
}

/// Menu item IDs (must be unique strings for tray-icon)
mod menu_ids {
    pub const SAVE_5: &str = "save_5";
    pub const SAVE_10: &str = "save_10";
    pub const SAVE_15: &str = "save_15";
    pub const TOGGLE_RECORDING: &str = "toggle";
    pub const PAUSE_RESUME: &str = "pause";
    pub const PREFERENCES: &str = "prefs";
    pub const OPEN_CLIPS: &str = "clips";
    pub const QUIT: &str = "quit";
}

/// System tray manager
pub struct TrayManager {
    icon_state: TrayIconState,
    tray_icon: Option<TrayIcon>,
    menu: Option<Menu>,
    action_tx: Sender<MenuAction>,
    action_rx: Receiver<MenuAction>,
    is_recording: bool,
    is_paused: bool,
}

impl TrayManager {
    /// Create a new tray manager
    pub fn new() -> Result<Self> {
        let (action_tx, action_rx) = mpsc::channel();

        Ok(Self {
            icon_state: TrayIconState::Idle,
            tray_icon: None,
            menu: None,
            action_tx,
            action_rx,
            is_recording: false,
            is_paused: false,
        })
    }

    /// Initialize the tray icon and menu
    pub fn init(&mut self) -> Result<()> {
        info!("Initializing system tray");

        // Create the menu
        let menu = self.create_menu()?;

        // Generate initial icon
        let icon = self.generate_icon(self.icon_state)?;

        // Create the tray icon
        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip("DevCam - Idle")
            .with_icon(icon)
            .build()
            .context("Failed to create tray icon")?;

        self.tray_icon = Some(tray_icon);
        self.menu = Some(menu);

        info!("System tray initialized");
        Ok(())
    }

    /// Create the tray menu
    fn create_menu(&self) -> Result<Menu> {
        let menu = Menu::new();

        // Status header (disabled, just for display)
        let status_item = MenuItem::with_id(
            "status",
            format!("DevCam - {}", self.icon_state.status_text()),
            false, // disabled - status display only
            None,  // no accelerator
        );
        menu.append(&status_item)?;
        menu.append(&PredefinedMenuItem::separator())?;

        // Save clip items
        let save_5 = MenuItem::with_id(menu_ids::SAVE_5, "Save Last 5 Minutes", true, None);
        let save_10 = MenuItem::with_id(menu_ids::SAVE_10, "Save Last 10 Minutes", true, None);
        let save_15 = MenuItem::with_id(menu_ids::SAVE_15, "Save Last 15 Minutes", true, None);

        menu.append(&save_5)?;
        menu.append(&save_10)?;
        menu.append(&save_15)?;
        menu.append(&PredefinedMenuItem::separator())?;

        // Recording controls
        let toggle_text = if self.is_recording { "Stop Recording" } else { "Start Recording" };
        let toggle_item = MenuItem::with_id(menu_ids::TOGGLE_RECORDING, toggle_text, true, None);
        menu.append(&toggle_item)?;

        let pause_text = if self.is_paused { "Resume" } else { "Pause" };
        let pause_item = MenuItem::with_id(menu_ids::PAUSE_RESUME, pause_text, true, None);
        menu.append(&pause_item)?;
        menu.append(&PredefinedMenuItem::separator())?;

        // Preferences and clips
        let prefs_item = MenuItem::with_id(menu_ids::PREFERENCES, "Preferences...", true, None);
        let clips_item = MenuItem::with_id(menu_ids::OPEN_CLIPS, "Open Clips Folder", true, None);

        menu.append(&prefs_item)?;
        menu.append(&clips_item)?;
        menu.append(&PredefinedMenuItem::separator())?;

        // Quit
        let quit_item = MenuItem::with_id(menu_ids::QUIT, "Quit DevCam", true, None);
        menu.append(&quit_item)?;

        Ok(menu)
    }

    /// Generate a colored circle icon for the given state
    fn generate_icon(&self, state: TrayIconState) -> Result<tray_icon::Icon> {
        let (r, g, b) = state.color();

        // Create a simple colored circle icon
        let mut rgba = vec![0u8; (ICON_SIZE * ICON_SIZE * 4) as usize];

        let center = ICON_SIZE as f32 / 2.0;
        let radius = center - 2.0;

        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let dx = x as f32 - center;
                let dy = y as f32 - center;
                let distance = (dx * dx + dy * dy).sqrt();

                let idx = ((y * ICON_SIZE + x) * 4) as usize;

                if distance <= radius {
                    // Inside the circle
                    rgba[idx] = r;      // R
                    rgba[idx + 1] = g;  // G
                    rgba[idx + 2] = b;  // B
                    rgba[idx + 3] = 255; // A (fully opaque)

                    // Add subtle shading for 3D effect
                    if distance > radius - 3.0 {
                        // Darker edge
                        rgba[idx] = (r as f32 * 0.7) as u8;
                        rgba[idx + 1] = (g as f32 * 0.7) as u8;
                        rgba[idx + 2] = (b as f32 * 0.7) as u8;
                    }
                } else if distance <= radius + 1.0 {
                    // Anti-aliasing at edge
                    let alpha = ((radius + 1.0 - distance) * 255.0) as u8;
                    rgba[idx] = r;
                    rgba[idx + 1] = g;
                    rgba[idx + 2] = b;
                    rgba[idx + 3] = alpha;
                } else {
                    // Outside - transparent
                    rgba[idx] = 0;
                    rgba[idx + 1] = 0;
                    rgba[idx + 2] = 0;
                    rgba[idx + 3] = 0;
                }
            }
        }

        tray_icon::Icon::from_rgba(rgba, ICON_SIZE, ICON_SIZE)
            .context("Failed to create tray icon from RGBA data")
    }

    /// Update the tray icon state
    pub fn set_state(&mut self, state: TrayIconState) -> Result<()> {
        if self.icon_state == state {
            return Ok(());
        }

        debug!("Tray icon state: {:?} -> {:?}", self.icon_state, state);
        self.icon_state = state;

        // Update recording state tracking
        self.is_recording = matches!(state,
            TrayIconState::Recording | TrayIconState::Degraded);
        self.is_paused = matches!(state, TrayIconState::Paused);

        // Update icon
        if let Some(ref tray_icon) = self.tray_icon {
            let icon = self.generate_icon(state)?;
            tray_icon.set_icon(Some(icon))?;

            // Update tooltip
            let tooltip = format!("DevCam - {}", state.status_text());
            tray_icon.set_tooltip(Some(&tooltip))?;
        }

        Ok(())
    }

    /// Get current icon state
    pub fn state(&self) -> TrayIconState {
        self.icon_state
    }

    /// Set tooltip text
    pub fn set_tooltip(&mut self, text: &str) -> Result<()> {
        debug!("Tray tooltip: {}", text);
        if let Some(ref tray_icon) = self.tray_icon {
            tray_icon.set_tooltip(Some(text))?;
        }
        Ok(())
    }

    /// Process menu events and return any actions
    pub fn poll_menu_event(&self) -> Option<MenuAction> {
        // Check for menu events from tray-icon
        if let Ok(event) = MenuEvent::receiver().try_recv() {
            let action = match event.id.0.as_str() {
                menu_ids::SAVE_5 => Some(MenuAction::SaveFiveMinutes),
                menu_ids::SAVE_10 => Some(MenuAction::SaveTenMinutes),
                menu_ids::SAVE_15 => Some(MenuAction::SaveFifteenMinutes),
                menu_ids::TOGGLE_RECORDING => Some(MenuAction::ToggleRecording),
                menu_ids::PAUSE_RESUME => Some(MenuAction::PauseResume),
                menu_ids::PREFERENCES => Some(MenuAction::OpenPreferences),
                menu_ids::OPEN_CLIPS => Some(MenuAction::OpenClips),
                menu_ids::QUIT => Some(MenuAction::Quit),
                _ => None,
            };

            if let Some(a) = action {
                debug!("Menu action: {:?}", a);
                return Some(a);
            }
        }

        None
    }

    /// Get the action receiver for external handling
    pub fn action_receiver(&self) -> &Receiver<MenuAction> {
        &self.action_rx
    }

    /// Show a desktop notification
    pub fn show_notification(&self, title: &str, message: &str) -> Result<()> {
        info!("Notification: {} - {}", title, message);

        #[cfg(not(target_os = "macos"))]
        {
            if let Err(e) = notify_rust::Notification::new()
                .summary(title)
                .body(message)
                .appname("DevCam")
                .timeout(notify_rust::Timeout::Milliseconds(5000))
                .show()
            {
                warn!("Failed to show notification: {}", e);
            }
        }

        Ok(())
    }

    /// Show notification for clip saved
    pub fn notify_clip_saved(&self, path: &std::path::Path, duration_mins: u32) -> Result<()> {
        let filename = path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("clip.mp4");

        self.show_notification(
            "Clip Saved",
            &format!("Saved {} minute clip: {}", duration_mins, filename),
        )
    }

    /// Show notification for error
    pub fn notify_error(&self, message: &str) -> Result<()> {
        self.show_notification("DevCam Error", message)
    }

    /// Update recording state (affects menu items)
    pub fn set_recording(&mut self, recording: bool) {
        self.is_recording = recording;
        // In a full implementation, we'd update the menu item text here
    }

    /// Update paused state (affects menu items)
    pub fn set_paused(&mut self, paused: bool) {
        self.is_paused = paused;
        // In a full implementation, we'd update the menu item text here
    }
}

impl Default for TrayManager {
    fn default() -> Self {
        Self::new().expect("Failed to create tray manager")
    }
}

impl Drop for TrayManager {
    fn drop(&mut self) {
        debug!("Dropping TrayManager");
        // tray_icon will be cleaned up automatically
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tray_icon_state_from_recording_state() {
        assert_eq!(TrayIconState::from(RecordingState::Stopped), TrayIconState::Idle);
        assert_eq!(TrayIconState::from(RecordingState::Recording), TrayIconState::Recording);
        assert_eq!(TrayIconState::from(RecordingState::Paused), TrayIconState::Paused);
        assert_eq!(TrayIconState::from(RecordingState::Recovering), TrayIconState::Error);
        assert_eq!(TrayIconState::from(RecordingState::Degraded), TrayIconState::Degraded);
    }

    #[test]
    fn test_tray_icon_state_colors() {
        // Recording should be green
        let (r, g, b) = TrayIconState::Recording.color();
        assert!(g > r && g > b); // Green is dominant

        // Error should be red
        let (r, g, b) = TrayIconState::Error.color();
        assert!(r > g && r > b); // Red is dominant
    }

    #[test]
    fn test_tray_manager_creation() {
        let manager = TrayManager::new();
        assert!(manager.is_ok());

        let manager = manager.unwrap();
        assert_eq!(manager.state(), TrayIconState::Idle);
        assert!(!manager.is_recording);
        assert!(!manager.is_paused);
    }

    #[test]
    fn test_menu_action_variants() {
        // Ensure all menu actions are distinct
        let actions = [
            MenuAction::SaveFiveMinutes,
            MenuAction::SaveTenMinutes,
            MenuAction::SaveFifteenMinutes,
            MenuAction::ToggleRecording,
            MenuAction::PauseResume,
            MenuAction::OpenPreferences,
            MenuAction::OpenClips,
            MenuAction::Quit,
        ];

        for (i, a1) in actions.iter().enumerate() {
            for (j, a2) in actions.iter().enumerate() {
                if i != j {
                    assert_ne!(a1, a2);
                }
            }
        }
    }
}
