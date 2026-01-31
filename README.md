# DevCam

DevCam is a cross-platform developer body camera that continuously records your screen with retroactive clip saving. It runs in the background, keeps a rolling buffer of recent video, and lets you save the last 5/10/15 minutes on demand.

## Documentation

Start with the documentation index: `docs/README.md`.

## Features

- Continuous background capture with a rolling buffer (default 15 minutes)
- Hotkeys for instant clip saving (Ctrl+Alt+5/6/7)
- System tray controls and preferences UI
- Windows (DXGI) and Linux (X11) capture paths
- Local-only storage (no network sync)

## Quick Start

### Installation

Download the latest release for your platform from the Releases page.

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

### Runtime dependency

DevCam requires `ffmpeg` and `ffprobe` to be available on `PATH`.

### Usage

1. Launch DevCam (tray icon appears)
2. Recording starts automatically (configurable)
3. Use hotkeys to save clips:
   - `Ctrl+Alt+5` - Save last 5 minutes
   - `Ctrl+Alt+6` - Save last 10 minutes
   - `Ctrl+Alt+7` - Save last 15 minutes
4. Clips are saved to `~/Videos/DevCam/` by default

## Configuration

See `docs/CONFIGURATION.md` for full settings and paths.

## Building from Source

See `docs/INSTALLATION.md` and `docs/DEVELOPMENT.md` for prerequisites, build steps, and scripts.

## Troubleshooting

See `docs/TROUBLESHOOTING.md`.

## Security

See `SECURITY.md` and `docs/SECURITY.md`.

## Contributing

See `CONTRIBUTING.md`.

## License

MIT (see `Cargo.toml`).
