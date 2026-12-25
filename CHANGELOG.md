# Changelog

All notable changes to Silq are documented here.

## v0.1.2

- Redesigned Capture Home with monitor previews, plain scaling percentages, a single-row audio/countdown/hide control bar, readable recent recordings, and an Open Recordings Folder button.
- Redesigned the Studio Editor, Inspector, and Timeline with higher text contrast, a keyboard shortcuts dialog (`?`), always-labeled timeline tools (`Speed Up Pauses`, `Trim Silence`, `Add Zoom`), labeled `Video` and `Auto-Zoom` tracks, wider trim handles, and a drag-to-refocus zoom hint on the canvas.
- Redesigned the Export dialog with descriptive format cards (`MP4 Video`, `GitHub GIF`, `Animated WebP`), readable export summary, and a native Windows `Choose Folder` dialog.
- Updated translations across English, Arabic, German, French, Simplified Chinese, and Hindi.

## v0.1.1

- Added in-app UI translations for English, Arabic, German, French, Simplified Chinese, and Hindi with a header language switcher saved in `%LOCALAPPDATA%\Silq\defaults.json`.
- Added translated READMEs (`README.ar.md`, `README.de.md`, `README.fr.md`, `README.zh-CN.md`, `README.hi.md`), a direct Windows download button, demo GIF (`docs/media/silq-demo.gif`), and studio screenshots.
- Added `SECURITY.md`, `AGENTS.md`, `CHANGELOG.md`, and `.github/pull_request_template.md`, and expanded `CONTRIBUTING.md`.
- Cleaned internal labels from Rust test report output.

## v0.1.0

- Initial Windows x64 release (NSIS `.exe`, `.msi`, portable `.zip`, and `SHA256SUMS.txt`).
- Free-threaded Windows Graphics Capture (`WGC`) with 60fps CFR pacer, Per-Monitor DPI Aware V2 physical pixel mapping, and `WDA_EXCLUDEFROMCAPTURE` recording chrome.
- Analytical 240 Hz spring auto-zoom with 200 ms look-ahead, dead-air pause speed-up, 1-Euro + Catmull-Rom vector cursor, and shortcut-only Keystroke HUD.
- Unified 256-byte `CompositorUniforms` layout shared between WebGL2 60fps preview (`composite.frag.glsl`) and headless `wgpu` export (`composite.wgsl`) with automatic NVENC / AMF / QSV detection.
- 48 kHz Rust PCM click Foley, WASAPI system + microphone audio capture, built-in FFmpeg setup, `< 10 MB` GitHub README GIF preset, Animated WebP, MP4 up to 4K, and Windows `CF_HDROP` clipboard copy.
