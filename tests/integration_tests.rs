//! Integration tests for DevCam
//!
//! These tests verify that components work together correctly.

use std::path::PathBuf;
use std::fs;
use tempfile::TempDir;

/// Test that settings can be saved and loaded correctly
#[test]
fn test_settings_roundtrip() {
    use devcam::core::settings::{Settings, Quality};

    let temp_dir = TempDir::new().unwrap();
    let config_path = temp_dir.path().join("config.toml");

    // Create custom settings
    let mut settings = Settings::default();
    settings.quality = Quality::High;
    settings.max_segments = 20;
    settings.target_fps = 30;
    settings.launch_at_login = true;
    settings.notifications_enabled = false;

    // Save to temp file
    let toml_str = toml::to_string_pretty(&settings).unwrap();
    fs::write(&config_path, &toml_str).unwrap();

    // Load and verify
    let content = fs::read_to_string(&config_path).unwrap();
    let loaded: Settings = toml::from_str(&content).unwrap();

    assert_eq!(loaded.quality, Quality::High);
    assert_eq!(loaded.max_segments, 20);
    assert_eq!(loaded.target_fps, 30);
    assert!(loaded.launch_at_login);
    assert!(!loaded.notifications_enabled);
}

/// Test SegmentInfo creation and time tracking
#[test]
fn test_segment_info_creation() {
    use devcam::core::buffer_manager::SegmentInfo;

    let segment = SegmentInfo::new(PathBuf::from("/tmp/test.mp4"), 0);

    assert_eq!(segment.index, 0);
    assert_eq!(segment.size_bytes, 0);
    assert!(!segment.is_complete);
}

/// Test SegmentInfo time overlap detection
#[test]
fn test_segment_time_overlap() {
    use devcam::core::buffer_manager::SegmentInfo;
    use chrono::{Utc, Duration};

    let now = Utc::now();
    let mut seg1 = SegmentInfo::new(PathBuf::from("/tmp/seg1.mp4"), 0);
    seg1.start_time = now - Duration::seconds(120);
    seg1.duration_secs = 60.0;
    seg1.is_complete = true;

    let mut seg2 = SegmentInfo::new(PathBuf::from("/tmp/seg2.mp4"), 1);
    seg2.start_time = now - Duration::seconds(60);
    seg2.duration_secs = 60.0;
    seg2.is_complete = true;

    // Check time containment
    let middle_time = now - Duration::seconds(90);
    assert!(seg1.contains_time(middle_time));
    assert!(!seg2.contains_time(middle_time));
}

/// Test health stats tracking
#[test]
fn test_health_stats_recording_lifecycle() {
    use devcam::core::health_stats::{HealthStats, RecordingState};

    let mut stats = HealthStats::new();

    // Initially stopped
    assert_eq!(stats.state(), RecordingState::Stopped);
    assert!(stats.uptime().is_none());

    // Start recording
    stats.start_recording();
    assert_eq!(stats.state(), RecordingState::Recording);
    assert!(stats.uptime().is_some());

    // Record some frames
    for _ in 0..100 {
        stats.record_frame_captured();
    }
    stats.record_frame_dropped();
    stats.record_frame_dropped();

    assert_eq!(stats.frames_captured(), 100);
    assert_eq!(stats.frames_dropped(), 2);

    // Drop rate should be ~2%
    let drop_rate = stats.drop_rate();
    assert!(drop_rate > 0.01 && drop_rate < 0.03);

    // Stop recording
    stats.stop_recording();
    assert_eq!(stats.state(), RecordingState::Stopped);
}

/// Test clips browser listing
#[test]
fn test_clips_browser_list_and_filter() {
    use devcam::ui::clips_browser;

    let temp_dir = TempDir::new().unwrap();

    // Create some test files
    fs::write(temp_dir.path().join("clip1.mp4"), b"fake mp4 content").unwrap();
    fs::write(temp_dir.path().join("clip2.mp4"), b"more content").unwrap();
    fs::write(temp_dir.path().join("not_a_clip.txt"), b"text file").unwrap();
    fs::write(temp_dir.path().join("another.avi"), b"wrong format").unwrap();

    // List clips
    let clips = clips_browser::list_clips(&temp_dir.path().to_path_buf()).unwrap();

    // Should only find .mp4 files
    assert_eq!(clips.len(), 2);
    assert!(clips.iter().all(|c| c.name.ends_with(".mp4")));
}

/// Test clips browser state management
#[test]
fn test_clips_browser_state_management() {
    use devcam::ui::clips_browser::ClipsBrowserState;

    let mut state = ClipsBrowserState::new();

    // Initially needs refresh
    assert!(state.needs_refresh());

    // Test delete flow
    let test_path = PathBuf::from("/tmp/test_clip.mp4");
    state.request_delete(test_path.clone());
    assert_eq!(state.pending_delete, Some(test_path.clone()));

    state.cancel_delete();
    assert_eq!(state.pending_delete, None);

    // Test duration cache
    state.cache_duration(test_path.clone(), 300.5);
    // Cache should store the value (internal implementation detail)
}

/// Test encoder config from quality presets
#[test]
fn test_encoder_config_quality_presets() {
    use devcam::encode::ffmpeg::EncoderConfig;
    use devcam::core::settings::Quality;

    let configs = [
        (Quality::Low, 2000),
        (Quality::Medium, 5000),
        (Quality::High, 10000),
        (Quality::Ultra, 20000),
    ];

    for (quality, expected_bitrate) in configs {
        let config = EncoderConfig::from_quality(quality, 1920, 1080, 60);
        assert_eq!(config.bitrate_kbps, expected_bitrate);
    }
}

/// Test format helpers
#[test]
fn test_format_helpers() {
    use devcam::ui::clips_browser::{format_size, format_duration};

    // Size formatting
    assert_eq!(format_size(500), "500 B");
    assert_eq!(format_size(1024), "1.00 KB");
    assert_eq!(format_size(1048576), "1.00 MB");
    assert_eq!(format_size(1073741824), "1.00 GB");

    // Duration formatting
    assert_eq!(format_duration(0.0), "0:00");
    assert_eq!(format_duration(65.0), "1:05");
    assert_eq!(format_duration(3665.0), "1:01:05");
}

/// Test battery status helpers
#[test]
fn test_battery_status_logic() {
    use devcam::platform::battery::BatteryStatus;

    // Low battery on battery power
    let low_battery = BatteryStatus {
        level: 15,
        is_charging: false,
        is_on_battery: true,
        has_battery: true,
    };
    assert!(low_battery.is_low(20));
    assert!(!low_battery.is_low(10));

    // Same level but charging - not "low"
    let charging = BatteryStatus {
        level: 15,
        is_charging: true,
        is_on_battery: false,
        has_battery: true,
    };
    assert!(!charging.is_low(20));

    // No battery (desktop)
    let desktop = BatteryStatus::default();
    assert!(!desktop.is_low(20));
}

/// Test quality preset properties
#[test]
fn test_quality_presets_ordering() {
    use devcam::core::settings::Quality;

    // Bitrates should increase with quality
    assert!(Quality::Low.bitrate_kbps() < Quality::Medium.bitrate_kbps());
    assert!(Quality::Medium.bitrate_kbps() < Quality::High.bitrate_kbps());
    assert!(Quality::High.bitrate_kbps() < Quality::Ultra.bitrate_kbps());

    // Scale factors should increase (or stay same for high-end)
    assert!(Quality::Low.scale_factor() < Quality::Medium.scale_factor());
    assert!(Quality::Medium.scale_factor() <= Quality::High.scale_factor());
}

/// Test tray icon state conversions
#[test]
fn test_tray_state_from_recording_state() {
    use devcam::ui::tray::TrayIconState;
    use devcam::core::health_stats::RecordingState;

    assert_eq!(TrayIconState::from(RecordingState::Stopped), TrayIconState::Idle);
    assert_eq!(TrayIconState::from(RecordingState::Recording), TrayIconState::Recording);
    assert_eq!(TrayIconState::from(RecordingState::Paused), TrayIconState::Paused);
    assert_eq!(TrayIconState::from(RecordingState::Recovering), TrayIconState::Error);
    assert_eq!(TrayIconState::from(RecordingState::Degraded), TrayIconState::Degraded);
}

/// Test DevCamApp initialization
#[test]
fn test_app_initialization() {
    use devcam::ui::app::{DevCamApp, PreferencesTab};
    use devcam::core::settings::Settings;

    let settings = Settings::default();
    let app = DevCamApp::new(settings);

    // Check initial state
    assert!(!app.is_preferences_open());
    assert!(!app.onboarding_active);
    assert_eq!(app.preferences_tab, PreferencesTab::General);
}

/// Test segment time containment
#[test]
fn test_segment_time_containment() {
    use devcam::core::buffer_manager::SegmentInfo;
    use chrono::{Utc, Duration};

    let now = Utc::now();
    let mut segment = SegmentInfo::new(PathBuf::from("/tmp/test.mp4"), 0);

    // Set times manually for testing
    segment.start_time = now - Duration::seconds(60);
    segment.duration_secs = 60.0;
    segment.is_complete = true;

    // Check time containment
    let middle_time = now - Duration::seconds(30);
    assert!(segment.contains_time(middle_time));

    let before_time = now - Duration::seconds(120);
    assert!(!segment.contains_time(before_time));

    let after_time = now + Duration::seconds(10);
    assert!(!segment.contains_time(after_time));
}
