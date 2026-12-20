import { create } from "zustand";
import {
  cancelFfmpegDownload,
  cancelRecordingCountdown,
  checkFfmpegStatus,
  detectDeadAir,
  downloadFfmpeg,
  evaluateTimeline,
  generateAutoZoom,
  listCaptureTargets,
  listRecentProjects,
  loadDefaultSettings,
  loadProject,
  openRegionSelector,
  resetDefaultSettings,
  runRecordingCountdown,
  saveDefaultSettings,
  saveProjectSettings,
  setCountdownDefault,
  setExcludeFromCapture,
  startRecording,
  stopRecording,
  suggestTrimSilence,
} from "../api/tauri";
import type {
  CaptureTargetRequest,
  CaptureTargets,
  MappedRegionTarget,
  RecordingStatus,
} from "../types/capture";
import type { FfmpegSetupProgress, FfmpegStatus } from "../types/export";
import type {
  LoadedProject,
  ProjectSettings,
  RecentProjectSummary,
  ZoomSegment,
} from "../types/project";
import { useI18nStore } from "../i18n";
import { playbackEngine } from "./playbackEngine";

export type AppMode = "capture" | "editor";
export type InspectorTab = "background" | "frame" | "motion" | "cursor";

interface StudioStore {
  mode: AppMode;
  errorBanner: string | null;

  // Capture & Home state
  targets: CaptureTargets | null;
  loadingTargets: boolean;
  selectedTarget: CaptureTargetRequest | null;
  selectedTargetLabel: string;
  selectedRegion: MappedRegionTarget | null;
  captureSystemAudio: boolean;
  captureMicAudio: boolean;
  excludeFromCapture: boolean;
  excludeApplied: boolean;
  countdownEnabled: boolean;
  countdownActive: boolean;
  recordingStatus: RecordingStatus;
  recentProjects: RecentProjectSummary[];
  ffmpegStatus: FfmpegStatus | null;
  ffmpegInstalling: boolean;
  ffmpegInstallProgress: FfmpegSetupProgress | null;
  ffmpegInstallError: string | null;

  // Active Editor project state
  loaded: LoadedProject | null;
  selectedZoomId: string | null;
  inspectorTab: InspectorTab;
  compareRaw: boolean;
  debugOverlay: boolean;
  previewSystemAudio: boolean;
  previewMicAudio: boolean;
  exportModalOpen: boolean;
  savingProject: boolean;

  // Actions
  clearError: () => void;
  setError: (msg: string | null) => void;
  bootstrap: () => Promise<void>;
  refreshTargets: () => Promise<void>;
  refreshRecentProjects: () => Promise<void>;
  selectTarget: (target: CaptureTargetRequest, label: string) => void;
  toggleCaptureSystemAudio: () => void;
  toggleCaptureMicAudio: () => void;
  toggleExcludeFromCapture: () => Promise<void>;
  toggleCountdownEnabled: () => Promise<void>;
  launchRegionSelector: () => Promise<void>;
  applySelectedRegion: (mapped: MappedRegionTarget) => void;
  setFfmpegInstallProgress: (progress: FfmpegSetupProgress | null) => void;
  installFfmpegAutomatically: () => Promise<void>;
  cancelFfmpegInstall: () => Promise<void>;
  beginRecording: () => Promise<void>;
  finishRecording: () => Promise<void>;
  toggleRecordFromHotkey: () => Promise<void>;
  pollRecordingElapsed: (elapsedSec: number, framesEncoded: number) => void;

  // Editor actions
  openProject: (projectDir: string) => Promise<void>;
  returnToCapture: () => Promise<void>;
  setInspectorTab: (tab: InspectorTab) => void;
  setSelectedZoomId: (id: string | null) => void;
  setCompareRaw: (active: boolean) => void;
  toggleDebugOverlay: () => void;
  togglePreviewSystemAudio: () => void;
  togglePreviewMicAudio: () => void;
  setExportModalOpen: (open: boolean) => void;
  updateProject: (
    updater: (prev: ProjectSettings) => ProjectSettings,
    options?: { recomputeMotion?: boolean; immediate?: boolean }
  ) => void;
  saveCurrentAsDefault: () => Promise<boolean>;
  resetStyleToFactoryDefaults: () => Promise<void>;
  regenerateAutoZoom: () => Promise<void>;
  toggleSpeedUpDeadAir: () => Promise<void>;
  applyTrimSilence: () => Promise<void>;
  toggleSelectedZoomFollowCursor: () => void;
  resetSelectedZoomTarget: () => void;
  addManualZoomAt: (tSec: number, x?: number, y?: number) => void;
  deleteZoomSegment: (id: string) => void;
}

let evalDebounceTimer: ReturnType<typeof setTimeout> | null = null;
let saveDebounceTimer: ReturnType<typeof setTimeout> | null = null;

function scheduleMotionEval(loaded: LoadedProject, immediate: boolean): void {
  if (evalDebounceTimer !== null) {
    clearTimeout(evalDebounceTimer);
    evalDebounceTimer = null;
  }
  const run = async () => {
    try {
      const dur = Math.max(0.05, loaded.events.duration_sec);
      const frames = await evaluateTimeline(loaded.events, loaded.project, 0, dur, 60);
      playbackEngine.setFrameCache(frames, 60, dur);
    } catch (err) {
      console.error("evaluate_timeline failed:", err);
    }
  };
  if (immediate) {
    void run();
  } else {
    evalDebounceTimer = setTimeout(() => void run(), 65);
  }
}

function scheduleProjectSave(
  loaded: LoadedProject,
  setSaving: (saving: boolean) => void
): void {
  if (saveDebounceTimer !== null) {
    clearTimeout(saveDebounceTimer);
    saveDebounceTimer = null;
  }
  setSaving(true);
  saveDebounceTimer = setTimeout(async () => {
    try {
      await saveProjectSettings(loaded.project_dir, loaded.project);
    } catch (err) {
      console.error("save_project_settings failed:", err);
    } finally {
      setSaving(false);
    }
  }, 350);
}

export const useStudioStore = create<StudioStore>((set, get) => ({
  mode: "capture",
  errorBanner: null,

  targets: null,
  loadingTargets: false,
  selectedTarget: null,
  selectedTargetLabel: "",
  selectedRegion: null,
  captureSystemAudio: true,
  captureMicAudio: false,
  excludeFromCapture: true,
  excludeApplied: false,
  countdownEnabled: true,
  countdownActive: false,
  recordingStatus: {
    is_recording: false,
    elapsed_sec: 0,
    frames_encoded: 0,
    target_label: null,
    encoder: null,
    project_dir: null,
  },
  recentProjects: [],
  ffmpegStatus: null,
  ffmpegInstalling: false,
  ffmpegInstallProgress: null,
  ffmpegInstallError: null,

  loaded: null,
  selectedZoomId: null,
  inspectorTab: "background",
  compareRaw: false,
  debugOverlay: false,
  previewSystemAudio: true,
  previewMicAudio: true,
  exportModalOpen: false,
  savingProject: false,

  clearError: () => set({ errorBanner: null }),
  setError: (msg) => set({ errorBanner: msg }),

  bootstrap: async () => {
    await Promise.all([
      get().refreshTargets(),
      get().refreshRecentProjects(),
      (async () => {
        try {
          const ff = await checkFfmpegStatus();
          set({ ffmpegStatus: ff });
        } catch {
          // Non-fatal
        }
      })(),
      (async () => {
        try {
          const defaults = await loadDefaultSettings();
          set({ countdownEnabled: defaults.countdown_enabled ?? true });
          useI18nStore.getState().hydrateLocale(defaults.language);
        } catch {
          // Non-fatal outside Tauri
        }
      })(),
    ]);
  },

  refreshTargets: async () => {
    set({ loadingTargets: true });
    try {
      const targets = await listCaptureTargets();
      const prev = get().selectedTarget;
      let nextTarget = prev;
      let nextLabel = get().selectedTargetLabel;

      const stillValid =
        prev &&
        ((prev.kind === "display" &&
          targets.displays.some((d) => d.hmonitor === prev.hmonitor)) ||
          (prev.kind === "window" &&
            targets.windows.some((w) => w.hwnd === prev.hwnd)) ||
          (prev.kind === "region" &&
            targets.displays.some((d) => d.hmonitor === prev.hmonitor)));

      if (!stillValid && targets.displays.length > 0) {
        const primary = targets.displays.find((d) => d.is_primary) ?? targets.displays[0];
        nextTarget = { kind: "display", hmonitor: primary.hmonitor };
        nextLabel = primary.name;
      }

      set({
        targets,
        selectedTarget: nextTarget,
        selectedTargetLabel: nextLabel,
        loadingTargets: false,
      });
    } catch (err) {
      set({
        loadingTargets: false,
        errorBanner: `Failed to enumerate displays/windows: ${String(err)}`,
      });
    }
  },

  refreshRecentProjects: async () => {
    try {
      const recent = await listRecentProjects();
      set({ recentProjects: recent });
    } catch {
      // Ignore empty folder on fresh launch
    }
  },

  selectTarget: (target, label) =>
    set({ selectedTarget: target, selectedTargetLabel: label }),

  toggleCaptureSystemAudio: () =>
    set((s) => ({ captureSystemAudio: !s.captureSystemAudio })),

  toggleCaptureMicAudio: () =>
    set((s) => ({ captureMicAudio: !s.captureMicAudio })),

  toggleExcludeFromCapture: async () => {
    const next = !get().excludeFromCapture;
    set({ excludeFromCapture: next });
    if (get().recordingStatus.is_recording) {
      try {
        const applied = await setExcludeFromCapture(next);
        set({ excludeApplied: applied });
      } catch {
        // Ignore on unsupported OS
      }
    }
  },

  toggleCountdownEnabled: async () => {
    const next = !get().countdownEnabled;
    set({ countdownEnabled: next });
    try {
      await setCountdownDefault(next);
    } catch {
      // Ignore outside Tauri
    }
  },

  launchRegionSelector: async () => {
    set({ errorBanner: null });
    try {
      await openRegionSelector();
    } catch (err) {
      set({ errorBanner: `Could not open region selector: ${String(err)}` });
    }
  },

  applySelectedRegion: (mapped) => {
    set({
      selectedRegion: mapped,
      selectedTarget: mapped.target,
      selectedTargetLabel: mapped.label,
      errorBanner: null,
    });
  },

  setFfmpegInstallProgress: (progress) => set({ ffmpegInstallProgress: progress }),

  installFfmpegAutomatically: async () => {
    if (get().ffmpegInstalling) {
      return;
    }
    set({
      ffmpegInstalling: true,
      ffmpegInstallError: null,
      ffmpegInstallProgress: {
        stage: "downloading",
        downloaded_bytes: 0,
        total_bytes: null,
        percent: 2,
        detail: "Connecting to FFmpeg mirror…",
      },
    });
    try {
      const status = await downloadFfmpeg();
      set({
        ffmpegStatus: status,
        ffmpegInstalling: false,
        ffmpegInstallProgress: null,
        ffmpegInstallError: null,
      });
      await get().refreshTargets();
    } catch (err) {
      const msg = String(err);
      set({
        ffmpegInstalling: false,
        ffmpegInstallProgress: null,
        ffmpegInstallError: msg.toLowerCase().includes("cancelled") ? null : msg,
      });
    }
  },

  cancelFfmpegInstall: async () => {
    try {
      await cancelFfmpegDownload();
    } catch {
      // Ignore
    }
  },

  beginRecording: async () => {
    const state = get();
    if (state.recordingStatus.is_recording || state.countdownActive) {
      return;
    }
    let target = state.selectedTarget;
    let label = state.selectedTargetLabel;
    if (!target) {
      await get().refreshTargets();
      target = get().selectedTarget;
      label = get().selectedTargetLabel;
    }
    if (!target) {
      set({ errorBanner: "No capture target selected." });
      return;
    }

    set({ errorBanner: null });

    // Optional native 3·2·1 click-through countdown (WDA_EXCLUDEFROMCAPTURE) BEFORE starting WGC
    if (state.countdownEnabled && typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      let cx: number | null = null;
      let cy: number | null = null;
      if (target.kind === "region") {
        cx = Math.round(target.x + target.width / 2);
        cy = Math.round(target.y + target.height / 2);
      } else if (target.kind === "display") {
        const d = state.targets?.displays.find((item) => item.hmonitor === target.hmonitor);
        if (d) {
          cx = Math.round(d.bounds.x + d.bounds.width / 2);
          cy = Math.round(d.bounds.y + d.bounds.height / 2);
        }
      } else if (target.kind === "window") {
        const w = state.targets?.windows.find((item) => item.hwnd === target.hwnd);
        if (w) {
          cx = Math.round(w.bounds.x + w.bounds.width / 2);
          cy = Math.round(w.bounds.y + w.bounds.height / 2);
        }
      }

      set({ countdownActive: true });
      try {
        const completed = await runRecordingCountdown(3, cx, cy);
        set({ countdownActive: false });
        if (!completed) {
          // User aborted via Esc or hotkey — zero recording bundle created
          return;
        }
      } catch (err) {
        set({
          countdownActive: false,
          errorBanner: `Countdown failed: ${String(err)}`,
        });
        return;
      }
    }

    const freshState = get();
    try {
      if (freshState.excludeFromCapture) {
        const applied = await setExcludeFromCapture(true).catch(() => false);
        set({ excludeApplied: applied });
      }
      const status = await startRecording({
        target,
        fps: 60,
        capture_system_audio: freshState.captureSystemAudio,
        capture_mic_audio: freshState.captureMicAudio,
        project_name: label || "Screen Recording",
      });
      set({
        mode: "capture",
        recordingStatus: status,
      });
    } catch (err) {
      await setExcludeFromCapture(false).catch(() => false);
      set({
        excludeApplied: false,
        errorBanner: `Could not start recording: ${String(err)}`,
      });
    }
  },

  finishRecording: async () => {
    if (!get().recordingStatus.is_recording) {
      return;
    }
    try {
      const result = await stopRecording();
      await setExcludeFromCapture(false).catch(() => false);
      set({
        excludeApplied: false,
        recordingStatus: {
          is_recording: false,
          elapsed_sec: 0,
          frames_encoded: 0,
          target_label: null,
          encoder: null,
          project_dir: null,
        },
      });
      await get().refreshRecentProjects();
      await get().openProject(result.project_dir);
    } catch (err) {
      await setExcludeFromCapture(false).catch(() => false);
      set({
        excludeApplied: false,
        recordingStatus: {
          is_recording: false,
          elapsed_sec: 0,
          frames_encoded: 0,
          target_label: null,
          encoder: null,
          project_dir: null,
        },
        errorBanner: `Failed to stop recording cleanly: ${String(err)}`,
      });
    }
  },

  toggleRecordFromHotkey: async () => {
    if (get().countdownActive) {
      await cancelRecordingCountdown().catch(() => false);
      return;
    }
    if (get().recordingStatus.is_recording) {
      await get().finishRecording();
    } else if (get().mode === "capture") {
      await get().beginRecording();
    } else {
      // Allow starting a fresh recording cleanly from anywhere via Ctrl+Shift+R
      playbackEngine.pause();
      set({ mode: "capture", exportModalOpen: false });
      await get().beginRecording();
    }
  },

  pollRecordingElapsed: (elapsedSec, framesEncoded) =>
    set((s) => ({
      recordingStatus: {
        ...s.recordingStatus,
        elapsed_sec: elapsedSec,
        frames_encoded: framesEncoded,
      },
    })),

  openProject: async (projectDir) => {
    playbackEngine.reset();
    set({ errorBanner: null, selectedZoomId: null, compareRaw: false });
    try {
      const loaded = await loadProject(projectDir);
      // Ensure trim.out_sec defaults sensibly to full duration
      if (loaded.project.trim.out_sec <= loaded.project.trim.in_sec) {
        loaded.project.trim = { in_sec: 0, out_sec: loaded.events.duration_sec };
      }
      if (!loaded.project.audio) {
        loaded.project.audio = {
          click_sfx_enabled: true,
          click_sfx_volume: 0.45,
          click_sfx_humanize: true,
          click_sfx_double_accent: true,
          click_sfx_preset: "default",
          click_sfx_path: null,
          zoom_sfx_enabled: false,
          zoom_sfx_volume: 0.2,
          zoom_sfx_path: null,
        };
      }
      playbackEngine.setClickEvents(loaded.events.click_events);
      playbackEngine.setProject(loaded.project);
      playbackEngine.setAudioMute(true, true);
      set({
        loaded,
        mode: "editor",
        previewSystemAudio: true,
        previewMicAudio: true,
        selectedZoomId: loaded.project.zoom_segments[0]?.id ?? null,
      });
      scheduleMotionEval(loaded, true);
    } catch (err) {
      set({ errorBanner: `Failed to open project: ${String(err)}` });
    }
  },

  returnToCapture: async () => {
    playbackEngine.reset();
    set({
      mode: "capture",
      loaded: null,
      selectedZoomId: null,
      exportModalOpen: false,
      compareRaw: false,
    });
    await Promise.all([get().refreshTargets(), get().refreshRecentProjects()]);
  },

  setInspectorTab: (tab) => set({ inspectorTab: tab }),
  setSelectedZoomId: (id) => set({ selectedZoomId: id }),

  setCompareRaw: (active) => {
    playbackEngine.setCompareRaw(active);
    set({ compareRaw: active });
  },

  toggleDebugOverlay: () => set((s) => ({ debugOverlay: !s.debugOverlay })),

  togglePreviewSystemAudio: () =>
    set((s) => {
      const next = !s.previewSystemAudio;
      playbackEngine.setAudioMute(next, s.previewMicAudio);
      return { previewSystemAudio: next };
    }),

  togglePreviewMicAudio: () =>
    set((s) => {
      const next = !s.previewMicAudio;
      playbackEngine.setAudioMute(s.previewSystemAudio, next);
      return { previewMicAudio: next };
    }),

  setExportModalOpen: (open) => {
    if (open) {
      playbackEngine.pause();
    }
    set({ exportModalOpen: open });
  },

  updateProject: (updater, options) => {
    const current = get().loaded;
    if (!current) {
      return;
    }
    const nextProject = updater(current.project);
    const nextLoaded: LoadedProject = { ...current, project: nextProject };
    set({ loaded: nextLoaded });
    playbackEngine.setProject(nextProject);

    if (options?.recomputeMotion) {
      scheduleMotionEval(nextLoaded, options.immediate ?? false);
    }
    scheduleProjectSave(nextLoaded, (saving) => set({ savingProject: saving }));
  },

  saveCurrentAsDefault: async () => {
    const current = get().loaded;
    if (!current) {
      return false;
    }
    try {
      await saveDefaultSettings(
        current.project,
        get().countdownEnabled,
        useI18nStore.getState().locale
      );
      return true;
    } catch (err) {
      set({ errorBanner: `Failed saving defaults: ${String(err)}` });
      return false;
    }
  },

  resetStyleToFactoryDefaults: async () => {
    try {
      const factory = await resetDefaultSettings();
      set({ countdownEnabled: factory.countdown_enabled });
      if (get().loaded) {
        get().updateProject(
          (prev) => ({
            ...prev,
            aspect_ratio: factory.aspect_ratio,
            background: factory.background,
            frame: factory.frame,
            motion: factory.motion,
            cursor: factory.cursor,
            audio: factory.audio,
          }),
          { recomputeMotion: true, immediate: true }
        );
      }
    } catch (err) {
      set({ errorBanner: `Failed resetting defaults: ${String(err)}` });
    }
  },

  regenerateAutoZoom: async () => {
    const current = get().loaded;
    if (!current) {
      return;
    }
    try {
      const segments = await generateAutoZoom(current.events, current.project.motion);
      get().updateProject(
        (prev) => ({ ...prev, zoom_segments: segments }),
        { recomputeMotion: true, immediate: true }
      );
      set({ selectedZoomId: segments[0]?.id ?? null });
    } catch (err) {
      set({ errorBanner: `Auto-Zoom regeneration failed: ${String(err)}` });
    }
  },

  toggleSpeedUpDeadAir: async () => {
    const current = get().loaded;
    if (!current) {
      return;
    }
    const existing = current.project.speed_segments ?? [];
    if (existing.length > 0) {
      get().updateProject(
        (prev) => ({ ...prev, speed_segments: [] }),
        { recomputeMotion: false }
      );
      return;
    }
    try {
      const detected = await detectDeadAir(current.events, 2.5, 2.5);
      if (detected.length === 0) {
        set({ errorBanner: "No idle pauses longer than 2.5s detected in this recording." });
        return;
      }
      set({ errorBanner: null });
      get().updateProject(
        (prev) => ({ ...prev, speed_segments: detected }),
        { recomputeMotion: false }
      );
    } catch (err) {
      set({ errorBanner: `Dead-air detection failed: ${String(err)}` });
    }
  },

  applyTrimSilence: async () => {
    const current = get().loaded;
    if (!current) {
      return;
    }
    try {
      const suggested = await suggestTrimSilence(current.events);
      if (!suggested) {
        set({ errorBanner: "No leading or trailing dead air to trim." });
        return;
      }
      set({ errorBanner: null });
      get().updateProject(
        (prev) => ({ ...prev, trim: suggested }),
        { recomputeMotion: false }
      );
      playbackEngine.seek(suggested.in_sec);
    } catch (err) {
      set({ errorBanner: `Trim silence failed: ${String(err)}` });
    }
  },

  toggleSelectedZoomFollowCursor: () => {
    const id = get().selectedZoomId;
    if (!id) {
      return;
    }
    get().updateProject(
      (prev) => ({
        ...prev,
        zoom_segments: prev.zoom_segments.map((seg) =>
          seg.id === id ? { ...seg, follow_cursor: !seg.follow_cursor } : seg
        ),
      }),
      { recomputeMotion: true, immediate: true }
    );
  },

  resetSelectedZoomTarget: () => {
    const id = get().selectedZoomId;
    if (!id) {
      return;
    }
    get().updateProject(
      (prev) => ({
        ...prev,
        zoom_segments: prev.zoom_segments.map((seg) => {
          if (seg.id !== id) {
            return seg;
          }
          const rx = seg.auto_target_x ?? 0.5;
          const ry = seg.auto_target_y ?? 0.5;
          return {
            ...seg,
            target_x: rx,
            target_y: ry,
            follow_cursor: seg.auto_generated ? true : seg.follow_cursor,
            focus_points:
              seg.focus_points.length > 0
                ? seg.focus_points.map((fp, i) =>
                    i === 0 ? { ...fp, x: rx, y: ry } : fp
                  )
                : [{ t_sec: seg.start_sec, x: rx, y: ry }],
          };
        }),
      }),
      { recomputeMotion: true, immediate: true }
    );
  },

  addManualZoomAt: (tSec, x = 0.5, y = 0.5) => {
    const current = get().loaded;
    if (!current) {
      return;
    }
    const dur = Math.max(0.5, current.events.duration_sec);
    const start = Math.max(0, Math.min(dur - 0.4, tSec));
    const end = Math.min(dur, start + Math.min(2.0, Math.max(0.8, dur * 0.2)));
    const id = `manual-zoom-${Date.now()}`;
    const newSeg: ZoomSegment = {
      id,
      start_sec: start,
      end_sec: end,
      target_x: x,
      target_y: y,
      zoom: current.project.motion.default_zoom,
      focus_points: [{ t_sec: start, x, y }],
      follow_cursor: false,
      auto_generated: false,
      trigger_reason: "manual",
      auto_target_x: x,
      auto_target_y: y,
    };
    get().updateProject(
      (prev) => ({
        ...prev,
        zoom_segments: [...prev.zoom_segments, newSeg].sort(
          (a, b) => a.start_sec - b.start_sec
        ),
      }),
      { recomputeMotion: true, immediate: true }
    );
    set({ selectedZoomId: id });
  },

  deleteZoomSegment: (id) => {
    get().updateProject(
      (prev) => ({
        ...prev,
        zoom_segments: prev.zoom_segments.filter((z) => z.id !== id),
      }),
      { recomputeMotion: true, immediate: true }
    );
    if (get().selectedZoomId === id) {
      set({ selectedZoomId: null });
    }
  },
}));
