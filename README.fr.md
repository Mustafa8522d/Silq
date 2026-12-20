<div align="center">

<p>
  <a href="README.md">English</a>
  &middot;
  <a href="README.ar.md">العربية</a>
  &middot;
  <a href="README.de.md">Deutsch</a>
  &middot;
  <strong>Français</strong>
  &middot;
  <a href="README.zh-CN.md">简体中文</a>
  &middot;
  <a href="README.hi.md">हिन्दी</a>
</p>

<img src="docs/media/silq-icon.svg" alt="Silq" width="96" height="96" />

<h1>Silq</h1>

<p>
  <strong>Un enregistreur d'écran et studio d'animation natif pour Windows, développé en Rust et wgpu.</strong><br />
  Enregistrez en 60fps, appliquez un zoom automatique à ressorts analytiques et exportez en MP4, GIF GitHub (&lt; 10 Mo) ou WebP localement.
</p>

<p>
  <a href="https://github.com/Mustafa8522d/Silq/releases/latest/download/Silq-Setup-x64.exe">
    <img src="docs/media/download-windows.svg" alt="Télécharger pour Windows (installeur 4,3 Mo)" height="46" />
  </a>
</p>

<p>
  Gratuit &amp; open source (MIT) &middot; Natif Windows 10/11 x64 &middot; Installeur 4,3 Mo<br />
  <a href="https://github.com/Mustafa8522d/Silq/releases/latest/download/Silq-Portable-x64.zip">ZIP portable (5,9 Mo)</a>
  &middot;
  <a href="https://github.com/Mustafa8522d/Silq/releases/latest">Notes de version &amp; empreintes</a>
  &middot;
  <a href="#install">Guide d'installation</a>
</p>

</div>

> **L'installeur n'est pas encore signé numériquement et déclenche Windows SmartScreen au premier lancement.** Conservez les protections Windows actives, vérifiez le téléchargement avec [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/latest/download/SHA256SUMS.txt), ou [compilez depuis les sources](#build-from-source).

---

![Démo Silq montrant le zoom automatique à ressort et le curseur vectoriel sous Windows, exportée avec le profil GIF GitHub](docs/media/silq-demo.gif)

Enregistré sous Windows et exporté directement avec le profil GIF GitHub de Silq (5,9 Mo, 15s).

<details>
<summary>Captures du studio (éditeur, barre de capture, fenêtre d'export)</summary>

![Éditeur Silq montrant les segments de zoom automatique, le HUD de raccourcis, les ondes de clic et l'inspecteur de mouvement](docs/media/studio-editor.png)

<p align="center">
  <img src="docs/media/capture-bar.png" width="49%" alt="Barre de capture Silq avec résolution DPI multi-écrans, options audio et bouton Ctrl+Shift+R" />
  <img src="docs/media/export-modal.png" width="49%" alt="Fenêtre d'export Silq avec indicateur NVENC et profils MP4, GIF GitHub et WebP" />
</p>

</details>

## Fonctionnement

1. **Capturez des images propres.** Choisissez un écran, une fenêtre ou une zone en pixels physiques et appuyez sur `Ctrl+Shift+R`. Silq utilise Windows Graphics Capture tout en masquant son propre HUD d'enregistrement et le compte à rebours `3 · 2 · 1` du flux vidéo.
2. **Générez le mouvement à partir d'entrées réelles.** Des hooks souris et raccourcis bas niveau enregistrent clics, glissements, pauses et combinaisons de modificateurs (jamais la saisie texte brute ni les mots de passe) pour placer les zooms automatiques et les badges de raccourcis.
3. **Éditez avec un aperçu GPU 60fps.** Coupez les temps morts, réglez la profondeur de zoom, la courbe de ressort (`Snappy`, `Silky`, `Bouncy`), le flou de mouvement, l'arrière-plan, la taille du curseur et le bruitage des clics dans un aperçu WebGL2 identique au shader `wgpu` hors ligne.
4. **Exportez localement ou collez immédiatement.** Exportez en MP4 60fps (jusqu'en 4K via NVENC, AMF ou QSV), en GIF GitHub `< 10 Mo` ou en WebP animé, puis copiez directement le fichier dans le presse-papiers Windows (`CF_HDROP`) pour le coller par `Ctrl+V` dans Discord, Slack, Chrome, X ou GitHub.

## Ce qui est inclus

| Domaine | Détails |
| :--- | :--- |
| **Taille binaire** | Exécutable autonome `silq.exe` de `16,0 Mo` (Rust + Tauri v2, thin LTO, stripped) ; ZIP portable `5,9 Mo`, installeur NSIS `.exe` `4,3 Mo`, `.msi` `6,0 Mo`. |
| **Rendu** | Exporteur hors ligne `wgpu` WGSL (`composite.wgsl`) et aperçu WebGL2 60fps (`composite.frag.glsl`) partageant une structure uniforme identique de 256 octets, avec détection automatique NVENC / AMF / QSV. |
| **Mouvement** | Ressorts analytiques 240 Hz, anticipation de 200 ms sur le zoom auto, curseur vectoriel 1-Euro + Catmull-Rom, et flou de mouvement directionnel + radial à 11 échantillons désactivé sous `0,75 px` pour préserver la netteté du texte. |
| **Audio** | Bruitage de clic PCM 48 kHz en Rust (`Tactile`, `Sharp`, `Deep` ou WAV personnalisé), souffle de zoom optionnel, et synchronisation audio système + microphone WASAPI. |
| **Export** | MP4 60fps (Source, 1080p, 4K), GIF GitHub adaptatif en deux passes (`< 10 Mo`), WebP animé, et copie fichier native Windows `CF_HDROP`. |
| **Confidentialité & langues** | Traitement 100 % local, aucun filigrane, aucune télémétrie, licence MIT, interface en 6 langues (anglais, arabe, allemand, français, chinois et hindi). Voir [SECURITY.md](SECURITY.md). |

<a id="install"></a>
## Installation

Nécessite **Windows 10 (2004+) ou Windows 11 (x64)**.

### Téléchargements directs (v0.1.1)

| Paquet | Taille | Lien direct |
| :--- | :--- | :--- |
| **Installeur Windows (NSIS `.exe`)** | `4,3 Mo` | [`Silq_0.1.1_x64-setup.exe`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.1/Silq_0.1.1_x64-setup.exe) |
| **ZIP portable (sans installation)** | `5,9 Mo` | [`silq-v0.1.1-windows-x64-portable.zip`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.1/silq-v0.1.1-windows-x64-portable.zip) |
| **Installeur Windows (`.msi`)** | `6,0 Mo` | [`Silq_0.1.1_x64_en-US.msi`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.1/Silq_0.1.1_x64_en-US.msi) |
| **Empreintes SHA-256** | `463 o` | [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.1/SHA256SUMS.txt) |

**Premier lancement :**
1. Lancez l'installeur (ou décompressez l'archive portable et exécutez `silq.exe`).
2. Si FFmpeg n'est pas encore installé, cliquez sur **Installer FFmpeg automatiquement** dans Silq (installé dans `%LOCALAPPDATA%\Silq\bin`) ou exécutez `winget install Gyan.FFmpeg`.

<a id="build-from-source"></a>
### Compiler depuis les sources

Nécessite **Windows 10 (2004+) / 11**, **Rust (stable, `x86_64-pc-windows-msvc`)**, **Node.js 20+** et **FFmpeg** dans le `PATH`.

```powershell
git clone https://github.com/Mustafa8522d/Silq.git
cd Silq
npm install

# Vérification TypeScript, build frontend, Rust sans avertissements et tests Rust (39 tests)
npx tsc --noEmit
npm run build
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml

# Mode développement (UI hot-reload + backend Rust)
npm run tauri dev

# Binaire Release (LTO + stripped -> src-tauri/target/release/silq.exe)
npm run tauri build -- --no-bundle
```

## Architecture

- **Cadenceur WGC VFR vers 60fps CFR :** Windows Graphics Capture (`Direct3D11CaptureFramePool::CreateFreeThreaded`) cesse d'émettre des trames sur un écran fixe. Silq verrouille une origine monotone partagée `t0` sur la première vraie image WGC et cadence un flux constant à 60fps vers FFmpeg, maintenant `raw.mp4` synchronisé avec `events.json` même durant les longues pauses.
- **Parité DPI par écran (`DWMWA_EXTENDED_FRAME_BOUNDS`) :** Le thread de capture et le thread sans blocage des hooks `WH_MOUSE_LL` / `WH_KEYBOARD_LL` fonctionnent en `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`. Les limites de fenêtres excluent les ombres DWM invisibles (7 px) et les zones sélectionnées utilisent les pixels physiques du bureau virtuel (DPI 100 % à 200 %, multi-écrans).
- **Interface exclue de la capture (`WDA_EXCLUDEFROMCAPTURE`) :** La barre d'enregistrement, le sélecteur de zone et le compte à rebours `3 · 2 · 1` appliquent `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` afin de rester visibles pour vous mais invisibles dans la vidéo.
- **Parité `std140` WGSL et WebGL2 :** `src-tauri/src/render/shaders/composite.wgsl` et `src/webgl/composite.frag.glsl` partagent exactement le même bloc `CompositorUniforms` de 256 octets (transformation `video_uv -> scene_uv -> screen_uv`, ombres SDF double couche, tramage IGN, curseurs vectoriels suréchantillonnés 4x4 et flou de mouvement à seuil).
- **Normalisation presse-papiers Windows `CF_HDROP` :** Les chemins exportés sont canonisés et débarrassés du préfixe verbatim Rust `\\?\` avant la création du bloc UTF-16LE `DROPFILES`, garantissant le collage par `Ctrl+V` dans Discord, Slack, Chrome, X et GitHub.

## Raccourcis clavier

| Raccourci | Action |
| :--- | :--- |
| `Ctrl+Shift+R` | Démarrer / arrêter l'enregistrement partout sous Windows |
| `Esc` | Annuler le compte à rebours ou la sélection de zone |
| `Space` | Lecture / pause de l'aperçu studio |
| `←` / `→` (`Shift`) | Avancer / reculer de `0,1s` (ou `1` image avec `Shift`) |
| `I` / `O` | Définir le début / la fin de coupe sur la tête de lecture |
| `Maintenir Tab` | Comparer la capture brute et le rendu Silq |
| `D` | Afficher / masquer le diagnostic d'alignement zoom et curseur |
| `Delete` / `Backspace` | Supprimer le segment de zoom sélectionné |
| `Ctrl+E` | Ouvrir la fenêtre d'export |

## Limitations

- **Windows x64 uniquement :** La capture, le DPI, la boucle audio système et `WDA_EXCLUDEFROMCAPTURE` reposent sur les API Win32 / WinRT (Windows 10 2004+ et Windows 11). macOS et Linux ne sont pas pris en charge.
- **Binaires non signés :** Les installeurs et `silq.exe` ne sont pas encore signés numériquement ; Windows SmartScreen peut avertir au premier lancement. Vérifiez `SHA256SUMS.txt` ou compilez depuis les sources.
- **Dépendance FFmpeg :** L'enregistrement et l'export nécessitent `ffmpeg` et `ffprobe` (dans le `PATH` ou via l'installeur intégré à Silq).
- **Script comparatif Avant/Après :** Pour assembler une capture brute et son export Silq côte à côte en MP4 et GIF `< 9,5 Mo`, exécutez `.\scripts\make-before-after.ps1 -RawPath raw.mp4 -SilqPath export.mp4 -OutDir docs\media`.

## Développement

La CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) exécute la vérification TypeScript, le build Vite de production, `cargo check` avec `-D warnings` et les 39 tests unitaires et bout-en-bout Rust sur `windows-latest`. Voir [CONTRIBUTING.md](CONTRIBUTING.md), [CHANGELOG.md](CHANGELOG.md) et [SECURITY.md](SECURITY.md).

## Licence

MIT. Voir [LICENSE](LICENSE).
