# Operations Runbook

This runbook is intended for operators deploying or supporting DevCam on desktops.

## Start/stop

- **Start**: launch `devcam` (or start via OS login auto-start).
- **Stop**: use the tray menu → Quit.
- **Pause/Resume**: tray menu or UI controls.

## Hotkeys

- `Ctrl+Alt+5` → Save last 5 minutes
- `Ctrl+Alt+6` → Save last 10 minutes
- `Ctrl+Alt+7` → Save last 15 minutes

## Tray menu

The tray menu provides:

- Save last 5/10/15 minutes
- Start/Stop recording
- Pause/Resume
- Preferences
- Open clips folder
- Quit

Tray icon color indicates state: idle (gray), recording (green), paused (yellow), degraded (orange), error (red).

## Data locations

See [Configuration](CONFIGURATION.md) for default paths. Key locations:

- **Buffer segments**: `buffer/segment_00000.mp4`, `segment_00001.mp4`, ...
- **Clips**: `DevCam_YYYYMMDD_HHMMSS_{N}min.mp4`
- **Config**: `config.toml`

## Disk usage and retention

- Buffer retention is controlled by `max_segments` and `segment_duration_secs`.
- Exported clips are not automatically deleted; implement your own retention policy if needed.

## Autostart

- Windows: registry entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
- Linux: XDG autostart file `~/.config/autostart/devcam.desktop`

## Logs

Logging is emitted to stdout/stderr. Use `RUST_LOG` to control verbosity.

## Upgrade

1. Stop DevCam.
2. Replace the binary with the new version.
3. Restart DevCam.

Configuration files and clips are preserved across upgrades.

## Uninstall

- Remove the installed binary (and `/opt/devcam` if installed via `install.sh`).
- Delete the config, buffer, cache, and clips directories if you want to remove data.
