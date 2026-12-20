<div align="center">

<p>
  <a href="README.md">English</a>
  &middot;
  <a href="README.ar.md">العربية</a>
  &middot;
  <a href="README.de.md">Deutsch</a>
  &middot;
  <a href="README.fr.md">Français</a>
  &middot;
  <a href="README.zh-CN.md">简体中文</a>
  &middot;
  <strong>हिन्दी</strong>
</p>

<img src="docs/media/silq-icon.svg" alt="Silq" width="96" height="96" />

<h1>Silq</h1>

<p>
  <strong>Rust और wgpu से बना Windows के लिए नेटिव स्क्रीन रिकॉर्डर और मोशन स्टूडियो।</strong><br />
  60fps वीडियो रिकॉर्ड करें, एनालिटिकल स्प्रिंग ऑटो-ज़ूम लगाएँ, और MP4, &lt;10 MB GitHub GIF या WebP पूरी तरह लोकल एक्सपोर्ट करें।
</p>

<p>
  <a href="https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64-setup.exe">
    <img src="docs/media/download-windows.svg" alt="Windows के लिए डाउनलोड करें (4.3 MB इंस्टॉलर)" height="46" />
  </a>
</p>

<p>
  निःशुल्क व ओपन सोर्स (MIT) &middot; नेटिव Windows 10/11 x64 &middot; 4.3 MB इंस्टॉलर<br />
  <a href="https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/silq-v0.1.0-windows-x64-portable.zip">पोर्टेबल ZIP (5.9 MB)</a>
  &middot;
  <a href="https://github.com/Mustafa8522d/Silq/releases/tag/v0.1.0">रिलीज़ नोट्स और चेकसम</a>
  &middot;
  <a href="#install">सेटअप गाइड</a>
</p>

</div>

> **सेटअप अभी डिजिटल रूप से साइन नहीं है और पहली बार चलाने पर Windows SmartScreen चेतावनी दिखाता है।** Windows सुरक्षा चालू रखें, [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/SHA256SUMS.txt) से फ़ाइल सत्यापित करें, या [सोर्स से बिल्ड करें](#build-from-source)।

---

![Windows पर स्प्रिंग ऑटो-ज़ूम और वेक्टर कर्सर दिखाता Silq डेमो, सीधे GitHub GIF प्रीसेट से एक्सपोर्ट किया गया](docs/media/silq-demo.gif)

Windows पर रिकॉर्ड किया गया और सीधे Silq के GitHub GIF प्रीसेट से एक्सपोर्ट किया गया (5.9 MB, 15s)।

<details>
<summary>स्टूडियो स्क्रीनशॉट्स (एडिटर, कैप्चर बार, एक्सपोर्ट डायलॉग)</summary>

![ऑटो-ज़ूम सेगमेंट, कीस्ट्रोक HUD, क्लिक रिपल और मोशन इंस्पेक्टर दिखाता Silq स्टूडियो एडिटर](docs/media/studio-editor.png)

<p align="center">
  <img src="docs/media/capture-bar.png" width="49%" alt="मल्टी-मॉनिटर DPI रीडआउट, ऑडियो टॉगल और Ctrl+Shift+R रिकॉर्ड बटन के साथ Silq कैप्चर बार" />
  <img src="docs/media/export-modal.png" width="49%" alt="NVENC इंडिकेटर और MP4, GitHub GIF तथा WebP प्रीसेट के साथ Silq एक्सपोर्ट डायलॉग" />
</p>

</details>

## यह कैसे काम करता है

1. **साफ़ फ्रेम रिकॉर्ड करें।** कोई डिस्प्ले, विंडो या फ़िज़िकल-पिक्सेल क्षेत्र चुनें और `Ctrl+Shift+R` दबाएँ। Silq Windows Graphics Capture से रिकॉर्ड करता है और अपने रिकॉर्डिंग HUD तथा `3 · 2 · 1` काउंटडाउन को वीडियो से पूरी तरह छिपा देता है।
2. **असली इनपुट से मोशन बनाएँ।** लो-लेवल माउस और शॉर्टकट हुक्स क्लिक, ड्रैग, पॉज़ और मॉडिफ़ायर शॉर्टकट रिकॉर्ड करते हैं (कभी भी सामान्य टाइप किया गया टेक्स्ट या पासवर्ड नहीं) ताकि सटीक स्प्रिंग ऑटो-ज़ूम और कीस्ट्रोक HUD लगाए जा सकें।
3. **60fps GPU प्रीव्यू के साथ एडिट करें।** खाली पॉज़ काटें, ज़ूम गहराई, स्प्रिंग कर्व (`Snappy`, `Silky`, `Bouncy`), मोशन ब्लर, बैकड्रॉप, कर्सर स्केल और क्लिक ध्वनि को ऐसे WebGL2 प्रीव्यू में एडिट करें जो ऑफ़लाइन `wgpu` शेडर से बिल्कुल मेल खाता है।
4. **लोकल एक्सपोर्ट करें या तुरंत पेस्ट करें।** 60fps MP4 (NVENC, AMF या QSV के ज़रिए 4K तक), `< 10 MB` GitHub README GIF या एनिमेटेड WebP एक्सपोर्ट करें, और फ़ाइल को सीधे Windows क्लिपबोर्ड (`CF_HDROP`) में कॉपी करके Discord, Slack, Chrome, X या GitHub में `Ctrl+V` से पेस्ट करें।

## मुख्य विशेषताएँ

| क्षेत्र | विवरण |
| :--- | :--- |
| **बाइनरी आकार** | `16.0 MB` स्टैंडअलोन `silq.exe` (Rust + Tauri v2, thin LTO, stripped); `5.9 MB` पोर्टेबल ZIP, `4.3 MB` NSIS `.exe`, `6.0 MB` `.msi`। |
| **रेंडरिंग** | एकीकृत `wgpu` WGSL (`composite.wgsl`) ऑफ़लाइन एक्सपोर्टर और 60fps WebGL2 (`composite.frag.glsl`) प्रीव्यू, एक ही 256-बाइट यूनिफ़ॉर्म लेआउट और स्वचालित NVENC / AMF / QSV पहचान के साथ। |
| **मोशन** | 240 Hz एनालिटिकल क्लोज़्ड-फ़ॉर्म स्प्रिंग्स, 200 ms लुक-अहेड ऑटो-ज़ूम, 1-Euro + Catmull-Rom वेक्टर कर्सर, और 11-टैप डायरेक्शनल + रेडियल मोशन ब्लर (`0.75 px` से कम पर बंद ताकि स्थिर टेक्स्ट एकदम शार्प रहे)। |
| **ऑडियो** | 48 kHz Rust PCM क्लिक ध्वनि (`Tactile`, `Sharp`, `Deep` या कस्टम WAV), वैकल्पिक ज़ूम वूश, और WASAPI सिस्टम + माइक्रोफ़ोन सिंक रिकॉर्डिंग। |
| **एक्सपोर्ट** | 60fps MP4 (सोर्स, 1080p, 4K), अडैप्टिव टू-पास `< 10 MB` GitHub README GIF, एनिमेटेड WebP, और नेटिव Windows `CF_HDROP` फ़ाइल क्लिपबोर्ड कॉपी। |
| **गोपनीयता व भाषाएँ** | 100% लोकल प्रोसेसिंग, कोई वॉटरमार्क नहीं, कोई टेलीमेट्री नहीं, MIT लाइसेंस, और 6 UI भाषाएँ (EN, AR RTL, DE, FR, ZH, HI)। देखें [SECURITY.md](SECURITY.md)। |

<a id="install"></a>
## इंस्टॉल करें

**Windows 10 (2004+) या Windows 11 (x64)** आवश्यक है।

### डायरेक्ट डाउनलोड (v0.1.0)

| पैकेज | आकार | डायरेक्ट डाउनलोड |
| :--- | :--- | :--- |
| **Windows इंस्टॉलर (NSIS `.exe`)** | `4.3 MB` | [`Silq_0.1.0_x64-setup.exe`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64-setup.exe) |
| **पोर्टेबल ZIP (बिना इंस्टॉल)** | `5.9 MB` | [`silq-v0.1.0-windows-x64-portable.zip`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/silq-v0.1.0-windows-x64-portable.zip) |
| **Windows इंस्टॉलर (`.msi`)** | `6.0 MB` | [`Silq_0.1.0_x64_en-US.msi`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64_en-US.msi) |
| **SHA-256 चेकसम** | `288 B` | [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/SHA256SUMS.txt) |

**पहली बार चलाने पर:**
1. इंस्टॉलर चलाएँ (या पोर्टेबल ZIP अनज़िप करके `silq.exe` खोलें)।
2. यदि आपके सिस्टम पर FFmpeg इंस्टॉल नहीं है, तो Silq के अंदर **FFmpeg स्वतः इंस्टॉल करें** पर क्लिक करें (`%LOCALAPPDATA%\Silq\bin` में निजी रूप से इंस्टॉल होता है) या `winget install Gyan.FFmpeg` चलाएँ।

<a id="build-from-source"></a>
### सोर्स से बिल्ड करें

आवश्यकताएँ: **Windows 10 (2004+) / 11**, **Rust (stable, `x86_64-pc-windows-msvc`)**, **Node.js 20+**, और `PATH` में **FFmpeg**।

```powershell
git clone https://github.com/Mustafa8522d/Silq.git
cd Silq
npm install

# TypeScript जाँच, फ्रंटएंड बिल्ड, ज़ीरो-वॉर्निंग Rust जाँच और Rust टेस्ट (39 टेस्ट)
npx tsc --noEmit
npm run build
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml

# डेवलपमेंट मोड (हॉट-रीलोड UI + Rust बैकएंड)
npm run tauri dev

# रिलीज़ बाइनरी (LTO + stripped -> src-tauri/target/release/silq.exe)
npm run tauri build -- --no-bundle
```

## आर्किटेक्चर

- **WGC VFR से 60fps CFR पेसर:** Windows Graphics Capture (`Direct3D11CaptureFramePool::CreateFreeThreaded`) स्थिर स्क्रीन पर नए फ्रेम भेजना बंद कर देता है। Silq पहले वास्तविक WGC फ्रेम पर साझा समय मूल `t0` लॉक करता है और FFmpeg को स्थिर 60fps स्ट्रीम देता है, जिससे लंबे पॉज़ में भी `raw.mp4` और `events.json` पूरी तरह सिंक रहते हैं।
- **पर-मॉनिटर DPI सटीकता (`DWMWA_EXTENDED_FRAME_BOUNDS`):** कैप्चर थ्रेड और लॉक-फ्री `WH_MOUSE_LL` / `WH_KEYBOARD_LL` हुक थ्रेड दोनों `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` के तहत चलते हैं। विंडो बाउंड्स अदृश्य 7 px DWM शैडो हटाते हैं और क्षेत्र चयन 100% से 200% DPI व मल्टी-मॉनिटर में सटीक फ़िज़िकल पिक्सेल पर मैप होता है।
- **रिकॉर्डिंग से छिपा UI (`WDA_EXCLUDEFROMCAPTURE`):** फ़्लोटिंग रिकॉर्डिंग HUD, क्षेत्र चयनकर्ता और क्लिक-थ्रू `3 · 2 · 1` काउंटडाउन पर `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` लागू रहता है, जिससे वे केवल आपको दिखते हैं, रिकॉर्डिंग में नहीं।
- **WGSL और WebGL2 `std140` समानता:** `src-tauri/src/render/shaders/composite.wgsl` और `src/webgl/composite.frag.glsl` एक ही 256-बाइट `CompositorUniforms` लेआउट साझा करते हैं (`video_uv -> scene_uv -> screen_uv` कैमरा गणित, दो-परत SDF शैडो, IGN ग्रेडिएंट डिदरिंग, 4x4 सुपरसैंपल्ड वेक्टर कर्सर और गेटेड मोशन ब्लर)।
- **Windows `CF_HDROP` क्लिपबोर्ड पथ सुधार:** UTF-16LE `DROPFILES` क्लिपबोर्ड पेलोड बनाने से पहले एक्सपोर्ट पथ से Rust का `\\?\` उपसर्ग हटा दिया जाता है ताकि Discord, Slack, Chrome, X और GitHub में `Ctrl+V` पेस्ट हमेशा काम करे।

## कीबोर्ड शॉर्टकट

| शॉर्टकट | कार्य |
| :--- | :--- |
| `Ctrl+Shift+R` | Windows पर कहीं से भी रिकॉर्डिंग शुरू / बंद करें |
| `Esc` | काउंटडाउन या क्षेत्र चयन रद्द करें |
| `Space` | स्टूडियो प्रीव्यू चलाएँ / रोकें |
| `←` / `→` (`Shift`) | `0.1s` आगे/पीछे जाएँ (`Shift` के साथ `1` फ्रेम) |
| `I` / `O` | प्लेहेड पर ट्रिम इन / आउट सेट करें |
| `Tab दबाए रखें` | मूल कैप्चर और Silq कंपोज़िट की तुलना करें |
| `D` | ज़ूम और कर्सर संरेखण डायग्नोस्टिक ओवरले टॉगल करें |
| `Delete` / `Backspace` | चयनित ज़ूम सेगमेंट हटाएँ |
| `Ctrl+E` | एक्सपोर्ट डायलॉग खोलें |

## सीमाएँ

- **केवल Windows x64:** कैप्चर, DPI स्केलिंग, ऑडियो लूपबैक और `WDA_EXCLUDEFROMCAPTURE` Win32 / WinRT APIs (Windows 10 2004+ व Windows 11) पर निर्भर हैं। macOS और Linux समर्थित नहीं हैं।
- **अहस्ताक्षरित बाइनरी:** प्रीबिल्ट इंस्टॉलर और `silq.exe` अभी कोड-साइन नहीं हैं, इसलिए पहली बार Windows SmartScreen चेतावनी आ सकती है। `SHA256SUMS.txt` से सत्यापित करें या सोर्स से बिल्ड करें।
- **FFmpeg निर्भरता:** रिकॉर्डिंग और एक्सपोर्ट के लिए `ffmpeg` और `ffprobe` आवश्यक हैं (`PATH` में या Silq के अंतर्निर्मित सेटअप से)।
- **पहले/बाद डेमो स्क्रिप्ट:** रॉ रिकॉर्डिंग और Silq एक्सपोर्ट को साथ-साथ MP4 और `< 9.5 MB` GIF में जोड़ने के लिए `.\scripts\make-before-after.ps1 -RawPath raw.mp4 -SilqPath export.mp4 -OutDir docs\media` चलाएँ।

## डेवलपमेंट

CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) `windows-latest` पर TypeScript टाइपचेक, Vite प्रोडक्शन बिल्ड, `-D warnings` के साथ `cargo check` और सभी 39 Rust यूनिट व एंड-टू-एंड टेस्ट चलाता है। देखें [CONTRIBUTING.md](CONTRIBUTING.md), [CHANGELOG.md](CHANGELOG.md) और [SECURITY.md](SECURITY.md)।

## लाइसेंस

MIT। देखें [LICENSE](LICENSE)।
