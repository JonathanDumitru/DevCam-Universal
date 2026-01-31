# Configuration

DevCam uses a TOML configuration file stored in platform-specific config directories.

## Config file locations

| Platform | Config file | Buffer directory | Cache directory |
|---|---|---|---|
| Windows | `%APPDATA%\DevCam\config.toml` | `%LOCALAPPDATA%\DevCam\buffer\` | `%LOCALAPPDATA%\DevCam\cache\` |
| Linux | `~/.config/devcam/config.toml` | `~/.local/share/devcam/buffer/` | `~/.cache/devcam/` |

Clips are stored in the user’s Videos directory by default:

- Windows: `%USERPROFILE%\Videos\DevCam\`
- Linux: `~/Videos/DevCam/`

## Settings reference

The following settings are supported by `Settings` in `src/core/settings.rs`.

| Key | Type | Default | Description |
|---|---|---|---|
| `clips_directory` | string (path) | platform default | Directory where exported clips are saved. |
| `quality` | string | `"medium"` | Quality preset (`low`, `medium`, `high`, `ultra`). |
| `display_index` | integer | `0` | Display index to record (0 = primary). |
| `launch_at_login` | bool | `false` | Start DevCam at login. |
| `notifications_enabled` | bool | `true` | Show notifications when clips are saved. |
| `pause_on_low_battery` | bool | `true` | Pause recording when battery < 20%. |
| `start_recording_on_launch` | bool | `true` | Start recording automatically on launch. |
| `max_segments` | integer | `15` | Number of segment files to keep in the rolling buffer. |
| `target_fps` | integer | `60` | Target capture frame rate. |
| `segment_duration_secs` | integer | `60` | Duration of each segment file in seconds. |
| `onboarding_complete` | bool | `false` | Internal UI flag indicating onboarding completion. |

### Derived behavior

- Total buffer duration = `max_segments * segment_duration_secs` (default: 15 * 60 = 900 seconds).
- Segment files are named `segment_00000.mp4`, `segment_00001.mp4`, etc.

## Example config

```toml
# DevCam configuration
clips_directory = "/home/user/Videos/DevCam"
quality = "medium"
display_index = 0
launch_at_login = false
notifications_enabled = true
pause_on_low_battery = true
start_recording_on_launch = true
max_segments = 15
target_fps = 60
segment_duration_secs = 60
```

## Notes

- The default template file is `config/default.toml`.
- `onboarding_complete` is typically managed by the UI and does not need manual editing.
