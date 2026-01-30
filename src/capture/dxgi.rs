//! Windows DXGI Desktop Duplication capture
//!
//! Uses the DXGI Desktop Duplication API to capture the screen
//! with hardware acceleration. This provides efficient, low-overhead
//! screen capture on Windows 8 and later.
//!
//! # Architecture
//!
//! ```text
//! D3D11Device → DXGIDevice → DXGIAdapter → DXGIOutput → OutputDuplication
//!                                                              ↓
//!                                              AcquireNextFrame (GPU texture)
//!                                                              ↓
//!                                              Copy to staging texture (CPU-readable)
//!                                                              ↓
//!                                              Map and read BGRA pixels
//! ```

#![cfg(target_os = "windows")]

use anyhow::{Context, Result};
use std::time::Instant;
use tracing::{debug, info, warn};
use windows::{
    core::Interface,
    Win32::Graphics::{
        Direct3D::D3D_DRIVER_TYPE_HARDWARE,
        Direct3D11::{
            D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
            D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
            D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        },
        Dxgi::{
            Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION},
            IDXGIAdapter1, IDXGIDevice, IDXGIOutput, IDXGIOutput1, IDXGIOutputDuplication,
            DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
            DXGI_OUTPUT_DESC,
        },
    },
};

use super::{CapturedFrame, CaptureSource, DisplayInfo};

/// Timeout for acquiring frames in milliseconds
const FRAME_TIMEOUT_MS: u32 = 100;

/// DXGI-based screen capture for Windows
pub struct DxgiCapture {
    // Display information
    displays: Vec<DisplayInfo>,
    selected_display: Option<usize>,
    initialized: bool,

    // Frame tracking
    frame_count: u64,
    start_time: Option<Instant>,

    // D3D11 resources
    device: Option<ID3D11Device>,
    context: Option<ID3D11DeviceContext>,

    // DXGI resources
    output_duplication: Option<IDXGIOutputDuplication>,
    staging_texture: Option<ID3D11Texture2D>,

    // Current output dimensions
    output_width: u32,
    output_height: u32,
    output_rotation: DXGI_MODE_ROTATION,
}

impl DxgiCapture {
    /// Create a new DXGI capture instance
    pub fn new() -> Result<Self> {
        Ok(Self {
            displays: Vec::new(),
            selected_display: None,
            initialized: false,
            frame_count: 0,
            start_time: None,
            device: None,
            context: None,
            output_duplication: None,
            staging_texture: None,
            output_width: 0,
            output_height: 0,
            output_rotation: DXGI_MODE_ROTATION(0),
        })
    }

    /// Create D3D11 device with BGRA support
    fn create_device(&mut self) -> Result<()> {
        info!("Creating D3D11 device");

        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;

        unsafe {
            D3D11CreateDevice(
                None, // Use default adapter
                D3D_DRIVER_TYPE_HARDWARE,
                None, // No software rasterizer
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None, // Default feature levels
                D3D11_SDK_VERSION,
                Some(&mut device),
                None, // Don't need feature level output
                Some(&mut context),
            )
            .context("Failed to create D3D11 device")?;
        }

        self.device = device;
        self.context = context;

        debug!("D3D11 device created successfully");
        Ok(())
    }

    /// Enumerate available displays using DXGI
    fn enumerate_displays(&mut self) -> Result<()> {
        let device = self.device.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Device not created"))?;

        // Get DXGI device from D3D11 device
        let dxgi_device: IDXGIDevice = device.cast()
            .context("Failed to get DXGI device")?;

        // Get adapter
        let adapter: IDXGIAdapter1 = unsafe {
            dxgi_device.GetAdapter()
                .context("Failed to get DXGI adapter")?
                .cast()
                .context("Failed to cast to IDXGIAdapter1")?
        };

        self.displays.clear();
        let mut output_index: u32 = 0;

        loop {
            // Try to enumerate the next output
            let output_result: Result<IDXGIOutput, _> = unsafe {
                adapter.EnumOutputs(output_index)
            };

            match output_result {
                Ok(output) => {
                    // Get output description
                    let desc: DXGI_OUTPUT_DESC = unsafe {
                        output.GetDesc().context("Failed to get output description")?
                    };

                    // Extract display info from description
                    let name = String::from_utf16_lossy(
                        &desc.DeviceName[..desc.DeviceName.iter()
                            .position(|&c| c == 0)
                            .unwrap_or(desc.DeviceName.len())]
                    );

                    let rect = desc.DesktopCoordinates;
                    let width = (rect.right - rect.left) as u32;
                    let height = (rect.bottom - rect.top) as u32;

                    let display_info = DisplayInfo {
                        index: output_index as usize,
                        name: if name.is_empty() {
                            format!("Display {}", output_index + 1)
                        } else {
                            name
                        },
                        width,
                        height,
                        is_primary: output_index == 0, // First output is typically primary
                    };

                    info!(
                        "Found display {}: {} ({}x{})",
                        display_info.index, display_info.name, display_info.width, display_info.height
                    );

                    self.displays.push(display_info);
                    output_index += 1;
                }
                Err(_) => {
                    // No more outputs
                    break;
                }
            }
        }

        if self.displays.is_empty() {
            anyhow::bail!("No displays found");
        }

        info!("Enumerated {} display(s)", self.displays.len());
        Ok(())
    }

    /// Initialize output duplication for the selected display
    fn init_duplication(&mut self, display_index: usize) -> Result<()> {
        let device = self.device.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Device not created"))?;

        // Get DXGI device from D3D11 device
        let dxgi_device: IDXGIDevice = device.cast()
            .context("Failed to get DXGI device")?;

        // Get adapter
        let adapter: IDXGIAdapter1 = unsafe {
            dxgi_device.GetAdapter()
                .context("Failed to get DXGI adapter")?
                .cast()
                .context("Failed to cast to IDXGIAdapter1")?
        };

        // Get the output for the selected display
        let output: IDXGIOutput = unsafe {
            adapter.EnumOutputs(display_index as u32)
                .context("Failed to get output for display")?
        };

        // Cast to IDXGIOutput1 for DuplicateOutput
        let output1: IDXGIOutput1 = output.cast()
            .context("Failed to cast to IDXGIOutput1 - Desktop Duplication requires Windows 8+")?;

        // Get output description for dimensions
        let desc: DXGI_OUTPUT_DESC = unsafe {
            output1.GetDesc().context("Failed to get output description")?
        };

        let rect = desc.DesktopCoordinates;
        self.output_width = (rect.right - rect.left) as u32;
        self.output_height = (rect.bottom - rect.top) as u32;
        self.output_rotation = desc.Rotation;

        info!(
            "Output dimensions: {}x{}, rotation: {:?}",
            self.output_width, self.output_height, self.output_rotation.0
        );

        // Create output duplication
        let duplication: IDXGIOutputDuplication = unsafe {
            output1.DuplicateOutput(device)
                .context("Failed to create output duplication - ensure no other app is capturing")?
        };

        self.output_duplication = Some(duplication);

        // Create staging texture for CPU access
        self.create_staging_texture()?;

        info!("Output duplication initialized for display {}", display_index);
        Ok(())
    }

    /// Create a staging texture for reading frame data
    fn create_staging_texture(&mut self) -> Result<()> {
        let device = self.device.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Device not created"))?;

        let texture_desc = D3D11_TEXTURE2D_DESC {
            Width: self.output_width,
            Height: self.output_height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };

        let mut staging_texture: Option<ID3D11Texture2D> = None;

        unsafe {
            device.CreateTexture2D(&texture_desc, None, Some(&mut staging_texture))
                .context("Failed to create staging texture")?;
        }

        self.staging_texture = staging_texture;
        debug!("Created staging texture {}x{}", self.output_width, self.output_height);
        Ok(())
    }

    /// Release output duplication resources
    fn release_duplication(&mut self) {
        // Release in reverse order of creation
        self.staging_texture = None;
        self.output_duplication = None;
        debug!("Released output duplication resources");
    }

    /// Acquire and process a frame from Desktop Duplication
    fn acquire_frame(&mut self) -> Result<CapturedFrame> {
        let duplication = self.output_duplication.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Output duplication not initialized"))?;
        let context = self.context.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Device context not available"))?;
        let staging = self.staging_texture.as_ref()
            .ok_or_else(|| anyhow::anyhow!("Staging texture not created"))?;

        let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut desktop_resource = None;

        // Try to acquire the next frame
        let result = unsafe {
            duplication.AcquireNextFrame(
                FRAME_TIMEOUT_MS,
                &mut frame_info,
                &mut desktop_resource,
            )
        };

        match result {
            Ok(()) => {}
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                // No new frame available - return empty frame or last frame
                // For continuous capture, we might want to return the last frame
                anyhow::bail!("Frame timeout - no new frame available");
            }
            Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST => {
                // Need to reinitialize duplication
                warn!("Desktop duplication access lost - reinitializing");
                return Err(anyhow::anyhow!("Access lost - need reinit"));
            }
            Err(e) => {
                return Err(anyhow::anyhow!("Failed to acquire frame: {:?}", e));
            }
        }

        let resource = desktop_resource
            .ok_or_else(|| anyhow::anyhow!("No desktop resource returned"))?;

        // Get the texture from the resource
        let frame_texture: ID3D11Texture2D = resource.cast()
            .context("Failed to cast resource to texture")?;

        // Copy frame texture to staging texture
        unsafe {
            context.CopyResource(staging, &frame_texture);
        }

        // Map staging texture to read pixels
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .context("Failed to map staging texture")?;
        }

        // Copy pixel data
        let row_pitch = mapped.RowPitch as usize;
        let height = self.output_height as usize;
        let width = self.output_width as usize;
        let expected_stride = width * 4;

        let mut data = Vec::with_capacity(height * expected_stride);

        unsafe {
            let src = mapped.pData as *const u8;
            for row in 0..height {
                let row_start = src.add(row * row_pitch);
                let row_slice = std::slice::from_raw_parts(row_start, expected_stride);
                data.extend_from_slice(row_slice);
            }
        }

        // Unmap staging texture
        unsafe {
            context.Unmap(staging, 0);
        }

        // Release the acquired frame
        unsafe {
            let _ = duplication.ReleaseFrame();
        }

        // Calculate timestamp
        let timestamp_us = self.start_time
            .map(|t| t.elapsed().as_micros() as u64)
            .unwrap_or(0);

        self.frame_count += 1;

        Ok(CapturedFrame {
            data,
            width: self.output_width,
            height: self.output_height,
            timestamp_us,
            stride: expected_stride as u32,
        })
    }
}

impl CaptureSource for DxgiCapture {
    fn init(&mut self) -> Result<()> {
        if self.initialized {
            return Ok(());
        }

        info!("Initializing DXGI capture");

        // Create D3D11 device
        self.create_device()?;

        // Enumerate displays
        self.enumerate_displays()?;

        // Select primary display by default
        if !self.displays.is_empty() {
            self.selected_display = Some(0);
            self.init_duplication(0)?;
        }

        self.start_time = Some(Instant::now());
        self.initialized = true;
        info!("DXGI capture initialized");

        Ok(())
    }

    fn capture_frame(&mut self) -> Result<CapturedFrame> {
        if !self.initialized {
            anyhow::bail!("Capture not initialized");
        }

        self.acquire_frame()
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

        // Release existing duplication
        self.release_duplication();

        // Initialize duplication for new display
        self.init_duplication(index)?;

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

        info!("Shutting down DXGI capture");

        // Release resources in reverse order
        self.release_duplication();
        self.context = None;
        self.device = None;

        self.initialized = false;
        self.frame_count = 0;
        self.start_time = None;

        info!("DXGI capture shutdown complete");
        Ok(())
    }
}

impl Drop for DxgiCapture {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dxgi_capture_creation() {
        let capture = DxgiCapture::new();
        assert!(capture.is_ok());

        let capture = capture.unwrap();
        assert!(!capture.initialized);
        assert!(capture.displays.is_empty());
        assert!(capture.selected_display.is_none());
    }

    // Note: Full integration tests require running on Windows with a display
    // These would be marked #[ignore] for CI environments
}
