# Troubleshooting

## Recording does not start

- Ensure `ffmpeg` is installed and available on `PATH`.
- On Linux, verify you are running X11 (Wayland is not supported).
- Check logs by running with `RUST_LOG=devcam=debug`.

## Clip save fails or produces empty output

- Confirm `ffmpeg` is installed and accessible.
- Verify disk space in the buffer and clips directories.
- Ensure the buffer has completed segments (wait at least one segment duration).

## High CPU usage

- Lower `quality` (e.g., `medium` or `low`).
- Reduce `target_fps` to 30.
- Increase `segment_duration_secs` to reduce rotation overhead.

## Hotkeys not working

- Another application may be using `Ctrl+Alt+5/6/7`.
- Some desktop environments require accessibility permissions for global hotkeys.
- Try restarting DevCam after closing conflicting apps.

## No tray icon

- Verify the system tray is available in your desktop environment.
- On Linux, ensure `libayatana-appindicator` or equivalent tray support is installed.

## Clips folder does not open

- Ensure the configured `clips_directory` exists and is writable.
- Verify your file manager is installed and associated with folders.
