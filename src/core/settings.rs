//! Settings management for DevCam
//!
//! Handles loading, saving, and accessing configuration values.
//! Uses TOML format stored in platform-specific config directories.

use anyhow::Result;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::fs;
use tracing::{debug, info};

/// Recording quality presets
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// 1080p, lower bitrate - good for slower machines
    Low,
    /// 1080p, balanced bitrate
    #[default]
    Medium,
    /// Native resolution, high bitrate
    High,
    /// Native resolution, maximum quality
    Ultra,
}

impl Quality {
    pub fn bitrate_kbps(&self) -> u32 {
        match self {
            Quality::Low => 2_000,
            Quality::Medium => 5_000,
            Quality::High => 10_000,
            Quality::Ultra => 20_000,
        }
    }

    pub fn scale_factor(&self) -> f32 {
        match self {
            Quality::Low => 0.5,
            Quality::Medium => 0.75,
            Quality::High => 1.0,
            Quality::Ultra => 1.0,
        }
    }
}

/// Application settings
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Directory to save clips
    pub clips_directory: PathBuf,

    /// Recording quality preset
    pub quality: Quality,

    /// Selected display index (0 = primary)
    pub display_index: usize,

    /// Launch application at login
    pub launch_at_login: bool,

    /// Show notifications for clip saves
    pub notifications_enabled: bool,

    /// Pause recording on low battery (< 20%)
    pub pause_on_low_battery: bool,

    /// Start recording automatically on launch
    pub start_recording_on_launch: bool,

    /// Number of segment files to keep (each ~60 seconds)
    pub max_segments: usize,

    /// Target frame rate
    pub target_fps: u32,

    /// Segment duration in seconds
    pub segment_duration_secs: u64,

    /// Whether onboarding has been completed
    pub onboarding_complete: bool,

    #[serde(skip)]
    config_path: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            clips_directory: default_clips_directory(),
            quality: Quality::default(),
            display_index: 0,
            launch_at_login: false,
            notifications_enabled: true,
            pause_on_low_battery: true,
            start_recording_on_launch: true,
            max_segments: 15, // 15 minutes with 60-second segments
            target_fps: 60,
            segment_duration_secs: 60,
            onboarding_complete: false,
            config_path: None,
        }
    }
}

impl Settings {
    /// Load settings from the config file, or create default if not found
    /// Returns (settings, is_first_launch)
    pub fn load() -> Result<Self> {
        let config_path = config_file_path()?;

        let mut settings = if config_path.exists() {
            debug!("Loading settings from {:?}", config_path);
            let content = fs::read_to_string(&config_path)?;
            toml::from_str(&content)?
        } else {
            info!("No config file found, using defaults");
            Self::default()
        };

        settings.config_path = Some(config_path);

        // Ensure clips directory exists
        if !settings.clips_directory.exists() {
            fs::create_dir_all(&settings.clips_directory)?;
        }

        Ok(settings)
    }

    /// Check if onboarding should be shown
    pub fn needs_onboarding(&self) -> bool {
        !self.onboarding_complete
    }

    /// Mark onboarding as complete
    pub fn complete_onboarding(&mut self) {
        self.onboarding_complete = true;
    }

    /// Save current settings to the config file
    pub fn save(&self) -> Result<()> {
        let config_path = self.config_path.clone()
            .unwrap_or_else(|| config_file_path().expect("Failed to get config path"));

        // Ensure parent directory exists
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let content = toml::to_string_pretty(self)?;
        fs::write(&config_path, content)?;

        info!("Settings saved to {:?}", config_path);
        Ok(())
    }

    /// Get the config file path
    pub fn config_path(&self) -> Option<&PathBuf> {
        self.config_path.as_ref()
    }

    /// Get the buffer directory (for temporary segment files)
    pub fn buffer_directory(&self) -> Result<PathBuf> {
        let path = buffer_directory()?;
        if !path.exists() {
            fs::create_dir_all(&path)?;
        }
        Ok(path)
    }

    /// Calculate total buffer duration in seconds
    pub fn total_buffer_duration_secs(&self) -> u64 {
        self.max_segments as u64 * self.segment_duration_secs
    }
}

/// Get the platform-specific config file path
fn config_file_path() -> Result<PathBuf> {
    let proj_dirs = ProjectDirs::from("com", "devcam", "DevCam")
        .ok_or_else(|| anyhow::anyhow!("Could not determine config directory"))?;

    Ok(proj_dirs.config_dir().join("config.toml"))
}

/// Get the platform-specific buffer directory
fn buffer_directory() -> Result<PathBuf> {
    let proj_dirs = ProjectDirs::from("com", "devcam", "DevCam")
        .ok_or_else(|| anyhow::anyhow!("Could not determine data directory"))?;

    Ok(proj_dirs.data_local_dir().join("buffer"))
}

/// Get the default clips directory
fn default_clips_directory() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|dirs| dirs.video_dir().map(|p| p.join("DevCam")))
        .unwrap_or_else(|| {
            directories::BaseDirs::new()
                .map(|dirs| dirs.home_dir().join("Videos").join("DevCam"))
                .unwrap_or_else(|| PathBuf::from("./clips"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_default_settings() {
        let settings = Settings::default();
        assert_eq!(settings.max_segments, 15);
        assert_eq!(settings.target_fps, 60);
        assert_eq!(settings.segment_duration_secs, 60);
        assert_eq!(settings.quality, Quality::Medium);
        assert!(!settings.launch_at_login);
        assert!(settings.notifications_enabled);
        assert!(settings.pause_on_low_battery);
    }

    #[test]
    fn test_quality_bitrates() {
        assert!(Quality::Low.bitrate_kbps() < Quality::Medium.bitrate_kbps());
        assert!(Quality::Medium.bitrate_kbps() < Quality::High.bitrate_kbps());
        assert!(Quality::High.bitrate_kbps() < Quality::Ultra.bitrate_kbps());
    }

    #[test]
    fn test_quality_scale_factors() {
        assert!(Quality::Low.scale_factor() < Quality::Medium.scale_factor());
        assert!(Quality::Medium.scale_factor() < Quality::High.scale_factor());
        assert_eq!(Quality::High.scale_factor(), Quality::Ultra.scale_factor());
    }

    #[test]
    fn test_buffer_duration() {
        let settings = Settings::default();
        // 15 segments * 60 seconds = 900 seconds = 15 minutes
        assert_eq!(settings.total_buffer_duration_secs(), 900);
    }

    #[test]
    fn test_settings_serialization() {
        let settings = Settings {
            clips_directory: PathBuf::from("/tmp/clips"),
            quality: Quality::High,
            display_index: 1,
            launch_at_login: true,
            notifications_enabled: false,
            pause_on_low_battery: false,
            start_recording_on_launch: true,
            max_segments: 20,
            target_fps: 30,
            segment_duration_secs: 90,
            onboarding_complete: true,
            config_path: None,
        };

        let toml_str = toml::to_string_pretty(&settings).unwrap();

        // Verify key fields are present
        assert!(toml_str.contains("quality = \"high\""));
        assert!(toml_str.contains("display_index = 1"));
        assert!(toml_str.contains("launch_at_login = true"));
        assert!(toml_str.contains("max_segments = 20"));
    }

    #[test]
    fn test_onboarding_flag() {
        let mut settings = Settings::default();
        assert!(!settings.onboarding_complete);
        assert!(settings.needs_onboarding());

        settings.complete_onboarding();
        assert!(settings.onboarding_complete);
        assert!(!settings.needs_onboarding());
    }

    #[test]
    fn test_settings_deserialization() {
        let toml_str = r#"
            clips_directory = "/home/user/Videos/DevCam"
            quality = "ultra"
            display_index = 2
            launch_at_login = true
            notifications_enabled = true
            pause_on_low_battery = false
            max_segments = 30
            target_fps = 60
            segment_duration_secs = 45
        "#;

        let settings: Settings = toml::from_str(toml_str).unwrap();

        assert_eq!(settings.clips_directory, PathBuf::from("/home/user/Videos/DevCam"));
        assert_eq!(settings.quality, Quality::Ultra);
        assert_eq!(settings.display_index, 2);
        assert!(settings.launch_at_login);
        assert!(!settings.pause_on_low_battery);
        assert_eq!(settings.max_segments, 30);
        assert_eq!(settings.segment_duration_secs, 45);
    }

    #[test]
    fn test_settings_deserialization_with_defaults() {
        // Partial config - missing fields should use defaults
        let toml_str = r#"
            quality = "low"
        "#;

        let settings: Settings = toml::from_str(toml_str).unwrap();

        assert_eq!(settings.quality, Quality::Low);
        // These should be defaults
        assert_eq!(settings.max_segments, 15);
        assert_eq!(settings.target_fps, 60);
        assert!(!settings.launch_at_login);
    }

    #[test]
    fn test_settings_save_and_load() {
        let temp_dir = TempDir::new().unwrap();
        let config_path = temp_dir.path().join("config.toml");

        // Create settings with custom values
        let mut settings = Settings::default();
        settings.quality = Quality::High;
        settings.max_segments = 25;
        settings.config_path = Some(config_path.clone());

        // Save
        settings.save().unwrap();

        // Verify file exists
        assert!(config_path.exists());

        // Load and verify
        let content = fs::read_to_string(&config_path).unwrap();
        let loaded: Settings = toml::from_str(&content).unwrap();

        assert_eq!(loaded.quality, Quality::High);
        assert_eq!(loaded.max_segments, 25);
    }

    #[test]
    fn test_quality_roundtrip() {
        // Ensure quality can be serialized and deserialized in a settings struct
        for quality in [Quality::Low, Quality::Medium, Quality::High, Quality::Ultra] {
            let settings = Settings {
                quality,
                ..Settings::default()
            };
            let toml_str = toml::to_string_pretty(&settings).unwrap();
            let loaded: Settings = toml::from_str(&toml_str).unwrap();
            assert_eq!(loaded.quality, quality);
        }
    }
}
