//! Platform-specific paths
//!
//! Provides platform-appropriate paths for configuration, data, and clips.

use anyhow::Result;
use directories::{BaseDirs, ProjectDirs, UserDirs};
use std::path::PathBuf;

/// Get project directories (config, data, cache)
fn project_dirs() -> Result<ProjectDirs> {
    ProjectDirs::from("com", "devcam", "DevCam")
        .ok_or_else(|| anyhow::anyhow!("Could not determine project directories"))
}

/// Get user directories (home, videos, etc.)
fn user_dirs() -> Result<UserDirs> {
    UserDirs::new().ok_or_else(|| anyhow::anyhow!("Could not determine user directories"))
}

/// Get base directories (home, config, data, etc.)
fn base_dirs() -> Result<BaseDirs> {
    BaseDirs::new().ok_or_else(|| anyhow::anyhow!("Could not determine base directories"))
}

/// Get the configuration file path
///
/// - Windows: `%APPDATA%\DevCam\config.toml`
/// - Linux: `~/.config/devcam/config.toml`
pub fn config_file() -> Result<PathBuf> {
    Ok(project_dirs()?.config_dir().join("config.toml"))
}

/// Get the configuration directory
///
/// - Windows: `%APPDATA%\DevCam\`
/// - Linux: `~/.config/devcam/`
pub fn config_dir() -> Result<PathBuf> {
    Ok(project_dirs()?.config_dir().to_path_buf())
}

/// Get the buffer directory (for temporary segment files)
///
/// - Windows: `%LOCALAPPDATA%\DevCam\buffer\`
/// - Linux: `~/.local/share/devcam/buffer/`
pub fn buffer_dir() -> Result<PathBuf> {
    Ok(project_dirs()?.data_local_dir().join("buffer"))
}

/// Get the default clips directory
///
/// - Windows: `%USERPROFILE%\Videos\DevCam\`
/// - Linux: `~/Videos/DevCam/`
pub fn clips_dir() -> Result<PathBuf> {
    let video_dir = user_dirs()?
        .video_dir()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| {
            base_dirs()
                .map(|d| d.home_dir().join("Videos"))
                .unwrap_or_else(|_| PathBuf::from("./Videos"))
        });

    Ok(video_dir.join("DevCam"))
}

/// Get the cache directory
///
/// - Windows: `%LOCALAPPDATA%\DevCam\cache\`
/// - Linux: `~/.cache/devcam/`
pub fn cache_dir() -> Result<PathBuf> {
    Ok(project_dirs()?.cache_dir().to_path_buf())
}

/// Get the log file path
///
/// - Windows: `%LOCALAPPDATA%\DevCam\logs\devcam.log`
/// - Linux: `~/.local/share/devcam/logs/devcam.log`
pub fn log_file() -> Result<PathBuf> {
    Ok(project_dirs()?.data_local_dir().join("logs").join("devcam.log"))
}

/// Get the thumbnail cache directory
///
/// - Windows: `%LOCALAPPDATA%\DevCam\cache\thumbnails\`
/// - Linux: `~/.cache/devcam/thumbnails/`
pub fn thumbnail_cache_dir() -> Result<PathBuf> {
    Ok(project_dirs()?.cache_dir().join("thumbnails"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_paths_exist() {
        // These should not error
        assert!(config_file().is_ok());
        assert!(config_dir().is_ok());
        assert!(buffer_dir().is_ok());
        assert!(clips_dir().is_ok());
        assert!(cache_dir().is_ok());
        assert!(log_file().is_ok());
    }

    #[test]
    fn test_config_file_has_toml_extension() {
        let path = config_file().unwrap();
        assert_eq!(path.extension().unwrap(), "toml");
    }
}
