import { useEffect, useMemo, useRef, useState } from "react";
import { toAssetUrl } from "../../api/tauri";
import { useI18n } from "../../i18n";
import {
  aspectRatioNumber,
  type CameraSnapshot,
  playbackEngine,
} from "../../store/playbackEngine";
import { useStudioStore } from "../../store/studioStore";
import type { FrameState, ZoomSegment } from "../../types/project";
import {
  cameraPivotScene,
  computeWindowRect,
  videoToScene,
  videoToScreen,
} from "../../webgl/cameraMath";
import { CompositeRenderer } from "../../webgl/CompositeRenderer";

function formatHudKey(raw: string): string {
  switch (raw) {
    case "Backspace":
      return "BKSP";
    case "Delete":
      return "DEL";
    case "Insert":
      return "INS";
    case "PageUp":
      return "PGUP";
    case "PageDown":
      return "PGDN";
    case "Space":
      return "SPACE";
    default:
      return raw.toUpperCase();
  }
}

function resolveDisplayFocus(
  seg: ZoomSegment,
  tSec: number
): { x: number; y: number } {
  if (seg.focus_points.length === 0 || tSec < seg.start_sec || tSec > seg.end_sec) {
    return { x: seg.target_x, y: seg.target_y };
  }
  let chosen = seg.focus_points[0];
  for (let i = 0; i < seg.focus_points.length; i++) {
    if (seg.focus_points[i].t_sec <= tSec) {
      chosen = seg.focus_points[i];
    } else {
      break;
    }
  }
  return { x: chosen.x, y: chosen.y };
}

export function PreviewStage() {
  const { t, isRtl } = useI18n();
  const loaded = useStudioStore((s) => s.loaded);
  const selectedZoomId = useStudioStore((s) => s.selectedZoomId);
  const compareRaw = useStudioStore((s) => s.compareRaw);
  const debugOverlay = useStudioStore((s) => s.debugOverlay);
  const updateProject = useStudioStore((s) => s.updateProject);

  const stageRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const sysAudioRef = useRef<HTMLAudioElement | null>(null);
  const micAudioRef = useRef<HTMLAudioElement | null>(null);
  const rendererRef = useRef<CompositeRenderer | null>(null);

  // Zero-re-render 60fps overlay DOM refs (Reticle, Keystroke HUD, `D` Diagnostic HUD)
  const reticleRef = useRef<HTMLDivElement | null>(null);
  const reticleCoordRef = useRef<HTMLSpanElement | null>(null);
  const keystrokeBoxRef = useRef<HTMLDivElement | null>(null);
  const keystrokeChipsRef = useRef<HTMLDivElement | null>(null);
  const lastKeystrokeSigRef = useRef<string>("");

  const debugCursorCrossRef = useRef<HTMLDivElement | null>(null);
  const debugTargetCrossRef = useRef<HTMLDivElement | null>(null);
  const debugClampLineRef = useRef<SVGLineElement | null>(null);
  const debugReadoutRef = useRef<HTMLPreElement | null>(null);

  // Dragging aim reticle freezes the camera matrix on pointerdown to eliminate oscillation
  const aimDragRef = useRef<{
    active: boolean;
    frozenCamera: CameraSnapshot;
    liveTarget: { x: number; y: number } | null;
  }>({
    active: false,
    frozenCamera: { cameraX: 0.5, cameraY: 0.5, cameraZoom: 1.0 },
    liveTarget: null,
  });

  const [webglError, setWebglError] = useState<string | null>(null);
  const [draggingAim, setDraggingAim] = useState(false);
  const [canvasCssSize, setCanvasCssSize] = useState<{ w: number; h: number }>({
    w: 960,
    h: 540,
  });

  const isQaPath = loaded?.raw_video_path.startsWith("qa://") ?? false;

  const videoSrc = useMemo(
    () => (loaded && !isQaPath ? toAssetUrl(loaded.raw_video_path) : ""),
    [loaded?.raw_video_path, isQaPath]
  );
  const sysAudioSrc = useMemo(
    () =>
      loaded?.system_audio_path && !isQaPath
        ? toAssetUrl(loaded.system_audio_path)
        : "",
    [loaded?.system_audio_path, isQaPath]
  );
  const micAudioSrc = useMemo(
    () =>
      loaded?.mic_audio_path && !isQaPath
        ? toAssetUrl(loaded.mic_audio_path)
        : "",
    [loaded?.mic_audio_path, isQaPath]
  );

  // Keep latest reactive refs for the 60fps DOM overlay subscriber
  const overlayContextRef = useRef({
    loaded,
    selectedZoomId,
    compareRaw,
    debugOverlay,
    canvasCssSize,
  });
  overlayContextRef.current = {
    loaded,
    selectedZoomId,
    compareRaw,
    debugOverlay,
    canvasCssSize,
  };

  // Initialize WebGL2 CompositeRenderer once per mounted editor
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) {
      return;
    }
    try {
      const renderer = new CompositeRenderer(canvas);
      rendererRef.current = renderer;
      playbackEngine.attachRenderer(renderer);
      setWebglError(null);
      return () => {
        playbackEngine.attachRenderer(null);
        renderer.dispose();
        rendererRef.current = null;
      };
    } catch (err) {
      setWebglError(String(err));
      return;
    }
  }, []);

  // Attach hidden media elements to playbackEngine
  useEffect(() => {
    playbackEngine.attachMedia(
      videoRef.current,
      sysAudioRef.current,
      micAudioRef.current
    );
    return () => {
      playbackEngine.attachMedia(null, null, null);
    };
  }, [videoSrc, sysAudioSrc, micAudioSrc]);

  // Fit preview canvas cleanly inside center stage with generous breathing room
  useEffect(() => {
    const stage = stageRef.current;
    if (!stage || !loaded) {
      return;
    }

    const recalc = () => {
      const padX = 32;
      const padY = 24;
      const availW = Math.max(240, stage.clientWidth - padX);
      const availH = Math.max(180, stage.clientHeight - padY);
      const targetAspect = aspectRatioNumber(
        loaded.project.aspect_ratio,
        loaded.events.source_width,
        loaded.events.source_height
      );

      let cssW = availW;
      let cssH = cssW / targetAspect;
      if (cssH > availH) {
        cssH = availH;
        cssW = cssH * targetAspect;
      }

      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const pixelW = Math.max(2, Math.round(cssW * dpr));
      const pixelH = Math.max(2, Math.round(cssH * dpr));

      setCanvasCssSize({ w: Math.round(cssW), h: Math.round(cssH) });
      rendererRef.current?.resize(pixelW, pixelH);
      playbackEngine.renderCurrentFrame();
    };

    recalc();
    const observer = new ResizeObserver(recalc);
    observer.observe(stage);
    return () => observer.disconnect();
  }, [
    loaded?.project.aspect_ratio,
    loaded?.events.source_width,
    loaded?.events.source_height,
  ]);

  // 60fps zero-re-render DOM driver for Aim Reticle, Keystroke HUD, and `D` Diagnostic Overlay
  useEffect(() => {
    const onFrame = (frame: FrameState, isRaw: boolean) => {
      const ctx = overlayContextRef.current;
      const curLoaded = ctx.loaded;
      if (!curLoaded) {
        return;
      }

      const cssW = ctx.canvasCssSize.w;
      const cssH = ctx.canvasCssSize.h;
      const rect = computeWindowRect(
        cssW,
        cssH,
        curLoaded.events.source_width,
        curLoaded.events.source_height,
        curLoaded.project.frame.padding
      );

      // 1. Interactive Zoom Target Reticle positioning
      const reticleEl = reticleRef.current;
      if (reticleEl) {
        const seg = !isRaw && ctx.selectedZoomId
          ? curLoaded.project.zoom_segments.find((z) => z.id === ctx.selectedZoomId) ?? null
          : null;
        if (seg) {
          const focus =
            aimDragRef.current.active && aimDragRef.current.liveTarget
              ? aimDragRef.current.liveTarget
              : resolveDisplayFocus(seg, frame.t_sec);
          const camX = aimDragRef.current.active
            ? aimDragRef.current.frozenCamera.cameraX
            : frame.camera_x;
          const camY = aimDragRef.current.active
            ? aimDragRef.current.frozenCamera.cameraY
            : frame.camera_y;
          const camZ = aimDragRef.current.active
            ? aimDragRef.current.frozenCamera.cameraZoom
            : frame.camera_zoom;

          const screen = videoToScreen(rect, focus.x, focus.y, camX, camY, camZ);
          const px = Math.max(0, Math.min(cssW, screen.x * cssW));
          const py = Math.max(0, Math.min(cssH, screen.y * cssH));
          reticleEl.style.opacity = "1";
          reticleEl.style.transform = `translate3d(${px.toFixed(1)}px, ${py.toFixed(1)}px, 0)`;
          if (reticleCoordRef.current) {
            reticleCoordRef.current.textContent = `${Math.round(focus.x * 100)}%, ${Math.round(focus.y * 100)}%`;
          }
        } else {
          reticleEl.style.opacity = "0";
        }
      }

      // 2. Studio Keystroke Shortcut HUD (Live Preview 1:1 with Export `keystroke_hud.rs`)
      const ksBox = keystrokeBoxRef.current;
      const ksChips = keystrokeChipsRef.current;
      const showHud =
        !isRaw && (curLoaded.project.cursor.show_keystroke_hud ?? true);
      const ks = showHud ? frame.active_keystroke ?? null : null;
      if (ksBox && ksChips) {
        if (ks && ks.keys.length > 0 && ks.opacity > 0.005) {
          const sig = ks.keys.join("+");
          if (sig !== lastKeystrokeSigRef.current) {
            lastKeystrokeSigRef.current = sig;
            ksChips.replaceChildren();
            ks.keys.forEach((rawKey, idx) => {
              const kbd = document.createElement("span");
              kbd.className =
                "font-mono-time inline-flex h-[30px] min-w-[30px] items-center justify-center rounded-[8px] border border-[rgba(216,226,240,0.22)] bg-[#0F1F42] px-2.5 text-[12px] font-semibold tracking-[0.04em] text-[#D8E2F0] shadow-[inset_0_1px_0_rgba(216,226,240,0.22)]";
              kbd.textContent = formatHudKey(rawKey);
              ksChips.appendChild(kbd);

              if (idx + 1 < ks.keys.length) {
                const plus = document.createElement("span");
                plus.className =
                  "font-mono-time px-0.5 text-[11px] font-medium text-[#B9BFCB]/65";
                plus.textContent = "+";
                ksChips.appendChild(plus);
              }
            });
          }
          ksBox.style.opacity = ks.opacity.toFixed(3);
          ksBox.style.transform = `translate3d(-50%, 0, 0) scale(${ks.scale.toFixed(3)})`;
        } else {
          ksBox.style.opacity = "0";
        }
      }

      // 3. Built-In Zoom Accuracy Diagnostic Overlay (`D` key, strictly non-exported)
      if (ctx.debugOverlay && !isRaw) {
        const rawX = frame.raw_cursor_x ?? frame.cursor_x;
        const rawY = frame.raw_cursor_y ?? frame.cursor_y;
        const tgtX = frame.camera_target_x ?? frame.camera_x;
        const tgtY = frame.camera_target_y ?? frame.camera_y;

        const rawScreen = videoToScreen(
          rect,
          rawX,
          rawY,
          frame.camera_x,
          frame.camera_y,
          frame.camera_zoom
        );
        const tgtScreen = videoToScreen(
          rect,
          tgtX,
          tgtY,
          frame.camera_x,
          frame.camera_y,
          frame.camera_zoom
        );
        const tgtScene = videoToScene(rect, tgtX, tgtY);
        const pivScene = cameraPivotScene(
          rect,
          frame.camera_x,
          frame.camera_y,
          frame.camera_zoom
        );

        if (debugCursorCrossRef.current) {
          debugCursorCrossRef.current.style.transform = `translate3d(${(rawScreen.x * cssW).toFixed(1)}px, ${(rawScreen.y * cssH).toFixed(1)}px, 0)`;
        }
        if (debugTargetCrossRef.current) {
          debugTargetCrossRef.current.style.transform = `translate3d(${(tgtScreen.x * cssW).toFixed(1)}px, ${(tgtScreen.y * cssH).toFixed(1)}px, 0)`;
        }
        if (debugClampLineRef.current) {
          debugClampLineRef.current.setAttribute("x1", (cssW * 0.5).toFixed(1));
          debugClampLineRef.current.setAttribute("y1", (cssH * 0.5).toFixed(1));
          debugClampLineRef.current.setAttribute(
            "x2",
            (tgtScreen.x * cssW).toFixed(1)
          );
          debugClampLineRef.current.setAttribute(
            "y2",
            (tgtScreen.y * cssH).toFixed(1)
          );
        }
        if (debugReadoutRef.current) {
          const segLabel = frame.active_zoom_id ?? "idle";
          const trigLabel = frame.trigger_reason ?? "none";
          debugReadoutRef.current.textContent =
            `VID  (${rawX.toFixed(3)}, ${rawY.toFixed(3)})  TGT (${tgtX.toFixed(3)}, ${tgtY.toFixed(3)})\n` +
            `SCN  (${tgtScene.x.toFixed(3)}, ${tgtScene.y.toFixed(3)})  PIV (${pivScene.x.toFixed(3)}, ${pivScene.y.toFixed(3)})\n` +
            `ZOOM ${frame.camera_zoom.toFixed(2)}×  SEG ${segLabel}  TRIG ${trigLabel}`;
        }
      }
    };

    const unsub = playbackEngine.subscribeFrameRender(onFrame);
    return () => unsub();
  }, []);

  // Re-sync overlays whenever selection, debug toggle, padding, or size changes
  useEffect(() => {
    playbackEngine.renderCurrentFrame();
  }, [selectedZoomId, debugOverlay, canvasCssSize, loaded?.project.zoom_segments, loaded?.project.frame.padding, loaded?.project.cursor.show_keystroke_hud]);

  const applyAimAtClientPoint = (
    clientX: number,
    clientY: number,
    frozenCamera: CameraSnapshot,
    immediate: boolean
  ) => {
    if (!loaded || !selectedZoomId || compareRaw) {
      return;
    }
    const canvas = canvasRef.current;
    if (!canvas) {
      return;
    }
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      return;
    }
    const normX = (clientX - rect.left) / rect.width;
    const normY = (clientY - rect.top) / rect.height;
    const src = playbackEngine.canvasPointToSourceUv(
      normX,
      normY,
      canvas.width,
      canvas.height,
      loaded.events.source_width,
      loaded.events.source_height,
      frozenCamera
    );

    aimDragRef.current.liveTarget = src;
    const playheadT = playbackEngine.getCurrentTime();

    updateProject(
      (prev) => ({
        ...prev,
        zoom_segments: prev.zoom_segments.map((seg) => {
          if (seg.id !== selectedZoomId) {
            return seg;
          }
          // Preserve original auto target if not already stored
          const autoX = seg.auto_target_x ?? seg.target_x;
          const autoY = seg.auto_target_y ?? seg.target_y;
          const nextFocusPoints =
            seg.focus_points.length > 0 &&
            playheadT >= seg.start_sec &&
            playheadT <= seg.end_sec
              ? seg.focus_points.map((fp, idx, arr) => {
                  const nextFp = arr[idx + 1];
                  const isActiveFp =
                    playheadT >= fp.t_sec &&
                    (!nextFp || playheadT < nextFp.t_sec);
                  return isActiveFp ? { ...fp, x: src.x, y: src.y } : fp;
                })
              : [{ t_sec: seg.start_sec, x: src.x, y: src.y, zoom: seg.zoom }];

          return {
            ...seg,
            target_x: src.x,
            target_y: src.y,
            follow_cursor: false,
            auto_target_x: autoX,
            auto_target_y: autoY,
            focus_points: nextFocusPoints,
          };
        }),
      }),
      { recomputeMotion: true, immediate }
    );
  };

  const handleAimPointerDown = (e: React.PointerEvent<HTMLElement>) => {
    if (!loaded || !selectedZoomId || compareRaw || e.button !== 0) {
      return;
    }
    e.stopPropagation();
    const canvas = canvasRef.current;
    canvas?.setPointerCapture(e.pointerId);
    const frozenCamera = playbackEngine.getCameraSnapshot();
    aimDragRef.current = {
      active: true,
      frozenCamera,
      liveTarget: null,
    };
    setDraggingAim(true);
    applyAimAtClientPoint(e.clientX, e.clientY, frozenCamera, false);
  };

  const handleCanvasPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!aimDragRef.current.active) {
      return;
    }
    applyAimAtClientPoint(
      e.clientX,
      e.clientY,
      aimDragRef.current.frozenCamera,
      false
    );
  };

  const handleCanvasPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!aimDragRef.current.active) {
      return;
    }
    const frozen = aimDragRef.current.frozenCamera;
    aimDragRef.current.active = false;
    aimDragRef.current.liveTarget = null;
    setDraggingAim(false);
    try {
      canvasRef.current?.releasePointerCapture(e.pointerId);
    } catch {
      // Ignore if capture already released
    }
    applyAimAtClientPoint(e.clientX, e.clientY, frozen, true);
  };

  if (!loaded) {
    return null;
  }

  return (
    <div
      ref={stageRef}
      className="relative flex flex-1 items-center justify-center overflow-hidden bg-[#050B18]"
    >
      {/* Hidden hardware-decoded media sources streamed via Tauri asset:// protocol */}
      {videoSrc && (
        <video
          ref={videoRef}
          src={videoSrc}
          crossOrigin="anonymous"
          playsInline
          preload="auto"
          muted
          className="hidden"
          onLoadedData={() => {
            playbackEngine.seek(loaded.project.trim.in_sec || 0);
          }}
          onSeeked={() => {
            playbackEngine.renderCurrentFrame();
          }}
        />
      )}
      {sysAudioSrc && (
        <audio
          ref={sysAudioRef}
          src={sysAudioSrc}
          crossOrigin="anonymous"
          preload="auto"
          className="hidden"
        />
      )}
      {micAudioSrc && (
        <audio
          ref={micAudioRef}
          src={micAudioSrc}
          crossOrigin="anonymous"
          preload="auto"
          className="hidden"
        />
      )}

      {webglError ? (
        <div className="rounded-[12px] border border-[#DC2626]/35 bg-[#DC2626]/12 px-4 py-3 text-[12px] text-[#FCA5A5]">
          WebGL2 preview initialization error: {webglError}
        </div>
      ) : (
        <div
          dir="ltr"
          className="relative overflow-hidden rounded-xl border border-[rgba(216,226,240,0.12)] shadow-[0_24px_70px_rgba(2,6,16,0.8)]"
          style={{ width: canvasCssSize.w, height: canvasCssSize.h }}
        >
          <canvas
            ref={canvasRef}
            onPointerDown={handleAimPointerDown}
            onPointerMove={handleCanvasPointerMove}
            onPointerUp={handleCanvasPointerUp}
            onPointerCancel={handleCanvasPointerUp}
            className={`block h-full w-full ${
              selectedZoomId && !compareRaw ? "cursor-crosshair" : "cursor-default"
            }`}
          />

          {/* Interactive Precision Zoom Target Reticle (shown when a Zoom Pill is selected) */}
          <div
            ref={reticleRef}
            onPointerDown={handleAimPointerDown}
            style={{ opacity: 0 }}
            className={`absolute top-0 left-0 z-10 -mt-[22px] -ml-[22px] flex h-[44px] w-[44px] items-center justify-center transition-opacity duration-150 ${
              selectedZoomId && !compareRaw
                ? "pointer-events-auto cursor-grab active:cursor-grabbing"
                : "pointer-events-none"
            }`}
            title={t("editor.aimTooltip")}
          >
            {/* Outer subtle focal ring */}
            <div
              className={`absolute inset-0 rounded-full border transition-transform duration-150 ${
                draggingAim
                  ? "scale-110 border-[#D8E2F0] bg-[#1B3A73]/30 shadow-[0_0_0_4px_rgba(27,58,115,0.35)]"
                  : "border-[#D8E2F0]/65 bg-[#1B3A73]/18 shadow-[0_2px_12px_rgba(2,6,16,0.55)]"
              }`}
            />
            {/* 4 precision crosshair ticks */}
            <span className="pointer-events-none absolute top-1 h-2 w-[1.5px] rounded-full bg-[#D8E2F0] shadow-[0_0_2px_#050B18]" />
            <span className="pointer-events-none absolute bottom-1 h-2 w-[1.5px] rounded-full bg-[#D8E2F0] shadow-[0_0_2px_#050B18]" />
            <span className="pointer-events-none absolute left-1 h-[1.5px] w-2 rounded-full bg-[#D8E2F0] shadow-[0_0_2px_#050B18]" />
            <span className="pointer-events-none absolute right-1 h-[1.5px] w-2 rounded-full bg-[#D8E2F0] shadow-[0_0_2px_#050B18]" />
            {/* Center dot */}
            <span className="pointer-events-none h-[5px] w-[5px] rounded-full bg-[#D8E2F0] ring-2 ring-[#0A1631]" />
            {/* Always-visible quiet helper pill below reticle (per Stitch redesign) */}
            <div
              dir={isRtl ? "rtl" : "ltr"}
              className="pointer-events-none absolute top-[50px] left-1/2 flex -translate-x-1/2 items-center gap-1.5 rounded-md border border-[rgba(216,226,240,0.22)] bg-[#0A1631]/94 px-2 py-0.5 text-[10.5px] font-medium whitespace-nowrap text-[#D8E2F0] shadow-md backdrop-blur-md"
            >
              <span dir="ltr" ref={reticleCoordRef} className="font-mono-time text-[#D8E2F0]" />
              <span className="text-[rgba(185,191,203,0.55)]">·</span>
              <span className="text-[#B9BFCB]">{t("editor.dragToRefocus")}</span>
            </div>
          </div>

          {/* Studio Keystroke Shortcut HUD (Live Preview 1:1 with Export) */}
          <div
            ref={keystrokeBoxRef}
            style={{ opacity: 0, bottom: "5%" }}
            className="pointer-events-none absolute left-1/2 z-10 origin-bottom rounded-[14px] border border-[rgba(216,226,240,0.18)] bg-[#0A1631]/92 px-3 py-2 shadow-[inset_0_1px_0_rgba(216,226,240,0.22),0_12px_32px_rgba(2,6,16,0.65)] backdrop-blur-md will-change-transform"
          >
            <div ref={keystrokeChipsRef} className="flex items-center gap-1.5" />
          </div>

          {/* Built-In Zoom Accuracy Diagnostic Overlay (`D` key, strictly non-exported) */}
          {debugOverlay && !compareRaw && (
            <div className="pointer-events-none absolute inset-0 z-20">
              {/* Screen-center pivot marker + dashed clamp-offset line */}
              <svg
                width={canvasCssSize.w}
                height={canvasCssSize.h}
                className="absolute inset-0 h-full w-full"
              >
                <line
                  ref={debugClampLineRef}
                  x1={canvasCssSize.w * 0.5}
                  y1={canvasCssSize.h * 0.5}
                  x2={canvasCssSize.w * 0.5}
                  y2={canvasCssSize.h * 0.5}
                  stroke="rgba(216, 226, 240, 0.45)"
                  strokeWidth="1"
                  strokeDasharray="4 3"
                />
                <circle
                  cx={canvasCssSize.w * 0.5}
                  cy={canvasCssSize.h * 0.5}
                  r="4"
                  fill="none"
                  stroke="rgba(216, 226, 240, 0.55)"
                  strokeWidth="1"
                />
              </svg>

              {/* Green crosshair: exact raw cursor_screen */}
              <div
                ref={debugCursorCrossRef}
                className="absolute top-0 left-0 -mt-3 -ml-3 h-6 w-6"
              >
                <span className="absolute top-0 left-1/2 h-full w-[1.5px] -translate-x-1/2 bg-[#22C55E]" />
                <span className="absolute top-1/2 left-0 h-[1.5px] w-full -translate-y-1/2 bg-[#22C55E]" />
                <span className="absolute top-1/2 left-1/2 h-2 w-2 -translate-x-1/2 -translate-y-1/2 rounded-full border border-[#22C55E]" />
              </div>

              {/* Soft Sky crosshair: exact camera_target_screen */}
              <div
                ref={debugTargetCrossRef}
                className="absolute top-0 left-0 -mt-3.5 -ml-3.5 h-7 w-7"
              >
                <span className="absolute top-0 left-1/2 h-full w-[1.5px] -translate-x-1/2 bg-[#D8E2F0]" />
                <span className="absolute top-1/2 left-0 h-[1.5px] w-full -translate-y-1/2 bg-[#D8E2F0]" />
                <span className="absolute top-1/2 left-1/2 h-3 w-3 -translate-x-1/2 -translate-y-1/2 rounded-full border border-[#D8E2F0]" />
              </div>

              {/* Compact Monospace Telemetry Readout */}
              <div className="absolute top-3 right-3 rounded-[10px] border border-[rgba(216,226,240,0.18)] bg-[#0A1631]/92 px-3 py-2 shadow-[0_10px_28px_rgba(2,6,16,0.65)] backdrop-blur-md">
                <div className="mb-1 flex items-center gap-3 text-[9.5px] font-semibold uppercase tracking-[0.08em] text-[#B9BFCB]">
                  <span className="inline-flex items-center gap-1">
                    <span className="h-1.5 w-1.5 rounded-full bg-[#22C55E]" />
                    {t("editor.debugRawCursor")}
                  </span>
                  <span className="inline-flex items-center gap-1">
                    <span className="h-1.5 w-1.5 rounded-full bg-[#D8E2F0]" />
                    {t("editor.debugCamTarget")}
                  </span>
                </div>
                <pre
                  ref={debugReadoutRef}
                  className="font-mono-time m-0 text-[10px] leading-[1.45] text-[#D8E2F0]"
                />
              </div>
            </div>
          )}

          {compareRaw && (
            <div className="pointer-events-none absolute top-2.5 left-2.5 rounded-[5px] border border-[rgba(216,226,240,0.14)] bg-[#0A1631]/90 px-2 py-0.5 text-[10px] font-medium tracking-[0.06em] text-[#D8E2F0]">
              {t("editor.rawBadge")}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
