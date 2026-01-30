//! DevCam - Cross-platform developer body camera
//!
//! Entry point for the DevCam application.

use anyhow::Result;
use tracing::info;

mod capture;
mod core;
mod encode;
mod platform;
mod ui;
mod util;

use core::recording_manager::RecordingManager;
use core::settings::Settings;
use util::logger;

fn main() -> Result<()> {
    // Initialize logging
    logger::init()?;

    info!("DevCam starting...");

    // Load settings
    let settings = Settings::load()?;
    info!("Settings loaded from {:?}", settings.config_path());

    // Initialize the recording manager
    let _recording_manager = RecordingManager::new(settings.clone())?;

    // Run the UI (blocks until quit)
    ui::run(settings)?;

    info!("DevCam shutting down...");
    Ok(())
}
