//! Build script for DevCam
//!
//! Handles platform-specific build configuration.

fn main() {
    // Platform-specific configuration
    #[cfg(target_os = "windows")]
    {
        // Windows-specific build configuration
        println!("cargo:rustc-link-lib=user32");
        println!("cargo:rustc-link-lib=gdi32");
        println!("cargo:rustc-link-lib=d3d11");
        println!("cargo:rustc-link-lib=dxgi");
    }

    #[cfg(target_os = "linux")]
    {
        // Linux-specific build configuration
        // X11 libraries are handled by x11rb crate
        println!("cargo:rustc-link-lib=X11");
        println!("cargo:rustc-link-lib=Xext");
    }

    // FFmpeg libraries (linked dynamically)
    // These are typically found by pkg-config via ffmpeg-next crate

    // Embed icon resources on Windows
    #[cfg(target_os = "windows")]
    {
        // Could use winres crate to embed icon
        // let mut res = winres::WindowsResource::new();
        // res.set_icon("assets/icon.ico");
        // res.compile().unwrap();
    }

    // Rebuild if build.rs changes
    println!("cargo:rerun-if-changed=build.rs");
}
