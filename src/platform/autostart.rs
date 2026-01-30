//! Launch at login functionality
//!
//! Manages auto-start on system boot using platform-specific mechanisms.
//! - Windows: Registry key in HKCU\Software\Microsoft\Windows\CurrentVersion\Run
//! - Linux: XDG autostart .desktop file in ~/.config/autostart/

use anyhow::Result;
use tracing::{debug, info};

/// Application name used for autostart entries
const APP_NAME: &str = "DevCam";

/// Enable launch at login
pub fn enable() -> Result<()> {
    info!("Enabling launch at login");

    #[cfg(target_os = "windows")]
    {
        enable_windows()?;
    }

    #[cfg(target_os = "linux")]
    {
        enable_linux()?;
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        anyhow::bail!("Autostart not supported on this platform");
    }

    Ok(())
}

/// Disable launch at login
pub fn disable() -> Result<()> {
    info!("Disabling launch at login");

    #[cfg(target_os = "windows")]
    {
        disable_windows()?;
    }

    #[cfg(target_os = "linux")]
    {
        disable_linux()?;
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        anyhow::bail!("Autostart not supported on this platform");
    }

    Ok(())
}

/// Check if launch at login is enabled
pub fn is_enabled() -> Result<bool> {
    #[cfg(target_os = "windows")]
    {
        is_enabled_windows()
    }

    #[cfg(target_os = "linux")]
    {
        is_enabled_linux()
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Ok(false)
    }
}

// ============================================================================
// Windows implementation using Registry
// ============================================================================

#[cfg(target_os = "windows")]
fn enable_windows() -> Result<()> {
    use std::env;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let exe_path = env::current_exe()?;
    let exe_path_str = exe_path.to_string_lossy();

    // Convert strings to wide (UTF-16) for Windows API
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = format!("{}\0", APP_NAME).encode_utf16().collect();
    let value_data: Vec<u16> = format!("\"{}\"\0", exe_path_str).encode_utf16().collect();

    unsafe {
        let mut key: HKEY = HKEY::default();

        // Open or create the Run key
        let result = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        );

        if result.is_err() {
            anyhow::bail!("Failed to open registry key: {:?}", result);
        }

        // Set the value
        let result = RegSetValueExW(
            key,
            PCWSTR::from_raw(value_name.as_ptr()),
            0,
            REG_SZ,
            Some(&value_data.align_to::<u8>().1[..value_data.len() * 2]),
        );

        RegCloseKey(key)?;

        if result.is_err() {
            anyhow::bail!("Failed to set registry value: {:?}", result);
        }
    }

    debug!("Added autostart registry entry for {:?}", exe_path);
    Ok(())
}

#[cfg(target_os = "windows")]
fn disable_windows() -> Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
    };

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = format!("{}\0", APP_NAME).encode_utf16().collect();

    unsafe {
        let mut key: HKEY = HKEY::default();

        // Open the Run key
        let result = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(subkey.as_ptr()),
            0,
            KEY_WRITE,
            &mut key,
        );

        if result.is_err() {
            // Key doesn't exist, nothing to delete
            debug!("Registry key doesn't exist, nothing to disable");
            return Ok(());
        }

        // Delete the value (ignore error if it doesn't exist)
        let _ = RegDeleteValueW(key, PCWSTR::from_raw(value_name.as_ptr()));

        RegCloseKey(key)?;
    }

    debug!("Removed autostart registry entry");
    Ok(())
}

#[cfg(target_os = "windows")]
fn is_enabled_windows() -> Result<bool> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
    };

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = format!("{}\0", APP_NAME).encode_utf16().collect();

    unsafe {
        let mut key: HKEY = HKEY::default();

        // Open the Run key
        let result = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut key,
        );

        if result.is_err() {
            return Ok(false);
        }

        // Check if value exists
        let mut value_type: u32 = 0;
        let mut data_size: u32 = 0;

        let result = RegQueryValueExW(
            key,
            PCWSTR::from_raw(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            None,
            Some(&mut data_size),
        );

        RegCloseKey(key)?;

        // Value exists if query succeeded and type is REG_SZ
        Ok(result.is_ok() && value_type == REG_SZ.0)
    }
}

// ============================================================================
// Linux implementation using XDG autostart
// ============================================================================

#[cfg(target_os = "linux")]
use std::path::PathBuf;

#[cfg(target_os = "linux")]
fn get_autostart_path() -> Result<PathBuf> {
    let config_dir = directories::BaseDirs::new()
        .ok_or_else(|| anyhow::anyhow!("Could not determine config directory"))?
        .config_dir()
        .join("autostart");

    Ok(config_dir.join("devcam.desktop"))
}

#[cfg(target_os = "linux")]
fn enable_linux() -> Result<()> {
    use std::env;
    use std::fs;

    let autostart_path = get_autostart_path()?;

    // Ensure autostart directory exists
    if let Some(parent) = autostart_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let exe_path = env::current_exe()?;

    // Create XDG desktop entry
    let desktop_entry = format!(
        r#"[Desktop Entry]
Type=Application
Name=DevCam
Comment=Developer body camera - continuous screen recording with retroactive clip saving
Exec="{}"
Icon=devcam
Terminal=false
Categories=Utility;Video;AudioVideo;
StartupNotify=false
X-GNOME-Autostart-enabled=true
"#,
        exe_path.display()
    );

    fs::write(&autostart_path, desktop_entry)?;
    debug!("Created autostart entry: {:?}", autostart_path);

    Ok(())
}

#[cfg(target_os = "linux")]
fn disable_linux() -> Result<()> {
    use std::fs;

    let autostart_path = get_autostart_path()?;

    if autostart_path.exists() {
        fs::remove_file(&autostart_path)?;
        debug!("Removed autostart entry: {:?}", autostart_path);
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn is_enabled_linux() -> Result<bool> {
    let autostart_path = get_autostart_path()?;
    Ok(autostart_path.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_name_constant() {
        assert_eq!(APP_NAME, "DevCam");
    }

    // Note: Full autostart tests would require system permissions
    // and are best done as integration tests
}
