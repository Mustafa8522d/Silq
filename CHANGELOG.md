# Changelog

All notable changes to Silq are documented here.

## Unreleased

- Replaced broken README demo links with a real Silq-exported demo GIF (`docs/media/silq-demo.gif`) and application screenshots (`studio-editor.png`, `capture-bar.png`, `export-modal.png`), and restructured `README.md` with first-screen download links, workflow steps, and limitations.
- Added `SECURITY.md`, `AGENTS.md`, `CHANGELOG.md`, and `.github/pull_request_template.md`, and expanded `CONTRIBUTING.md` with zero-warning and authorship expectations.
- Cleaned internal phase labels from Rust test report output.

## v0.1.0

- Initial Windows x64 release (NSIS `.exe`, `.msi`, portable `.zip`, and `SHA256SUMS.txt`).
- Free-threaded Windows Graphics Capture (`WGC`) with 60fps CFR pacer, Per-Monitor DPI Aware V2 physical pixel mapping, and `WDA_EXCLUDEFROMCAPTURE` recording chrome.
- Analytical 240 Hz spring auto-zoom with 200 ms look-ahead, dead-air pause speed-up, 1-Euro + Catmull-Rom vector cursor, and shortcut-only Keystroke HUD.
- Unified 256-byte `CompositorUniforms` layout shared between WebGL2 60fps preview (`composite.frag.glsl`) and headless `wgpu` export (`composite.wgsl`) with automatic NVENC / AMF / QSV detection.
- 48 kHz Rust PCM click Foley, WASAPI system + microphone audio capture, built-in FFmpeg setup, `< 10 MB` GitHub README GIF preset, Animated WebP, MP4 up to 4K, and Windows `CF_HDROP` clipboard copy.
