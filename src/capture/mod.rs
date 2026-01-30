//! Screen capture abstraction
//!
//! Provides a platform-agnostic trait for screen capture,
//! with platform-specific implementations and frame rate control.

#[cfg(target_os = "windows")]
pub mod dxgi;

#[cfg(target_os = "linux")]
pub mod x11;

mod frame_timer;

pub use frame_timer::FrameTimer;

use anyhow::Result;

/// Raw frame data captured from the screen
#[derive(Debug)]
pub struct CapturedFrame {
    /// Raw pixel data (BGRA format typically)
    pub data: Vec<u8>,

    /// Frame width in pixels
    pub width: u32,

    /// Frame height in pixels
    pub height: u32,

    /// Timestamp when frame was captured (microseconds since start)
    pub timestamp_us: u64,

    /// Bytes per row (may include padding)
    pub stride: u32,
}

/// Information about a display/monitor
#[derive(Debug, Clone)]
pub struct DisplayInfo {
    /// Display index
    pub index: usize,

    /// Display name
    pub name: String,

    /// Width in pixels
    pub width: u32,

    /// Height in pixels
    pub height: u32,

    /// Whether this is the primary display
    pub is_primary: bool,
}

/// Trait for screen capture implementations
pub trait CaptureSource: Send + Sync {
    /// Initialize the capture source
    fn init(&mut self) -> Result<()>;

    /// Capture a single frame
    fn capture_frame(&mut self) -> Result<CapturedFrame>;

    /// Get list of available displays
    fn list_displays(&self) -> Result<Vec<DisplayInfo>>;

    /// Select which display to capture
    fn select_display(&mut self, index: usize) -> Result<()>;

    /// Get the currently selected display info
    fn current_display(&self) -> Option<&DisplayInfo>;

    /// Release resources
    fn shutdown(&mut self) -> Result<()>;
}

/// Create the appropriate capture source for the current platform
pub fn create_capture_source() -> Result<Box<dyn CaptureSource>> {
    #[cfg(target_os = "windows")]
    {
        Ok(Box::new(dxgi::DxgiCapture::new()?))
    }

    #[cfg(target_os = "linux")]
    {
        Ok(Box::new(x11::X11Capture::new()?))
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        anyhow::bail!("Screen capture not supported on this platform")
    }
}
