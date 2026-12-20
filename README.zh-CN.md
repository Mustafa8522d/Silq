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
  <strong>简体中文</strong>
  &middot;
  <a href="README.hi.md">हिन्दी</a>
</p>

<img src="docs/media/silq-icon.svg" alt="Silq" width="96" height="96" />

<h1>Silq</h1>

<p>
  <strong>基于 Rust 和 wgpu 构建的 Windows 原生录屏与动效工作室。</strong><br />
  录制 60fps 视频，自动生成解析弹簧缩放，并在本地离线导出 MP4、&lt; 10 MB GitHub GIF 或动态 WebP。
</p>

<p>
  <a href="https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64-setup.exe">
    <img src="docs/media/download-windows.svg" alt="下载 Windows 安装包 (4.3 MB)" height="46" />
  </a>
</p>

<p>
  免费开源 (MIT) &middot; 原生 Windows 10/11 x64 &middot; 4.3 MB 安装包<br />
  <a href="https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/silq-v0.1.0-windows-x64-portable.zip">绿色便携版 ZIP (5.9 MB)</a>
  &middot;
  <a href="https://github.com/Mustafa8522d/Silq/releases/tag/v0.1.0">发布说明与校验和</a>
  &middot;
  <a href="#install">安装指南</a>
</p>

</div>

> **安装包目前尚未进行代码签名，首次运行时会触发 Windows SmartScreen 提示。** 请保持 Windows 防护开启，通过 [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/SHA256SUMS.txt) 校验下载文件，或直接[从源码构建](#build-from-source)。

---

![Silq 在 Windows 上的演示，展示弹簧自动缩放与矢量光标，直接使用 GitHub GIF 预设导出](docs/media/silq-demo.gif)

在 Windows 上录制，并直接使用 Silq 的 GitHub GIF 预设导出（5.9 MB，15 秒）。

<details>
<summary>工作室截图（编辑器、录制栏、导出窗口）</summary>

![Silq 工作室编辑器界面，展示自动缩放片段、快捷键浮层、点击波纹和动效检查器](docs/media/studio-editor.png)

<p align="center">
  <img src="docs/media/capture-bar.png" width="49%" alt="Silq 录制栏，包含多显示器 DPI 信息、音频开关和 Ctrl+Shift+R 录制按钮" />
  <img src="docs/media/export-modal.png" width="49%" alt="Silq 导出窗口，包含 NVENC 标识以及 MP4、GitHub GIF 和 WebP 预设" />
</p>

</details>

## 工作流程

1. **纯净帧采集。** 选择显示器、窗口或物理像素区域并按下 `Ctrl+Shift+R`。Silq 通过 Windows Graphics Capture 录屏，并自动从视频流中隐藏自身的录制控制条和 `3 · 2 · 1` 倒计时。
2. **基于真实输入生成运镜。** 底层鼠标与快捷键钩子记录点击、拖拽、停顿与组合快捷键（绝不记录普通打字内容或密码），自动生成解析弹簧缩放片段与快捷键提示浮层。
3. **60fps GPU 实时编辑。** 裁切停顿、调整缩放倍率、弹簧曲线（`Snappy`、`Silky`、`Bouncy`）、运动模糊、背景画布、光标缩放与点击音效；WebGL2 实时预览与离线 `wgpu` 着色器保持 1:1 数学一致。
4. **本地导出与一键粘贴。** 导出 60fps MP4（通过 NVENC、AMF 或 QSV 最高支持 4K）、`< 10 MB` GitHub README GIF 或动态 WebP，并直接通过 Windows 剪贴板（`CF_HDROP`）复制文件，随时 `Ctrl+V` 粘贴到 Discord、Slack、Chrome、X 或 GitHub。

## 核心特性

| 模块 | 规格详情 |
| :--- | :--- |
| **体积轻量** | 独立可执行文件 `silq.exe` 仅 `16.0 MB`（Rust + Tauri v2，thin LTO，stripped）；便携 ZIP `5.9 MB`，NSIS `.exe` 安装包 `4.3 MB`，`.msi` 安装包 `6.0 MB`。 |
| **渲染引擎** | 离线导出 `wgpu` WGSL（`composite.wgsl`）与 60fps WebGL2 实时预览（`composite.frag.glsl`）共享同一 256 字节 Uniform 内存布局，自动识别 NVENC / AMF / QSV 硬件编码。 |
| **运动物理** | 240 Hz 闭式解析弹簧、200 ms 自动缩放前瞻预判、1-Euro + Catmull-Rom 矢量光标，以及 11 采样方向+径向运动模糊（低于 `0.75 px` 自动关闭以保证静态文字绝对锐利）。 |
| **音频引擎** | 48 kHz 纯 Rust PCM 点击拟音（`Tactile`、`Sharp`、`Deep` 或自定义 WAV）、可选缩放气流声，以及 WASAPI 系统声音与麦克风同步录制。 |
| **开发友好导出** | 60fps MP4（原画、1080p、4K）、自适应双通道调色板 `< 10 MB` GitHub README GIF、动态 WebP，以及 Windows `CF_HDROP` 原生文件剪贴板复制。 |
| **隐私与多语言** | 100% 本地处理，零水印、零遥测，MIT 开源协议，内置 6 种界面语言（英、阿 RTL、德、法、简中、印地语）。详见 [SECURITY.md](SECURITY.md)。 |

<a id="install"></a>
## 安装

需要 **Windows 10 (2004+) 或 Windows 11 (x64)**。

### 直接下载 (v0.1.0)

| 安装包类型 | 大小 | 直接下载 |
| :--- | :--- | :--- |
| **Windows 安装程序 (NSIS `.exe`)** | `4.3 MB` | [`Silq_0.1.0_x64-setup.exe`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64-setup.exe) |
| **便携版 ZIP（免安装）** | `5.9 MB` | [`silq-v0.1.0-windows-x64-portable.zip`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/silq-v0.1.0-windows-x64-portable.zip) |
| **Windows 安装程序 (`.msi`)** | `6.0 MB` | [`Silq_0.1.0_x64_en-US.msi`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/Silq_0.1.0_x64_en-US.msi) |
| **SHA-256 校验和** | `288 B` | [`SHA256SUMS.txt`](https://github.com/Mustafa8522d/Silq/releases/download/v0.1.0/SHA256SUMS.txt) |

**首次启动：**
1. 运行安装程序（或解压便携版 ZIP 并直接启动 `silq.exe`）。
2. 如果系统中尚未安装 FFmpeg，点击 Silq 界面内的 **自动安装 FFmpeg**（将私有下载到 `%LOCALAPPDATA%\Silq\bin`），或在终端执行 `winget install Gyan.FFmpeg`。

<a id="build-from-source"></a>
### 从源码构建

需要 **Windows 10 (2004+) / 11**、**Rust (stable, `x86_64-pc-windows-msvc`)**、**Node.js 20+**，并在 `PATH` 中配置 **FFmpeg**。

```powershell
git clone https://github.com/Mustafa8522d/Silq.git
cd Silq
npm install

# TypeScript 类型检查、前端构建、零警告 Rust 检查及全部 39 项 Rust 测试
npx tsc --noEmit
npm run build
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml

# 开发模式（前端热更新 + Rust 后端）
npm run tauri dev

# 构建发布版可执行文件 (LTO + stripped -> src-tauri/target/release/silq.exe)
npm run tauri build -- --no-bundle
```

## 技术架构

- **WGC VFR 转 60fps CFR 稳帧器：** Windows Graphics Capture（`Direct3D11CaptureFramePool::CreateFreeThreaded`）在画面静止时不会触发新帧。Silq 在首个真实 WGC 帧到达时锁定统一单调时间原点 `t0`，并以恒定 60fps 推送至 FFmpeg，确保长时间静止下 `raw.mp4` 与 `events.json` 依然逐帧对齐。
- **每显示器 DPI 一致性（`DWMWA_EXTENDED_FRAME_BOUNDS`）：** 采集线程与无锁 `WH_MOUSE_LL` / `WH_KEYBOARD_LL` 钩子线程均显式启用 `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`。窗口边界排除 7 px 不可见 DWM 阴影，区域裁剪在 100%–200% 混合 DPI 及多屏环境下严格按物理像素映射。
- **录屏排除界面（`WDA_EXCLUDEFROMCAPTURE`）：** 悬浮录制栏、区域选择器和点击穿透 `3 · 2 · 1` 倒计时均应用 `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`，仅对用户可见，不进入录屏画面。
- **WGSL 与 WebGL2 `std140` 严格一致：** `src-tauri/src/render/shaders/composite.wgsl` 与 `src/webgl/composite.frag.glsl` 共用 256 字节 `CompositorUniforms`（`video_uv -> scene_uv -> screen_uv` 相机变换、双层解析 SDF 阴影、IGN 渐变抖动去色带、4x4 超采样矢量光标与速度门控运动模糊）。
- **Windows `CF_HDROP` 剪贴板路径规范化：** 导出文件路径规范化后会自动剥离 Rust 的 `\\?\` 扩展前缀，再构建 UTF-16LE `DROPFILES` 结构，确保 Discord、Slack、Chrome、X 和 GitHub 均可直接 `Ctrl+V` 粘贴文件。

## 快捷键

| 快捷键 | 功能 |
| :--- | :--- |
| `Ctrl+Shift+R` | Windows 全局开始 / 停止录制 |
| `Esc` | 取消录制前倒计时或区域选择 |
| `Space` | 播放 / 暂停工作室预览 |
| `←` / `→` (`Shift`) | 步进 `0.1s`（按住 `Shift` 逐帧步进） |
| `I` / `O` | 在当前播放头位置设置入点 / 出点裁切 |
| `按住 Tab` | 实时对比原始画面与 Silq 合成效果 |
| `D` | 开关缩放与光标像素对齐诊断浮层 |
| `Delete` / `Backspace` | 删除选中的缩放片段 |
| `Ctrl+E` | 打开导出窗口 |

## 当前限制

- **仅支持 Windows x64：** 录屏采集、DPI 缩放、系统音频回环和 `WDA_EXCLUDEFROMCAPTURE` 依赖 Win32 / WinRT 接口（Windows 10 2004+ 和 Windows 11），暂不支持 macOS 或 Linux。
- **未签名的二进制文件：** 预编译安装包与 `silq.exe` 尚未进行代码签名，首次运行可能弹出 Windows SmartScreen 警告。请对照 `SHA256SUMS.txt` 校验或自行从源码编译。
- **依赖 FFmpeg：** 录制与导出需要 `ffmpeg` 和 `ffprobe`（位于 `PATH` 或通过 Silq 内置一键安装获取）。
- **前后对比演示拼接脚本：** 如需将原始录屏与 Silq 导出视频左右拼接为 MP4 和 `< 9.5 MB` GIF，可运行 `.\scripts\make-before-after.ps1 -RawPath raw.mp4 -SilqPath export.mp4 -OutDir docs\media`。

## 开发与测试

CI（[`.github/workflows/ci.yml`](.github/workflows/ci.yml)）在 `windows-latest` 上自动运行 TypeScript 类型检查、Vite 生产构建、`cargo check -D warnings` 及全部 39 项 Rust 单元与端到端测试。请参阅 [CONTRIBUTING.md](CONTRIBUTING.md)、[CHANGELOG.md](CHANGELOG.md) 和 [SECURITY.md](SECURITY.md)。

## 许可证

MIT。详见 [LICENSE](LICENSE)。
