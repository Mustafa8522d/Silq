<div align="center">

<p>
  <a href="README.md">English</a>
  &middot;
  <a href="README.ar.md">العربية</a>
  &middot;
  <strong>Deutsch</strong>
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
  <strong>Ein nativer Bildschirmrekorder und Motion-Studio für Windows, entwickelt mit Rust und wgpu.</strong><br />
  Nimm 60fps-Videos auf, nutze analytischen Feder-Auto-Zoom und exportiere MP4, GitHub-GIFs (&lt; 10 MB) oder WebP vollständig lokal.
</p>

<p>
  <a href="https://github.com/Mustafa8522d/Silq/releases/latest/download/Silq-Setup-x64.exe">
    <img src="docs/media/download-windows.svg" alt="Für Windows herunterladen (4,2 MB Installer)" height="46" />
  </a>
</p>

<p>
  Kostenlos &amp; Open Source (MIT) &middot; Natives Windows 10/11 x64 &middot; 4,2 MB Installer<br />
  <a href="https://github.com/Mustafa8522d/Silq/releases/latest/download/Silq-Portable-x64.zip">Portable ZIP (5,8 MB)</a>
  &middot;
  <a href="https://github.com/Mustafa8522d/Silq/releases/latest">Versionshinweise &amp; Prüfsummen</a>
  &middot;
  <a href="#install">Einrichtungsanleitung</a>
</p>

</div>

> **Der Installer ist noch nicht digital signiert und löst beim ersten Start Windows SmartScreen aus.** Lass den Windows-Schutz aktiviert, überprüfe den Download anhand von [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/latest/download/SHA256SUMS.txt) oder [baue direkt aus dem Quellcode](#build-from-source).

---

![Silq-Demo mit Feder-Auto-Zoom und Vektor-Cursor unter Windows, exportiert mit dem GitHub-GIF-Preset](docs/media/silq-demo.gif)

Unter Windows aufgenommen und direkt mit Silqs GitHub-GIF-Preset exportiert (5,9 MB, 15s).

<details>
<summary>Studio-Screenshots (Editor, Aufnahmeleiste, Exportdialog)</summary>

![Silq Studio-Editor mit Auto-Zoom-Segmenten, Tastenkürzel-HUD, Klick-Wellen und Bewegungsinspektor](docs/media/studio-editor.png)

<p align="center">
  <img src="docs/media/capture-bar.png" width="49%" alt="Silq Aufnahmeleiste mit Multi-Monitor-DPI-Anzeige, Audio-Schaltern und Ctrl+Shift+R" />
  <img src="docs/media/export-modal.png" width="49%" alt="Silq Exportdialog mit NVENC-Anzeige, MP4-, GitHub-GIF- und WebP-Presets" />
</p>

</details>

## So funktioniert es

1. **Saubere Frames aufnehmen.** Wähle einen Bildschirm, ein Fenster oder einen physischen Pixelbereich und drücke `Ctrl+Shift+R`. Silq nutzt Windows Graphics Capture und blendet die eigene Aufnahme-HUD sowie den `3 · 2 · 1`-Countdown im Videostream komplett aus.
2. **Bewegung aus echten Eingaben erzeugen.** Low-Level-Maus- und Tastenkürzel-Hooks erfassen Klicks, Ziehbewegungen, Pausen und Tastenkombinationen (niemals normalen Text oder Passwörter), um analytische Feder-Auto-Zooms und Tastenkürzel-Einblendungen zu platzieren.
3. **Bearbeiten mit 60fps-GPU-Vorschau.** Kürze Pausen, passe Zoomtiefe, Federkurve (`Snappy`, `Silky`, `Bouncy`), Bewegungsunschärfe, Hintergrund, Cursorgröße und Klick-Foley in einer WebGL2-Vorschau an, die dem Offline-`wgpu`-Shader exakt entspricht.
4. **Lokal exportieren oder direkt einfügen.** Exportiere 60fps-MP4 (bis 4K über NVENC, AMF oder QSV), `< 10 MB` GitHub-README-GIFs oder animiertes WebP und kopiere die Datei direkt in die Windows-Zwischenablage (`CF_HDROP`) zum Einfügen per `Ctrl+V` in Discord, Slack, Chrome, X oder GitHub.

## Funktionsumfang

| Bereich | Details |
| :--- | :--- |
| **Dateigröße** | `16,1 MB` eigenständige `silq.exe` (Rust + Tauri v2, thin LTO, stripped); `5,8 MB` Portable-ZIP, `4,2 MB` NSIS-`.exe`, `5,9 MB` `.msi`. |
| **Rendering** | Einheitlicher `wgpu`-WGSL-Exporter (`composite.wgsl`) und 60fps-WebGL2-Vorschau (`composite.frag.glsl`) mit gemeinsamem 256-Byte-Uniform-Layout und automatischer NVENC-/AMF-/QSV-Erkennung. |
| **Bewegung** | Analytische 240-Hz-Federn in geschlossener Form, 200 ms Auto-Zoom-Vorausschau, 1-Euro- + Catmull-Rom-Vektorcursor und 11-Tap-Bewegungsunschärfe (gesperrt unter `0,75 px`, damit statischer Text gestochen scharf bleibt). |
| **Audio** | 48-kHz-Rust-PCM-Klick-Foley (`Tactile`, `Sharp`, `Deep` oder eigene WAV-Datei), optionaler Zoom-Whoosh sowie synchronisierte WASAPI-System- und Mikrofonaufnahme. |
| **Export** | 60fps-MP4 (Quelle, 1080p, 4K), adaptives Two-Pass-GitHub-GIF (`< 10 MB`), animiertes WebP und native Windows-`CF_HDROP`-Zwischenablage. |
| **Datenschutz & Sprachen** | 100 % lokale Verarbeitung, keine Wasserzeichen, keine Telemetrie, MIT-Lizenz, UI in 6 Sprachen (Englisch, Arabisch, Deutsch, Französisch, Chinesisch und Hindi). Siehe [SECURITY.md](SECURITY.md). |

<a id="install"></a>
## Installation

Erfordert **Windows 10 (2004+) oder Windows 11 (x64)**.

### Direkte Downloads (v0.1.2)

| Paket | Größe | Direkter Download |
| :--- | :--- | :--- |
| **Windows Installer (NSIS `.exe`)** | `4,2 MB` | [`Silq_0.1.2_x64-setup.exe`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.2/Silq_0.1.2_x64-setup.exe) |
| **Portable ZIP (ohne Installation)** | `5,8 MB` | [`silq-v0.1.2-windows-x64-portable.zip`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.2/silq-v0.1.2-windows-x64-portable.zip) |
| **Windows Installer (`.msi`)** | `5,9 MB` | [`Silq_0.1.2_x64_en-US.msi`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.2/Silq_0.1.2_x64_en-US.msi) |
| **SHA-256-Prüfsummen** | `463 B` | [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.2/SHA256SUMS.txt) |

**Erster Start:**
1. Führe den Installer aus (oder entpacke das Portable-ZIP und starte `silq.exe`).
2. Falls FFmpeg noch nicht installiert ist, klicke in Silq auf **FFmpeg automatisch installieren** (wird lokal unter `%LOCALAPPDATA%\Silq\bin` abgelegt) oder führe `winget install Gyan.FFmpeg` aus.

<a id="build-from-source"></a>
### Aus dem Quellcode bauen

Erfordert **Windows 10 (2004+) / 11**, **Rust (stable, `x86_64-pc-windows-msvc`)**, **Node.js 20+** und **FFmpeg** im `PATH`.

```powershell
git clone https://github.com/Mustafa8522d/Silq.git
cd Silq
npm install

# Typecheck, Frontend-Build, warnungsfreier Rust-Check und Rust-Tests (39 Tests)
npx tsc --noEmit
npm run build
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml

# Entwicklungsmodus (Hot-Reload-UI + Rust-Backend)
npm run tauri dev

# Release-Binary (LTO + stripped -> src-tauri/target/release/silq.exe)
npm run tauri build -- --no-bundle
```

## Architektur

- **WGC-VFR-zu-60fps-CFR-Pacer:** Windows Graphics Capture (`Direct3D11CaptureFramePool::CreateFreeThreaded`) sendet bei statischem Bild keine Frames. Silq verankert einen gemeinsamen Zeitursprung `t0` am ersten echten Frame und speist einen konstanten 60fps-Strom in FFmpeg, sodass `raw.mp4` auch bei langen Pausen synchron zu `events.json` bleibt.
- **Per-Monitor-DPI-Parität (`DWMWA_EXTENDED_FRAME_BOUNDS`):** Sowohl der Capture-Thread als auch der sperrfreie `WH_MOUSE_LL`/`WH_KEYBOARD_LL`-Hook-Thread laufen mit `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`. Fensterrahmen schließen unsichtbare 7-px-DWM-Schatten aus, und Bereichsausschnitte rechnen exakt in physischen Desktop-Pixeln (100 % bis 200 % DPI, Multi-Monitor).
- **Aufnahme-ausgeschlossene UI (`WDA_EXCLUDEFROMCAPTURE`):** Aufnahme-HUD, Bereichsauswahl und Klick-durchlässiger `3 · 2 · 1`-Countdown setzen `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` und bleiben so nur für dich sichtbar.
- **WGSL- und WebGL2-`std140`-Parität:** `src-tauri/src/render/shaders/composite.wgsl` und `src/webgl/composite.frag.glsl` teilen ein identisches 256-Byte-`CompositorUniforms`-Layout (`video_uv -> scene_uv -> screen_uv`, zweistufige SDF-Schatten, IGN-Dithering, 4x4-Supersampling-Vektorcursor und geschwindigkeitsabhängige Bewegungsunschärfe).
- **Windows-`CF_HDROP`-Pfadnormalisierung:** Exportpfade werden kanonisiert und vor dem Schreiben der UTF-16LE-`DROPFILES`-Struktur von Rusts `\\?\`-Präfix befreit, damit `Ctrl+V` in Discord, Slack, Chrome, X und GitHub zuverlässig funktioniert.

## Tastenkürzel

| Tastenkürzel | Aktion |
| :--- | :--- |
| `Ctrl+Shift+R` | Aufnahme systemweit starten / stoppen |
| `Esc` | Countdown oder Bereichsauswahl abbrechen |
| `Space` | Vorschau abspielen / pausieren |
| `←` / `→` (`Shift`) | `0,1s` schrittweise bewegen (oder `1` Frame mit `Shift`) |
| `I` / `O` | Schnitt-In / Schnitt-Out am Abspielkopf setzen |
| `Tab halten` | Rohaufnahme mit Silq-Komposition vergleichen |
| `D` | Diagnose-Overlay für Zoom- und Cursor-Ausrichtung umschalten |
| `Delete` / `Backspace` | Ausgewähltes Zoom-Segment löschen |
| `Ctrl+E` | Exportdialog öffnen |

## Einschränkungen

- **Nur Windows x64:** Aufnahme, DPI-Skalierung, System-Audio-Loopback und `WDA_EXCLUDEFROMCAPTURE` nutzen Win32-/WinRT-APIs (Windows 10 2004+ und Windows 11). macOS und Linux werden nicht unterstützt.
- **Unsignierte Binaries:** Vorgefertigte Installer und `silq.exe` sind noch nicht signiert; Windows SmartScreen warnt beim ersten Start. Prüfe die `SHA256SUMS.txt` oder baue selbst aus dem Quellcode.
- **FFmpeg-Abhängigkeit:** Aufnahme und Export benötigen `ffmpeg` und `ffprobe` (im `PATH` oder über Silqs automatische Einrichtung).
- **Vorher/Nachher-Demo-Skript:** Um Rohaufnahme und Export nebeneinander als MP4 und `< 9,5 MB` GIF zusammenzusetzen, führe `.\scripts\make-before-after.ps1 -RawPath raw.mp4 -SilqPath export.mp4 -OutDir docs\media` aus.

## Entwicklung

Die CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) führt TypeScript-Prüfung, Vite-Produktionsbuild, `cargo check` mit `-D warnings` und alle 39 Rust-Unit- und End-to-End-Tests auf `windows-latest` aus. Siehe [CONTRIBUTING.md](CONTRIBUTING.md), [CHANGELOG.md](CHANGELOG.md) und [SECURITY.md](SECURITY.md).

## Lizenz

MIT. Siehe [LICENSE](LICENSE).
