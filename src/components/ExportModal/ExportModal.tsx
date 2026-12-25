import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Check,
  ClipboardCopy,
  Download,
  FolderOpen,
  Mic,
  Volume2,
  X,
} from "lucide-react";
import {
  cancelExport,
  copyFileToClipboard,
  defaultExportPath,
  pickExportFolder,
  revealInExplorer,
  startExport,
} from "../../api/tauri";
import { useI18n } from "../../i18n";
import { useStudioStore } from "../../store/studioStore";
import {
  EXPORT_PROGRESS_EVENT,
  type ExportFormat,
  type ExportProgress,
  type ExportResolution,
  type ExportResult,
} from "../../types/export";
import { FfmpegSetupCard } from "../ui/FfmpegSetupCard";
import { SegmentedControl } from "../ui/SegmentedControl";
import { StudioButton } from "../ui/StudioButton";
import { StudioToggleRow } from "../ui/StudioSwitch";

const MP4_FPS_OPTIONS = [
  { value: "60", label: "60 fps" },
  { value: "30", label: "30 fps" },
] as const;

const WEBP_FPS_OPTIONS = [
  { value: "15", label: "15 fps" },
  { value: "20", label: "20 fps" },
  { value: "24", label: "24 fps" },
] as const;

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

function shortEncoderLabel(raw: string): string {
  if (raw.includes("NVENC")) return "NVENC";
  if (raw.includes("AMF")) return "AMD AMF";
  if (raw.includes("QSV") || raw.includes("QuickSync")) return "QuickSync";
  if (raw.includes("x264")) return "x264";
  return raw;
}

function extractFilename(fullPath: string, fallbackExt: string): string {
  const parts = fullPath.split(/[\\/]/);
  const last = parts[parts.length - 1];
  return last && last.trim().length > 0 ? last : `silq-export.${fallbackExt}`;
}

export function ExportModal() {
  const { t } = useI18n();
  const loaded = useStudioStore((s) => s.loaded);
  const ffmpegStatus = useStudioStore((s) => s.ffmpegStatus);
  const previewSystemAudio = useStudioStore((s) => s.previewSystemAudio);
  const previewMicAudio = useStudioStore((s) => s.previewMicAudio);
  const setExportModalOpen = useStudioStore((s) => s.setExportModalOpen);

  const [format, setFormat] = useState<ExportFormat>("mp4");
  const [resolution, setResolution] = useState<ExportResolution>("1080p");
  const [mp4Fps, setMp4Fps] = useState<string>("60");
  const [webpFps, setWebpFps] = useState<string>("20");
  const [includeSystemAudio, setIncludeSystemAudio] =
    useState(previewSystemAudio);
  const [includeMicAudio, setIncludeMicAudio] = useState(previewMicAudio);
  const [outputPath, setOutputPath] = useState("");

  const [exporting, setExporting] = useState(false);
  const [progress, setProgress] = useState<ExportProgress | null>(null);
  const [result, setResult] = useState<ExportResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copiedToast, setCopiedToast] = useState(false);

  useEffect(() => {
    if (!loaded) {
      return;
    }
    let cancelled = false;
    const isTauri =
      typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    if (!isTauri) {
      const ext =
        format === "mp4" ? "mp4" : format === "github_gif" ? "gif" : "webp";
      setOutputPath(`C:\\Users\\Studio\\Videos\\Silq\\product-launch-demo.${ext}`);
      return;
    }
    void defaultExportPath(loaded.project.name, format).then((p) => {
      if (!cancelled) {
        setOutputPath(p);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [loaded?.project.name, format]);

  useEffect(() => {
    const isTauri =
      typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    if (!isTauri) {
      return;
    }
    let unlisten: (() => void) | null = null;
    void listen<ExportProgress>(EXPORT_PROGRESS_EVENT, (ev) => {
      setProgress(ev.payload);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  if (!loaded) {
    return null;
  }

  const handleChooseFolder = async () => {
    const isTauri =
      typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    if (!isTauri) {
      return;
    }
    try {
      const folder = await pickExportFolder();
      if (!folder) {
        return;
      }
      const ext =
        format === "mp4" ? "mp4" : format === "github_gif" ? "gif" : "webp";
      const fileName = extractFilename(outputPath, ext);
      const trimmedFolder = folder.replace(/[\\/]+$/, "");
      setOutputPath(`${trimmedFolder}\\${fileName}`);
    } catch (err) {
      setError(String(err));
    }
  };

  const handleStartExport = async () => {
    if (!outputPath.trim() || exporting) {
      return;
    }
    setExporting(true);
    setError(null);
    setResult(null);
    setProgress(null);
    setCopiedToast(false);

    try {
      const res = await startExport({
        project_dir: loaded.project_dir,
        output_path: outputPath.trim(),
        format,
        resolution: format === "mp4" ? resolution : "1080p",
        fps:
          format === "mp4"
            ? parseInt(mp4Fps, 10)
            : format === "webp"
              ? parseInt(webpFps, 10)
              : 20,
        webp_quality: 82,
        include_system_audio: includeSystemAudio,
        include_mic_audio: includeMicAudio,
        project_override: loaded.project,
      });
      setResult(res);
    } catch (err) {
      const msg = String(err);
      if (!msg.toLowerCase().includes("cancelled")) {
        setError(msg);
      }
    } finally {
      setExporting(false);
    }
  };

  const handleCancel = async () => {
    await cancelExport();
  };

  const handleCopyClipboard = async () => {
    if (!result) {
      return;
    }
    try {
      await copyFileToClipboard(result.output_path);
      setCopiedToast(true);
      setTimeout(() => setCopiedToast(false), 3000);
    } catch (err) {
      setError(`Clipboard copy failed: ${String(err)}`);
    }
  };

  const handleReveal = async () => {
    if (!result) {
      return;
    }
    try {
      await revealInExplorer(result.output_path);
    } catch (err) {
      setError(`Could not open Explorer: ${String(err)}`);
    }
  };

  const trimmedDur = Math.max(
    0.1,
    (loaded.project.trim.out_sec > loaded.project.trim.in_sec
      ? loaded.project.trim.out_sec
      : loaded.events.duration_sec) - loaded.project.trim.in_sec
  );
  const clickSfxOn =
    (loaded.project.audio?.click_sfx_enabled ?? true) &&
    (loaded.project.audio?.click_sfx_volume ?? 0.45) > 0.01;
  const zoomSfxOn =
    (loaded.project.audio?.zoom_sfx_enabled ?? false) &&
    (loaded.project.audio?.zoom_sfx_volume ?? 0.2) > 0.01;

  const formatCards: readonly {
    value: ExportFormat;
    title: string;
    desc: string;
  }[] = [
    {
      value: "mp4",
      title: t("export.mp4Title"),
      desc: t("export.mp4Desc"),
    },
    {
      value: "github_gif",
      title: t("export.format.gif"),
      desc: t("export.gifDesc"),
    },
    {
      value: "webp",
      title: t("export.webpTitle"),
      desc: t("export.webpDesc"),
    },
  ];

  const resOptions = [
    { value: "source" as ExportResolution, label: t("export.res.source") },
    { value: "1080p" as ExportResolution, label: "1080p" },
    { value: "4k" as ExportResolution, label: "4K" },
  ] as const;

  const encoderShort = ffmpegStatus?.available
    ? shortEncoderLabel(ffmpegStatus.detected_encoder)
    : null;
  const isHwEncoder =
    encoderShort !== null && encoderShort !== "x264";

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[rgba(5,11,24,0.72)] p-4 backdrop-blur-sm"
      onClick={() => {
        if (!exporting) {
          setExportModalOpen(false);
        }
      }}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-[520px] rounded-2xl border border-[rgba(216,226,240,0.16)] bg-[#0A1631] p-6 shadow-[0_28px_80px_rgba(2,6,16,0.85)]"
      >
        <div className="mb-5 flex items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <h2 className="text-[15px] font-semibold tracking-[-0.015em] text-[#D8E2F0]">
              {t("export.titleFull")}
            </h2>
            {encoderShort && (
              <span className="font-mono-time rounded-md border border-[rgba(216,226,240,0.14)] bg-[#0E1C3D] px-2 py-0.5 text-[10.5px] font-medium text-[#B9BFCB]">
                {isHwEncoder
                  ? t("export.hardwareBadge", { encoder: encoderShort })
                  : encoderShort}
              </span>
            )}
          </div>
          <StudioButton
            variant="ghost"
            size="icon"
            disabled={exporting}
            onClick={() => setExportModalOpen(false)}
            aria-label={t("window.close")}
          >
            <X className="h-4 w-4" strokeWidth={1.75} />
          </StudioButton>
        </div>

        <div className="space-y-4">
          <FfmpegSetupCard compact />

          {error && (
            <div className="rounded-lg border border-[#DC2626]/35 bg-[#DC2626]/12 px-3 py-2 text-[12px] text-[#FCA5A5]">
              {error}
            </div>
          )}

          {result ? (
            <div className="space-y-4">
              <div className="rounded-xl border border-[rgba(216,226,240,0.10)] bg-[#050B18]/75 p-4">
                <div className="flex items-center justify-between">
                  <span className="inline-flex items-center gap-2 text-[13px] font-semibold text-[#D8E2F0]">
                    <span className="flex h-5 w-5 items-center justify-center rounded-full bg-[#1B3A73] text-[#D8E2F0]">
                      <Check className="h-3 w-3" strokeWidth={2.5} />
                    </span>
                    {t("export.complete")}
                  </span>
                  <span
                    dir="ltr"
                    className="font-mono-time text-[12.5px] font-semibold text-[#D8E2F0]"
                  >
                    {formatBytes(result.file_size_bytes)}
                  </span>
                </div>

                <div
                  dir="ltr"
                  className="font-mono-time mt-2.5 flex flex-wrap items-center gap-1.5 text-[11px] text-[#B9BFCB]"
                >
                  <span>
                    {result.width}×{result.height}
                  </span>
                  <span>·</span>
                  <span>{result.fps} fps</span>
                  <span>·</span>
                  <span>{result.duration_sec.toFixed(2)}s</span>
                  <span>·</span>
                  <span>
                    {t("export.renderElapsed", {
                      sec: result.elapsed_sec.toFixed(1),
                    })}
                  </span>
                </div>

                <div
                  dir="ltr"
                  className="font-mono-time mt-2 truncate text-[11px] text-[rgba(185,191,203,0.65)]"
                >
                  {result.output_path}
                </div>
              </div>

              <div className="flex items-center gap-2.5">
                <StudioButton
                  variant="primary"
                  size="md"
                  onClick={() => void handleCopyClipboard()}
                  className="flex-1"
                >
                  {copiedToast ? (
                    <>
                      <Check className="h-4 w-4" strokeWidth={2.2} />
                      <span>{t("export.copied")}</span>
                    </>
                  ) : (
                    <>
                      <ClipboardCopy className="h-4 w-4" strokeWidth={1.75} />
                      <span>{t("export.copyFileHint")}</span>
                    </>
                  )}
                </StudioButton>

                <StudioButton
                  variant="surface"
                  size="md"
                  onClick={() => void handleReveal()}
                >
                  <FolderOpen className="h-4 w-4" strokeWidth={1.65} />
                  <span>{t("export.revealInFolder")}</span>
                </StudioButton>
              </div>

              <StudioButton
                variant="ghost"
                size="sm"
                onClick={() => {
                  setResult(null);
                  setProgress(null);
                }}
                className="w-full"
              >
                {t("export.another")}
              </StudioButton>
            </div>
          ) : exporting ? (
            <div className="space-y-4 py-1">
              <div className="space-y-2.5 rounded-xl border border-[rgba(216,226,240,0.09)] bg-[#050B18]/75 p-4">
                <div className="flex items-center justify-between text-[12.5px]">
                  <span className="truncate font-medium text-[#D8E2F0]">
                    {progress?.detail ?? t("export.preparing")}
                  </span>
                  <span
                    dir="ltr"
                    className="font-mono-time ms-3 text-[12px] font-semibold text-[#D8E2F0]"
                  >
                    {Math.round(progress?.percent ?? 0)}%
                  </span>
                </div>

                <div
                  dir="ltr"
                  className="h-2 w-full overflow-hidden rounded-full bg-[#0A1631]"
                >
                  <div
                    className="h-full rounded-full transition-all duration-140"
                    style={{
                      width: `${Math.min(100, Math.max(3, progress?.percent ?? 3))}%`,
                      background:
                        "linear-gradient(90deg, #1B3A73 0%, #244B91 65%, #D8E2F0 100%)",
                    }}
                  />
                </div>

                <div
                  dir="ltr"
                  className="font-mono-time flex items-center justify-between text-[11px] text-[rgba(185,191,203,0.68)]"
                >
                  <span>
                    {progress?.current_frame ?? 0} / {progress?.total_frames ?? 0}
                  </span>
                  <span>
                    {progress && progress.fps > 0
                      ? `${progress.fps.toFixed(1)} fps · ${progress.eta_sec.toFixed(1)}s`
                      : t("export.starting")}
                  </span>
                </div>
              </div>

              <StudioButton
                variant="danger-subtle"
                size="md"
                onClick={() => void handleCancel()}
                className="w-full"
              >
                {t("common.cancel")}
              </StudioButton>
            </div>
          ) : (
            <>
              {/* 3 Descriptive Format Cards */}
              <div>
                <div className="mb-2 text-[11px] font-semibold uppercase tracking-[0.07em] text-[rgba(185,191,203,0.65)]">
                  {t("export.format")}
                </div>
                <div className="grid grid-cols-3 gap-2.5">
                  {formatCards.map((card) => {
                    const active = format === card.value;
                    return (
                      <button
                        key={card.value}
                        type="button"
                        onClick={() => setFormat(card.value)}
                        className={`flex cursor-pointer flex-col items-start rounded-xl border p-3 text-start transition-colors duration-140 ${
                          active
                            ? "border-[#D8E2F0]/60 bg-[#1B3A73]/55"
                            : "border-[rgba(216,226,240,0.09)] bg-[#0E1C3D]/65 hover:border-[rgba(216,226,240,0.22)] hover:bg-[#14264F]/75"
                        }`}
                      >
                        <div className="flex w-full items-center justify-between gap-1">
                          <span className="text-[12.5px] font-semibold text-[#D8E2F0]">
                            {card.title}
                          </span>
                          {active && (
                            <span className="h-2 w-2 shrink-0 rounded-full bg-[#D8E2F0]" />
                          )}
                        </div>
                        <span className="mt-1 text-[11px] leading-snug text-[#B9BFCB]">
                          {card.desc}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>

              {format === "mp4" && (
                <div className="grid grid-cols-[1.4fr_1fr] gap-3">
                  <div className="space-y-1.5">
                    <div className="text-[11px] font-semibold uppercase tracking-[0.07em] text-[rgba(185,191,203,0.65)]">
                      {t("export.resolution")}
                    </div>
                    <SegmentedControl
                      size="sm"
                      mono
                      ltr
                      value={resolution}
                      onChange={setResolution}
                      options={resOptions}
                    />
                  </div>

                  <div className="space-y-1.5">
                    <div className="text-[11px] font-semibold uppercase tracking-[0.07em] text-[rgba(185,191,203,0.65)]">
                      {t("export.frameRate")}
                    </div>
                    <SegmentedControl
                      size="sm"
                      mono
                      ltr
                      value={mp4Fps}
                      onChange={setMp4Fps}
                      options={MP4_FPS_OPTIONS}
                    />
                  </div>
                </div>
              )}

              {format === "github_gif" && (
                <div className="rounded-xl border border-[rgba(216,226,240,0.09)] bg-[#050B18]/70 px-3.5 py-2.5 text-[11.5px] text-[#B9BFCB]">
                  {t("export.gifNote")}
                </div>
              )}

              {format === "webp" && (
                <div className="space-y-1.5">
                  <div className="text-[11px] font-semibold uppercase tracking-[0.07em] text-[rgba(185,191,203,0.65)]">
                    {t("export.frameRate")}
                  </div>
                  <SegmentedControl
                    size="sm"
                    mono
                    ltr
                    value={webpFps}
                    onChange={setWebpFps}
                    options={WEBP_FPS_OPTIONS}
                  />
                </div>
              )}

              {/* Friendly Human-Readable Export Summary Strip */}
              <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[rgba(216,226,240,0.09)] bg-[#050B18]/75 px-3.5 py-2.5 text-[12px]">
                <div className="flex flex-wrap items-center gap-2 text-[#D8E2F0]">
                  <span className="font-mono-time">
                    {t("export.trimmedMeta", { sec: trimmedDur.toFixed(2) })}
                  </span>
                  <span className="text-[rgba(185,191,203,0.5)]">·</span>
                  <span>
                    {t("export.zoomKeyframes", {
                      count: loaded.project.zoom_segments.length,
                    })}
                  </span>
                  {format === "mp4" && clickSfxOn && (
                    <>
                      <span className="text-[rgba(185,191,203,0.5)]">·</span>
                      <span className="text-[#B9BFCB]">
                        {t("export.clickSoundOn")}
                      </span>
                    </>
                  )}
                  {format === "mp4" && zoomSfxOn && (
                    <>
                      <span className="text-[rgba(185,191,203,0.5)]">·</span>
                      <span className="text-[#B9BFCB]">
                        {t("export.whooshOn")}
                      </span>
                    </>
                  )}
                </div>
              </div>

              {format === "mp4" &&
                (loaded.system_audio_path || loaded.mic_audio_path) && (
                  <div className="space-y-0.5">
                    {loaded.system_audio_path && (
                      <StudioToggleRow
                        label={t("inspector.systemAudio")}
                        icon={Volume2}
                        checked={includeSystemAudio}
                        onToggle={() => setIncludeSystemAudio((v) => !v)}
                      />
                    )}
                    {loaded.mic_audio_path && (
                      <StudioToggleRow
                        label={t("inspector.microphone")}
                        icon={Mic}
                        checked={includeMicAudio}
                        onToggle={() => setIncludeMicAudio((v) => !v)}
                      />
                    )}
                  </div>
                )}

              {/* Save Location + Native Choose Folder Button */}
              <div className="space-y-1.5">
                <div className="text-[11px] font-semibold uppercase tracking-[0.07em] text-[rgba(185,191,203,0.65)]">
                  {t("export.saveLocation")}
                </div>
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    dir="ltr"
                    value={outputPath}
                    onChange={(e) => setOutputPath(e.target.value)}
                    className="font-mono-time studio-recessed flex-1 rounded-lg px-3 py-2 text-[11.5px] text-[#D8E2F0] outline-none transition-colors focus:border-[#244B91]"
                  />
                  <StudioButton
                    variant="surface"
                    size="sm"
                    onClick={() => void handleChooseFolder()}
                    className="h-[34px] shrink-0"
                  >
                    <FolderOpen className="h-3.5 w-3.5 text-[#B9BFCB]" strokeWidth={1.65} />
                    <span>{t("export.chooseFolder")}</span>
                  </StudioButton>
                </div>
              </div>

              {/* Primary Export CTA + Post-Export Workflow Hint */}
              <div className="space-y-2.5 pt-1">
                <StudioButton
                  variant="primary"
                  size="md"
                  disabled={
                    !outputPath.trim() ||
                    (ffmpegStatus !== null && !ffmpegStatus.available)
                  }
                  onClick={() => void handleStartExport()}
                  className="h-10 w-full rounded-xl text-[13px]"
                >
                  <Download className="h-4 w-4" strokeWidth={2} />
                  <span>
                    {format === "mp4"
                      ? t("export.actionMp4", { fps: mp4Fps })
                      : format === "github_gif"
                        ? t("export.actionGif")
                        : t("export.actionWebp", { fps: webpFps })}
                  </span>
                </StudioButton>

                <div className="flex flex-wrap items-center justify-center gap-2.5 text-[11.5px] text-[rgba(185,191,203,0.65)]">
                  <span>{t("export.afterExport")}</span>
                  <span className="inline-flex items-center gap-1 text-[#B9BFCB]">
                    <ClipboardCopy className="h-3 w-3" strokeWidth={1.75} />
                    {t("export.copyFileHint")}
                  </span>
                  <span>·</span>
                  <span className="inline-flex items-center gap-1 text-[#B9BFCB]">
                    <FolderOpen className="h-3 w-3" strokeWidth={1.75} />
                    {t("export.revealInFolder")}
                  </span>
                </div>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
