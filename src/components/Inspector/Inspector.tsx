import { useState } from "react";
import {
  Check,
  FolderOpen,
  Frame,
  Keyboard,
  Mic,
  MousePointer2,
  Palette,
  RotateCcw,
  Sparkles,
  Volume2,
  X,
} from "lucide-react";
import { pickClickSfxFile } from "../../api/tauri";
import { clickSfxPlayer } from "../../audio/ClickSfxPlayer";
import { type TranslationKey, useI18n } from "../../i18n";
import { type InspectorTab, useStudioStore } from "../../store/studioStore";
import type {
  AudioSettings,
  ClickSfxPreset,
  MotionPreset,
} from "../../types/project";
import { BACKGROUND_PRESETS } from "../../webgl/types";
import { SegmentedControl } from "../ui/SegmentedControl";
import { StudioButton } from "../ui/StudioButton";
import { StudioSlider } from "../ui/StudioSlider";
import { StudioToggleRow } from "../ui/StudioSwitch";

const DEFAULT_AUDIO: AudioSettings = {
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

function rgbaToCss(c: [number, number, number, number]): string {
  return `rgba(${Math.round(c[0] * 255)}, ${Math.round(c[1] * 255)}, ${Math.round(c[2] * 255)}, ${c[3]})`;
}

function hexToRgba(hex: string): [number, number, number, number] {
  const clean = hex.replace("#", "");
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  return [
    Number.isFinite(r) ? r : 0.06,
    Number.isFinite(g) ? g : 0.09,
    Number.isFinite(b) ? b : 0.16,
    1.0,
  ];
}

function rgbaToHex(c: [number, number, number, number]): string {
  const toHex = (v: number) =>
    Math.max(0, Math.min(255, Math.round(v * 255)))
      .toString(16)
      .padStart(2, "0");
  return `#${toHex(c[0])}${toHex(c[1])}${toHex(c[2])}`;
}

function basename(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function SectionHeading({
  children,
  inline = false,
}: {
  children: string;
  inline?: boolean;
}) {
  return (
    <div
      className={`${inline ? "" : "mb-2.5"} text-[11px] font-semibold uppercase tracking-[0.07em] text-[rgba(185,191,203,0.65)]`}
    >
      {children}
    </div>
  );
}

export function Inspector() {
  const { t } = useI18n();
  const loaded = useStudioStore((s) => s.loaded);
  const inspectorTab = useStudioStore((s) => s.inspectorTab);
  const setInspectorTab = useStudioStore((s) => s.setInspectorTab);
  const updateProject = useStudioStore((s) => s.updateProject);
  const previewSystemAudio = useStudioStore((s) => s.previewSystemAudio);
  const previewMicAudio = useStudioStore((s) => s.previewMicAudio);
  const togglePreviewSystemAudio = useStudioStore(
    (s) => s.togglePreviewSystemAudio
  );
  const togglePreviewMicAudio = useStudioStore((s) => s.togglePreviewMicAudio);
  const saveCurrentAsDefault = useStudioStore((s) => s.saveCurrentAsDefault);
  const resetStyleToFactoryDefaults = useStudioStore(
    (s) => s.resetStyleToFactoryDefaults
  );
  const [savedDefaultFlash, setSavedDefaultFlash] = useState(false);

  if (!loaded) {
    return null;
  }
  const { project } = loaded;
  const audio: AudioSettings = { ...DEFAULT_AUDIO, ...(project.audio ?? {}) };
  const currentHex = rgbaToHex(
    project.background.colors[0] ?? [0.06, 0.09, 0.16, 1]
  );

  const patchAudio = (patch: Partial<AudioSettings>, audition = false) => {
    const nextAudio: AudioSettings = { ...audio, ...patch };
    updateProject((prev) => ({
      ...prev,
      audio: nextAudio,
    }));
    if (audition) {
      void clickSfxPlayer.preview(nextAudio);
    }
  };

  const handlePickCustomWav = async () => {
    try {
      const picked = await pickClickSfxFile();
      if (picked) {
        patchAudio({ click_sfx_path: picked, click_sfx_enabled: true }, true);
      }
    } catch {
      // Ignore outside Tauri or cancelled dialog
    }
  };

  const handlePickCustomZoomWav = async () => {
    try {
      const picked = await pickClickSfxFile();
      if (picked) {
        const nextAudio: AudioSettings = {
          ...audio,
          zoom_sfx_path: picked,
          zoom_sfx_enabled: true,
        };
        updateProject((prev) => ({ ...prev, audio: nextAudio }));
        void clickSfxPlayer.previewZoomWhoosh(nextAudio);
      }
    } catch {
      // Ignore outside Tauri or cancelled dialog
    }
  };

  const handleSaveAsDefault = async () => {
    const ok = await saveCurrentAsDefault();
    if (ok) {
      setSavedDefaultFlash(true);
      setTimeout(() => setSavedDefaultFlash(false), 1500);
    }
  };

  const inspectorTabs = [
    { value: "background" as InspectorTab, label: t("inspector.tab.canvas"), icon: Palette },
    { value: "frame" as InspectorTab, label: t("inspector.tab.frame"), icon: Frame },
    { value: "motion" as InspectorTab, label: t("inspector.tab.motion"), icon: Sparkles },
    { value: "cursor" as InspectorTab, label: t("inspector.tab.cursor"), icon: MousePointer2 },
  ] as const;

  const motionPresets = [
    { value: "snappy" as MotionPreset, label: t("inspector.preset.snappy") },
    { value: "silky" as MotionPreset, label: t("inspector.preset.silky") },
    { value: "bouncy" as MotionPreset, label: t("inspector.preset.bouncy") },
  ] as const;

  const sfxPresets = [
    { value: "default" as ClickSfxPreset, label: t("inspector.sfx.tactile") },
    { value: "sharp" as ClickSfxPreset, label: t("inspector.sfx.sharp") },
    { value: "deep" as ClickSfxPreset, label: t("inspector.sfx.deep") },
  ] as const;

  const sfxVariations = [
    { value: "natural", label: t("inspector.sfx.natural") },
    { value: "crisp", label: t("inspector.sfx.crisp") },
  ] as const;

  return (
    <aside className="flex w-[292px] shrink-0 flex-col border-s border-[rgba(216,226,240,0.09)] bg-[#0A1631]">
      {/* Compact 4-Tab Switcher */}
      <div className="border-b border-[rgba(216,226,240,0.09)] px-3.5 py-3">
        <SegmentedControl
          stacked
          value={inspectorTab}
          onChange={setInspectorTab}
          options={inspectorTabs}
        />
      </div>

      {/* Clean Architectural Controls Body (Zero Nested Card Boxes) */}
      <div className="flex-1 space-y-5 overflow-y-auto px-3.5 py-4">
        {inspectorTab === "background" && (
          <>
            <div>
              <SectionHeading>{t("inspector.backdrop")}</SectionHeading>
              <div className="grid grid-cols-2 gap-2">
                {BACKGROUND_PRESETS.map((preset) => {
                  const selected = project.background.preset_id === preset.id;
                  const swatchBg =
                    preset.style.kind === "transparent"
                      ? "repeating-conic-gradient(#14264F 0% 25%, #0A1631 0% 50%) 50% / 10px 10px"
                      : preset.style.kind === "solid"
                        ? rgbaToCss(preset.style.colors[0])
                        : `linear-gradient(${preset.style.angle_deg}deg, ${rgbaToCss(preset.style.colors[0])}, ${rgbaToCss(preset.style.colors[1])}, ${rgbaToCss(preset.style.colors[3])})`;
                  const bgKey = `bg.${preset.id}` as TranslationKey;
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() =>
                        updateProject((prev) => ({
                          ...prev,
                          background: { ...preset.style },
                        }))
                      }
                      className={`flex cursor-pointer flex-col overflow-hidden rounded-[8px] text-start transition-colors duration-140 ${
                        selected
                          ? "border border-[#D8E2F0] ring-1 ring-[#1B3A73]"
                          : "border border-[rgba(216,226,240,0.08)] hover:border-[rgba(216,226,240,0.20)]"
                      }`}
                    >
                      <div
                        className="h-[38px] w-full"
                        style={{ background: swatchBg }}
                      />
                      <div className="truncate bg-[#0E1C3D] px-2 py-1.5 text-[11px] font-medium text-[#D8E2F0]">
                        {t(bgKey)}
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="border-t border-[rgba(216,226,240,0.07)] pt-4">
              <SectionHeading>{t("inspector.solidColor")}</SectionHeading>
              <label className="flex cursor-pointer items-center justify-between rounded-[7px] border border-[rgba(216,226,240,0.08)] bg-[#0E1C3D] px-2.5 py-2 transition-colors duration-140 hover:border-[rgba(216,226,240,0.16)]">
                <div className="flex items-center gap-2">
                  <span
                    className="h-4 w-4 rounded-[4px] border border-[rgba(216,226,240,0.20)]"
                    style={{ backgroundColor: currentHex }}
                  />
                  <span dir="ltr" className="font-mono-time text-[11.5px] uppercase text-[#D8E2F0]">
                    {currentHex}
                  </span>
                </div>
                <input
                  type="color"
                  value={currentHex}
                  onChange={(e) => {
                    const rgba = hexToRgba(e.target.value);
                    updateProject((prev) => ({
                      ...prev,
                      background: {
                        kind: "solid",
                        preset_id: "custom_solid",
                        colors: [rgba, rgba, rgba, rgba],
                        angle_deg: 0,
                        noise_amount: 0.7,
                        wallpaper_path: null,
                      },
                    }));
                  }}
                  className="sr-only"
                />
              </label>
            </div>
          </>
        )}

        {inspectorTab === "frame" && (
          <>
            <div className="space-y-3.5">
              <SectionHeading>{t("inspector.geometry")}</SectionHeading>
              <StudioSlider
                label={t("inspector.padding")}
                valueLabel={`${Math.round(project.frame.padding * 100)}%`}
                min={0}
                max={0.18}
                step={0.005}
                defaultValue={0.06}
                value={project.frame.padding}
                onChange={(v) =>
                  updateProject(
                    (prev) => ({
                      ...prev,
                      frame: { ...prev.frame, padding: v },
                    }),
                    { recomputeMotion: true }
                  )
                }
              />
              <StudioSlider
                label={t("inspector.cornerRadius")}
                valueLabel={`${Math.round(project.frame.border_radius)}px`}
                min={0}
                max={40}
                step={1}
                defaultValue={16}
                value={project.frame.border_radius}
                onChange={(v) =>
                  updateProject((prev) => ({
                    ...prev,
                    frame: { ...prev.frame, border_radius: v },
                  }))
                }
              />
            </div>

            <div className="space-y-3 border-t border-[rgba(216,226,240,0.07)] pt-4">
              <SectionHeading>{t("inspector.shadow")}</SectionHeading>
              <StudioSlider
                label={t("inspector.shadow")}
                valueLabel={`${Math.round(project.frame.shadow_intensity * 100)}%`}
                min={0}
                max={1}
                step={0.02}
                defaultValue={0.65}
                value={project.frame.shadow_intensity}
                onChange={(v) =>
                  updateProject((prev) => ({
                    ...prev,
                    frame: { ...prev.frame, shadow_intensity: v },
                  }))
                }
              />
              <StudioToggleRow
                label={t("inspector.insetBorder")}
                checked={project.frame.inset_border_opacity > 0.01}
                onToggle={() =>
                  updateProject((prev) => ({
                    ...prev,
                    frame: {
                      ...prev.frame,
                      inset_border_opacity:
                        prev.frame.inset_border_opacity > 0.01 ? 0 : 0.16,
                    },
                  }))
                }
              />
            </div>
          </>
        )}

        {inspectorTab === "motion" && (
          <>
            <div>
              <SectionHeading inline>{t("inspector.cameraFeel")}</SectionHeading>
              <p className="mt-1 mb-2.5 text-[11.5px] text-[#B9BFCB]">
                {t("inspector.cameraFeelDesc")}
              </p>
              <SegmentedControl
                size="sm"
                value={project.motion.preset}
                onChange={(preset) =>
                  updateProject(
                    (prev) => ({
                      ...prev,
                      motion: { ...prev.motion, preset },
                    }),
                    { recomputeMotion: true, immediate: true }
                  )
                }
                options={motionPresets}
              />
            </div>

            <div className="space-y-3.5 border-t border-[rgba(216,226,240,0.07)] pt-4">
              <SectionHeading>{t("inspector.camera")}</SectionHeading>
              <StudioSlider
                label={t("inspector.zoomDepth")}
                valueLabel={`${project.motion.default_zoom.toFixed(1)}×`}
                min={1.3}
                max={3.2}
                step={0.1}
                defaultValue={2.0}
                value={project.motion.default_zoom}
                onChange={(v) =>
                  updateProject(
                    (prev) => ({
                      ...prev,
                      motion: { ...prev.motion, default_zoom: v },
                      zoom_segments: prev.zoom_segments.map((z) =>
                        z.auto_generated ? { ...z, zoom: v } : z
                      ),
                    }),
                    { recomputeMotion: true }
                  )
                }
              />
              <StudioSlider
                label={t("inspector.motionBlur")}
                valueLabel={`${Math.round(project.motion.motion_blur_shutter * 100)}%`}
                min={0}
                max={1}
                step={0.05}
                defaultValue={0.5}
                value={project.motion.motion_blur_shutter}
                onChange={(v) =>
                  updateProject((prev) => ({
                    ...prev,
                    motion: { ...prev.motion, motion_blur_shutter: v },
                  }))
                }
              />
              <StudioSlider
                label={t("inspector.lookAhead")}
                valueLabel={`${Math.round(project.motion.look_ahead_ms)}ms`}
                min={120}
                max={260}
                step={10}
                defaultValue={200}
                value={project.motion.look_ahead_ms}
                onChange={(v) =>
                  updateProject(
                    (prev) => ({
                      ...prev,
                      motion: { ...prev.motion, look_ahead_ms: v },
                    }),
                    { recomputeMotion: true }
                  )
                }
              />
              <StudioToggleRow
                label={t("inspector.hoverDwell")}
                checked={project.motion.dwell_zoom_enabled ?? true}
                onToggle={() =>
                  updateProject((prev) => ({
                    ...prev,
                    motion: {
                      ...prev.motion,
                      dwell_zoom_enabled: !(prev.motion.dwell_zoom_enabled ?? true),
                    },
                  }))
                }
              />
            </div>

            {/* Subtle Optional Zoom Whoosh Foley */}
            <div className="space-y-2.5 border-t border-[rgba(216,226,240,0.07)] pt-3.5">
              <div className="flex items-center justify-between">
                <SectionHeading inline>{t("inspector.zoomAudio")}</SectionHeading>
                <StudioButton
                  variant="ghost"
                  size="icon"
                  onClick={() => void clickSfxPlayer.previewZoomWhoosh(audio)}
                  title={t("inspector.previewWhoosh")}
                  aria-label={t("inspector.previewWhoosh")}
                  className="h-6 w-6"
                >
                  <Volume2 className="h-[13.5px] w-[13.5px]" strokeWidth={1.65} />
                </StudioButton>
              </div>

              <StudioToggleRow
                label={t("inspector.zoomWhoosh")}
                checked={audio.zoom_sfx_enabled ?? false}
                onToggle={() => {
                  const nextOn = !(audio.zoom_sfx_enabled ?? false);
                  const nextAudio: AudioSettings = {
                    ...audio,
                    zoom_sfx_enabled: nextOn,
                    zoom_sfx_volume: audio.zoom_sfx_volume ?? 0.2,
                  };
                  updateProject((prev) => ({ ...prev, audio: nextAudio }));
                  if (nextOn) {
                    void clickSfxPlayer.previewZoomWhoosh(nextAudio);
                  }
                }}
              />

              {(audio.zoom_sfx_enabled ?? false) && (
                <div className="space-y-2.5">
                  <StudioSlider
                    label={t("inspector.whooshVolume")}
                    valueLabel={`${Math.round((audio.zoom_sfx_volume ?? 0.2) * 100)}%`}
                    min={0}
                    max={1}
                    step={0.02}
                    defaultValue={0.2}
                    value={audio.zoom_sfx_volume ?? 0.2}
                    onChange={(v) => patchAudio({ zoom_sfx_volume: v })}
                    onCommit={(v) =>
                      void clickSfxPlayer.previewZoomWhoosh({
                        ...audio,
                        zoom_sfx_volume: v,
                      })
                    }
                  />

                  {audio.zoom_sfx_path ? (
                    <div className="flex items-center justify-between gap-2 rounded-[7px] border border-[rgba(216,226,240,0.09)] bg-[#0E1C3D] px-2.5 py-1.5">
                      <span
                        dir="ltr"
                        className="font-mono-time truncate text-[11px] text-[#D8E2F0]"
                        title={audio.zoom_sfx_path}
                      >
                        {basename(audio.zoom_sfx_path)}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          const nextAudio: AudioSettings = {
                            ...audio,
                            zoom_sfx_path: null,
                          };
                          updateProject((prev) => ({ ...prev, audio: nextAudio }));
                          void clickSfxPlayer.previewZoomWhoosh(nextAudio);
                        }}
                        title={t("common.reset")}
                        className="cursor-pointer rounded-[4px] p-0.5 text-[#B9BFCB] transition-colors hover:text-[#D8E2F0]"
                      >
                        <X className="h-3 w-3" strokeWidth={1.7} />
                      </button>
                    </div>
                  ) : (
                    <div className="flex items-center justify-between">
                      <span className="text-[11px] text-[rgba(185,191,203,0.55)]">
                        {t("inspector.warmAir")}
                      </span>
                      <button
                        type="button"
                        onClick={() => void handlePickCustomZoomWav()}
                        className="inline-flex cursor-pointer items-center gap-1 rounded-[5px] px-1.5 py-0.5 text-[10.5px] font-medium text-[#B9BFCB] transition-colors duration-140 hover:bg-[#0E1C3D] hover:text-[#D8E2F0]"
                      >
                        <FolderOpen className="h-3 w-3" strokeWidth={1.65} />
                        <span>{t("inspector.customWav")}</span>
                      </button>
                    </div>
                  )}
                </div>
              )}
            </div>

            {(loaded.system_audio_path || loaded.mic_audio_path) && (
              <div className="space-y-1 border-t border-[rgba(216,226,240,0.07)] pt-4">
                <SectionHeading>{t("inspector.audioMix")}</SectionHeading>
                {loaded.system_audio_path && (
                  <StudioToggleRow
                    label={t("inspector.systemAudio")}
                    icon={Volume2}
                    checked={previewSystemAudio}
                    onToggle={togglePreviewSystemAudio}
                  />
                )}
                {loaded.mic_audio_path && (
                  <StudioToggleRow
                    label={t("inspector.microphone")}
                    icon={Mic}
                    checked={previewMicAudio}
                    onToggle={togglePreviewMicAudio}
                  />
                )}
              </div>
            )}
          </>
        )}

        {inspectorTab === "cursor" && (
          <>
            <div className="space-y-1.5">
              <SectionHeading>{t("inspector.pointer")}</SectionHeading>
              <StudioToggleRow
                label={t("inspector.vectorCursor")}
                checked={project.cursor.visible}
                onToggle={() =>
                  updateProject(
                    (prev) => ({
                      ...prev,
                      cursor: { ...prev.cursor, visible: !prev.cursor.visible },
                    }),
                    { recomputeMotion: true, immediate: true }
                  )
                }
              />
              <div className="py-1">
                <StudioSlider
                  label={t("inspector.scale")}
                  valueLabel={`${Math.round(project.cursor.size * 100)}%`}
                  min={0.6}
                  max={2.0}
                  step={0.05}
                  defaultValue={1.0}
                  value={project.cursor.size}
                  onChange={(v) =>
                    updateProject((prev) => ({
                      ...prev,
                      cursor: { ...prev.cursor, size: v },
                    }))
                  }
                />
              </div>
              <StudioToggleRow
                label={t("inspector.motionTilt")}
                checked={project.cursor.tilt_strength > 0.01}
                onToggle={() =>
                  updateProject(
                    (prev) => ({
                      ...prev,
                      cursor: {
                        ...prev.cursor,
                        tilt_strength: prev.cursor.tilt_strength > 0.01 ? 0 : 0.5,
                      },
                    }),
                    { recomputeMotion: true, immediate: true }
                  )
                }
              />
              <StudioToggleRow
                label={t("inspector.clickRipple")}
                checked={project.cursor.click_ripple}
                onToggle={() =>
                  updateProject(
                    (prev) => {
                      const next = !prev.cursor.click_ripple;
                      return {
                        ...prev,
                        cursor: {
                          ...prev.cursor,
                          click_ripple: next,
                          click_squish: next,
                        },
                      };
                    },
                    { recomputeMotion: true, immediate: true }
                  )
                }
              />
              <StudioToggleRow
                label={t("inspector.autoHideIdle")}
                checked={project.cursor.auto_hide_idle_sec > 0}
                onToggle={() =>
                  updateProject(
                    (prev) => ({
                      ...prev,
                      cursor: {
                        ...prev.cursor,
                        auto_hide_idle_sec:
                          prev.cursor.auto_hide_idle_sec > 0 ? 0 : 2.0,
                      },
                    }),
                    { recomputeMotion: true, immediate: true }
                  )
                }
              />
              <StudioToggleRow
                label={t("inspector.keystrokeHud")}
                description={t("inspector.keystrokeHudDesc")}
                icon={Keyboard}
                checked={project.cursor.show_keystroke_hud ?? true}
                onToggle={() =>
                  updateProject(
                    (prev) => ({
                      ...prev,
                      cursor: {
                        ...prev.cursor,
                        show_keystroke_hud: !(prev.cursor.show_keystroke_hud ?? true),
                      },
                    }),
                    { recomputeMotion: true, immediate: true }
                  )
                }
              />
            </div>

            {/* Studio Click SFX Engine Controls */}
            <div className="space-y-2.5 border-t border-[rgba(216,226,240,0.07)] pt-3.5 pb-1">
              <div className="flex items-center justify-between">
                <SectionHeading inline>{t("inspector.clickSound")}</SectionHeading>
                <StudioButton
                  variant="ghost"
                  size="icon"
                  onClick={() => void clickSfxPlayer.preview(audio)}
                  title={t("inspector.previewClick")}
                  aria-label={t("inspector.previewClick")}
                  className="h-6 w-6"
                >
                  <Volume2 className="h-[13.5px] w-[13.5px]" strokeWidth={1.65} />
                </StudioButton>
              </div>

              <StudioToggleRow
                label={t("inspector.clickSfx")}
                checked={audio.click_sfx_enabled}
                onToggle={() =>
                  patchAudio(
                    { click_sfx_enabled: !audio.click_sfx_enabled },
                    !audio.click_sfx_enabled
                  )
                }
              />

              {audio.click_sfx_enabled && (
                <div className="space-y-2.5">
                  <StudioSlider
                    label={t("inspector.volume")}
                    valueLabel={`${Math.round(audio.click_sfx_volume * 100)}%`}
                    min={0}
                    max={1}
                    step={0.05}
                    defaultValue={0.45}
                    value={audio.click_sfx_volume}
                    onChange={(v) => patchAudio({ click_sfx_volume: v })}
                    onCommit={(v) =>
                      void clickSfxPlayer.preview({ ...audio, click_sfx_volume: v })
                    }
                  />

                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between">
                      <span className="text-[12px] font-medium text-[#B9BFCB]">
                        {t("inspector.sample")}
                      </span>
                      <button
                        type="button"
                        onClick={() => void handlePickCustomWav()}
                        className="inline-flex cursor-pointer items-center gap-1 rounded-[5px] px-1.5 py-0.5 text-[10.5px] font-medium text-[#B9BFCB] transition-colors duration-140 hover:bg-[#0E1C3D] hover:text-[#D8E2F0]"
                      >
                        <FolderOpen className="h-3 w-3" strokeWidth={1.65} />
                        <span>{t("inspector.customWav")}</span>
                      </button>
                    </div>

                    {audio.click_sfx_path ? (
                      <div className="flex items-center justify-between gap-2 rounded-[7px] border border-[rgba(216,226,240,0.09)] bg-[#0E1C3D] px-2.5 py-1.5">
                        <span
                          dir="ltr"
                          className="font-mono-time truncate text-[11px] text-[#D8E2F0]"
                          title={audio.click_sfx_path}
                        >
                          {basename(audio.click_sfx_path)}
                        </span>
                        <button
                          type="button"
                          onClick={() => patchAudio({ click_sfx_path: null }, true)}
                          title={t("common.reset")}
                          className="cursor-pointer rounded-[4px] p-0.5 text-[#B9BFCB] transition-colors hover:text-[#D8E2F0]"
                        >
                          <X className="h-3 w-3" strokeWidth={1.7} />
                        </button>
                      </div>
                    ) : (
                      <SegmentedControl
                        size="sm"
                        value={audio.click_sfx_preset}
                        onChange={(preset) =>
                          patchAudio(
                            { click_sfx_preset: preset, click_sfx_path: null },
                            true
                          )
                        }
                        options={sfxPresets}
                      />
                    )}
                  </div>

                  <div className="space-y-1.5">
                    <span className="text-[12px] font-medium text-[#B9BFCB]">
                      {t("inspector.variation")}
                    </span>
                    <SegmentedControl
                      size="sm"
                      value={audio.click_sfx_humanize ? "natural" : "crisp"}
                      onChange={(v) =>
                        patchAudio({ click_sfx_humanize: v === "natural" }, true)
                      }
                      options={sfxVariations}
                    />
                  </div>

                  <StudioToggleRow
                    label={t("inspector.doubleClickAccent")}
                    checked={audio.click_sfx_double_accent}
                    onToggle={() =>
                      patchAudio({
                        click_sfx_double_accent: !audio.click_sfx_double_accent,
                      })
                    }
                  />
                </div>
              )}
            </div>
          </>
        )}
      </div>

      {/* Persistent User Defaults Footer */}
      <div className="flex shrink-0 items-center justify-between border-t border-[rgba(216,226,240,0.09)] px-4 py-2.5">
        <button
          type="button"
          onClick={() => void handleSaveAsDefault()}
          className="inline-flex h-[30px] cursor-pointer items-center gap-1.5 rounded-md border border-[rgba(216,226,240,0.12)] bg-[#0E1C3D] px-2.5 text-[11.5px] font-medium text-[#D8E2F0] transition-colors duration-140 hover:bg-[#14264F]"
          title={t("inspector.saveDefaultTooltip")}
        >
          {savedDefaultFlash ? (
            <>
              <Check className="h-3.5 w-3.5 text-[#D8E2F0]" strokeWidth={2.1} />
              <span>{t("common.saved")}</span>
            </>
          ) : (
            <span>{t("inspector.saveDefault")}</span>
          )}
        </button>

        <button
          type="button"
          onClick={() => void resetStyleToFactoryDefaults()}
          title={t("inspector.resetDefaultTooltip")}
          className="inline-flex h-[30px] cursor-pointer items-center gap-1.5 rounded-md px-2.5 text-[11.5px] font-medium text-[#B9BFCB] transition-colors duration-140 hover:bg-[rgba(216,226,240,0.07)] hover:text-[#D8E2F0]"
        >
          <RotateCcw className="h-3.5 w-3.5" strokeWidth={1.65} />
          <span>{t("common.reset")}</span>
        </button>
      </div>
    </aside>
  );
}
