import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  AppWindow,
  ArrowRight,
  Check,
  Crop,
  EyeOff,
  FolderOpen,
  Mic,
  MicOff,
  Monitor,
  RefreshCw,
  Square,
  Timer,
  Volume2,
} from "lucide-react";
import { getRecordingStatus, openRecordingsFolder } from "../../api/tauri";
import { useI18n } from "../../i18n";
import { formatMmSs } from "../../store/playbackEngine";
import { useStudioStore } from "../../store/studioStore";
import { FfmpegSetupCard } from "../ui/FfmpegSetupCard";
import { LanguageSwitcher } from "../ui/LanguageSwitcher";
import { SegmentedControl } from "../ui/SegmentedControl";
import { StudioButton } from "../ui/StudioButton";
import { StudioSwitch } from "../ui/StudioSwitch";
import { WindowControls } from "../ui/WindowControls";

type TargetTab = "displays" | "windows" | "region";

function formatAspectLabel(ratio: string): string {
  switch (ratio) {
    case "ratio16x9":
      return "16:9";
    case "ratio4x3":
      return "4:3";
    case "ratio1x1":
      return "1:1";
    case "ratio9x16":
      return "9:16";
    default:
      return "16:9";
  }
}

function computeDisplayAspect(w: number, h: number): string {
  if (w <= 0 || h <= 0) return "16:9";
  const r = w / h;
  if (Math.abs(r - 16 / 9) < 0.08) return "16:9";
  if (Math.abs(r - 16 / 10) < 0.08) return "16:10";
  if (Math.abs(r - 21 / 9) < 0.12) return "21:9";
  if (Math.abs(r - 4 / 3) < 0.08) return "4:3";
  if (Math.abs(r - 9 / 16) < 0.08) return "9:16";
  return `${Math.round(r * 10) / 10}:1`;
}

function formatDurationHuman(sec: number): string {
  const s = Math.max(0, Math.round(sec));
  if (s < 60) {
    return `${s}s`;
  }
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}m ${rem.toString().padStart(2, "0")}s`;
}

const isTauriRuntime = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function CaptureHome() {
  const { t } = useI18n();
  const {
    targets,
    loadingTargets,
    selectedTarget,
    selectedRegion,
    captureSystemAudio,
    captureMicAudio,
    excludeFromCapture,
    excludeApplied,
    countdownEnabled,
    countdownActive,
    recordingStatus,
    recentProjects,
    ffmpegStatus,
    refreshTargets,
    selectTarget,
    launchRegionSelector,
    toggleCaptureSystemAudio,
    toggleCaptureMicAudio,
    toggleExcludeFromCapture,
    toggleCountdownEnabled,
    beginRecording,
    finishRecording,
    pollRecordingElapsed,
    openProject,
  } = useStudioStore();

  const [tab, setTab] = useState<TargetTab>(
    selectedTarget?.kind === "region" ? "region" : "displays"
  );

  useEffect(() => {
    if (selectedTarget?.kind === "region") {
      setTab("region");
    }
  }, [selectedTarget]);

  useEffect(() => {
    if (!recordingStatus.is_recording) {
      return;
    }
    const id = setInterval(async () => {
      try {
        const st = await getRecordingStatus();
        if (st.is_recording) {
          pollRecordingElapsed(st.elapsed_sec, st.frames_encoded);
        }
      } catch {
        // Ignore transient poll errors
      }
    }, 250);
    return () => clearInterval(id);
  }, [recordingStatus.is_recording, pollRecordingElapsed]);

  const handleTitlebarDoubleClick = () => {
    if (isTauriRuntime()) {
      void getCurrentWindow().toggleMaximize();
    }
  };

  // Active Recording HUD (Redesigned Floating Studio Bar)
  if (recordingStatus.is_recording) {
    return (
      <div className="flex h-full w-full flex-col bg-[#050B18]">
        <header
          data-tauri-drag-region
          onDoubleClick={handleTitlebarDoubleClick}
          className="flex h-[44px] shrink-0 items-center justify-between border-b border-[rgba(216,226,240,0.09)] bg-[#0A1631] ps-4 pe-2"
        >
          <div
            data-tauri-drag-region
            className="flex items-center gap-2 text-[13px] font-semibold tracking-[-0.015em] text-[#D8E2F0]"
          >
            <span className="h-2.5 w-2.5 rounded-full bg-[#DC2626]" />
            <span>Silq</span>
          </div>
          <div className="flex items-center gap-1.5">
            <LanguageSwitcher />
            <span className="h-3.5 w-px bg-[rgba(216,226,240,0.10)]" />
            <WindowControls />
          </div>
        </header>

        <div className="flex flex-1 items-center justify-center p-6">
          <div className="flex w-full max-w-[780px] flex-wrap items-center justify-between gap-4 rounded-2xl border border-[rgba(216,226,240,0.20)] bg-[#0A1631]/95 px-5 py-3.5 shadow-[0_20px_50px_rgba(2,6,16,0.82)] backdrop-blur-md">
            {/* Pulsing Dot + Live Tabular Timer + Active Target */}
            <div className="flex min-w-0 items-center gap-3.5">
              <div className="flex items-center gap-2.5">
                <span className="relative flex h-3 w-3 shrink-0 items-center justify-center">
                  <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-[#DC2626] opacity-70" />
                  <span className="relative inline-flex h-2 w-2 rounded-full bg-[#DC2626]" />
                </span>
                <span
                  dir="ltr"
                  className="font-mono-time text-[17px] font-semibold tracking-[-0.02em] text-[#D8E2F0]"
                >
                  {formatMmSs(recordingStatus.elapsed_sec)}
                </span>
              </div>

              <span className="h-5 w-px bg-[rgba(216,226,240,0.12)]" />

              <div className="flex min-w-0 items-center gap-2">
                <Monitor
                  className="h-4 w-4 shrink-0 text-[#B9BFCB]"
                  strokeWidth={1.65}
                />
                <div className="min-w-0">
                  <div
                    dir="auto"
                    className="truncate text-[12.5px] font-medium text-[#D8E2F0]"
                  >
                    {recordingStatus.target_label ?? t("capture.recording")}
                  </div>
                  <div
                    dir="ltr"
                    className="font-mono-time text-[10.5px] text-[rgba(185,191,203,0.65)]"
                  >
                    {t("capture.framesMeta", {
                      count: recordingStatus.frames_encoded,
                    })}
                  </div>
                </div>
              </div>
            </div>

            {/* Clear Status Pills + Stop CTA */}
            <div className="flex flex-wrap items-center gap-2">
              <span
                className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11.5px] font-medium ${
                  captureSystemAudio
                    ? "border-[rgba(216,226,240,0.14)] bg-[#0E1C3D] text-[#D8E2F0]"
                    : "border-[rgba(216,226,240,0.08)] bg-[#050B18]/70 text-[rgba(185,191,203,0.65)]"
                }`}
              >
                <Volume2
                  className={`h-3.5 w-3.5 ${
                    captureSystemAudio ? "text-[#34D399]" : "text-[rgba(185,191,203,0.55)]"
                  }`}
                  strokeWidth={1.7}
                />
                <span>{t("capture.system")}</span>
              </span>

              <span
                className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11.5px] font-medium ${
                  captureMicAudio
                    ? "border-[rgba(216,226,240,0.14)] bg-[#0E1C3D] text-[#D8E2F0]"
                    : "border-[rgba(216,226,240,0.08)] bg-[#050B18]/70 text-[rgba(185,191,203,0.65)]"
                }`}
              >
                {captureMicAudio ? (
                  <Mic className="h-3.5 w-3.5 text-[#34D399]" strokeWidth={1.7} />
                ) : (
                  <MicOff className="h-3.5 w-3.5" strokeWidth={1.65} />
                )}
                <span>
                  {captureMicAudio ? t("capture.mic") : t("capture.micOff")}
                </span>
              </span>

              <button
                type="button"
                onClick={() => void toggleExcludeFromCapture()}
                title={t("capture.hideTooltip")}
                className={`inline-flex cursor-pointer items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11.5px] font-medium transition-colors duration-140 ${
                  excludeFromCapture
                    ? "border-[rgba(216,226,240,0.14)] bg-[#1B3A73]/45 text-[#D8E2F0] hover:bg-[#1B3A73]/65"
                    : "border-[rgba(216,226,240,0.09)] bg-[#050B18]/70 text-[#B9BFCB] hover:text-[#D8E2F0]"
                }`}
              >
                <EyeOff className="h-3.5 w-3.5" strokeWidth={1.65} />
                <span>
                  {excludeFromCapture
                    ? excludeApplied
                      ? t("capture.hiddenFromCapture")
                      : t("capture.hideActive")
                    : t("capture.visibleInCapture")}
                </span>
              </button>

              <span className="mx-0.5 hidden h-5 w-px bg-[rgba(216,226,240,0.12)] sm:inline-block" />

              <StudioButton
                variant="record"
                size="md"
                onClick={() => void finishRecording()}
              >
                <Square className="h-2.5 w-2.5 fill-current" strokeWidth={1.65} />
                <span>{t("capture.stop")}</span>
                <kbd dir="ltr" className="studio-keycap text-white">
                  Ctrl+Shift+R
                </kbd>
              </StudioButton>
            </div>
          </div>
        </div>
      </div>
    );
  }

  const displays = targets?.displays ?? [];
  const windows = targets?.windows ?? [];

  return (
    <div className="flex h-full w-full flex-col bg-[#050B18] text-[#D8E2F0]">
      {/* Frameless Native Windows Top Bar (44px) */}
      <header
        data-tauri-drag-region
        onDoubleClick={handleTitlebarDoubleClick}
        className="flex h-[44px] shrink-0 items-center justify-between border-b border-[rgba(216,226,240,0.09)] bg-[#0A1631] ps-4 pe-2"
      >
        <div
          data-tauri-drag-region
          className="flex items-center gap-2.5 text-[13.5px] font-semibold tracking-[-0.015em] text-[#D8E2F0]"
          title={
            ffmpegStatus?.available
              ? `${ffmpegStatus.detected_encoder}`
              : undefined
          }
        >
          <span className="h-2.5 w-2.5 rounded-full bg-[#D8E2F0]" />
          <span>Silq</span>
        </div>

        <div className="flex items-center gap-1.5">
          <LanguageSwitcher />
          <span className="h-3.5 w-px bg-[rgba(216,226,240,0.10)]" />
          <WindowControls />
        </div>
      </header>

      {/* Main Centered Stage */}
      <div className="flex flex-1 flex-col items-center justify-center overflow-y-auto px-6 py-7">
        <div className="flex w-full max-w-[900px] flex-col gap-5">
          <FfmpegSetupCard />

          {/* Quiet Workflow Context Header */}
          <div className="flex flex-wrap items-center justify-between gap-3 px-1">
            <div>
              <h1 className="text-[16px] font-semibold tracking-[-0.015em] text-[#D8E2F0]">
                {t("capture.newRecording")}
              </h1>
              <p className="mt-0.5 text-[12px] text-[#B9BFCB]">
                {t("capture.newRecordingSubtitle")}
              </p>
            </div>

            <div className="hidden items-center gap-2 rounded-lg border border-[rgba(216,226,240,0.09)] bg-[#0A1631]/75 px-3 py-1.5 text-[11.5px] text-[#B9BFCB] md:flex">
              <span>
                <span className="font-semibold text-[#D8E2F0]">1.</span>{" "}
                {t("capture.step1")}
              </span>
              <span className="inline-block text-[rgba(185,191,203,0.55)] rtl:rotate-180">→</span>
              <span>
                <span className="font-semibold text-[#D8E2F0]">2.</span>{" "}
                {t("capture.step2")}
              </span>
              <span className="inline-block text-[rgba(185,191,203,0.55)] rtl:rotate-180">→</span>
              <span>
                <span className="font-semibold text-[#D8E2F0]">3.</span>{" "}
                {t("capture.step3")}
              </span>
            </div>
          </div>

          {/* Primary Capture Surface */}
          <section className="overflow-hidden rounded-xl border border-[rgba(216,226,240,0.12)] bg-[#0A1631] shadow-[0_20px_50px_rgba(2,6,16,0.55)]">
            {/* Source Switcher Header */}
            <div className="flex items-center justify-between gap-3 border-b border-[rgba(216,226,240,0.09)] px-4 py-3">
              <div className="w-full max-w-[390px]">
                <SegmentedControl
                  size="sm"
                  value={tab}
                  onChange={setTab}
                  options={[
                    {
                      value: "displays",
                      label: t("capture.displays", { count: displays.length }),
                      icon: Monitor,
                    },
                    {
                      value: "windows",
                      label: t("capture.windows", { count: windows.length }),
                      icon: AppWindow,
                    },
                    {
                      value: "region",
                      label: t("capture.region"),
                      icon: Crop,
                    },
                  ]}
                />
              </div>

              <StudioButton
                variant="surface"
                size="sm"
                disabled={loadingTargets}
                onClick={() => void refreshTargets()}
                title={t("capture.refresh")}
              >
                <RefreshCw
                  className={`h-3.5 w-3.5 ${loadingTargets ? "animate-spin" : ""}`}
                  strokeWidth={1.65}
                />
                <span>{t("capture.refreshLabel")}</span>
              </StudioButton>
            </div>

            {/* Source Picker Body */}
            <div className="p-4">
              {tab === "displays" && (
                <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                  {displays.map((d, idx) => {
                    const isSelected =
                      selectedTarget?.kind === "display" &&
                      selectedTarget.hmonitor === d.hmonitor;
                    const aspectLabel = computeDisplayAspect(
                      d.bounds.width,
                      d.bounds.height
                    );
                    const scalePct = Math.round(d.dpi_scale * 100);
                    return (
                      <button
                        key={d.id}
                        type="button"
                        onClick={() =>
                          selectTarget(
                            { kind: "display", hmonitor: d.hmonitor },
                            d.name
                          )
                        }
                        className={`group flex cursor-pointer flex-col gap-3 rounded-xl border p-3.5 text-start transition-colors duration-140 ${
                          isSelected
                            ? "border-[#D8E2F0]/55 bg-[#1B3A73]/45"
                            : "border-[rgba(216,226,240,0.09)] bg-[#0E1C3D]/65 hover:border-[rgba(216,226,240,0.22)] hover:bg-[#14264F]/75"
                        }`}
                      >
                        {/* Vector Monitor Schematic Preview */}
                        <div
                          dir="ltr"
                          className={`relative flex h-[106px] w-full items-center justify-center overflow-hidden rounded-lg border bg-[#050B18] p-2.5 ${
                            isSelected
                              ? "border-[rgba(216,226,240,0.16)]"
                              : "border-[rgba(216,226,240,0.09)]"
                          }`}
                        >
                          <div
                            className={`flex h-full w-[158px] flex-col overflow-hidden rounded border ${
                              isSelected
                                ? "border-[rgba(216,226,240,0.20)] bg-[#0C1833]"
                                : "border-[rgba(216,226,240,0.12)] bg-[#09132B]"
                            }`}
                          >
                            <div className="flex h-3 items-center gap-1 border-b border-[rgba(216,226,240,0.08)] bg-[#091229] px-1.5">
                              <span className="h-1 w-1 rounded-full bg-[rgba(216,226,240,0.35)]" />
                              <span className="h-1 w-6 rounded-full bg-[rgba(216,226,240,0.18)]" />
                            </div>
                            {idx === 0 ? (
                              <div className="flex flex-1 gap-1.5 p-1.5">
                                <div className="w-7 rounded-sm bg-[#1B3A73]/45" />
                                <div className="flex flex-1 flex-col gap-1">
                                  <div className="h-2 w-3/4 rounded-sm bg-[rgba(216,226,240,0.15)]" />
                                  <div className="flex-1 rounded-sm bg-[rgba(216,226,240,0.06)]" />
                                </div>
                              </div>
                            ) : (
                              <div className="flex flex-1 flex-col gap-1.5 p-1.5">
                                <div className="h-2 w-1/2 rounded-sm bg-[rgba(216,226,240,0.12)]" />
                                <div className="grid flex-1 grid-cols-2 gap-1.5">
                                  <div className="rounded-sm bg-[rgba(216,226,240,0.06)]" />
                                  <div className="rounded-sm bg-[rgba(216,226,240,0.06)]" />
                                </div>
                              </div>
                            )}
                            <div className="flex h-2.5 items-center justify-center gap-1 border-t border-[rgba(216,226,240,0.07)] bg-[#070E20]">
                              <span className="h-1 w-1 rounded-[1px] bg-[#D8E2F0]/65" />
                              <span className="h-1 w-1 rounded-[1px] bg-[#B9BFCB]/35" />
                              <span className="h-1 w-1 rounded-[1px] bg-[#B9BFCB]/35" />
                            </div>
                          </div>

                          <span
                            className={`font-mono-time absolute top-2 right-2 rounded border px-1.5 py-0.5 text-[10px] font-medium ${
                              isSelected
                                ? "border-[rgba(216,226,240,0.16)] bg-[#0A1631]/90 text-[#D8E2F0]"
                                : "border-[rgba(216,226,240,0.10)] bg-[#0A1631]/90 text-[#B9BFCB]"
                            }`}
                          >
                            {aspectLabel}
                          </span>
                        </div>

                        <div className="flex items-center justify-between gap-2">
                          <div className="min-w-0">
                            <div className="flex items-center gap-2">
                              <span
                                dir="auto"
                                className="truncate text-[13px] font-semibold text-[#D8E2F0]"
                              >
                                {d.name.split(" · ")[0]}
                              </span>
                              {isSelected && (
                                <span className="shrink-0 rounded bg-[#1B3A73] px-1.5 py-0.5 text-[10px] font-medium text-[#D8E2F0]">
                                  {t("capture.selected")}
                                </span>
                              )}
                            </div>
                            <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] text-[#B9BFCB]">
                              <span dir="ltr" className="font-mono-time">
                                {d.bounds.width} × {d.bounds.height}
                              </span>
                              <span className="text-[rgba(185,191,203,0.45)]">·</span>
                              <span className="font-mono-time">
                                {t("capture.scalePct", { pct: scalePct })}
                              </span>
                            </div>
                          </div>

                          {isSelected ? (
                            <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-[#D8E2F0] text-[#0A1631]">
                              <Check className="h-3 w-3" strokeWidth={2.5} />
                            </span>
                          ) : (
                            <span className="h-5 w-5 shrink-0 rounded-full border border-[rgba(216,226,240,0.22)]" />
                          )}
                        </div>
                      </button>
                    );
                  })}

                  {displays.length === 0 && (
                    <div className="col-span-full py-10 text-center text-[12.5px] text-[rgba(185,191,203,0.65)]">
                      {t("capture.noDisplays")}
                    </div>
                  )}
                </div>
              )}

              {tab === "windows" && (
                <div className="max-h-[224px] divide-y divide-[rgba(216,226,240,0.07)] overflow-y-auto rounded-lg border border-[rgba(216,226,240,0.08)] bg-[#050B18]/45">
                  {windows.map((w) => {
                    const isSelected =
                      selectedTarget?.kind === "window" &&
                      selectedTarget.hwnd === w.hwnd;
                    return (
                      <button
                        key={w.id}
                        type="button"
                        onClick={() =>
                          selectTarget({ kind: "window", hwnd: w.hwnd }, w.title)
                        }
                        className={`flex w-full cursor-pointer items-center justify-between gap-3 px-3.5 py-2.5 text-start transition-colors duration-140 ${
                          isSelected
                            ? "bg-[#1B3A73]/55 text-[#D8E2F0]"
                            : "hover:bg-[rgba(216,226,240,0.05)]"
                        }`}
                      >
                        <div className="flex min-w-0 items-center gap-3">
                          <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-[rgba(216,226,240,0.10)] bg-[#0E1C3D] text-[#B9BFCB]">
                            <AppWindow className="h-4 w-4" strokeWidth={1.65} />
                          </span>
                          <div className="min-w-0">
                            <div
                              dir="auto"
                              className="truncate text-[12.5px] font-medium text-[#D8E2F0]"
                            >
                              {w.title}
                            </div>
                            <div
                              dir="ltr"
                              className="font-mono-time mt-0.5 text-[11px] text-[rgba(185,191,203,0.68)]"
                            >
                              {w.process_name} · {w.bounds.width} × {w.bounds.height}
                            </div>
                          </div>
                        </div>
                        {isSelected ? (
                          <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-[#D8E2F0] text-[#0A1631]">
                            <Check className="h-3 w-3" strokeWidth={2.5} />
                          </span>
                        ) : (
                          <span className="h-5 w-5 shrink-0 rounded-full border border-[rgba(216,226,240,0.18)]" />
                        )}
                      </button>
                    );
                  })}
                  {windows.length === 0 && (
                    <div className="py-10 text-center text-[12.5px] text-[rgba(185,191,203,0.65)]">
                      {t("capture.noWindows")}
                    </div>
                  )}
                </div>
              )}

              {tab === "region" && (
                <div className="flex flex-wrap items-center justify-between gap-4 rounded-xl border border-[rgba(216,226,240,0.10)] bg-[#0E1C3D]/65 px-4 py-4">
                  <div className="flex min-w-0 items-center gap-3.5">
                    <span className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl border border-[rgba(216,226,240,0.16)] bg-[#050B18] text-[#D8E2F0]">
                      <Crop className="h-5 w-5" strokeWidth={1.65} />
                    </span>
                    <div className="min-w-0">
                      {selectedRegion ? (
                        <>
                          <div className="flex items-center gap-2 text-[13px] font-semibold text-[#D8E2F0]">
                            <span dir="ltr" className="font-mono-time">
                              {selectedRegion.bounds.width} ×{" "}
                              {selectedRegion.bounds.height}
                            </span>
                            {selectedTarget?.kind === "region" && (
                              <span className="rounded bg-[#1B3A73] px-1.5 py-0.5 text-[10px] font-medium text-[#D8E2F0]">
                                {t("capture.selected")}
                              </span>
                            )}
                          </div>
                          <div
                            dir="ltr"
                            className="font-mono-time mt-0.5 text-[11px] text-[#B9BFCB]"
                          >
                            {selectedRegion.display_name} · (
                            {selectedRegion.bounds.x}, {selectedRegion.bounds.y})
                            {" · "}
                            {t("capture.scalePct", {
                              pct: Math.round(selectedRegion.dpi_scale * 100),
                            })}
                          </div>
                        </>
                      ) : (
                        <>
                          <div className="text-[13px] font-semibold text-[#D8E2F0]">
                            {t("capture.customRegion")}
                          </div>
                          <div className="mt-0.5 text-[11.5px] text-[#B9BFCB]">
                            {t("capture.regionHint")}
                          </div>
                        </>
                      )}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-2">
                    {selectedRegion && selectedTarget?.kind !== "region" && (
                      <StudioButton
                        variant="surface"
                        size="sm"
                        onClick={() =>
                          selectTarget(
                            selectedRegion.target,
                            selectedRegion.label
                          )
                        }
                      >
                        {t("capture.useRegion")}
                      </StudioButton>
                    )}
                    <StudioButton
                      variant={selectedRegion ? "sapphire" : "primary"}
                      size="sm"
                      onClick={() => void launchRegionSelector()}
                    >
                      <Crop className="h-3.5 w-3.5" strokeWidth={1.75} />
                      <span>
                        {selectedRegion
                          ? t("capture.reselect")
                          : t("capture.selectRegion")}
                      </span>
                    </StudioButton>
                  </div>
                </div>
              )}
            </div>

            {/* Pre-Recording Options & Start Recording CTA Bar */}
            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[rgba(216,226,240,0.09)] bg-[#081228] px-4 py-3.5">
              <div className="flex flex-wrap items-center gap-x-3.5 gap-y-2.5">
                {/* System Audio */}
                <div
                  role="button"
                  tabIndex={0}
                  onClick={toggleCaptureSystemAudio}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      toggleCaptureSystemAudio();
                    }
                  }}
                  className="flex cursor-pointer items-center gap-2"
                >
                  <span
                    className={`flex h-7 w-7 items-center justify-center rounded-lg border ${
                      captureSystemAudio
                        ? "border-[rgba(216,226,240,0.12)] bg-[#0E1C3D] text-[#D8E2F0]"
                        : "border-[rgba(216,226,240,0.08)] bg-[#050B18] text-[#B9BFCB]"
                    }`}
                  >
                    <Volume2 className="h-3.5 w-3.5" strokeWidth={1.65} />
                  </span>
                  <div className="me-0.5 text-start">
                    <div
                      className={`text-[12px] leading-tight font-medium ${
                        captureSystemAudio ? "text-[#D8E2F0]" : "text-[#B9BFCB]"
                      }`}
                    >
                      {t("capture.systemAudio")}
                    </div>
                    <div className="text-[10.5px] leading-tight text-[rgba(185,191,203,0.65)]">
                      {captureSystemAudio ? t("capture.appSound") : t("common.off")}
                    </div>
                  </div>
                  <StudioSwitch
                    checked={captureSystemAudio}
                    onChange={toggleCaptureSystemAudio}
                    ariaLabel={t("capture.systemAudio")}
                  />
                </div>

                {/* Microphone */}
                <div
                  role="button"
                  tabIndex={0}
                  onClick={toggleCaptureMicAudio}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      toggleCaptureMicAudio();
                    }
                  }}
                  className="flex cursor-pointer items-center gap-2"
                >
                  <span
                    className={`flex h-7 w-7 items-center justify-center rounded-lg border ${
                      captureMicAudio
                        ? "border-[rgba(216,226,240,0.12)] bg-[#0E1C3D] text-[#D8E2F0]"
                        : "border-[rgba(216,226,240,0.08)] bg-[#050B18] text-[#B9BFCB]"
                    }`}
                  >
                    <Mic className="h-3.5 w-3.5" strokeWidth={1.65} />
                  </span>
                  <div className="me-0.5 text-start">
                    <div
                      className={`text-[12px] leading-tight font-medium ${
                        captureMicAudio ? "text-[#D8E2F0]" : "text-[#B9BFCB]"
                      }`}
                    >
                      {t("capture.microphone")}
                    </div>
                    <div className="text-[10.5px] leading-tight text-[rgba(185,191,203,0.65)]">
                      {captureMicAudio ? t("capture.micOn") : t("common.off")}
                    </div>
                  </div>
                  <StudioSwitch
                    checked={captureMicAudio}
                    onChange={toggleCaptureMicAudio}
                    ariaLabel={t("capture.microphone")}
                  />
                </div>

                {/* Hide Silq */}
                <div
                  role="button"
                  tabIndex={0}
                  title={t("capture.hideTooltip")}
                  onClick={() => void toggleExcludeFromCapture()}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      void toggleExcludeFromCapture();
                    }
                  }}
                  className="flex cursor-pointer items-center gap-2"
                >
                  <span
                    className={`flex h-7 w-7 items-center justify-center rounded-lg border ${
                      excludeFromCapture
                        ? "border-[rgba(216,226,240,0.12)] bg-[#0E1C3D] text-[#D8E2F0]"
                        : "border-[rgba(216,226,240,0.08)] bg-[#050B18] text-[#B9BFCB]"
                    }`}
                  >
                    <EyeOff className="h-3.5 w-3.5" strokeWidth={1.65} />
                  </span>
                  <div className="me-0.5 text-start">
                    <div
                      className={`text-[12px] leading-tight font-medium ${
                        excludeFromCapture ? "text-[#D8E2F0]" : "text-[#B9BFCB]"
                      }`}
                    >
                      {t("capture.hideSilq")}
                    </div>
                    <div className="text-[10.5px] leading-tight text-[rgba(185,191,203,0.65)]">
                      {excludeFromCapture
                        ? t("capture.fromVideo")
                        : t("capture.visibleShort")}
                    </div>
                  </div>
                  <StudioSwitch
                    checked={excludeFromCapture}
                    onChange={() => void toggleExcludeFromCapture()}
                    ariaLabel={t("capture.hideSilq")}
                  />
                </div>

                {/* 3s Countdown Pill */}
                <button
                  type="button"
                  onClick={() => void toggleCountdownEnabled()}
                  title={t("capture.countdownTooltip")}
                  className={`inline-flex h-[32px] cursor-pointer items-center gap-1.5 rounded-lg border px-2.5 text-[12px] font-medium transition-colors duration-140 ${
                    countdownEnabled
                      ? "border-[rgba(216,226,240,0.22)] bg-[#1B3A73]/65 text-[#D8E2F0] hover:bg-[#1B3A73]"
                      : "border-[rgba(216,226,240,0.10)] bg-[#050B18] text-[#B9BFCB] hover:text-[#D8E2F0]"
                  }`}
                >
                  <Timer className="h-3.5 w-3.5 shrink-0" strokeWidth={1.65} />
                  <span>
                    {countdownEnabled
                      ? t("capture.countdownLabel")
                      : t("capture.countdownOff")}
                  </span>
                </button>
              </div>

              <StudioButton
                variant="record"
                size="md"
                disabled={
                  !selectedTarget ||
                  countdownActive ||
                  (ffmpegStatus !== null && !ffmpegStatus.available)
                }
                onClick={() => void beginRecording()}
              >
                <span className="h-2.5 w-2.5 rounded-full bg-white" />
                <span>
                  {countdownActive
                    ? t("capture.starting")
                    : t("capture.startRecording")}
                </span>
                <kbd
                  dir="ltr"
                  className="studio-keycap border-white/25 text-white"
                >
                  Ctrl+Shift+R
                </kbd>
              </StudioButton>
            </div>
          </section>

          {/* Recent Recordings with Visual Aspect Thumbnails & Human Metadata */}
          {recentProjects.length > 0 && (
            <section className="flex flex-col gap-2">
              <div className="flex items-center justify-between px-1">
                <div className="flex items-center gap-2">
                  <h2 className="text-[11px] font-semibold uppercase tracking-[0.07em] text-[rgba(185,191,203,0.65)]">
                    {t("capture.recent")}
                  </h2>
                  <span className="font-mono-time rounded border border-[rgba(216,226,240,0.09)] bg-[#0A1631] px-1.5 py-0.5 text-[10.5px] text-[#B9BFCB]">
                    {recentProjects.length}
                  </span>
                </div>

                <button
                  type="button"
                  onClick={() => {
                    if (isTauriRuntime()) {
                      void openRecordingsFolder();
                    }
                  }}
                  className="inline-flex cursor-pointer items-center gap-1.5 rounded-md px-2 py-1 text-[11.5px] font-medium text-[#B9BFCB] transition-colors duration-140 hover:bg-[rgba(216,226,240,0.06)] hover:text-[#D8E2F0]"
                >
                  <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.65} />
                  <span>{t("capture.openFolder")}</span>
                </button>
              </div>

              <div className="divide-y divide-[rgba(216,226,240,0.08)] overflow-hidden rounded-xl border border-[rgba(216,226,240,0.10)] bg-[#0A1631]/85">
                {recentProjects.slice(0, 5).map((item) => {
                  const isVertical = item.aspect_ratio === "ratio9x16";
                  const isSquare = item.aspect_ratio === "ratio1x1";
                  const aspectTxt =
                    item.aspect_ratio === "native"
                      ? t("common.native")
                      : formatAspectLabel(item.aspect_ratio);

                  return (
                    <button
                      key={item.project_dir}
                      type="button"
                      onClick={() => void openProject(item.project_dir)}
                      className="group flex w-full cursor-pointer items-center justify-between gap-4 px-4 py-3 text-start transition-colors duration-140 hover:bg-[#0E1C3D]/65"
                    >
                      <div className="flex min-w-0 items-center gap-3.5">
                        {/* Clean Aspect-Ratio Mini Thumbnail */}
                        <div className="flex h-10 w-16 shrink-0 items-center justify-center rounded-md border border-[rgba(216,226,240,0.14)] bg-gradient-to-br from-[#0F1117] via-[#1C2330] to-[#283141] p-1.5">
                          <div
                            className={`rounded-[2px] border border-[rgba(216,226,240,0.24)] bg-[#0A1631]/90 ${
                              isVertical
                                ? "h-full w-4"
                                : isSquare
                                  ? "h-full w-7"
                                  : "h-full w-full"
                            }`}
                          />
                        </div>

                        <div className="min-w-0">
                          <div
                            dir="auto"
                            className="truncate text-[13px] font-medium text-[#D8E2F0]"
                          >
                            {item.name}
                          </div>
                          <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] text-[#B9BFCB]">
                            <span dir="ltr" className="font-mono-time">
                              {formatDurationHuman(item.duration_sec)}
                            </span>
                            <span className="text-[rgba(185,191,203,0.45)]">·</span>
                            <span dir="ltr" className="font-mono-time">
                              {aspectTxt}
                            </span>
                            <span className="text-[rgba(185,191,203,0.45)]">·</span>
                            <span className="font-medium text-[#D8E2F0]">
                              {t("capture.zoomCount", { count: item.zoom_count })}
                            </span>
                          </div>
                        </div>
                      </div>

                      <span className="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-[rgba(216,226,240,0.12)] bg-[#0E1C3D] px-2.5 py-1 text-[11.5px] font-medium text-[#D8E2F0] transition-colors duration-140 group-hover:border-[#244B91] group-hover:bg-[#1B3A73]">
                        <span>{t("capture.openInStudio")}</span>
                        <ArrowRight
                          className="h-3 w-3 rtl:rotate-180"
                          strokeWidth={1.8}
                        />
                      </span>
                    </button>
                  );
                })}
              </div>
            </section>
          )}

          {/* Subtle Shortcut Discovery Strip */}
          <div className="flex flex-wrap items-center justify-center gap-5 pt-0.5 text-[11.5px] text-[rgba(185,191,203,0.65)]">
            <span className="flex items-center gap-1.5">
              <kbd
                dir="ltr"
                className="font-mono-time rounded border border-[rgba(216,226,240,0.14)] bg-[#0A1631] px-1.5 py-0.5 text-[10.5px] text-[#B9BFCB]"
              >
                Ctrl+Shift+R
              </kbd>
              <span>{t("capture.shortcutStartStop")}</span>
            </span>
            <span className="h-3 w-px bg-[rgba(216,226,240,0.12)]" />
            <span className="flex items-center gap-1.5">
              <kbd
                dir="ltr"
                className="font-mono-time rounded border border-[rgba(216,226,240,0.14)] bg-[#0A1631] px-1.5 py-0.5 text-[10.5px] text-[#B9BFCB]"
              >
                Esc
              </kbd>
              <span>{t("capture.shortcutCancelCountdown")}</span>
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
