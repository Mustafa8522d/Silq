<div align="center">

<p>
  <strong>English</strong>
  &middot;
  <a href="README.ar.md">العربية</a>
  &middot;
  <a href="README.de.md">Deutsch</a>
  &middot;
  <a href="README.fr.md">Français</a>
  &middot;
  <a href="README.zh-CN.md">简体中文</a>
  &middot;
  <a href="README.hi.md">हिन्दी</a>
</p>

<img src="docs/media/silq-icon.svg" alt="Silq" width="96" height="96" />

<h1>Silq</h1>

<p>
  <strong>A native Windows screen recorder and motion studio built with Rust and wgpu.</strong><br />
  Record 60fps video, apply analytical spring auto-zoom, and export MP4, &lt;10 MB GitHub GIF, or WebP locally.
</p>

<p>
  <a href="https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64-setup.exe">
    <img src="docs/media/download-windows.svg" alt="Download for Windows (4.3 MB installer)" height="46" />
  </a>
</p>

<p>
  Free &amp; open source (MIT) &middot; Native Windows 10/11 x64 &middot; 4.3 MB installer<br />
  <a href="https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/silq-v0.1.0-windows-x64-portable.zip">Portable ZIP (5.9 MB)</a>
  &middot;
  <a href="https://github.com/Mustafa8522d/Silq/releases/tag/v0.1.0">Release notes and checksums</a>
  &middot;
  <a href="#install">Setup guide</a>
</p>

</div>

> **Setup is unsigned and triggers Windows SmartScreen on first launch.** Keep Windows protections enabled, verify the download against [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/SHA256SUMS.txt), or [build from source](#build-from-source).

---

![Silq demo showing spring auto-zoom and vector cursor on Windows, exported with Silq's GitHub GIF preset](docs/media/silq-demo.gif)

Recorded on Windows and exported directly with Silq's GitHub GIF preset (5.9 MB, 15s).

<details>
<summary>Studio screenshots (editor, capture bar, export dialog)</summary>

![Silq studio editor showing spring auto-zoom segments, keystroke HUD, click ripple, and motion inspector](docs/media/studio-editor.png)

<p align="center">
  <img src="docs/media/capture-bar.png" width="49%" alt="Silq capture bar with multi-monitor DPI readout, audio toggles, and Ctrl+Shift+R record button" />
  <img src="docs/media/export-modal.png" width="49%" alt="Silq export dialog with NVENC indicator, MP4, GitHub GIF, and WebP presets" />
</p>

</details>

## How it works

1. **Record clean frames.** Pick a display, window, or physical-pixel region and press `Ctrl+Shift+R`. Silq captures via Windows Graphics Capture while hiding its own recording HUD and `3 · 2 · 1` countdown from the video stream.
2. **Generate motion from real input.** Low-level mouse and shortcut hooks record clicks, drags, pauses, and modifier chords (never raw typed text or passwords) to place analytical spring auto-zoom segments and keystroke HUD callouts.
3. **Edit with 60fps GPU preview.** Trim pauses, adjust zoom depth, spring curve (`Snappy`, `Silky`, `Bouncy`), motion blur, backdrop, cursor scale, and click Foley in a WebGL2 preview that matches the offline `wgpu` shader.
4. **Export locally or paste immediately.** Export 60fps MP4 (up to 4K via NVENC, AMF, or QSV), `< 10 MB` GitHub README GIFs, or Animated WebP, and copy the resulting file straight to the Windows clipboard (`CF_HDROP`) for `Ctrl+V` paste into Discord, Slack, Chrome, X, or GitHub.

## What is included

| Area | Details |
| :--- | :--- |
| **Binary size** | `16.0 MB` standalone `silq.exe` (Rust + Tauri v2, thin LTO, stripped); `5.9 MB` portable ZIP, `4.3 MB` NSIS `.exe`, `6.0 MB` `.msi`. |
| **Rendering** | Unified `wgpu` WGSL (`composite.wgsl`) offline exporter and WebGL2 (`composite.frag.glsl`) 60fps preview sharing one 256-byte uniform layout, with automatic NVENC / AMF / QSV detection. |
| **Motion** | 240 Hz analytical closed-form springs, 200 ms look-ahead auto-zoom, 1-Euro + Catmull-Rom vector cursor, and 11-tap directional + radial velocity motion blur gated below `0.75 px` so static text stays sharp. |
| **Audio** | 48 kHz Rust PCM click Foley (`Tactile`, `Sharp`, `Deep`, or custom WAV), optional zoom whoosh, and WASAPI system + microphone recording sync. |
| **Export** | 60fps MP4 (Source, 1080p, 4K), adaptive two-pass `< 10 MB` GitHub README GIF, Animated WebP, and Windows `CF_HDROP` file clipboard copy. |
| **Privacy & languages** | 100% local processing, zero watermarks, zero telemetry, MIT license, and 6 UI languages (English, Arabic RTL, German, French, Simplified Chinese, Hindi). See [SECURITY.md](SECURITY.md). |

## Install

Requires **Windows 10 (2004+) or Windows 11 (x64)**.

### Direct downloads (v0.1.0)

| Package | Size | Direct download |
| :--- | :--- | :--- |
| **Windows Installer (NSIS `.exe`)** | `4.3 MB` | [`Silq_0.1.0_x64-setup.exe`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64-setup.exe) |
| **Portable ZIP (no install)** | `5.9 MB` | [`silq-v0.1.0-windows-x64-portable.zip`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/silq-v0.1.0-windows-x64-portable.zip) |
| **Windows Installer (`.msi`)** | `6.0 MB` | [`Silq_0.1.0_x64_en-US.msi`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64_en-US.msi) |
| **SHA-256 Checksums** | `288 B` | [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/SHA256SUMS.txt) |

**First launch:**
1. Run the installer (or unzip the portable archive and launch `silq.exe`).
2. If FFmpeg is not already installed on your system, click **Install FFmpeg Automatically** inside Silq (downloads privately to `%LOCALAPPDATA%\Silq\bin`) or run `winget install Gyan.FFmpeg`.

### Build from source

Requires **Windows 10 (2004+) / 11**, **Rust (stable, `x86_64-pc-windows-msvc`)**, **Node.js 20+**, and **FFmpeg** on `PATH`.

```powershell
git clone https://github.com/Mustafa8522d/Silq.git
cd Silq
npm install

# Typecheck, frontend build, zero-warning Rust check, and Rust tests (39 tests)
npx tsc --noEmit
npm run build
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml

# Development mode (hot-reload UI + Rust backend)
npm run tauri dev

# Release binary (LTO + stripped -> src-tauri/target/release/silq.exe)
npm run tauri build -- --no-bundle
```

## Architecture

- **WGC VFR to 60fps CFR pacer:** Windows Graphics Capture (`Direct3D11CaptureFramePool::CreateFreeThreaded`) stops emitting frames on static screens. Silq latches a shared monotonic origin `t0` on the first real WGC frame and paces a 60fps constant-frame-rate stream into FFmpeg, keeping `raw.mp4` aligned with `events.json` across long static pauses.
- **Per-monitor DPI parity (`DWMWA_EXTENDED_FRAME_BOUNDS`):** Both the capture thread and the lock-free `WH_MOUSE_LL` / `WH_KEYBOARD_LL` hook thread run under `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`. Window bounds exclude invisible 7 px DWM shadows and region crops map in physical virtual-desktop pixels across 100% to 200% DPI and multi-monitor layouts.
- **Capture-excluded UI (`WDA_EXCLUDEFROMCAPTURE`):** The floating recording HUD, region selector, and click-through `3 · 2 · 1` countdown apply `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` so they stay visible to you and invisible in the recording.
- **WGSL and WebGL2 `std140` parity:** `src-tauri/src/render/shaders/composite.wgsl` and `src/webgl/composite.frag.glsl` share an identical 256-byte `CompositorUniforms` layout (`video_uv -> scene_uv -> screen_uv` camera math, dual-layer analytic SDF shadows, IGN gradient dithering, 4x4 supersampled vector cursors, and gated velocity motion blur).
- **Windows `CF_HDROP` clipboard normalization:** Exported paths are canonicalized and stripped of Rust's verbatim `\\?\` prefix before building UTF-16LE `DROPFILES` clipboard payloads so `Ctrl+V` file paste works in Discord, Slack, Chrome, X, and GitHub.

## Keyboard shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+Shift+R` | Global start / stop recording from anywhere on Windows |
| `Esc` | Abort pre-recording countdown or region selection |
| `Space` | Play / pause studio preview |
| `←` / `→` (`Shift`) | Step `0.1s` (or `1` frame with `Shift`) |
| `I` / `O` | Set trim In / Out at playhead |
| `Hold Tab` | Compare raw capture vs. Silq composite |
| `D` | Toggle zoom and cursor alignment diagnostic overlay |
| `Delete` / `Backspace` | Delete selected zoom segment |
| `Ctrl+E` | Open export dialog |

## Limitations

- **Windows x64 only:** Capture, DPI scaling, audio loopback, and `WDA_EXCLUDEFROMCAPTURE` rely on Win32 / WinRT APIs (Windows 10 2004+ and Windows 11). macOS and Linux are not supported.
- **Unsigned binaries:** Prebuilt installers and `silq.exe` are not code-signed yet, so Windows SmartScreen may warn on first launch. Verify downloads against `SHA256SUMS.txt` or build from source.
- **FFmpeg dependency:** Recording and export require `ffmpeg` and `ffprobe` (either on `PATH` or installed via Silq's built-in setup).
- **Before/After demo helper:** To stitch a raw recording and its Silq export into a side-by-side MP4 and `< 9.5 MB` GIF, run `.\scripts\make-before-after.ps1 -RawPath raw.mp4 -SilqPath export.mp4 -OutDir docs\media`.

## Development

CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) runs TypeScript typechecking, production Vite build, `cargo check` with `-D warnings`, and the 39 Rust unit and end-to-end tests on `windows-latest`. See [CONTRIBUTING.md](CONTRIBUTING.md), [CHANGELOG.md](CHANGELOG.md), and [SECURITY.md](SECURITY.md).

## License

MIT. See [LICENSE](LICENSE).
