//! Main application state for egui
//!
//! Manages the egui application state and window rendering.

use eframe::egui;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::core::health_stats::HealthStats;
use crate::core::settings::Settings;
use super::clips_browser::ClipsBrowserState;

/// Which tab is currently selected in the preferences window
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreferencesTab {
    #[default]
    General,
    Recording,
    Clips,
    Health,
}

/// Available display information for preferences
#[derive(Debug, Clone)]
pub struct DisplayOption {
    pub index: usize,
    pub name: String,
    pub resolution: String,
    pub is_primary: bool,
}

impl DisplayOption {
    pub fn label(&self) -> String {
        if self.is_primary {
            format!("{} - {} (Primary)", self.name, self.resolution)
        } else {
            format!("{} - {}", self.name, self.resolution)
        }
    }
}

/// Main application state
pub struct DevCamApp {
    /// Current settings
    settings: Settings,

    /// Whether preferences window is open
    preferences_open: bool,

    /// Current preferences tab
    pub preferences_tab: PreferencesTab,

    /// Whether onboarding wizard is active
    pub onboarding_active: bool,

    /// Onboarding step (0-indexed)
    pub onboarding_step: usize,

    /// Health stats reference for live updates (optional - may not be available)
    health_stats: Option<Arc<RwLock<HealthStats>>>,

    /// Available displays for selection
    pub available_displays: Vec<DisplayOption>,

    /// Status message for user feedback
    pub status_message: Option<(String, std::time::Instant)>,

    /// Clips browser state
    pub clips_browser: ClipsBrowserState,

    /// Whether this is the first launch (onboarding needed)
    pub first_launch: bool,
}

impl DevCamApp {
    /// Create a new application state
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            preferences_open: false,
            preferences_tab: PreferencesTab::default(),
            onboarding_active: false,
            onboarding_step: 0,
            health_stats: None,
            available_displays: vec![DisplayOption {
                index: 0,
                name: "Display 0".to_string(),
                resolution: "Unknown".to_string(),
                is_primary: true,
            }],
            status_message: None,
            clips_browser: ClipsBrowserState::new(),
            first_launch: false,
        }
    }

    /// Create app with health stats reference
    pub fn with_health_stats(settings: Settings, health_stats: Arc<RwLock<HealthStats>>) -> Self {
        let mut app = Self::new(settings);
        app.health_stats = Some(health_stats);
        app
    }

    /// Create app marked as first launch (will show onboarding)
    pub fn with_first_launch(settings: Settings) -> Self {
        let mut app = Self::new(settings);
        app.first_launch = true;
        app.onboarding_active = true;
        app
    }

    /// Set available displays
    pub fn set_available_displays(&mut self, displays: Vec<DisplayOption>) {
        self.available_displays = displays;
    }

    /// Check if this is the first launch (no config file existed)
    pub fn is_first_launch(&self) -> bool {
        self.first_launch
    }

    /// Open the preferences window
    pub fn open_preferences(&mut self) {
        self.preferences_open = true;
    }

    /// Close the preferences window
    pub fn close_preferences(&mut self) {
        self.preferences_open = false;
    }

    /// Check if preferences is open
    pub fn is_preferences_open(&self) -> bool {
        self.preferences_open
    }

    /// Start the onboarding wizard
    pub fn start_onboarding(&mut self) {
        self.onboarding_active = true;
        self.onboarding_step = 0;
    }

    /// Finish the onboarding wizard
    pub fn finish_onboarding(&mut self) {
        self.onboarding_active = false;
    }

    /// Get current settings
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Get mutable settings
    pub fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }

    /// Get health stats reference
    pub fn health_stats(&self) -> Option<&Arc<RwLock<HealthStats>>> {
        self.health_stats.as_ref()
    }

    /// Set a status message that will disappear after a few seconds
    pub fn set_status_message(&mut self, message: impl Into<String>) {
        self.status_message = Some((message.into(), std::time::Instant::now()));
    }

    /// Get current status message if not expired
    pub fn get_status_message(&self) -> Option<&str> {
        if let Some((msg, time)) = &self.status_message {
            if time.elapsed().as_secs() < 5 {
                return Some(msg);
            }
        }
        None
    }
}

impl eframe::App for DevCamApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // This is called each frame when a window is open

        // Handle onboarding wizard
        if self.onboarding_active {
            super::onboarding::show_onboarding(ctx, self);
            return;
        }

        // Handle preferences window
        if self.preferences_open {
            super::preferences::show_preferences(ctx, self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_creation() {
        let settings = Settings::default();
        let app = DevCamApp::new(settings);

        assert!(!app.is_preferences_open());
        assert!(!app.onboarding_active);
        assert_eq!(app.preferences_tab, PreferencesTab::General);
    }

    #[test]
    fn test_preferences_toggle() {
        let settings = Settings::default();
        let mut app = DevCamApp::new(settings);

        assert!(!app.is_preferences_open());
        app.open_preferences();
        assert!(app.is_preferences_open());
        app.close_preferences();
        assert!(!app.is_preferences_open());
    }

    #[test]
    fn test_display_option_label() {
        let display = DisplayOption {
            index: 0,
            name: "HDMI-1".to_string(),
            resolution: "1920x1080".to_string(),
            is_primary: true,
        };
        assert!(display.label().contains("Primary"));

        let display2 = DisplayOption {
            index: 1,
            name: "DP-1".to_string(),
            resolution: "2560x1440".to_string(),
            is_primary: false,
        };
        assert!(!display2.label().contains("Primary"));
    }
}
