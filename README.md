<div align="center">

# Silq

**Native open-source Screen Studio alternative for Windows — Rust, wgpu, analytical spring auto-zoom, and 60fps GPU export.**

[![Windows 10/11](https://img.shields.io/badge/Windows-10%20%2F%2011-0A1631?style=flat-square&labelColor=050B18&color=1B3A73)](https://github.com/Mustafa8522d/silq/releases/latest)
[![Rust + Tauri v2](https://img.shields.io/badge/Stack-Rust%20%2B%20Tauri%20v2-0A1631?style=flat-square&labelColor=050B18&color=1B3A73)](#under-the-hood)
[![License: MIT](https://img.shields.io/badge/License-MIT-0A1631?style=flat-square&labelColor=050B18&color=1B3A73)](LICENSE)
[![Latest Release](https://img.shields.io/github/v/release/Mustafa8522d/silq?style=flat-square&label=Download&labelColor=050B18&color=244B91)](https://github.com/Mustafa8522d/silq/releases/latest)

</div>

<!--
  Demo media slot:
  1. Stitch a raw capture and its Silq export with:
     .\scripts\make-before-after.ps1 -RawPath raw.mp4 -SilqPath export.mp4 -OutDir docs\media
  2. Drag docs/media/silq-before-after.mp4 into any GitHub issue/PR comment to get a native
     autoplay user-attachments URL and paste it below, or commit docs/media/silq-before-after.gif.
-->

<div align="center">
  <a href="docs/media/silq-before-after.mp4">
    <img src="docs/media/silq-before-after.gif" alt="Silq Before vs After — raw Windows capture on left, Silq auto-zoom, motion blur, and vector cursor on right" width="100%" />
  </a>
  <br />
  <sub>Left: raw Windows capture &nbsp;·&nbsp; Right: Silq auto-zoom, spring camera, velocity motion blur, and vector cursor</sub>
</div>

---

## Why Silq?

| | Silq | Typical Electron / Paid Recorders |
| --- | --- | --- |
| **Binary Size** | **16.0 MB** standalone `silq.exe` (Rust + Tauri v2) | 150–300 MB bundled Chromium runtime |
| **Rendering Engine** | Unified `wgpu` WGSL + WebGL2 60fps zero-IPC preview, auto NVENC / AMF / QSV | CPU canvas or separate preview/export renderers |
| **Motion & Smoothness** | 240 Hz analytical closed-form springs, 200 ms look-ahead auto-zoom, 1-Euro + Catmull-Rom vector cursor, directional + radial velocity motion blur | Keyframed linear/ease curves or raw OS cursor baked into video |
| **Audio & Polish** | Sample-accurate 48 kHz Rust PCM click Foley, optional air zoom whoosh, WASAPI system + microphone sync | External editor required for click Foley or audio sync |
| **Dev-First Export** | Guaranteed `< 10 MB` GitHub README GIF, 60fps MP4 (up to 4K), Animated WebP, native Windows `CF_HDROP` Copy-to-Clipboard | Manual FFmpeg re-encoding for GitHub size caps |
| **Privacy & License** | 100% local, zero watermarks, zero telemetry, **MIT** | Paid subscription, cloud account, or watermarked free tier |

---

## Under the Hood

- **WGC VFR to 60fps CFR Pacer:** Windows Graphics Capture (`Direct3D11CaptureFramePool::CreateFreeThreaded`) is event-driven and stops emitting frames on static screens. Silq latches a shared monotonic origin `t0` on the very first real WGC frame and runs a deterministic 60fps Constant Frame Rate pacer into FFmpeg, keeping `raw.mp4` bit-accurate with `events.json` across long static pauses.
- **Exact `DWMWA_EXTENDED_FRAME_BOUNDS` DPI Parity:** Both the WGC capture thread and the lock-free `WH_MOUSE_LL` / `WH_KEYBOARD_LL` hook thread lock `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`. Window bounds exclude invisible 7 px DWM shadows and region crops map in physical virtual-desktop pixels so clicks, ripples, and zoom pivots stay pixel-accurate across 100%–200% DPI and multi-monitor layouts.
- **Invisible Recording Chrome (`WDA_EXCLUDEFROMCAPTURE`):** The floating recording HUD, multi-monitor region selector, and click-through `3 · 2 · 1` countdown overlay apply `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`, staying visible to the presenter while remaining completely invisible to screen capture.
- **1:1 `WGSL` and `WebGL2 std140` Shader Parity:** The 60fps live preview (`composite.frag.glsl`) and offline headless `wgpu` exporter (`composite.wgsl`) share an identical 256-byte `CompositorUniforms` layout — exact `video_uv -> scene_uv -> screen_uv` camera math, dual-layer analytic SDF shadows, IGN gradient dithering, 4×4 supersampled vector cursors, and an 11-tap directional + radial motion blur gated at `< 0.75 px` so static text stays sharp.
- **Windows `CF_HDROP` Clipboard Normalization:** Exported files are canonicalized and stripped of Rust's verbatim `\\?\` prefix before constructing UTF-16LE `DROPFILES` clipboard payloads, allowing direct `Ctrl+V` file paste into Discord, Slack, Chrome, X, and GitHub without broken path rejections.

---

## Quick Start

### Download (Windows 10 / 11 x64)

1. Grab the installer (`.exe` / `.msi`) or portable `.zip` from the [Latest Release](https://github.com/Mustafa8522d/silq/releases/latest).
2. Launch `Silq`. If FFmpeg is not already installed on your system, click **Install FFmpeg Automatically** once inside Silq (installs privately to `%LOCALAPPDATA%\Silq\bin`).

### Build from Source

Requires **Windows 10 (2004+) / 11**, **Rust (stable)**, **Node.js 20+**, and **FFmpeg** (`winget install Gyan.FFmpeg`).

```powershell
git clone https://github.com/Mustafa8522d/silq.git
cd silq
npm install

# Run typecheck, frontend build, and Rust tests
npx tsc --noEmit
npm run build
cargo test --manifest-path src-tauri/Cargo.toml

# Development mode (hot-reload UI + Rust backend)
npm run tauri dev

# Release binary (LTO + stripped -> src-tauri/target/release/silq.exe)
npm run tauri build -- --no-bundle
```

---

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+R` | Global start / stop recording from anywhere on Windows |
| `Esc` | Abort pre-recording countdown or region selection |
| `Space` | Play / pause studio preview |
| `←` / `→` (`Shift`) | Step `0.1s` (or `1` frame with `Shift`) |
| `I` / `O` | Set trim In / Out at playhead |
| `Hold Tab` | Compare raw capture vs. Silq composite |
| `D` | Toggle zoom & cursor alignment diagnostic overlay |
| `Delete` / `Backspace` | Delete selected zoom segment |
| `Ctrl+E` | Open export dialog |

---

## License

[MIT](LICENSE) — Copyright (c) 2026 Mustafa Hany
