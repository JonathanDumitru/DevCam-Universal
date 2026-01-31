# Architecture

## High-level flow

```text
Capture (DXGI / X11) → Encode (FFmpeg) → Segment Buffer → Clip Export
```

DevCam runs a continuous capture pipeline that writes short MP4 segments into a local circular buffer. When a user saves a clip, DevCam stitches the most recent segments into a single MP4 file in the clips directory.

## Main components

- `core/recording_manager`: Orchestrates recording, state transitions, watchdog, and recovery.
- `core/capture_pipeline`: Capture → encode loop and segment rotation.
- `core/buffer_manager`: Circular buffer of segment files and retention logic.
- `core/clip_exporter`: Stitch segments into final clips via FFmpeg concat.
- `core/health_stats`: Session health metrics (frames, drop rate, errors).
- `capture/`: Platform capture implementations (DXGI on Windows, X11 MIT-SHM on Linux).
- `encode/ffmpeg`: Subprocess-based FFmpeg encoder and concat helper.
- `ui/`: Tray and preferences UI, hotkeys, onboarding.
- `platform/`: Autostart, hotkeys, battery monitoring, paths.

## Concurrency model

- The recording manager runs in an async task and handles commands over a Tokio channel.
- The capture pipeline uses a dedicated thread for the capture → encode loop.
- UI runs on the main thread (egui/eframe).

## Storage layout

- **Buffer segments**: Local data directory (`buffer/segment_00000.mp4`, etc.)
- **Clips**: User videos directory (`DevCam_YYYYMMDD_HHMMSS_{N}min.mp4`)
- **Cache**: Thumbnail cache location defined in `platform/paths.rs`

## Resilience and recovery

- Watchdog timeout: 90 seconds without heartbeat triggers recovery logic.
- Recovery attempts: up to 3 retries with exponential backoff.
- Drop-rate monitoring: if frame drop rate exceeds 5%, the recording state is marked as degraded (quality changes are not automatic).

## Platform specifics

### Windows

- Capture: DXGI
- Autostart: HKCU\Software\Microsoft\Windows\CurrentVersion\Run

### Linux

- Capture: X11 + MIT-SHM (Wayland not supported)
- Autostart: `~/.config/autostart/devcam.desktop`

## External dependencies

- `ffmpeg` for encoding and concatenation
- `ffprobe` for duration probing and thumbnails
