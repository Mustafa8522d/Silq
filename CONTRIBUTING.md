# Contributing to Silq

Silq is a Windows-native screen recorder and motion editor built with Rust, `wgpu`, Tauri v2, and React/TypeScript.

## Prerequisites

- **Windows 10 (2004+) or Windows 11** (required for `WDA_EXCLUDEFROMCAPTURE` and free-threaded WGC)
- **Rust** (stable toolchain, MSVC target `x86_64-pc-windows-msvc`)
- **Node.js 20+** (`npm`)
- **FFmpeg** on `PATH` (e.g. `winget install Gyan.FFmpeg`) or installed via Silq's built-in installer

## Local development

```powershell
npm install
npm run tauri dev
```

## Verification before opening a PR

Run all checks locally and keep zero compiler warnings:

```powershell
npx tsc --noEmit
npm run build
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

## Architecture rules

1. **WGSL / WebGL2 shader parity:** Any change to camera transforms, background gradients, SDF window rounding, dual-layer shadows, motion blur, or cursor/ripple math MUST be applied identically to both:
   - `src-tauri/src/render/shaders/composite.wgsl` (offline `wgpu` export)
   - `src/webgl/composite.frag.glsl` (live 60fps WebGL2 preview)
   - Keep the 256-byte `CompositorUniforms` layout (`src-tauri/src/render/uniforms.rs` and `src/webgl/types.ts`) strictly matched.
2. **Zero blocking work inside Win32 input hooks:** `WH_MOUSE_LL` / `WH_KEYBOARD_LL` callbacks in `src-tauri/src/capture/input_hook.rs` must never perform disk I/O or take blocking locks.
3. **Physical pixel coordinates:** Capture, region cropping, and cursor normalization operate in Per-Monitor DPI Aware V2 physical pixels (`DWMWA_EXTENDED_FRAME_BOUNDS` and `MSLLHOOKSTRUCT.pt`).
4. **No console flashes or pipe deadlocks:** Every `ffmpeg` / `ffprobe` spawn must set `CREATE_NO_WINDOW` (`0x08000000`) and drain `stderr` continuously on a dedicated thread.

## Pull requests

- Keep PRs focused on a single bug fix or feature.
- Add or update Rust unit tests when changing capture, motion physics, rendering, or export code.
- State the authorship category in the PR description (**Human-authored**, **Hybrid**, or **Autonomous agent-authored**) along with what you verified directly on Windows. The submitting human is responsible for reviewing every changed line.
