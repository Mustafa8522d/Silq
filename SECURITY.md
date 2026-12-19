# Security Policy

Silq is a local-first Windows desktop application that uses Win32 screen capture, low-level input hooks during recording, and FFmpeg for media encoding. This file documents what Silq accesses on your machine and how to report security issues.

## What runs on your machine

- **Zero telemetry:** Silq sends no analytics, crash reports, or recordings over the network.
- **Input hooks (`src-tauri/src/capture/input_hook.rs`):** `WH_MOUSE_LL` and `WH_KEYBOARD_LL` hooks are installed only while a recording session is active and removed (`UnhookWindowsHookEx`) when recording stops. The keyboard hook records only modifier shortcut chords (for the optional Keystroke HUD) and coarse typing-activity timestamps; raw typed text and passwords are never recorded.
- **Optional FFmpeg download (`src-tauri/src/export/ffmpeg_setup.rs`):** The only outbound network request in Silq occurs if you explicitly click **Install FFmpeg Automatically**. It downloads an FFmpeg essentials ZIP from `gyan.dev` (falling back to `BtbN/FFmpeg-Builds` on GitHub Releases) over HTTPS and extracts `ffmpeg.exe` and `ffprobe.exe` into `%LOCALAPPDATA%\Silq\bin`. If you prefer not to use the built-in downloader, install FFmpeg yourself (for example via `winget install Gyan.FFmpeg`).
- **Local storage and clipboard:** Projects and recordings are stored locally. Clicking Copy File places the exported file path on the Windows clipboard (`CF_HDROP`).
- **Release checksums:** Every tagged release built by `.github/workflows/release.yml` includes `SHA256SUMS.txt` covering the `.exe`, `.msi`, and portable `.zip` artifacts.

## Reporting a vulnerability

If you find a security issue (such as unsafe ZIP extraction, command injection in FFmpeg invocation, unintended input logging, or privilege/path handling bugs):

1. Open a private security advisory in the repository's **Security > Advisories** tab on GitHub, if enabled.
2. Otherwise, open a GitHub issue summarizing the area affected without posting sensitive exploit details, and request a private channel.

Include affected file paths, Windows version, and reproduction steps.
