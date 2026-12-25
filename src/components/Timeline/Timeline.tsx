import { useEffect, useRef, useState } from "react";
import {
  FastForward,
  Film,
  Lock,
  Navigation,
  Pause,
  Play,
  Plus,
  RotateCcw,
  Scissors,
  SkipBack,
  Trash2,
  ZoomIn,
} from "lucide-react";
import { useI18n } from "../../i18n";
import { formatTimecode, playbackEngine } from "../../store/playbackEngine";
import { useStudioStore } from "../../store/studioStore";
import type { ZoomSegment } from "../../types/project";
import { StudioButton } from "../ui/StudioButton";
import { StudioSlider } from "../ui/StudioSlider";

type DragMode =
  | { kind: "scrub" }
  | { kind: "trim-in" }
  | { kind: "trim-out" }
  | {
      kind: "zoom-move";
      id: string;
      originStart: number;
      originEnd: number;
      originFocus: ZoomSegment["focus_points"];
      pointerStartSec: number;
    }
  | { kind: "zoom-left"; id: string; originEnd: number }
  | { kind: "zoom-right"; id: string; originStart: number };

const MIN_ZOOM_DUR = 0.35;
const MIN_TRIM_DUR = 0.25;

export function Timeline() {
  const { t } = useI18n();
  const loaded = useStudioStore((s) => s.loaded);
  const selectedZoomId = useStudioStore((s) => s.selectedZoomId);
  const setSelectedZoomId = useStudioStore((s) => s.setSelectedZoomId);
  const updateProject = useStudioStore((s) => s.updateProject);
  const addManualZoomAt = useStudioStore((s) => s.addManualZoomAt);
  const deleteZoomSegment = useStudioStore((s) => s.deleteZoomSegment);
  const toggleSelectedZoomFollowCursor = useStudioStore(
    (s) => s.toggleSelectedZoomFollowCursor
  );
  const resetSelectedZoomTarget = useStudioStore(
    (s) => s.resetSelectedZoomTarget
  );
  const toggleSpeedUpDeadAir = useStudioStore((s) => s.toggleSpeedUpDeadAir);
  const applyTrimSilence = useStudioStore((s) => s.applyTrimSilence);

  const trackAreaRef = useRef<HTMLDivElement | null>(null);
  const playheadRef = useRef<HTMLDivElement | null>(null);
  const timecodeRef = useRef<HTMLSpanElement | null>(null);
  const dragRef = useRef<DragMode | null>(null);

  const [isPlaying, setIsPlaying] = useState(false);

  useEffect(() => {
    playbackEngine.attachTimelineDom(playheadRef.current, timecodeRef.current);
    const unsub = playbackEngine.subscribePlaying(setIsPlaying);
    return () => {
      unsub();
      playbackEngine.attachTimelineDom(null, null);
    };
  }, [loaded?.project_dir]);

  if (!loaded) {
    return null;
  }

  const duration = Math.max(0.1, loaded.events.duration_sec);
  const trimIn = Math.max(0, Math.min(duration, loaded.project.trim.in_sec));
  const trimOut =
    loaded.project.trim.out_sec > trimIn + 0.05
      ? Math.min(duration, loaded.project.trim.out_sec)
      : duration;

  const selectedZoom =
    loaded.project.zoom_segments.find((z) => z.id === selectedZoomId) ?? null;
  const speedSegments = loaded.project.speed_segments ?? [];
  const hasSpeedUp = speedSegments.length > 0;
  const savedSeconds = speedSegments.reduce(
    (acc, s) =>
      acc + Math.max(0, (s.end_sec - s.start_sec) * (1 - 1 / Math.max(1, s.speed))),
    0
  );
  const selectedWasManuallyAimed =
    selectedZoom != null &&
    selectedZoom.auto_target_x != null &&
    selectedZoom.auto_target_y != null &&
    (Math.abs(selectedZoom.target_x - selectedZoom.auto_target_x) > 0.005 ||
      Math.abs(selectedZoom.target_y - selectedZoom.auto_target_y) > 0.005 ||
      (selectedZoom.auto_generated && !selectedZoom.follow_cursor));

  const clientXToTime = (clientX: number): number => {
    const rect = trackAreaRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) {
      return 0;
    }
    const frac = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    return frac * duration;
  };

  const pct = (sec: number) => `${Math.max(0, Math.min(100, (sec / duration) * 100))}%`;

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) {
      return;
    }
    const t = clientXToTime(e.clientX);

    if (drag.kind === "scrub") {
      playbackEngine.seek(t);
      return;
    }
    if (drag.kind === "trim-in") {
      const nextIn = Math.max(0, Math.min(trimOut - MIN_TRIM_DUR, t));
      updateProject((prev) => ({
        ...prev,
        trim: { in_sec: nextIn, out_sec: trimOut },
      }));
      playbackEngine.seek(nextIn);
      return;
    }
    if (drag.kind === "trim-out") {
      const nextOut = Math.min(duration, Math.max(trimIn + MIN_TRIM_DUR, t));
      updateProject((prev) => ({
        ...prev,
        trim: { in_sec: trimIn, out_sec: nextOut },
      }));
      playbackEngine.seek(nextOut);
      return;
    }
    if (drag.kind === "zoom-move") {
      const span = drag.originEnd - drag.originStart;
      const rawDelta = t - drag.pointerStartSec;
      const clampedStart = Math.max(
        0,
        Math.min(duration - span, drag.originStart + rawDelta)
      );
      const delta = clampedStart - drag.originStart;
      updateProject(
        (prev) => ({
          ...prev,
          zoom_segments: prev.zoom_segments.map((z) =>
            z.id === drag.id
              ? {
                  ...z,
                  start_sec: clampedStart,
                  end_sec: clampedStart + span,
                  focus_points: drag.originFocus.map((fp) => ({
                    ...fp,
                    t_sec: Math.max(clampedStart, fp.t_sec + delta),
                  })),
                }
              : z
          ),
        }),
        { recomputeMotion: true }
      );
      return;
    }
    if (drag.kind === "zoom-left") {
      const nextStart = Math.max(0, Math.min(drag.originEnd - MIN_ZOOM_DUR, t));
      updateProject(
        (prev) => ({
          ...prev,
          zoom_segments: prev.zoom_segments.map((z) =>
            z.id === drag.id ? { ...z, start_sec: nextStart } : z
          ),
        }),
        { recomputeMotion: true }
      );
      return;
    }
    if (drag.kind === "zoom-right") {
      const nextEnd = Math.min(duration, Math.max(drag.originStart + MIN_ZOOM_DUR, t));
      updateProject(
        (prev) => ({
          ...prev,
          zoom_segments: prev.zoom_segments.map((z) =>
            z.id === drag.id ? { ...z, end_sec: nextEnd } : z
          ),
        }),
        { recomputeMotion: true }
      );
    }
  };

  const handlePointerUp = () => {
    if (dragRef.current) {
      const wasZoom = dragRef.current.kind.startsWith("zoom-");
      dragRef.current = null;
      if (wasZoom) {
        updateProject((prev) => prev, { recomputeMotion: true, immediate: true });
      }
    }
  };

  const startDrag = (e: React.PointerEvent<HTMLElement>, mode: DragMode) => {
    e.stopPropagation();
    dragRef.current = mode;
    trackAreaRef.current?.setPointerCapture(e.pointerId);
    if (mode.kind === "scrub") {
      playbackEngine.pause();
      playbackEngine.seek(clientXToTime(e.clientX));
    }
  };

  const tickStep =
    duration <= 5 ? 0.5 : duration <= 15 ? 1 : duration <= 45 ? 5 : 10;
  const ticks: number[] = [];
  for (let t = 0; t <= duration + 1e-6; t += tickStep) {
    ticks.push(Math.min(duration, t));
  }

  const trimmedSec = Math.max(0.1, trimOut - trimIn);
  const showDoubleClickCue = !loaded.project.zoom_segments.some(
    (seg) => seg.end_sec / duration > 0.78
  );

  return (
    <section className="relative flex h-[180px] shrink-0 flex-col border-t border-[rgba(216,226,240,0.09)] bg-[#0A1631] select-none">
      {/* 44px Timeline Toolbar */}
      <div className="flex h-[44px] items-center justify-between gap-3 border-b border-[rgba(216,226,240,0.09)] px-4">
        <div className="flex items-center gap-2">
          <StudioButton
            variant="ghost"
            size="icon"
            onClick={() => {
              playbackEngine.pause();
              playbackEngine.seek(trimIn);
            }}
            title={t("timeline.jumpTrimIn")}
          >
            <SkipBack className="h-[15px] w-[15px]" strokeWidth={1.7} />
          </StudioButton>

          <button
            type="button"
            dir="ltr"
            onClick={() => playbackEngine.togglePlay()}
            title={t("timeline.playPause")}
            className="inline-flex h-[30px] w-[30px] cursor-pointer items-center justify-center rounded-full bg-[#D8E2F0] text-[#0A1631] transition-colors duration-140 hover:bg-[#E7EEF8]"
          >
            {isPlaying ? (
              <Pause className="h-3.5 w-3.5 fill-current" strokeWidth={1.65} />
            ) : (
              <Play className="ml-0.5 h-3.5 w-3.5 fill-current" strokeWidth={1.65} />
            )}
          </button>

          <div
            dir="ltr"
            className="font-mono-time ms-1 flex items-center gap-1.5 text-[12px]"
          >
            <span ref={timecodeRef} className="font-medium text-[#D8E2F0]">
              {formatTimecode(playbackEngine.getCurrentTime())}
            </span>
            <span className="text-[rgba(185,191,203,0.45)]">/</span>
            <span className="text-[#B9BFCB]">{formatTimecode(duration)}</span>
          </div>
          <span className="font-mono-time ms-1 hidden rounded bg-[#0E1C3D] px-1.5 py-0.5 text-[10.5px] text-[#B9BFCB] lg:inline">
            {t("timeline.trimmedSummary", { sec: trimmedSec.toFixed(2) })}
          </span>
        </div>

        {/* Center Selected-Zoom Controls */}
        <div className="flex flex-1 items-center justify-center">
          {selectedZoom && (
            <div className="flex items-center gap-2 rounded-lg border border-[rgba(216,226,240,0.14)] bg-[#0E1C3D] px-3 py-1">
              <span className="hidden text-[11px] font-medium text-[#B9BFCB] 2xl:inline">
                {t("timeline.selectedZoom")}
              </span>
              <ZoomIn className="h-[13.5px] w-[13.5px] text-[#B9BFCB]" strokeWidth={1.65} />
              <div className="w-[116px]">
                <StudioSlider
                  compact
                  label=""
                  valueLabel={`${selectedZoom.zoom.toFixed(1)}×`}
                  min={1.3}
                  max={3.0}
                  step={0.1}
                  defaultValue={2.0}
                  value={selectedZoom.zoom}
                  onChange={(val) =>
                    updateProject(
                      (prev) => ({
                        ...prev,
                        zoom_segments: prev.zoom_segments.map((z) =>
                          z.id === selectedZoom.id
                            ? {
                                ...z,
                                zoom: val,
                                focus_points: z.focus_points.map((fp) => ({
                                  ...fp,
                                  zoom: val,
                                })),
                              }
                            : z
                        ),
                      }),
                      { recomputeMotion: true }
                    )
                  }
                />
              </div>

              <span className="h-4 w-px bg-[rgba(216,226,240,0.12)]" />

              <button
                type="button"
                onClick={toggleSelectedZoomFollowCursor}
                title={
                  selectedZoom.follow_cursor
                    ? t("timeline.followTooltip")
                    : t("timeline.lockedTooltip")
                }
                className={`inline-flex h-[24px] cursor-pointer items-center gap-1.5 rounded-md px-2 text-[11px] font-medium transition-colors duration-140 ${
                  selectedZoom.follow_cursor
                    ? "bg-[#1B3A73] text-[#D8E2F0]"
                    : "text-[#B9BFCB] hover:bg-[rgba(216,226,240,0.07)] hover:text-[#D8E2F0]"
                }`}
              >
                {selectedZoom.follow_cursor ? (
                  <>
                    <Navigation className="h-3 w-3" strokeWidth={1.75} />
                    <span>{t("timeline.followCursor")}</span>
                  </>
                ) : (
                  <>
                    <Lock className="h-3 w-3" strokeWidth={1.75} />
                    <span>{t("timeline.locked")}</span>
                  </>
                )}
              </button>

              {selectedWasManuallyAimed && (
                <button
                  type="button"
                  onClick={resetSelectedZoomTarget}
                  title={t("timeline.resetAim")}
                  className="inline-flex h-[24px] cursor-pointer items-center gap-1 rounded-md px-2 text-[11px] font-medium text-[#B9BFCB] transition-colors duration-140 hover:bg-[rgba(216,226,240,0.07)] hover:text-[#D8E2F0]"
                >
                  <RotateCcw className="h-3 w-3" strokeWidth={1.75} />
                  <span>{t("common.reset")}</span>
                </button>
              )}

              <button
                type="button"
                onClick={() => deleteZoomSegment(selectedZoom.id)}
                title={t("timeline.deleteZoom")}
                className="inline-flex h-[24px] cursor-pointer items-center gap-1 rounded-md px-2 text-[11px] font-medium text-[#B9BFCB] transition-colors duration-140 hover:bg-[#DC2626]/20 hover:text-[#FCA5A5]"
              >
                <Trash2 className="h-3.5 w-3.5" strokeWidth={1.65} />
                <span className="hidden xl:inline">{t("timeline.delete")}</span>
              </button>
            </div>
          )}
        </div>

        {/* Right Timeline Quick Tools — Always Labeled for First-Time Clarity */}
        <div className="flex items-center gap-1.5">
          <StudioButton
            variant={hasSpeedUp ? "sapphire" : "surface"}
            size="xs"
            onClick={() => void toggleSpeedUpDeadAir()}
            title={
              hasSpeedUp
                ? t("timeline.speedPausesActive", { sec: savedSeconds.toFixed(1) })
                : t("timeline.speedPausesTooltip")
            }
          >
            <FastForward className="h-3.5 w-3.5" strokeWidth={1.65} />
            <span>
              {hasSpeedUp
                ? t("timeline.speedPausesActive", { sec: savedSeconds.toFixed(1) })
                : t("timeline.speedUpPauses")}
            </span>
          </StudioButton>

          <StudioButton
            variant="surface"
            size="xs"
            onClick={() => void applyTrimSilence()}
            title={t("timeline.trimSilenceTooltip")}
          >
            <Scissors className="h-3.5 w-3.5" strokeWidth={1.65} />
            <span>{t("timeline.trimSilence")}</span>
          </StudioButton>

          <StudioButton
            variant="sapphire"
            size="xs"
            onClick={() => addManualZoomAt(playbackEngine.getCurrentTime())}
          >
            <Plus className="h-3.5 w-3.5" strokeWidth={2} />
            <span>{t("timeline.addZoomFull")}</span>
          </StudioButton>
        </div>
      </div>

      {/* Track Area — Explicit Track Labels + Strict LTR Time Axis */}
      <div dir="ltr" className="relative flex flex-1 gap-3 px-4 py-2.5">
        {/* Left Track Labels Column */}
        <div className="flex w-[92px] shrink-0 flex-col justify-end gap-2 pb-0.5">
          <div className="flex h-9 items-center gap-2 text-[11.5px] font-medium text-[#B9BFCB]">
            <Film
              className="h-3.5 w-3.5 shrink-0 text-[rgba(185,191,203,0.65)]"
              strokeWidth={1.65}
            />
            <span className="truncate">{t("timeline.videoTrack")}</span>
          </div>
          <div className="flex h-9 items-center gap-2 text-[11.5px] font-medium text-[#B9BFCB]">
            <ZoomIn className="h-3.5 w-3.5 shrink-0 text-[#D8E2F0]" strokeWidth={1.65} />
            <span className="truncate">{t("timeline.autoZoomTrack")}</span>
          </div>
        </div>

        <div
          ref={trackAreaRef}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          className="relative flex h-full flex-1 flex-col gap-2"
        >
          {/* Time Ruler */}
          <div
            onPointerDown={(e) => startDrag(e, { kind: "scrub" })}
            className="relative h-4 w-full cursor-ew-resize"
          >
            {ticks.map((t, idx) => (
              <div
                key={idx}
                style={{ left: pct(t) }}
                className="pointer-events-none absolute top-0 bottom-0 flex -translate-x-1/2 flex-col items-center justify-between"
              >
                <span className="font-mono-time text-[10px] text-[rgba(185,191,203,0.65)]">
                  {t.toFixed(duration <= 5 ? 1 : 0)}s
                </span>
                <span className="h-1 w-px bg-[rgba(185,191,203,0.28)]" />
              </div>
            ))}
          </div>

          {/* Video Clip Track + Unmistakable 10px Trim Brackets */}
          <div
            onPointerDown={(e) => startDrag(e, { kind: "scrub" })}
            className="relative h-9 w-full overflow-hidden rounded-md border border-[rgba(216,226,240,0.09)] bg-[#0E1C3D]"
          >
            <div
              style={{ width: pct(trimIn) }}
              className="pointer-events-none absolute inset-y-0 left-0 bg-[#050B18]/80"
            />
            <div
              style={{ left: pct(trimOut), right: 0 }}
              className="pointer-events-none absolute inset-y-0 bg-[#050B18]/80"
            />

            <div
              style={{
                left: pct(trimIn),
                width: `${Math.max(0, ((trimOut - trimIn) / duration) * 100)}%`,
              }}
              className="pointer-events-none absolute inset-y-0 border-y border-[rgba(216,226,240,0.18)] bg-[#14264F]/65"
            >
              <div className="flex h-full items-center justify-between px-3.5 text-[11.5px] font-medium text-[#D8E2F0]">
                <span dir="auto" className="truncate">{loaded.project.name}</span>
                <span className="font-mono-time shrink-0 text-[10.5px] text-[#B9BFCB]">
                  {loaded.events.source_width}×{loaded.events.source_height} · 60fps
                </span>
              </div>
            </div>

            {speedSegments.map((sp) => (
              <div
                key={sp.id}
                style={{
                  left: pct(sp.start_sec),
                  width: `${Math.max(1.5, ((sp.end_sec - sp.start_sec) / duration) * 100)}%`,
                  backgroundImage:
                    "repeating-linear-gradient(-45deg, rgba(216,226,240,0.08) 0 4px, transparent 4px 9px)",
                }}
                className="pointer-events-none absolute inset-y-[2px] flex items-center justify-center rounded-[4px] border border-[rgba(216,226,240,0.24)] bg-[#1B3A73]/55"
              >
                <span className="font-mono-time rounded-[3px] bg-[#0A1631]/85 px-1 text-[9.5px] font-medium text-[#D8E2F0]">
                  {sp.speed.toFixed(1)}×
                </span>
              </div>
            ))}

            <div
              onPointerDown={(e) => startDrag(e, { kind: "trim-in" })}
              style={{ left: pct(trimIn) }}
              title={t("timeline.trimIn")}
              className="absolute inset-y-0 z-10 flex w-2.5 -translate-x-1/2 cursor-ew-resize items-center justify-center rounded-[3px] bg-[#D8E2F0] shadow transition-colors hover:bg-white"
            >
              <span className="h-3.5 w-[2px] rounded-full bg-[#0A1631]/75" />
            </div>

            <div
              onPointerDown={(e) => startDrag(e, { kind: "trim-out" })}
              style={{ left: pct(trimOut) }}
              title={t("timeline.trimOut")}
              className="absolute inset-y-0 z-10 flex w-2.5 -translate-x-1/2 cursor-ew-resize items-center justify-center rounded-[3px] bg-[#D8E2F0] shadow transition-colors hover:bg-white"
            >
              <span className="h-3.5 w-[2px] rounded-full bg-[#0A1631]/75" />
            </div>
          </div>

          {/* Auto-Zoom Lane */}
          <div
            onDoubleClick={(e) => {
              const t = clientXToTime(e.clientX);
              addManualZoomAt(t);
            }}
            onClick={() => setSelectedZoomId(null)}
            className="studio-recessed relative flex h-9 w-full items-center rounded-md"
          >
            {loaded.project.zoom_segments.map((seg) => {
              const leftPct = (seg.start_sec / duration) * 100;
              const widthPct = Math.max(
                2.5,
                ((seg.end_sec - seg.start_sec) / duration) * 100
              );
              const isSelected = seg.id === selectedZoomId;
              const showMode = widthPct >= 11;

              return (
                <div
                  key={seg.id}
                  style={{ left: `${leftPct}%`, width: `${widthPct}%` }}
                  onClick={(e) => {
                    e.stopPropagation();
                    setSelectedZoomId(seg.id);
                    playbackEngine.seek(
                      seg.start_sec +
                        Math.min(0.25, (seg.end_sec - seg.start_sec) * 0.35)
                    );
                  }}
                  onPointerDown={(e) => {
                    setSelectedZoomId(seg.id);
                    startDrag(e, {
                      kind: "zoom-move",
                      id: seg.id,
                      originStart: seg.start_sec,
                      originEnd: seg.end_sec,
                      originFocus: seg.focus_points,
                      pointerStartSec: clientXToTime(e.clientX),
                    });
                  }}
                  className={`group absolute inset-y-[3px] flex cursor-grab items-center justify-center rounded-[5px] px-2 transition-colors duration-140 active:cursor-grabbing ${
                    isSelected
                      ? "border border-[#D8E2F0] bg-[#1B3A73] text-[#D8E2F0] shadow"
                      : "border border-[rgba(216,226,240,0.18)] bg-[#1B3A73]/65 text-[#D8E2F0]/90 hover:bg-[#244B91]/80"
                  }`}
                >
                  <div
                    onPointerDown={(e) => {
                      setSelectedZoomId(seg.id);
                      startDrag(e, {
                        kind: "zoom-left",
                        id: seg.id,
                        originEnd: seg.end_sec,
                      });
                    }}
                    className="absolute inset-y-0 left-0 flex w-2.5 cursor-ew-resize items-center justify-center rounded-l-[5px] opacity-0 transition-opacity group-hover:opacity-100 hover:bg-[#D8E2F0]/25"
                  >
                    <span className="h-3 w-[1.5px] rounded-full bg-[#D8E2F0]/80" />
                  </div>

                  <span className="font-mono-time pointer-events-none truncate text-[11px] font-medium">
                    {seg.zoom.toFixed(1)}×
                    {showMode
                      ? ` · ${seg.follow_cursor ? t("timeline.follow") : t("timeline.locked")}`
                      : ""}
                  </span>

                  <div
                    onPointerDown={(e) => {
                      setSelectedZoomId(seg.id);
                      startDrag(e, {
                        kind: "zoom-right",
                        id: seg.id,
                        originStart: seg.start_sec,
                      });
                    }}
                    className="absolute inset-y-0 right-0 flex w-2.5 cursor-ew-resize items-center justify-center rounded-r-[5px] opacity-0 transition-opacity group-hover:opacity-100 hover:bg-[#D8E2F0]/25"
                  >
                    <span className="h-3 w-[1.5px] rounded-full bg-[#D8E2F0]/80" />
                  </div>
                </div>
              );
            })}

            {showDoubleClickCue && (
              <span className="pointer-events-none absolute right-3 text-[10.5px] text-[rgba(185,191,203,0.60)]">
                {t("timeline.doubleClickCue")}
              </span>
            )}
          </div>

          {/* Crisp 1.5px Soft Sky Playhead Needle */}
          <div
            ref={playheadRef}
            className="pointer-events-none absolute top-0 bottom-0 left-0 z-20 will-change-transform"
          >
            <svg
              width="10"
              height="11"
              viewBox="0 0 11 12"
              className="-translate-x-[4.5px]"
            >
              <path
                d="M1 2.5C1 1.12 2.12 0 3.5 0H7.5C8.88 0 10 1.12 10 2.5V6.2C10 7.1 9.55 7.94 8.8 8.44L5.5 11.2L2.2 8.44C1.45 7.94 1 7.1 1 6.2V2.5Z"
                fill="#D8E2F0"
              />
            </svg>
            <div className="mx-auto -mt-0.5 h-[calc(100%-8px)] w-[1.5px] -translate-x-[0.5px] bg-[#D8E2F0]" />
          </div>
        </div>
      </div>
    </section>
  );
}
