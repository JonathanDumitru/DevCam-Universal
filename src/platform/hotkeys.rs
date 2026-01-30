//! Global keyboard shortcuts
//!
//! Cross-platform global hotkey registration using the global-hotkey crate.

use anyhow::Result;
use global_hotkey::{GlobalHotKeyManager, GlobalHotKeyEvent, HotKeyState};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use tracing::{debug, info};

/// Hotkey actions
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    SaveFiveMinutes,
    SaveTenMinutes,
    SaveFifteenMinutes,
}

/// Global hotkey manager
pub struct HotkeyManager {
    manager: GlobalHotKeyManager,
    hotkey_5min: HotKey,
    hotkey_10min: HotKey,
    hotkey_15min: HotKey,
}

impl HotkeyManager {
    /// Create a new hotkey manager
    pub fn new() -> Result<Self> {
        let manager = GlobalHotKeyManager::new()
            .map_err(|e| anyhow::anyhow!("Failed to create hotkey manager: {}", e))?;

        // Ctrl+Alt+5 for 5 minutes
        let hotkey_5min = HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::ALT),
            Code::Digit5,
        );

        // Ctrl+Alt+6 for 10 minutes
        let hotkey_10min = HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::ALT),
            Code::Digit6,
        );

        // Ctrl+Alt+7 for 15 minutes
        let hotkey_15min = HotKey::new(
            Some(Modifiers::CONTROL | Modifiers::ALT),
            Code::Digit7,
        );

        Ok(Self {
            manager,
            hotkey_5min,
            hotkey_10min,
            hotkey_15min,
        })
    }

    /// Register all hotkeys
    pub fn register_all(&self) -> Result<()> {
        info!("Registering global hotkeys");

        self.manager.register(self.hotkey_5min)
            .map_err(|e| anyhow::anyhow!("Failed to register Ctrl+Alt+5: {}", e))?;

        self.manager.register(self.hotkey_10min)
            .map_err(|e| anyhow::anyhow!("Failed to register Ctrl+Alt+6: {}", e))?;

        self.manager.register(self.hotkey_15min)
            .map_err(|e| anyhow::anyhow!("Failed to register Ctrl+Alt+7: {}", e))?;

        info!("Global hotkeys registered: Ctrl+Alt+5/6/7");
        Ok(())
    }

    /// Unregister all hotkeys
    pub fn unregister_all(&self) -> Result<()> {
        info!("Unregistering global hotkeys");

        let _ = self.manager.unregister(self.hotkey_5min);
        let _ = self.manager.unregister(self.hotkey_10min);
        let _ = self.manager.unregister(self.hotkey_15min);

        Ok(())
    }

    /// Check for hotkey events (non-blocking)
    pub fn poll_event(&self) -> Option<HotkeyAction> {
        if let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state == HotKeyState::Pressed {
                let action = if event.id == self.hotkey_5min.id() {
                    Some(HotkeyAction::SaveFiveMinutes)
                } else if event.id == self.hotkey_10min.id() {
                    Some(HotkeyAction::SaveTenMinutes)
                } else if event.id == self.hotkey_15min.id() {
                    Some(HotkeyAction::SaveFifteenMinutes)
                } else {
                    None
                };

                if let Some(action) = action {
                    debug!("Hotkey pressed: {:?}", action);
                    return Some(action);
                }
            }
        }

        None
    }

    /// Get hotkey ID for 5-minute save
    pub fn hotkey_5min_id(&self) -> u32 {
        self.hotkey_5min.id()
    }

    /// Get hotkey ID for 10-minute save
    pub fn hotkey_10min_id(&self) -> u32 {
        self.hotkey_10min.id()
    }

    /// Get hotkey ID for 15-minute save
    pub fn hotkey_15min_id(&self) -> u32 {
        self.hotkey_15min.id()
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        let _ = self.unregister_all();
    }
}
