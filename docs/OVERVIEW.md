# Overview

DevCam is a cross-platform “developer body camera” for your screen. It continuously records in the background, maintains a rolling buffer of recent video, and lets you save retroactive clips (5/10/15 minutes) on demand.

## Audience

- Developers integrating or extending DevCam
- Operators packaging or deploying DevCam internally
- Security and compliance reviewers

## Core concepts

- **Rolling buffer**: A circular set of short segment files stored locally. Old segments are rotated out automatically when the buffer is full.
- **Segment**: A single MP4 file (~60 seconds by default) written to the local buffer directory.
- **Clip export**: A user-triggered operation that stitches recent segments into a single MP4 file in the clips directory.
- **Capture pipeline**: The capture → encode → segment rotation loop that runs continuously while recording.

## Key capabilities

- Continuous capture on Windows (DXGI) and Linux (X11 + MIT-SHM)
- Local-only storage of buffer segments and saved clips
- Global hotkeys (Ctrl+Alt+5/6/7) to save the last 5/10/15 minutes
- Tray-based controls (start/stop, pause/resume, open clips, preferences)
- Configurable quality, buffer size, FPS, and auto-start behavior

## Scope and non-goals

- DevCam currently targets Windows and Linux (X11). Wayland is not supported.
- There is no network or cloud sync in the current codebase.
- Clips and buffers are stored unencrypted on local disk.
- There is no CLI interface; operation is primarily via tray UI and hotkeys.
