import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { X } from "lucide-react";
import { HOTKEY_TOGGLE_RECORD_EVENT } from "./api/tauri";
import { CaptureHome } from "./components/CaptureBar/CaptureHome";
import { StudioEditor } from "./components/Editor/StudioEditor";
import { maybeHydrateQaPreview } from "./preview/qaHarness";
import { useStudioStore } from "./store/studioStore";
import {
  REGION_SELECTED_EVENT,
  type MappedRegionTarget,
} from "./types/capture";
import {
  FFMPEG_SETUP_PROGRESS_EVENT,
  type FfmpegSetupProgress,
} from "./types/export";

export default function App() {
  const mode = useStudioStore((s) => s.mode);
  const errorBanner = useStudioStore((s) => s.errorBanner);
  const clearError = useStudioStore((s) => s.clearError);
  const bootstrap = useStudioStore((s) => s.bootstrap);
  const toggleRecordFromHotkey = useStudioStore((s) => s.toggleRecordFromHotkey);
  const applySelectedRegion = useStudioStore((s) => s.applySelectedRegion);
  const setFfmpegInstallProgress = useStudioStore(
    (s) => s.setFfmpegInstallProgress
  );

  useEffect(() => {
    if (maybeHydrateQaPreview()) {
      return;
    }

    void bootstrap();

    const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    if (!isTauri) {
      return;
    }

    const unlisteners: (() => void)[] = [];
    void listen(HOTKEY_TOGGLE_RECORD_EVENT, () => {
      void toggleRecordFromHotkey();
    }).then((fn) => unlisteners.push(fn));

    void listen<MappedRegionTarget>(REGION_SELECTED_EVENT, (ev) => {
      applySelectedRegion(ev.payload);
    }).then((fn) => unlisteners.push(fn));

    void listen<FfmpegSetupProgress>(FFMPEG_SETUP_PROGRESS_EVENT, (ev) => {
      setFfmpegInstallProgress(ev.payload);
    }).then((fn) => unlisteners.push(fn));

    return () => {
      for (const fn of unlisteners) {
        fn();
      }
    };
  }, [bootstrap, toggleRecordFromHotkey, applySelectedRegion, setFfmpegInstallProgress]);

  return (
    <div className="relative flex h-full w-full flex-col overflow-hidden bg-[#050B18] text-[#D8E2F0]">
      {errorBanner && (
        <div className="z-40 flex items-center justify-between gap-3 border-b border-[#DC2626]/30 bg-[#DC2626]/16 px-4 py-2 text-[12px] text-[#FCA5A5]">
          <span className="truncate">{errorBanner}</span>
          <button
            type="button"
            onClick={clearError}
            className="cursor-pointer rounded-[7px] p-1 text-[#FCA5A5] transition hover:bg-white/10"
          >
            <X className="h-3.5 w-3.5" strokeWidth={1.75} />
          </button>
        </div>
      )}

      <div className="min-h-0 flex-1">
        {mode === "editor" ? <StudioEditor /> : <CaptureHome />}
      </div>
    </div>
  );
}
