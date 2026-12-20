# Changelog

All notable changes to Silq are documented here.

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
