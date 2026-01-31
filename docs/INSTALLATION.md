# Installation

## Prebuilt binaries

If you publish releases, download the latest archive for your platform from the repository’s Releases page and extract it. The Linux archive includes an `install.sh` helper that installs to `/opt/devcam` and creates a `/usr/local/bin/devcam` symlink.

## Runtime dependencies

DevCam relies on the `ffmpeg` and `ffprobe` executables at runtime for:

- Encoding segment files
- Stitching clips
- Generating thumbnails and probing clip duration

Ensure both are available on `PATH`.

## Build from source

### Prerequisites

- Rust toolchain (edition 2021)
- FFmpeg executables (`ffmpeg`, `ffprobe`) in `PATH`
- Linux build dependencies (X11 + tray UI):

```bash
# Ubuntu/Debian
sudo apt install libx11-dev libxrandr-dev libxcb1-dev \
  libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libgtk-3-dev libayatana-appindicator3-dev

# Fedora
sudo dnf install libX11-devel libXrandr-devel libxcb-devel \
  gtk3-devel libappindicator-gtk3-devel
```

### Build

```bash
# Debug build
cargo build

# Release build
cargo build --release
```

### Test

```bash
cargo test
```

## Platform build scripts

The `scripts/` directory provides convenience wrappers for packaging:

- Linux: `./scripts/build-linux.sh --release --package`
- Windows (PowerShell): `./scripts/build-windows.ps1 -Release -Package`

These scripts also run tests and produce a distributable archive under `dist/`.
