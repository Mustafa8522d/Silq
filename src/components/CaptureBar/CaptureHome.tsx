import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  AppWindow,
  Crop,
  EyeOff,
  Mic,
  Monitor,
  RefreshCw,
  Square,
  Timer,
  Volume2,
} from "lucide-react";
import { getRecordingStatus } from "../../api/tauri";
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
      return "Native";
  }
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

  if (recordingStatus.is_recording) {
    return (
      <div className="flex h-full w-full flex-col bg-[#050B18]">
        {/* Frameless drag titlebar */}
        <div
          data-tauri-drag-region
          onDoubleClick={handleTitlebarDoubleClick}
          className="flex h-9 shrink-0 items-center justify-between border-b border-[rgba(216,226,240,0.07)] bg-[#0A1631] px-3"
        >
          <div
            data-tauri-drag-region
            className="flex items-center gap-2 text-[12px] font-medium text-[#D8E2F0]"
          >
            <span className="h-2 w-2 rounded-full bg-[#DC2626]" />
            <span>Silq</span>
          </div>
          <div className="flex items-center gap-1">
            <LanguageSwitcher />
            <WindowControls />
          </div>
        </div>

        <div className="flex flex-1 items-center justify-center p-6">
          <div className="studio-surface w-full max-w-[540px] rounded-[12px] p-4">
            <div className="flex items-center justify-between gap-4">
              <div className="flex min-w-0 items-center gap-3">
                <span className="relative flex h-2.5 w-2.5 shrink-0">
                  <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-[#DC2626] opacity-70" />
                  <span className="relative inline-flex h-2.5 w-2.5 rounded-full bg-[#DC2626]" />
                </span>

                <span dir="ltr" className="font-mono-time text-[18px] font-medium tracking-[-0.02em] text-[#D8E2F0]">
                  {formatMmSs(recordingStatus.elapsed_sec)}
                </span>

                <span className="h-4 w-px bg-[rgba(216,226,240,0.10)]" />

                <div className="min-w-0">
                  <div className="truncate text-[12.5px] font-medium text-[#D8E2F0]">
                    {recordingStatus.target_label ?? t("capture.recording")}
                  </div>
                  <div className="font-mono-time mt-0.5 text-[10.5px] text-[rgba(185,191,203,0.5)]">
                    {t("capture.framesMeta", { count: recordingStatus.frames_encoded })}
                  </div>
                </div>
              </div>

              <StudioButton
                variant="record"
                size="md"
                onClick={() => void finishRecording()}
              >
                <Square className="h-3 w-3 fill-current" strokeWidth={1.65} />
                <span>{t("capture.stop")}</span>
                <kbd dir="ltr" className="studio-keycap text-[#D8E2F0]">Ctrl+Shift+R</kbd>
              </StudioButton>
            </div>

            <div className="mt-3.5 flex items-center justify-between border-t border-[rgba(216,226,240,0.07)] pt-3">
              <div className="flex items-center gap-3.5 text-[11.5px] text-[#B9BFCB]">
                <span className="inline-flex items-center gap-1.5">
                  <Volume2
                    className={`h-[13px] w-[13px] ${
                      captureSystemAudio ? "text-[#D8E2F0]" : "text-[rgba(185,191,203,0.35)]"
                    }`}
                    strokeWidth={1.65}
                  />
                  <span>{t("capture.system")}</span>
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <Mic
                    className={`h-[13px] w-[13px] ${
                      captureMicAudio ? "text-[#D8E2F0]" : "text-[rgba(185,191,203,0.35)]"
                    }`}
                    strokeWidth={1.65}
                  />
                  <span>{t("capture.mic")}</span>
                </span>
              </div>

              <button
                type="button"
                onClick={() => void toggleExcludeFromCapture()}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-[6px] px-2 py-1 text-[11.5px] text-[#B9BFCB] transition-colors duration-140 hover:bg-[rgba(216,226,240,0.06)] hover:text-[#D8E2F0]"
              >
                <EyeOff className="h-[13px] w-[13px]" strokeWidth={1.65} />
                <span>
                  {excludeFromCapture
                    ? excludeApplied
                      ? t("capture.hiddenFromCapture")
                      : t("capture.hideActive")
                    : t("capture.visibleInCapture")}
                </span>
              </button>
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
      {/* Frameless Native Windows Titlebar (36px) */}
      <header
        data-tauri-drag-region
        onDoubleClick={handleTitlebarDoubleClick}
        className="flex h-9 shrink-0 items-center justify-between border-b border-[rgba(216,226,240,0.07)] bg-[#0A1631] ps-3.5 pe-1.5"
      >
        <div
          data-tauri-drag-region
          className="flex items-center gap-2 text-[12.5px] font-medium tracking-[-0.015em] text-[#D8E2F0]"
          title={
            ffmpegStatus?.available
              ? `Encoder: ${ffmpegStatus.detected_encoder}`
              : undefined
          }
        >
          <span className="h-2 w-2 rounded-full bg-[#D8E2F0]" />
          <span>Silq</span>
        </div>

        <div className="flex items-center gap-1">
          <LanguageSwitcher />
          <WindowControls />
        </div>
      </header>

      {/* Poised Compact Native Launcher */}
      <div className="flex flex-1 flex-col items-center justify-center overflow-y-auto px-6 py-8">
        <div className="flex w-full max-w-[640px] flex-col gap-4">
          <FfmpegSetupCard />

          {/* Single Clean Architectural Capture Surface */}
          <section className="studio-surface overflow-hidden rounded-[12px]">
            {/* Target Switcher Header */}
            <div className="flex items-center justify-between gap-3 border-b border-[rgba(216,226,240,0.07)] px-3.5 py-2.5">
              <div className="w-[336px]">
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
                variant="ghost"
                size="icon"
                disabled={loadingTargets}
                onClick={() => void refreshTargets()}
                title={t("capture.refresh")}
                aria-label={t("capture.refresh")}
              >
                <RefreshCw
                  className={`h-[13.5px] w-[13.5px] ${loadingTargets ? "animate-spin" : ""}`}
                  strokeWidth={1.65}
                />
              </StudioButton>
            </div>

            {/* Target List */}
            <div className="p-3">
              {tab === "displays" && (
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  {displays.map((d) => {
                    const isSelected =
                      selectedTarget?.kind === "display" &&
                      selectedTarget.hmonitor === d.hmonitor;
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
                        className={`flex cursor-pointer items-center justify-between gap-3 rounded-[8px] px-3 py-2.5 text-start transition-colors duration-140 ${
                          isSelected
                            ? "border border-[rgba(216,226,240,0.42)] bg-[#1B3A73]/55"
                            : "border border-transparent bg-[#0E1C3D]/75 hover:bg-[#14264F]/80"
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <Monitor
                              className={`h-[14px] w-[14px] shrink-0 ${
                                isSelected ? "text-[#D8E2F0]" : "text-[#B9BFCB]/75"
                              }`}
                              strokeWidth={1.65}
                            />
                            <span className="truncate text-[12.5px] font-medium text-[#D8E2F0]">
                              {d.name.split(" · ")[0]}
                            </span>
                          </div>
                          <div dir="ltr" className="font-mono-time mt-1 text-[10.5px] text-[rgba(185,191,203,0.58)]">
                            {d.bounds.width}×{d.bounds.height} · {d.dpi_scale.toFixed(2)}×
                          </div>
                        </div>
                        <span
                          className={`h-2 w-2 shrink-0 rounded-full transition-colors ${
                            isSelected ? "bg-[#D8E2F0]" : "bg-[rgba(185,191,203,0.2)]"
                          }`}
                        />
                      </button>
                    );
                  })}
                  {displays.length === 0 && (
                    <div className="col-span-full py-8 text-center text-[12px] text-[rgba(185,191,203,0.45)]">
                      {t("capture.noDisplays")}
                    </div>
                  )}
                </div>
              )}
              {tab === "windows" && (
                <div className="max-h-[212px] divide-y divide-[rgba(216,226,240,0.06)] overflow-y-auto">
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
                        className={`flex w-full cursor-pointer items-center justify-between gap-3 rounded-[7px] px-2.5 py-2 text-start transition-colors duration-140 ${
                          isSelected
                            ? "bg-[#1B3A73]/55 text-[#D8E2F0]"
                            : "hover:bg-[rgba(216,226,240,0.04)]"
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="truncate text-[12px] font-medium text-[#D8E2F0]">
                            {w.title}
                          </div>
                          <div dir="ltr" className="font-mono-time text-[10.5px] text-[rgba(185,191,203,0.55)]">
                            {w.process_name} · {w.bounds.width}×{w.bounds.height}
                          </div>
                        </div>
                        <span
                          className={`h-2 w-2 shrink-0 rounded-full ${
                            isSelected ? "bg-[#D8E2F0]" : "bg-transparent"
                          }`}
                        />
                      </button>
                    );
                  })}
                  {windows.length === 0 && (
                    <div className="py-8 text-center text-[12px] text-[rgba(185,191,203,0.45)]">
                      {t("capture.noWindows")}
                    </div>
                  )}
                </div>
              )}
              {tab === "region" && (
                <div className="flex items-center justify-between gap-4 rounded-[8px] border border-[rgba(216,226,240,0.08)] bg-[#0E1C3D]/70 px-3.5 py-3">
                  <div className="min-w-0">
                    {selectedRegion ? (
                      <>
                        <div className="flex items-center gap-2 text-[12.5px] font-medium text-[#D8E2F0]">
                          <Crop
                            className="h-[14px] w-[14px] shrink-0 text-[#D8E2F0]"
                            strokeWidth={1.65}
                          />
                          <span dir="ltr" className="font-mono-time">
                            {selectedRegion.bounds.width} × {selectedRegion.bounds.height}
                          </span>
                        </div>
                        <div dir="ltr" className="font-mono-time mt-1 text-[10.5px] text-[rgba(185,191,203,0.58)]">
                          {selectedRegion.display_name} · ({selectedRegion.bounds.x},{" "}
                          {selectedRegion.bounds.y}) · {selectedRegion.dpi_scale.toFixed(2)}×
                        </div>
                      </>
                    ) : (
                      <>
                        <div className="text-[12.5px] font-medium text-[#D8E2F0]">
                          {t("capture.customRegion")}
                        </div>
                        <div className="mt-0.5 text-[11px] text-[rgba(185,191,203,0.55)]">
                          {t("capture.regionHint")}
                        </div>
                      </>
                    )}
                  </div>

                  <div className="flex shrink-0 items-center gap-2">
                    {selectedRegion && selectedTarget?.kind !== "region" && (
                      <StudioButton
                        variant="ghost"
                        size="sm"
                        onClick={() =>
                          selectTarget(selectedRegion.target, selectedRegion.label)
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
                      <Crop className="h-[13px] w-[13px]" strokeWidth={1.75} />
                      <span>
                        {selectedRegion ? t("capture.reselect") : t("capture.selectRegion")}
                      </span>
                    </StudioButton>
                  </div>
                </div>
              )}
            </div>

            {/* Quiet Bottom Capture Action Bar */}
            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[rgba(216,226,240,0.07)] bg-[#081228] px-3.5 py-2.5">
              <div className="flex items-center gap-3">
                <label className="flex cursor-pointer items-center gap-1.5 text-[12px] font-medium text-[#B9BFCB] hover:text-[#D8E2F0]">
                  <Volume2 className="h-[13.5px] w-[13.5px]" strokeWidth={1.65} />
                  <span>{t("capture.system")}</span>
                  <StudioSwitch
                    checked={captureSystemAudio}
                    onChange={toggleCaptureSystemAudio}
                    ariaLabel={t("capture.system")}
                  />
                </label>

                <label className="flex cursor-pointer items-center gap-1.5 text-[12px] font-medium text-[#B9BFCB] hover:text-[#D8E2F0]">
                  <Mic className="h-[13.5px] w-[13.5px]" strokeWidth={1.65} />
                  <span>{t("capture.mic")}</span>
                  <StudioSwitch
                    checked={captureMicAudio}
                    onChange={toggleCaptureMicAudio}
                    ariaLabel={t("capture.mic")}
                  />
                </label>

                <label
                  title={t("capture.hideTooltip")}
                  className="flex cursor-pointer items-center gap-1.5 text-[12px] font-medium text-[#B9BFCB] hover:text-[#D8E2F0]"
                >
                  <EyeOff className="h-[13.5px] w-[13.5px]" strokeWidth={1.65} />
                  <span>{t("capture.hide")}</span>
                  <StudioSwitch
                    checked={excludeFromCapture}
                    onChange={() => void toggleExcludeFromCapture()}
                    ariaLabel={t("capture.hide")}
                  />
                </label>

                <button
                  type="button"
                  onClick={() => void toggleCountdownEnabled()}
                  title={t("capture.countdownTooltip")}
                  className={`font-mono-time inline-flex h-[24px] cursor-pointer items-center gap-1 rounded-[6px] border px-2 text-[11px] font-medium transition-colors duration-140 ${
                    countdownEnabled
                      ? "border-[rgba(216,226,240,0.22)] bg-[#1B3A73]/65 text-[#D8E2F0]"
                      : "border-[rgba(216,226,240,0.08)] bg-[#0E1C3D]/60 text-[rgba(185,191,203,0.55)] hover:text-[#D8E2F0]"
                  }`}
                >
                  <Timer className="h-3 w-3" strokeWidth={1.7} />
                  <span>{countdownEnabled ? "3s" : t("common.off")}</span>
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
                <span className="h-2 w-2 rounded-full bg-[#D8E2F0]" />
                <span>{countdownActive ? t("capture.starting") : t("capture.record")}</span>
                <kbd dir="ltr" className="studio-keycap text-[#D8E2F0]">Ctrl+Shift+R</kbd>
              </StudioButton>
            </div>
          </section>

          {/* Compact Hairline Recent Recordings List */}
          {recentProjects.length > 0 && (
            <section className="px-0.5">
              <div className="mb-1.5 flex items-center justify-between px-1">
                <span className="text-[11px] font-medium uppercase tracking-[0.08em] text-[rgba(185,191,203,0.45)]">
                  {t("capture.recent")}
                </span>
                <span className="font-mono-time text-[10.5px] text-[rgba(185,191,203,0.45)]">
                  {recentProjects.length}
                </span>
              </div>

              <div className="divide-y divide-[rgba(216,226,240,0.06)] rounded-[10px] border border-[rgba(216,226,240,0.07)] bg-[#0A1631]/70">
                {recentProjects.slice(0, 5).map((item) => (
                  <button
                    key={item.project_dir}
                    type="button"
                    onClick={() => void openProject(item.project_dir)}
                    className="flex w-full cursor-pointer items-center justify-between gap-4 px-3.5 py-2 text-start transition-colors duration-140 first:rounded-t-[10px] last:rounded-b-[10px] hover:bg-[rgba(216,226,240,0.04)]"
                  >
                    <span dir="auto" className="truncate text-[12px] font-medium text-[#D8E2F0]">
                      {item.name}
                    </span>
                    <span dir="ltr" className="font-mono-time shrink-0 text-[11px] text-[rgba(185,191,203,0.58)]">
                      {formatMmSs(item.duration_sec)} ·{" "}
                      {item.aspect_ratio === "native"
                        ? t("common.native")
                        : formatAspectLabel(item.aspect_ratio)}{" "}
                      · {item.zoom_count}z
                    </span>
                  </button>
                ))}
              </div>
            </section>
          )}
        </div>
      </div>
    </div>
  );
}
