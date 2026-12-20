import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ArrowLeft, Columns2, Download, Wand2 } from "lucide-react";
import { useI18n } from "../../i18n";
import { playbackEngine } from "../../store/playbackEngine";
import { useStudioStore } from "../../store/studioStore";
import type { AspectRatio } from "../../types/project";
import { ExportModal } from "../ExportModal/ExportModal";
import { Inspector } from "../Inspector/Inspector";
import { Timeline } from "../Timeline/Timeline";
import { LanguageSwitcher } from "../ui/LanguageSwitcher";
import { SegmentedControl } from "../ui/SegmentedControl";
import { StudioButton } from "../ui/StudioButton";
import { WindowControls } from "../ui/WindowControls";
import { PreviewStage } from "./PreviewStage";

const ASPECT_OPTIONS = [
  { value: "ratio16x9" as AspectRatio, label: "16:9" },
  { value: "ratio4x3" as AspectRatio, label: "4:3" },
  { value: "ratio1x1" as AspectRatio, label: "1:1" },
  { value: "ratio9x16" as AspectRatio, label: "9:16" },
] as const;

const isTauriRuntime = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function StudioEditor() {
  const { t } = useI18n();
  const loaded = useStudioStore((s) => s.loaded);
  const compareRaw = useStudioStore((s) => s.compareRaw);
  const debugOverlay = useStudioStore((s) => s.debugOverlay);
  const savingProject = useStudioStore((s) => s.savingProject);
  const selectedZoomId = useStudioStore((s) => s.selectedZoomId);
  const exportModalOpen = useStudioStore((s) => s.exportModalOpen);
  const returnToCapture = useStudioStore((s) => s.returnToCapture);
  const setCompareRaw = useStudioStore((s) => s.setCompareRaw);
  const toggleDebugOverlay = useStudioStore((s) => s.toggleDebugOverlay);
  const updateProject = useStudioStore((s) => s.updateProject);
  const regenerateAutoZoom = useStudioStore((s) => s.regenerateAutoZoom);
  const deleteZoomSegment = useStudioStore((s) => s.deleteZoomSegment);
  const setExportModalOpen = useStudioStore((s) => s.setExportModalOpen);

  useEffect(() => {
    const isTypingTarget = (el: EventTarget | null) =>
      el instanceof HTMLInputElement ||
      el instanceof HTMLTextAreaElement ||
      (el instanceof HTMLElement && el.isContentEditable);

    const onKeyDown = (e: KeyboardEvent) => {
      if (isTypingTarget(e.target)) {
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "e") {
        e.preventDefault();
        setExportModalOpen(true);
        return;
      }

      if (exportModalOpen) {
        if (e.key === "Escape") {
          setExportModalOpen(false);
        }
        return;
      }

      if (e.code === "Space") {
        e.preventDefault();
        playbackEngine.togglePlay();
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        playbackEngine.stepBy(e.shiftKey ? -1 / 60 : -0.1);
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        playbackEngine.stepBy(e.shiftKey ? 1 / 60 : 0.1);
      } else if (e.key.toLowerCase() === "i" && loaded) {
        e.preventDefault();
        const t = playbackEngine.getCurrentTime();
        updateProject((prev) => ({
          ...prev,
          trim: {
            in_sec: Math.min(t, Math.max(0, prev.trim.out_sec - 0.25)),
            out_sec: prev.trim.out_sec,
          },
        }));
      } else if (e.key.toLowerCase() === "o" && loaded) {
        e.preventDefault();
        const t = playbackEngine.getCurrentTime();
        updateProject((prev) => ({
          ...prev,
          trim: {
            in_sec: prev.trim.in_sec,
            out_sec: Math.max(t, prev.trim.in_sec + 0.25),
          },
        }));
      } else if ((e.key === "Delete" || e.key === "Backspace") && selectedZoomId) {
        e.preventDefault();
        deleteZoomSegment(selectedZoomId);
      } else if (e.key === "Tab") {
        e.preventDefault();
        if (!e.repeat) {
          setCompareRaw(true);
        }
      } else if (
        e.key.toLowerCase() === "d" &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey
      ) {
        e.preventDefault();
        toggleDebugOverlay();
      }
    };

    const onKeyUp = (e: KeyboardEvent) => {
      if (e.key === "Tab") {
        setCompareRaw(false);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [
    loaded,
    selectedZoomId,
    exportModalOpen,
    setCompareRaw,
    toggleDebugOverlay,
    setExportModalOpen,
    updateProject,
    deleteZoomSegment,
  ]);

  if (!loaded) {
    return null;
  }

  const effectiveAspect: AspectRatio =
    loaded.project.aspect_ratio === "native"
      ? "ratio16x9"
      : loaded.project.aspect_ratio;

  const handleTopBarDoubleClick = (e: React.MouseEvent<HTMLElement>) => {
    if ((e.target as HTMLElement).closest("button, input")) {
      return;
    }
    if (isTauriRuntime()) {
      void getCurrentWindow().toggleMaximize();
    }
  };

  return (
    <div className="flex h-full w-full flex-col bg-[#050B18] text-[#D8E2F0]">
      {/* Frameless Native Studio Top Bar (44px) */}
      <header
        data-tauri-drag-region
        onDoubleClick={handleTopBarDoubleClick}
        className="flex h-[44px] shrink-0 items-center justify-between gap-3 border-b border-[rgba(216,226,240,0.07)] bg-[#0A1631] ps-2.5 pe-1.5"
      >
        <div className="flex min-w-0 items-center gap-2">
          <StudioButton
            variant="ghost"
            size="xs"
            onClick={() => void returnToCapture()}
            title={t("editor.backToCapture")}
          >
            <ArrowLeft className="h-[14px] w-[14px] rtl:rotate-180" strokeWidth={1.65} />
            <span>{t("editor.capture")}</span>
          </StudioButton>

          <span className="h-3.5 w-px bg-[rgba(216,226,240,0.09)]" />

          <input
            type="text"
            dir="auto"
            value={loaded.project.name}
            onChange={(e) =>
              updateProject((prev) => ({ ...prev, name: e.target.value }))
            }
            className="w-44 truncate rounded-[6px] border border-transparent bg-transparent px-2 py-0.5 text-[12.5px] font-medium tracking-[-0.015em] text-[#D8E2F0] outline-none transition-colors duration-140 hover:bg-[#0E1C3D]/70 focus:border-[rgba(216,226,240,0.18)] focus:bg-[#0E1C3D]"
          />

          {savingProject && (
            <span className="font-mono-time text-[10px] text-[rgba(185,191,203,0.45)]">
              {t("common.saving")}
            </span>
          )}
          {debugOverlay && (
            <span className="font-mono-time rounded-[5px] border border-[#22C55E]/35 bg-[#22C55E]/12 px-1.5 py-0.5 text-[10px] text-[#86EFAC]">
              DEBUG
            </span>
          )}
        </div>

        {/* Center Aspect Ratio Segmented Switcher */}
        <div
          data-tauri-drag-region
          className="flex flex-1 items-center justify-center"
        >
          <div className="w-[212px]">
            <SegmentedControl
              size="sm"
              mono
              ltr
              value={effectiveAspect}
              onChange={(ratio) =>
                updateProject(
                  (prev) => ({ ...prev, aspect_ratio: ratio }),
                  { recomputeMotion: true, immediate: true }
                )
              }
              options={ASPECT_OPTIONS}
            />
          </div>
        </div>

        {/* Right Actions + Language + Integrated Windows Chrome */}
        <div className="flex items-center gap-1.5">
          <StudioButton
            variant={compareRaw ? "sapphire" : "ghost"}
            size="xs"
            onClick={() => setCompareRaw(!compareRaw)}
            title={t("editor.compareTooltip")}
          >
            <Columns2 className="h-[13.5px] w-[13.5px]" strokeWidth={1.65} />
            <span className="hidden lg:inline">{t("editor.compare")}</span>
          </StudioButton>

          <StudioButton
            variant="ghost"
            size="xs"
            onClick={() => void regenerateAutoZoom()}
            title={t("editor.autoZoomTooltip")}
          >
            <Wand2 className="h-[13.5px] w-[13.5px]" strokeWidth={1.65} />
            <span className="hidden lg:inline">{t("editor.autoZoom")}</span>
          </StudioButton>

          <StudioButton
            variant="primary"
            size="xs"
            onClick={() => setExportModalOpen(true)}
            title={t("editor.exportTooltip")}
          >
            <Download className="h-[13px] w-[13px]" strokeWidth={1.85} />
            <span>{t("editor.export")}</span>
          </StudioButton>

          <span className="mx-1 h-3.5 w-px bg-[rgba(216,226,240,0.09)]" />

          <LanguageSwitcher />
          <WindowControls />
        </div>
      </header>

      {/* Main Middle Row: Maximum Canvas Dominance Stage + Tight 268px Right Inspector */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <PreviewStage />
        <Inspector />
      </div>

      {/* Architectural Bottom Timeline Dock (152px) */}
      <Timeline />

      {/* Export Modal */}
      {exportModalOpen && <ExportModal />}
    </div>
  );
}
