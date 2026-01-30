//! Linux X11 screen capture using XShm
//!
//! Uses X11 shared memory extension (MIT-SHM) for efficient screen capture.
//! Falls back to XGetImage if SHM is not available.
//!
//! # Architecture
//!
//! ```text
//! X11 Connection → Query Screens → Create SHM Segment → Attach to X Server
//!                                                              ↓
//!                                              XShmGetImage (zero-copy to SHM)
//!                                                              ↓
//!                                              Read pixels from shared memory
//! ```

#![cfg(target_os = "linux")]

use anyhow::{Context, Result};
use std::time::Instant;
use tracing::{debug, info, warn};
use x11rb::connection::Connection;
use x11rb::protocol::shm::{self, ConnectionExt as ShmConnectionExt};
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat, Screen};
use x11rb::rust_connection::RustConnection;

use super::{CapturedFrame, CaptureSource, DisplayInfo};

/// X11-based screen capture for Linux using MIT-SHM extension
pub struct X11Capture {
    // Display information
    displays: Vec<DisplayInfo>,
    selected_display: Option<usize>,
    initialized: bool,

    // Frame tracking
    frame_count: u64,
    start_time: Option<Instant>,

    // X11 connection
    connection: Option<RustConnection>,
    screen_num: usize,

    // SHM resources
    shm_available: bool,
    shm_seg: Option<shm::Seg>,
    shm_id: Option<i32>,
    shm_addr: Option<*mut libc::c_void>,
    shm_size: usize,

    // Current capture dimensions
    capture_width: u32,
    capture_height: u32,
    capture_depth: u8,
}

// Safety: The raw pointers in X11Capture point to shared memory that is
// managed by the struct's lifetime. Access is synchronized through the
// X11 connection.
unsafe impl Send for X11Capture {}
unsafe impl Sync for X11Capture {}

impl X11Capture {
    /// Create a new X11 capture instance
    pub fn new() -> Result<Self> {
        Ok(Self {
            displays: Vec::new(),
            selected_display: None,
            initialized: false,
            frame_count: 0,
            start_time: None,
            connection: None,
            screen_num: 0,
            shm_available: false,
            shm_seg: None,
            shm_id: None,
            shm_addr: None,
            shm_size: 0,
            capture_width: 0,
            capture_height: 0,
            capture_depth: 0,
        })
    }

    /// Connect to X server
    fn connect(&mut self) -> Result<()> {
        info!("Connecting to X server");

        let (conn, screen_num) = RustConnection::connect(None)
            .context("Failed to connect to X server. Is DISPLAY set?")?;

        self.connection = Some(conn);
        self.screen_num = screen_num;

        debug!("Connected to X server, screen {}", screen_num);
        Ok(())
    }

    /// Check if MIT-SHM extension is available
    fn check_shm_extension(&mut self) -> Result<bool> {
        let conn = self.connection.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not connected"))?;

        // Query SHM extension
        match conn.shm_query_version() {
            Ok(cookie) => {
                match cookie.reply() {
                    Ok(reply) => {
                        info!(
                            "MIT-SHM extension available: version {}.{}, shared_pixmaps={}",
                            reply.major_version, reply.minor_version, reply.shared_pixmaps
                        );
                        self.shm_available = true;
                        Ok(true)
                    }
                    Err(e) => {
                        warn!("MIT-SHM query failed: {}", e);
                        self.shm_available = false;
                        Ok(false)
                    }
                }
            }
            Err(e) => {
                warn!("MIT-SHM extension not available: {}", e);
                self.shm_available = false;
                Ok(false)
            }
        }
    }

    /// Get the screen info for the current screen
    fn get_screen(&self) -> Result<&Screen> {
        let conn = self.connection.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not connected"))?;

        conn.setup()
            .roots
            .get(self.screen_num)
            .ok_or_else(|| anyhow::anyhow!("Screen {} not found", self.screen_num))
    }

    /// Enumerate available screens/displays
    fn enumerate_displays(&mut self) -> Result<()> {
        let conn = self.connection.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not connected"))?;

        self.displays.clear();

        // Get all screens from the X server setup
        for (index, screen) in conn.setup().roots.iter().enumerate() {
            let display_info = DisplayInfo {
                index,
                name: format!("Screen {}", index),
                width: screen.width_in_pixels as u32,
                height: screen.height_in_pixels as u32,
                is_primary: index == self.screen_num,
            };

            info!(
                "Found display {}: {} ({}x{})",
                display_info.index, display_info.name, display_info.width, display_info.height
            );

            self.displays.push(display_info);
        }

        if self.displays.is_empty() {
            anyhow::bail!("No displays found");
        }

        info!("Enumerated {} display(s)", self.displays.len());
        Ok(())
    }

    /// Create shared memory segment for capture
    fn create_shm_segment(&mut self, width: u32, height: u32, depth: u8) -> Result<()> {
        // Clean up existing segment first
        self.destroy_shm_segment();

        let bytes_per_pixel = (depth as usize + 7) / 8;
        let size = (width as usize) * (height as usize) * bytes_per_pixel;

        info!("Creating SHM segment: {}x{}, depth={}, size={} bytes", width, height, depth, size);

        // Create shared memory segment using libc
        let shm_id = unsafe {
            libc::shmget(
                libc::IPC_PRIVATE,
                size,
                libc::IPC_CREAT | 0o600,
            )
        };

        if shm_id < 0 {
            anyhow::bail!("Failed to create shared memory segment: {}",
                std::io::Error::last_os_error());
        }

        // Attach shared memory
        let shm_addr = unsafe { libc::shmat(shm_id, std::ptr::null(), 0) };

        if shm_addr == (-1isize) as *mut libc::c_void {
            unsafe { libc::shmctl(shm_id, libc::IPC_RMID, std::ptr::null_mut()) };
            anyhow::bail!("Failed to attach shared memory: {}",
                std::io::Error::last_os_error());
        }

        // Create X11 SHM segment
        let conn = self.connection.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not connected"))?;

        let seg = conn.generate_id()?;

        conn.shm_attach(seg, shm_id as u32, false)
            .context("Failed to attach SHM to X server")?
            .check()
            .context("X server rejected SHM attach")?;

        // Mark segment for deletion when all processes detach
        unsafe { libc::shmctl(shm_id, libc::IPC_RMID, std::ptr::null_mut()) };

        self.shm_seg = Some(seg);
        self.shm_id = Some(shm_id);
        self.shm_addr = Some(shm_addr);
        self.shm_size = size;
        self.capture_width = width;
        self.capture_height = height;
        self.capture_depth = depth;

        debug!("SHM segment created and attached");
        Ok(())
    }

    /// Destroy shared memory segment
    fn destroy_shm_segment(&mut self) {
        // Detach from X server
        if let (Some(conn), Some(seg)) = (self.connection.as_ref(), self.shm_seg) {
            let _ = conn.shm_detach(seg);
        }
        self.shm_seg = None;

        // Detach from process
        if let Some(addr) = self.shm_addr {
            unsafe { libc::shmdt(addr) };
        }
        self.shm_addr = None;
        self.shm_id = None;
        self.shm_size = 0;

        debug!("SHM segment destroyed");
    }

    /// Capture frame using XShmGetImage
    fn capture_with_shm(&mut self) -> Result<CapturedFrame> {
        let conn = self.connection.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not connected"))?;
        let seg = self.shm_seg
            .ok_or_else(|| anyhow::anyhow!("SHM segment not created"))?;
        let shm_addr = self.shm_addr
            .ok_or_else(|| anyhow::anyhow!("SHM not attached"))?;

        let screen = self.get_screen()?;
        let root = screen.root;

        // Capture the screen using SHM
        conn.shm_get_image(
            root,
            0, 0,  // x, y offset
            self.capture_width as u16,
            self.capture_height as u16,
            !0,  // plane_mask (all planes)
            ImageFormat::Z_PIXMAP.into(),
            seg,
            0,  // offset in SHM
        )
        .context("Failed to send ShmGetImage request")?
        .reply()
        .context("ShmGetImage failed")?;

        // Copy data from shared memory
        let data = unsafe {
            std::slice::from_raw_parts(
                shm_addr as *const u8,
                self.shm_size,
            ).to_vec()
        };

        // Calculate timestamp
        let timestamp_us = self.start_time
            .map(|t| t.elapsed().as_micros() as u64)
            .unwrap_or(0);

        self.frame_count += 1;

        let bytes_per_pixel = (self.capture_depth as u32 + 7) / 8;
        let stride = self.capture_width * bytes_per_pixel;

        Ok(CapturedFrame {
            data,
            width: self.capture_width,
            height: self.capture_height,
            timestamp_us,
            stride,
        })
    }

    /// Capture frame using XGetImage (fallback, slower)
    fn capture_with_getimage(&mut self) -> Result<CapturedFrame> {
        let conn = self.connection.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Not connected"))?;

        let screen = self.get_screen()?;
        let root = screen.root;

        // Get image data
        let reply = conn.get_image(
            ImageFormat::Z_PIXMAP,
            root,
            0, 0,
            self.capture_width as u16,
            self.capture_height as u16,
            !0,  // plane_mask
        )
        .context("Failed to send GetImage request")?
        .reply()
        .context("GetImage failed")?;

        let data = reply.data;

        // Calculate timestamp
        let timestamp_us = self.start_time
            .map(|t| t.elapsed().as_micros() as u64)
            .unwrap_or(0);

        self.frame_count += 1;

        let bytes_per_pixel = (self.capture_depth as u32 + 7) / 8;
        let stride = self.capture_width * bytes_per_pixel;

        Ok(CapturedFrame {
            data,
            width: self.capture_width,
            height: self.capture_height,
            timestamp_us,
            stride,
        })
    }

    /// Initialize capture for the selected display
    fn init_capture(&mut self, display_index: usize) -> Result<()> {
        let display = self.displays.get(display_index)
            .ok_or_else(|| anyhow::anyhow!("Display {} not found", display_index))?
            .clone();

        // Get screen depth
        let screen = self.get_screen()?;
        let depth = screen.root_depth;

        // Create SHM segment if available
        if self.shm_available {
            self.create_shm_segment(display.width, display.height, depth)?;
        } else {
            // Just store dimensions for XGetImage fallback
            self.capture_width = display.width;
            self.capture_height = display.height;
            self.capture_depth = depth;
        }

        info!(
            "Capture initialized for display {}: {}x{}, depth={}",
            display_index, display.width, display.height, depth
        );

        Ok(())
    }
}

impl CaptureSource for X11Capture {
    fn init(&mut self) -> Result<()> {
        if self.initialized {
            return Ok(());
        }

        info!("Initializing X11 capture");

        // Connect to X server
        self.connect()?;

        // Check for SHM extension
        self.check_shm_extension()?;

        // Enumerate displays
        self.enumerate_displays()?;

        // Select primary display by default
        if !self.displays.is_empty() {
            self.selected_display = Some(0);
            self.init_capture(0)?;
        }

        self.start_time = Some(Instant::now());
        self.initialized = true;
        info!("X11 capture initialized");

        Ok(())
    }

    fn capture_frame(&mut self) -> Result<CapturedFrame> {
        if !self.initialized {
            anyhow::bail!("Capture not initialized");
        }

        if self.shm_available && self.shm_seg.is_some() {
            self.capture_with_shm()
        } else {
            self.capture_with_getimage()
        }
    }

    fn list_displays(&self) -> Result<Vec<DisplayInfo>> {
        Ok(self.displays.clone())
    }

    fn select_display(&mut self, index: usize) -> Result<()> {
        if index >= self.displays.len() {
            anyhow::bail!("Display index {} out of range (have {} displays)",
                index, self.displays.len());
        }

        if self.selected_display == Some(index) {
            return Ok(()); // Already selected
        }

        info!("Selecting display {}: {}", index, self.displays[index].name);

        // Reinitialize capture for new display
        self.init_capture(index)?;

        self.selected_display = Some(index);
        Ok(())
    }

    fn current_display(&self) -> Option<&DisplayInfo> {
        self.selected_display.and_then(|i| self.displays.get(i))
    }

    fn shutdown(&mut self) -> Result<()> {
        if !self.initialized {
            return Ok(());
        }

        info!("Shutting down X11 capture");

        // Destroy SHM segment
        self.destroy_shm_segment();

        // Connection will be dropped automatically
        self.connection = None;

        self.initialized = false;
        self.frame_count = 0;
        self.start_time = None;

        info!("X11 capture shutdown complete");
        Ok(())
    }
}

impl Drop for X11Capture {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_x11_capture_creation() {
        let capture = X11Capture::new();
        assert!(capture.is_ok());

        let capture = capture.unwrap();
        assert!(!capture.initialized);
        assert!(capture.displays.is_empty());
        assert!(capture.selected_display.is_none());
        assert!(!capture.shm_available);
    }

    // Note: Full integration tests require running on Linux with X11
    // These would be marked #[ignore] for CI environments without display
}
