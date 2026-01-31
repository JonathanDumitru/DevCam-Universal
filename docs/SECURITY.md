# Security

## Data handling

- DevCam stores all data locally on disk (buffer segments, clips, config).
- There is no network communication in the current codebase.
- Clips and buffers are not encrypted at rest. Use OS-level disk encryption if required.

## Privacy considerations

- The rolling buffer contains recent screen recordings even before a clip is saved.
- Operators should ensure local storage and access permissions align with organizational policy.

## Dependency surface

- `ffmpeg`/`ffprobe` executables are invoked as subprocesses.
- Platform capture uses native APIs (DXGI on Windows, X11 on Linux).

## Vulnerability reporting

If you find a security issue, use your organization’s standard disclosure process. If this project is hosted on GitHub with Security Advisories enabled, prefer reporting via a private advisory. Otherwise, open an issue marked **security** and avoid sharing sensitive details publicly.
