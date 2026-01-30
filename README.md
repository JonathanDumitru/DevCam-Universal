# DevCam

A developer body camera that continuously records your screen with retroactive clip saving. Never lose an important moment again.

## Features

- **Continuous Recording** - 60fps screen capture running silently in the background
- **Rolling Buffer** - Maintains a 15-minute circular buffer of recordings
- **Instant Clip Save** - Press a hotkey to save the last 5, 10, or 15 minutes
- **Low Resource Usage** - Optimized for <5% CPU usage during recording
- **System Tray Integration** - Unobtrusive operation with status indicators
- **Cross-Platform** - Works on Windows and Linux

## Quick Start

### Installation

Download the latest release for your platform from the [Releases](../../releases) page.

**Windows:**
```powershell
# Extract and run
Expand-Archive devcam-windows-x86_64.zip -DestinationPath C:\Program Files\DevCam
```

**Linux:**
```bash
# Extract and install
tar -xzf devcam-linux-x86_64.tar.gz
cd devcam-linux-x86_64
./install.sh
```

### Usage

1. Launch DevCam - it will appear in your system tray
2. Recording starts automatically (configurable)
3. When you need to save a clip, use the hotkeys:
   - `Ctrl+Alt+5` - Save last 5 minutes
   - `Ctrl+Alt+6` - Save last 10 minutes
   - `Ctrl+Alt+7` - Save last 15 minutes
4. Clips are saved to `~/Videos/DevCam/` (configurable)

## Building from Source

### Prerequisites

- Rust 1.70+ (install from [rustup.rs](https://rustup.rs))
- FFmpeg development libraries

**Linux:**
```bash
# Ubuntu/Debian
sudo apt install libx11-dev libxrandr-dev libxcb1-dev \
  libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libgtk-3-dev libayatana-appindicator3-dev ffmpeg

# Fedora
sudo dnf install libX11-devel libXrandr-devel libxcb-devel \
  gtk3-devel libappindicator-gtk3-devel ffmpeg
```

**Windows:**
- Visual Studio Build Tools with C++ workload
- FFmpeg (available via chocolatey: `choco install ffmpeg`)

### Build

```bash
# Debug build
cargo build

# Release build
cargo build --release

# Run tests
cargo test
```

### Build Scripts

Platform-specific build scripts are available in the `scripts/` directory:

```bash
# Linux
./scripts/build-linux.sh --release --package

# Windows (PowerShell)
.\scripts\build-windows.ps1 -Release -Package
```

## Configuration

Settings are stored in platform-specific locations:

| Platform | Config File |
|----------|-------------|
| Windows | `%APPDATA%\DevCam\config.toml` |
| Linux | `~/.config/devcam/config.toml` |

### Example Configuration

```toml
# Directory to save clips
clips_directory = "/home/user/Videos/DevCam"

# Quality preset: low, medium, high, ultra
quality = "medium"

# Display to record (0 = primary)
display_index = 0

# Launch at system startup
launch_at_login = false

# Show notifications when clips are saved
notifications_enabled = true

# Pause recording when battery is below 20%
pause_on_low_battery = true

# Start recording automatically on launch
start_recording_on_launch = true

# Number of 60-second segments to keep (15 = 15 minutes)
max_segments = 15

# Target frame rate
target_fps = 60
```

## Architecture

```
devcam/
├── src/
│   ├── main.rs              # Entry point
│   ├── core/                # Core business logic
│   │   ├── buffer_manager   # Circular segment buffer
│   │   ├── recording_manager# Recording orchestration
│   │   ├── clip_exporter    # Segment stitching
│   │   ├── settings         # Configuration management
│   │   └── health_stats     # Health monitoring
│   ├── capture/             # Screen capture
│   │   ├── dxgi.rs          # Windows DXGI
│   │   └── x11.rs           # Linux X11
│   ├── encode/              # Video encoding
│   │   └── ffmpeg.rs        # FFmpeg wrapper
│   ├── ui/                  # User interface
│   │   ├── tray.rs          # System tray
│   │   ├── preferences.rs   # Settings window
│   │   └── onboarding.rs    # First-run wizard
│   └── platform/            # Platform-specific code
│       ├── hotkeys.rs       # Global shortcuts
│       ├── autostart.rs     # Launch at login
│       └── battery.rs       # Power monitoring
└── tests/                   # Integration tests
```

## How It Works

1. **Capture**: Screen frames are captured at 60fps using platform-native APIs (DXGI on Windows, X11 on Linux)

2. **Encode**: Frames are encoded to H.264 using FFmpeg with hardware acceleration when available

3. **Buffer**: Encoded video is written to 60-second segment files in a circular buffer

4. **Save**: When you save a clip, the relevant segments are stitched together using FFmpeg

## Troubleshooting

### Recording doesn't start

- **Linux**: Ensure X11 is running (Wayland has limited support)
- **Windows**: Grant screen recording permission if prompted

### High CPU usage

- Lower the quality preset in preferences
- Reduce the target frame rate to 30fps
- Select a smaller display to record

### Clips are corrupted

- Ensure FFmpeg is installed and in your PATH
- Check available disk space in the buffer directory

### Hotkeys don't work

- Another application may be using the same shortcuts
- Try running DevCam with administrator/root privileges

## License

MIT License - see [LICENSE](LICENSE) for details.

## Contributing

Contributions are welcome! Please read our contributing guidelines before submitting PRs.

1. Fork the repository
2. Create a feature branch
3. Make your changes
4. Run tests: `cargo test`
5. Submit a pull request
