//! Battery monitoring
//!
//! Monitors battery level to pause recording when low.

use anyhow::Result;
use tracing::debug;

/// Battery status
#[derive(Debug, Clone, Copy)]
pub struct BatteryStatus {
    /// Battery level as percentage (0-100)
    pub level: u8,

    /// Whether the device is plugged in
    pub is_charging: bool,

    /// Whether on battery power (not plugged in)
    pub is_on_battery: bool,

    /// Whether battery info is available
    pub has_battery: bool,
}

impl Default for BatteryStatus {
    fn default() -> Self {
        Self {
            level: 100,
            is_charging: false,
            is_on_battery: false,
            has_battery: false,
        }
    }
}

impl BatteryStatus {
    /// Check if battery is low (below threshold) and on battery power
    pub fn is_low(&self, threshold: u8) -> bool {
        self.has_battery && self.is_on_battery && self.level < threshold
    }

    /// Get a human-readable status string
    pub fn status_string(&self) -> String {
        if !self.has_battery {
            return "No battery".to_string();
        }

        if self.is_charging {
            format!("Charging ({}%)", self.level)
        } else if self.is_on_battery {
            format!("On battery ({}%)", self.level)
        } else {
            format!("Plugged in ({}%)", self.level)
        }
    }
}

/// Get current battery status
pub fn get_status() -> Result<BatteryStatus> {
    #[cfg(target_os = "windows")]
    {
        get_status_windows()
    }

    #[cfg(target_os = "linux")]
    {
        get_status_linux()
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        // Assume desktop without battery
        Ok(BatteryStatus::default())
    }
}

/// Check if battery is low (below threshold)
pub fn is_low_battery(threshold: u8) -> Result<bool> {
    let status = get_status()?;
    Ok(status.is_low(threshold))
}

// Windows implementation using GetSystemPowerStatus
#[cfg(target_os = "windows")]
fn get_status_windows() -> Result<BatteryStatus> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut status = SYSTEM_POWER_STATUS::default();

    unsafe {
        GetSystemPowerStatus(&mut status)?;
    }

    // BatteryLifePercent: 0-100, or 255 if unknown
    let level = if status.BatteryLifePercent == 255 {
        100 // Unknown, assume full
    } else {
        status.BatteryLifePercent
    };

    // ACLineStatus: 0 = offline (on battery), 1 = online (plugged in), 255 = unknown
    let is_on_battery = status.ACLineStatus == 0;
    let is_plugged_in = status.ACLineStatus == 1;

    // BatteryFlag: 1 = high, 2 = low, 4 = critical, 8 = charging, 128 = no battery, 255 = unknown
    let has_battery = status.BatteryFlag != 128 && status.BatteryFlag != 255;
    let is_charging = (status.BatteryFlag & 8) != 0;

    debug!(
        "Windows battery: level={}%, on_battery={}, charging={}, has_battery={}, flags={}",
        level, is_on_battery, is_charging, has_battery, status.BatteryFlag
    );

    Ok(BatteryStatus {
        level,
        is_charging,
        is_on_battery,
        has_battery,
    })
}

// Linux implementation using /sys/class/power_supply
#[cfg(target_os = "linux")]
fn get_status_linux() -> Result<BatteryStatus> {
    use std::fs;
    use std::path::Path;

    let power_supply_path = Path::new("/sys/class/power_supply");

    if !power_supply_path.exists() {
        // No power supply info available (desktop?)
        return Ok(BatteryStatus::default());
    }

    // Find battery device (usually BAT0 or BAT1)
    let mut battery_path = None;
    for entry in fs::read_dir(power_supply_path)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        if name_str.starts_with("BAT") {
            battery_path = Some(entry.path());
            break;
        }
    }

    let battery_path = match battery_path {
        Some(p) => p,
        None => return Ok(BatteryStatus::default()), // No battery
    };

    // Read capacity (percentage)
    let capacity_path = battery_path.join("capacity");
    let level: u8 = if capacity_path.exists() {
        fs::read_to_string(&capacity_path)?
            .trim()
            .parse()
            .unwrap_or(100)
    } else {
        100
    };

    // Read status (Charging, Discharging, Full, Not charging, etc.)
    let status_path = battery_path.join("status");
    let status_str = if status_path.exists() {
        fs::read_to_string(&status_path)?.trim().to_lowercase()
    } else {
        "unknown".to_string()
    };

    let is_charging = status_str == "charging";
    let is_on_battery = status_str == "discharging";

    debug!(
        "Linux battery: {}%, status='{}', charging={}, on_battery={}",
        level, status_str, is_charging, is_on_battery
    );

    Ok(BatteryStatus {
        level,
        is_charging,
        is_on_battery,
        has_battery: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_battery_status_default() {
        let status = BatteryStatus::default();
        assert_eq!(status.level, 100);
        assert!(!status.is_charging);
        assert!(!status.is_on_battery);
        assert!(!status.has_battery);
    }

    #[test]
    fn test_battery_is_low() {
        let status = BatteryStatus {
            level: 15,
            is_charging: false,
            is_on_battery: true,
            has_battery: true,
        };
        assert!(status.is_low(20));
        assert!(!status.is_low(10));

        // Not on battery - should not be considered low
        let plugged_in = BatteryStatus {
            level: 15,
            is_charging: true,
            is_on_battery: false,
            has_battery: true,
        };
        assert!(!plugged_in.is_low(20));
    }

    #[test]
    fn test_battery_status_string() {
        let no_battery = BatteryStatus::default();
        assert_eq!(no_battery.status_string(), "No battery");

        let charging = BatteryStatus {
            level: 50,
            is_charging: true,
            is_on_battery: false,
            has_battery: true,
        };
        assert!(charging.status_string().contains("Charging"));
        assert!(charging.status_string().contains("50%"));

        let on_battery = BatteryStatus {
            level: 75,
            is_charging: false,
            is_on_battery: true,
            has_battery: true,
        };
        assert!(on_battery.status_string().contains("On battery"));
        assert!(on_battery.status_string().contains("75%"));
    }
}
