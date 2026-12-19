# AGENTS.md

Instructions for coding agents working on the `Silq` repository.

## Layout

- `src/`: React 19 + TypeScript + Tailwind v4 frontend (`components/`, `store/`, `webgl/`, `audio/`, `api/`, `types/`).
- `src/webgl/composite.frag.glsl` and `src/webgl/types.ts`: Live 60fps WebGL2 preview shader and 256-byte uniform packing.
- `src-tauri/src/capture/`: Free-threaded WGC capture, 60fps CFR pacer, Win32 `WH_MOUSE_LL` / `WH_KEYBOARD_LL` hooks, WASAPI audio, countdown, region selector.
- `src-tauri/src/motion/`: 240 Hz analytical spring physics, auto-zoom generator, dead-air detection, 1-Euro filter, Catmull-Rom spline, timeline evaluator.
- `src-tauri/src/render/`: Headless `wgpu` compositor (`shaders/composite.wgsl`, `uniforms.rs`), vector cursor atlas, keystroke HUD.
- `src-tauri/src/export/`: FFmpeg/FFprobe wrapper, built-in FFmpeg downloader, 48 kHz PCM SFX mixer, MP4/GIF/WebP presets, Windows `CF_HDROP` clipboard copy.
- `src-tauri/src/project/`: Project schema, defaults, and storage.
- `scripts/make-before-after.ps1`: Side-by-side raw vs. Silq MP4 and `< 9.5 MB` GIF stitcher.

## Hard invariants

1. **WGSL / WebGL2 shader parity:** Keep `src-tauri/src/render/shaders/composite.wgsl` and `src/webgl/composite.frag.glsl` matched on camera math, backgrounds, SDF rounding, shadows, motion blur, and cursor/ripple rendering. Keep `CompositorUniforms` strictly 256 bytes in both `src-tauri/src/render/uniforms.rs` and `src/webgl/types.ts`.
2. **Non-blocking Win32 input hooks:** Callbacks in `src-tauri/src/capture/input_hook.rs` must never block or perform disk I/O, and the keyboard hook must never log raw typed text or passwords.
3. **Physical pixel coordinates:** Capture, cropping, and cursor math run under `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` physical virtual-desktop pixels (`DWMWA_EXTENDED_FRAME_BOUNDS`).
4. **No console flashes or pipe deadlocks:** Every `ffmpeg` / `ffprobe` spawn must set `CREATE_NO_WINDOW` (`0x08000000`) and continuously drain `stderr` on a dedicated thread.
5. **Zero compiler warnings:** CI runs `cargo check` with `RUSTFLAGS="-D warnings"`.

## Required verification

Run all four checks from the repository root before finishing:

```powershell
npx tsc --noEmit
npm run build
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```
