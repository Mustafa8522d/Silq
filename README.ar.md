<div align="center">

<p>
  <a href="README.md">English</a>
  &middot;
  <strong>العربية</strong>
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

<p dir="rtl">
  <strong>أداة تسجيل شاشة واستوديو حركة أصلي لنظام Windows مبنية بـ Rust وwgpu.</strong><br />
  سجّل فيديو بمعدل 60 إطارًا في الثانية، طبّق تكبيرًا تلقائيًا بنوابض تحليلية، وصدّر MP4 أو GitHub GIF بأقل من 10 MB أو WebP محليًا بالكامل.
</p>

<p>
  <a href="https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64-setup.exe">
    <img src="docs/media/download-windows.svg" alt="تحميل لنظام Windows (مثبّت 4.3 MB)" height="46" />
  </a>
</p>

<p dir="rtl">
  مجاني ومفتوح المصدر (MIT) &middot; أصلي لـ Windows 10/11 x64 &middot; مثبّت 4.3 MB<br />
  <a href="https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/silq-v0.1.0-windows-x64-portable.zip">نسخة محمولة ZIP (5.9 MB)</a>
  &middot;
  <a href="https://github.com/Mustafa8522d/Silq/releases/tag/v0.1.0">ملاحظات الإصدار وبصمات التحقق</a>
  &middot;
  <a href="#install">دليل التثبيت</a>
</p>

</div>

<div dir="rtl">

> **ملف التثبيت غير موقّع رقميًا حاليًا، لذا قد يعرض Windows SmartScreen تحذيرًا عند التشغيل الأول.** أبقِ حماية Windows مفعّلة، وتحقق من الملف عبر [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/SHA256SUMS.txt)، أو [ابنِ التطبيق من الشفرة المصدرية](#build-from-source).

---

![عرض عملي لتطبيق Silq يوضّح التكبير التلقائي والمؤشر المتجهي على Windows، تم تصديره بإعداد GitHub GIF](docs/media/silq-demo.gif)

تم تسجيله على Windows وتصديره مباشرةً بإعداد GitHub GIF داخل Silq ‏(5.9 MB، مدة 15 ثانية).

<details>
<summary>لقطات من الاستوديو (المحرر، شريط التسجيل، نافذة التصدير)</summary>

![محرر Silq يعرض مقاطع التكبير التلقائي وعرض الاختصارات وتموّج النقرات ولوحة الحركة](docs/media/studio-editor.png)

<p align="center">
  <img src="docs/media/capture-bar.png" width="49%" alt="شريط تسجيل Silq مع عرض الشاشات وDPI ومفاتيح الصوت وزر Ctrl+Shift+R" />
  <img src="docs/media/export-modal.png" width="49%" alt="نافذة التصدير في Silq مع مؤشر NVENC وخيارات MP4 وGitHub GIF وWebP" />
</p>

</details>

## كيف يعمل

1. **تسجيل إطارات نظيفة.** اختر شاشة أو نافذة أو منطقة مخصصة بالبكسل الفيزيائي ثم اضغط `Ctrl+Shift+R`. يلتقط Silq الشاشة عبر Windows Graphics Capture مع إخفاء شريط التسجيل والعدّ التنازلي `3 · 2 · 1` تمامًا من الفيديو.
2. **توليد الحركة من التفاعل الحقيقي.** تسجّل خطافات الفأرة والاختصارات منخفضة المستوى النقرات والسحب والتوقفات ومفاتيح الاختصار المركّبة (دون تسجيل النصوص المكتوبة أو كلمات المرور أبدًا) لبناء مقاطع تكبير تلقائي بنوابض تحليلية وإظهار شريط الاختصارات.
3. **تحرير بمعاينة GPU بمعدل 60fps.** قصّ فترات السكون، وعدّل عمق التكبير ومنحنى النابض (`Snappy` و`Silky` و`Bouncy`) وضبابية الحركة والخلفية وحجم المؤشر وصوت النقرات في معاينة WebGL2 مطابقة تمامًا لمظلّل `wgpu` في التصدير.
4. **تصدير محلي أو لصق فوري.** صدّر MP4 بمعدل 60fps (حتى 4K عبر NVENC أو AMF أو QSV) أو GitHub README GIF بحجم أقل من `10 MB` أو WebP متحرك، ثم انسخ الملف مباشرةً إلى حافظة Windows (`CF_HDROP`) للصقه بـ `Ctrl+V` في Discord وSlack وChrome وX وGitHub.

## ما الذي يتضمنه

| المجال | التفاصيل |
| :--- | :--- |
| **حجم الملف التنفيذي** | ملف `silq.exe` مستقل بحجم `16.0 MB`‏ (Rust + Tauri v2 مع LTO وتجريد الرموز)؛ نسخة محمولة ZIP بحجم `5.9 MB`، مثبّت NSIS `.exe` بحجم `4.3 MB`، وحزمة `.msi` بحجم `6.0 MB`. |
| **محرك التصيير** | مظلّل موحّد بين `wgpu` WGSL (`composite.wgsl`) للتصدير وWebGL2 (`composite.frag.glsl`) للمعاينة بسرعة 60fps بتخطيط ذاكرة واحد `256` بايت، مع اكتشاف تلقائي لـ NVENC / AMF / QSV. |
| **الحركة والسلاسة** | نوابض تحليلية مغلقة بتردد `240 Hz`، استباق `200 ms` للتكبير التلقائي، مؤشر متجهي بمرشّح 1-Euro وCatmull-Rom، وضبابية حركة اتجاهية وشعاعية بـ 11 عينة تتوقف أسفل `0.75 px` لبقاء النصوص حادة. |
| **الصوت** | مؤثرات نقرات PCM بدقة `48 kHz` بـ Rust (`Tactile` و`Sharp` و`Deep` أو ملف WAV مخصص)، وصوت حفيف تكبير اختياري، ومزامنة صوت النظام والميكروفون عبر WASAPI. |
| **التصدير** | فيديو MP4 بمعدل 60fps (أصلي، 1080p، 4K)، وGitHub README GIF بمرورين وميزانية تلقائية `< 10 MB`، وWebP متحرك، ونسخ مباشر للملف إلى حافظة Windows (`CF_HDROP`). |
| **الخصوصية واللغات** | معالجة محلية 100%، دون علامات مائية أو تتبع، رخصة MIT، وواجهة بـ 6 لغات (العربية RTL، الإنجليزية، الألمانية، الفرنسية، الصينية، الهندية). راجع [SECURITY.md](SECURITY.md). |

<a id="install"></a>
## التثبيت

يتطلب **Windows 10 (إصدار 2004 فأحدث) أو Windows 11 (x64)**.

### التنزيل المباشر (v0.1.0)

| الحزمة | الحجم | رابط مباشر |
| :--- | :--- | :--- |
| **مثبّت Windows (NSIS `.exe`)** | `4.3 MB` | [`Silq_0.1.0_x64-setup.exe`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64-setup.exe) |
| **نسخة محمولة ZIP (دون تثبيت)** | `5.9 MB` | [`silq-v0.1.0-windows-x64-portable.zip`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/silq-v0.1.0-windows-x64-portable.zip) |
| **مثبّت Windows (`.msi`)** | `6.0 MB` | [`Silq_0.1.0_x64_en-US.msi`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64_en-US.msi) |
| **بصمات SHA-256** | `288 B` | [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/SHA256SUMS.txt) |

**عند التشغيل الأول:**
1. شغّل المثبّت (أو فك ضغط الأرشيف المحمول وشغّل `silq.exe`).
2. إذا لم يكن FFmpeg مثبّتًا لديك، اضغط **تثبيت FFmpeg تلقائيًا** داخل Silq (يُثبّت محليًا في `%LOCALAPPDATA%\Silq\bin`) أو نفّذ `winget install Gyan.FFmpeg`.

<a id="build-from-source"></a>
### البناء من الشفرة المصدرية

يتطلب **Windows 10 (2004+) / 11**، و**Rust (stable, `x86_64-pc-windows-msvc`)**، و**Node.js 20+**، و**FFmpeg** في `PATH`.

</div>

```powershell
git clone https://github.com/Mustafa8522d/Silq.git
cd Silq
npm install

# فحص TypeScript وبناء الواجهة وفحص Rust دون تحذيرات وتشغيل الاختبارات (39 اختبارًا)
npx tsc --noEmit
npm run build
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml

# وضع التطوير (تحديث فوري للواجهة + Rust)
npm run tauri dev

# بناء النسخة النهائية (LTO + stripped -> src-tauri/target/release/silq.exe)
npm run tauri build -- --no-bundle
```

<div dir="rtl">

## البنية الهندسية

- **محوّل WGC VFR إلى 60fps CFR:** واجهة Windows Graphics Capture (`Direct3D11CaptureFramePool::CreateFreeThreaded`) تتوقف عن إرسال الإطارات عند ثبات الشاشة. يثبّت Silq نقطة الأصل الزمنية `t0` على أول إطار فعلي ويدفع تدفقًا ثابت المعدل 60fps إلى FFmpeg، ما يحفظ تزامن `raw.mp4` مع `events.json` بدقة حتى أثناء التوقفات الطويلة.
- **تطابق DPI لكل شاشة (`DWMWA_EXTENDED_FRAME_BOUNDS`):** يعمل كل من خيط الالتقاط وخيط خطافات الإدخال (`WH_MOUSE_LL` / `WH_KEYBOARD_LL`) بوضع `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`. تستبعد حدود النوافذ ظلال DWM الخفية (7 px) وتُحسب مناطق القص بالبكسل الفيزيائي بدقة عبر نسب DPI من 100% إلى 200% وتعدد الشاشات.
- **عزل واجهة التسجيل (`WDA_EXCLUDEFROMCAPTURE`):** يطبّق شريط التسجيل ومحدّد المنطقة والعدّ التنازلي `3 · 2 · 1` الخاصية `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` لتظهر لك وتختفي تمامًا عن الفيديو المسجّل.
- **تطابق `std140` بين WGSL وWebGL2:** يتشارك `src-tauri/src/render/shaders/composite.wgsl` و`src/webgl/composite.frag.glsl` نفس بنية `CompositorUniforms` بحجم 256 بايت (معادلات الكاميرا `video_uv -> scene_uv -> screen_uv`، ظلال SDF ثنائية الطبقة، تنقيط IGN لمنع تدرج الألوان، مؤشرات متجهية فائقة العينات 4x4، وضبابية حركة محكومة بالسرعة).
- **تطبيع مسارات حافظة Windows (`CF_HDROP`):** تُزال بادئة Rust الممتدة `\\?\` من المسار الكامل قبل بناء حمولة `DROPFILES` بترميز UTF-16LE لضمان نجاح لصق الملفات بـ `Ctrl+V` في Discord وSlack وChrome وX وGitHub.

## اختصارات لوحة المفاتيح

| الاختصار | الوظيفة |
| :--- | :--- |
| `Ctrl+Shift+R` | بدء / إيقاف التسجيل من أي مكان على Windows |
| `Esc` | إلغاء العدّ التنازلي أو تحديد المنطقة |
| `Space` | تشغيل / إيقاف مؤقت لمعاينة الاستوديو |
| `←` / `→` (`Shift`) | التحرك بمقدار `0.1s` (أو إطار واحد مع `Shift`) |
| `I` / `O` | تعيين بداية / نهاية القص عند مؤشر التشغيل |
| `Hold Tab` | مقارنة التسجيل الخام بالنتيجة المعالجة في Silq |
| `D` | إظهار / إخفاء طبقة تشخيص محاذاة التكبير والمؤشر |
| `Delete` / `Backspace` | حذف مقطع التكبير المحدد |
| `Ctrl+E` | فتح نافذة التصدير |

## القيود الحالية

- **Windows x64 فقط:** يعتمد الالتقاط وقياس DPI وتسجيل صوت النظام و`WDA_EXCLUDEFROMCAPTURE` على واجهات Win32 / WinRT (Windows 10 2004+ وWindows 11). لا يدعم macOS أو Linux.
- **ملفات تنفيذية غير موقّعة رقميًا:** المثبّتات و`silq.exe` غير موقّعة بشهادة كود بعد، لذا قد يظهر تحذير Windows SmartScreen في المرة الأولى. تحقق عبر `SHA256SUMS.txt` أو ابنِ من المصدر.
- **الاعتماد على FFmpeg:** يتطلب التسجيل والتصدير `ffmpeg` و`ffprobe` (إما في `PATH` أو عبر المثبّت المدمج داخل Silq).
- **أداة دمج عرض قبل/بعد:** لدمج التسجيل الخام والتصدير النهائي جنبًا إلى جنب في ملف MP4 وGIF بحجم `< 9.5 MB`، نفّذ `.\scripts\make-before-after.ps1 -RawPath raw.mp4 -SilqPath export.mp4 -OutDir docs\media`.

## التطوير

يتحقق مسار CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) من فحص TypeScript وبناء Vite وفحص `cargo check` مع `-D warnings` وتشغيل جميع اختبارات Rust الـ 39 على `windows-latest`. راجع [CONTRIBUTING.md](CONTRIBUTING.md) و[CHANGELOG.md](CHANGELOG.md) و[SECURITY.md](SECURITY.md).

## الترخيص

رخصة MIT. راجع [LICENSE](LICENSE).

</div>
