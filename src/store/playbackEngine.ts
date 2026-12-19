import { clickSfxPlayer } from "../audio/ClickSfxPlayer";
import type {
  AspectRatio,
  AudioSettings,
  ClickEvent,
  FrameState,
  ProjectSettings,
} from "../types/project";
import {
  computeWindowRect,
  screenToVideo,
  videoToScreen,
} from "../webgl/cameraMath";
import type { CompositeRenderer } from "../webgl/CompositeRenderer";

export function formatTimecode(sec: number): string {
  const clamped = Math.max(0, Number.isFinite(sec) ? sec : 0);
  const mins = Math.floor(clamped / 60);
  const rem = clamped - mins * 60;
  const wholeSec = Math.floor(rem);
  const centis = Math.floor((rem - wholeSec) * 100);
  return `${String(mins).padStart(2, "0")}:${String(wholeSec).padStart(2, "0")}.${String(centis).padStart(2, "0")}`;
}

export function formatMmSs(sec: number): string {
  const clamped = Math.max(0, Number.isFinite(sec) ? sec : 0);
  const mins = Math.floor(clamped / 60);
  const wholeSec = Math.floor(clamped % 60);
  return `${String(mins).padStart(2, "0")}:${String(wholeSec).padStart(2, "0")}`;
}

export function aspectRatioNumber(
  ratio: AspectRatio,
  sourceW: number,
  sourceH: number
): number {
  switch (ratio) {
    case "ratio16x9":
      return 16 / 9;
    case "ratio4x3":
      return 4 / 3;
    case "ratio1x1":
      return 1;
    case "ratio9x16":
      return 9 / 16;
    case "native":
      return sourceH > 0 ? sourceW / sourceH : 16 / 9;
  }
}

export interface CameraSnapshot {
  cameraX: number;
  cameraY: number;
  cameraZoom: number;
}

export type FrameRenderListener = (
  frame: FrameState,
  compareRaw: boolean
) => void;

function makeBlankFrame(): FrameState {
  return {
    t_sec: 0,
    camera_x: 0.5,
    camera_y: 0.5,
    camera_zoom: 1.0,
    camera_vx: 0,
    camera_vy: 0,
    camera_vzoom: 0,
    cursor_x: 0.5,
    cursor_y: 0.5,
    cursor_vx: 0,
    cursor_vy: 0,
    cursor_scale: 1.0,
    cursor_tilt: 0,
    cursor_opacity: 1.0,
    cursor_kind: "arrow",
    ripple_progress: 0,
    ripple_x: 0.5,
    ripple_y: 0.5,
    active_ripples: [],
    raw_cursor_x: 0.5,
    raw_cursor_y: 0.5,
    camera_target_x: 0.5,
    camera_target_y: 0.5,
    active_zoom_id: null,
    trigger_reason: null,
    active_keystroke: null,
  };
}

/**
 * High-frequency mutable playback & 60fps WebGL2 driver kept strictly OUTSIDE React
 * `useState` so playback never triggers React re-renders.
 *
 * - Reads from the cached 60Hz `FrameState[]` array evaluated once in Rust.
 * - Drives WebGL2 `CompositeRenderer` inside `requestAnimationFrame`.
 * - Updates timeline playhead position directly via DOM `transform: translate3d(...)`.
 * - Notifies zero-re-render canvas DOM overlays (Aim Reticle, Keystroke HUD, `D` Diagnostic HUD).
 * - Dynamically applies non-destructive `speed_segments` playback rates on video & audio tracks.
 */
class StudioPlaybackEngine {
  private frames: FrameState[] = [];
  private cacheFps = 60;
  private durationSec = 0;
  private currentTime = 0;
  private playing = false;
  private compareRaw = false;
  private previewSystemAudio = true;
  private previewMicAudio = true;

  private project: ProjectSettings | null = null;
  private clickEvents: ClickEvent[] = [];
  private prevPlayTime = -1;
  private renderer: CompositeRenderer | null = null;
  private videoEl: HTMLVideoElement | null = null;
  private syntheticSource: { rgba: Uint8Array; width: number; height: number } | null = null;
  private systemAudioEl: HTMLAudioElement | null = null;
  private micAudioEl: HTMLAudioElement | null = null;
  private playheadEl: HTMLDivElement | null = null;
  private timecodeEl: HTMLSpanElement | null = null;

  private rafId: number | null = null;
  private lastTimecodeEmitMs = 0;
  private playStateListeners = new Set<(playing: boolean) => void>();
  private frameRenderListeners = new Set<FrameRenderListener>();

  private readonly scratchFrame: FrameState = makeBlankFrame();
  private readonly rawFrame: FrameState = makeBlankFrame();

  public setFrameCache(frames: FrameState[], fps: number, durationSec: number): void {
    this.frames = frames;
    this.cacheFps = Math.max(1, fps);
    this.durationSec = Math.max(0.01, durationSec);
    this.renderCurrentFrame();
  }

  public setProject(project: ProjectSettings | null): void {
    this.project = project;
    if (project?.audio) {
      void clickSfxPlayer.preload(project.audio);
      if (project.audio.zoom_sfx_enabled) {
        void clickSfxPlayer.preloadZoomWhoosh(project.audio);
      }
    }
    this.renderCurrentFrame();
  }

  public setClickEvents(clicks: ClickEvent[]): void {
    this.clickEvents = clicks
      .filter((c) => c.kind === "down" || c.kind === "double_click")
      .slice()
      .sort((a, b) => a.t_sec - b.t_sec);
  }

  public setCompareRaw(active: boolean): void {
    if (this.compareRaw !== active) {
      this.compareRaw = active;
      this.renderCurrentFrame();
    }
  }

  public setAudioMute(systemEnabled: boolean, micEnabled: boolean): void {
    this.previewSystemAudio = systemEnabled;
    this.previewMicAudio = micEnabled;
    if (this.systemAudioEl) {
      this.systemAudioEl.muted = !systemEnabled;
    }
    if (this.micAudioEl) {
      this.micAudioEl.muted = !micEnabled;
    }
  }

  public setSyntheticSource(
    rgba: Uint8Array | null,
    width = 0,
    height = 0
  ): void {
    this.syntheticSource = rgba && width > 0 && height > 0 ? { rgba, width, height } : null;
    this.renderCurrentFrame();
  }

  public attachRenderer(renderer: CompositeRenderer | null): void {
    this.renderer = renderer;
    if (renderer) {
      this.renderCurrentFrame();
    }
  }

  public attachMedia(
    video: HTMLVideoElement | null,
    systemAudio: HTMLAudioElement | null,
    micAudio: HTMLAudioElement | null
  ): void {
    this.videoEl = video;
    this.systemAudioEl = systemAudio;
    this.micAudioEl = micAudio;
    this.setAudioMute(this.previewSystemAudio, this.previewMicAudio);
  }

  public attachTimelineDom(
    playhead: HTMLDivElement | null,
    timecode: HTMLSpanElement | null
  ): void {
    this.playheadEl = playhead;
    this.timecodeEl = timecode;
    this.updateTimelineDom(this.currentTime, true);
  }

  public subscribePlaying(listener: (playing: boolean) => void): () => void {
    this.playStateListeners.add(listener);
    return () => this.playStateListeners.delete(listener);
  }

  public subscribeFrameRender(listener: FrameRenderListener): () => void {
    this.frameRenderListeners.add(listener);
    // Deliver immediate current frame state so mounted overlays align on frame 0
    this.sampleFrameAt(this.currentTime, this.scratchFrame);
    listener(this.compareRaw ? this.rawFrame : this.scratchFrame, this.compareRaw);
    return () => this.frameRenderListeners.delete(listener);
  }

  public isPlaying(): boolean {
    return this.playing;
  }

  public getCurrentTime(): number {
    return this.currentTime;
  }

  public getDuration(): number {
    return this.durationSec;
  }

  public getCameraSnapshot(): CameraSnapshot {
    this.sampleFrameAt(this.currentTime, this.scratchFrame);
    return {
      cameraX: this.scratchFrame.camera_x,
      cameraY: this.scratchFrame.camera_y,
      cameraZoom: this.scratchFrame.camera_zoom,
    };
  }

  public seek(tSec: number): void {
    const clamped = Math.max(0, Math.min(this.durationSec, tSec));
    this.currentTime = clamped;
    this.prevPlayTime = clamped;
    if (this.videoEl && Number.isFinite(this.videoEl.duration)) {
      this.videoEl.currentTime = Math.min(clamped, Math.max(0, this.videoEl.duration - 0.002));
    }
    this.syncAudioElements(clamped, true);
    this.updateTimelineDom(clamped, true);
    this.renderCurrentFrame();
  }

  public async play(): Promise<void> {
    if (!this.videoEl || this.playing) {
      return;
    }
    const trim = this.effectiveTrim();
    if (this.currentTime < trim.inSec || this.currentTime >= trim.outSec - 0.03) {
      this.seek(trim.inSec);
    }
    this.prevPlayTime = this.currentTime;
    if (this.project?.audio) {
      void clickSfxPlayer.preload(this.project.audio);
    }
    this.applyPlaybackRateAt(this.currentTime);
    try {
      await this.videoEl.play();
    } catch {
      return;
    }
    this.playing = true;
    this.notifyPlayState();
    this.playAudioElement(this.systemAudioEl, this.previewSystemAudio);
    this.playAudioElement(this.micAudioEl, this.previewMicAudio);
    this.startLoop();
  }

  public pause(): void {
    if (this.videoEl && !this.videoEl.paused) {
      this.videoEl.pause();
    }
    this.systemAudioEl?.pause();
    this.micAudioEl?.pause();
    this.stopLoop();
    if (this.playing) {
      this.playing = false;
      this.notifyPlayState();
    }
    this.updateTimelineDom(this.currentTime, true);
    this.renderCurrentFrame();
  }

  public togglePlay(): void {
    if (this.playing) {
      this.pause();
    } else {
      void this.play();
    }
  }

  public stepBy(deltaSec: number): void {
    this.pause();
    this.seek(this.currentTime + deltaSec);
  }

  public reset(): void {
    this.pause();
    this.frames = [];
    this.clickEvents = [];
    this.prevPlayTime = -1;
    this.durationSec = 0;
    this.currentTime = 0;
    this.compareRaw = false;
    this.updateTimelineDom(0, true);
  }

  public renderCurrentFrame(): void {
    if (!this.renderer || !this.project) {
      return;
    }
    if (this.syntheticSource) {
      this.renderer.uploadRawRgba(
        this.syntheticSource.rgba,
        this.syntheticSource.width,
        this.syntheticSource.height
      );
    } else if (this.videoEl) {
      this.renderer.uploadSource(this.videoEl);
    }

    if (this.compareRaw) {
      const rawProj: ProjectSettings = {
        ...this.project,
        frame: {
          ...this.project.frame,
          padding: 0,
          border_radius: 0,
          shadow_intensity: 0,
          inset_border_opacity: 0,
        },
        motion: {
          ...this.project.motion,
          motion_blur_shutter: 0,
        },
        cursor: {
          ...this.project.cursor,
          visible: false,
          click_ripple: false,
        },
      };
      this.rawFrame.t_sec = this.currentTime;
      this.rawFrame.camera_x = 0.5;
      this.rawFrame.camera_y = 0.5;
      this.rawFrame.camera_zoom = 1.0;
      this.rawFrame.cursor_opacity = 0.0;
      this.rawFrame.active_keystroke = null;
      this.renderer.render(this.rawFrame, rawProj);
      this.notifyFrameRender(this.rawFrame, true);
      return;
    }

    this.sampleFrameAt(this.currentTime, this.scratchFrame);
    this.renderer.render(this.scratchFrame, this.project);
    this.notifyFrameRender(this.scratchFrame, false);
  }

  /**
   * Exact inverse transform mapping a canvas click/drag point `[0, 1]^2` back to
   * normalized video UV `[0, 1]^2` (1:1 match with `composite.frag.glsl` & `composite.wgsl`).
   * Pass `cameraOverride` to freeze camera projection during interactive reticle drag.
   */
  public canvasPointToSourceUv(
    normCanvasX: number,
    normCanvasY: number,
    outW: number,
    outH: number,
    srcW: number,
    srcH: number,
    cameraOverride?: CameraSnapshot
  ): { x: number; y: number } {
    if (!this.project) {
      return { x: normCanvasX, y: normCanvasY };
    }
    const cam = cameraOverride ?? this.getCameraSnapshot();
    const rect = computeWindowRect(
      outW,
      outH,
      srcW,
      srcH,
      this.project.frame.padding
    );
    const vid = screenToVideo(
      rect,
      normCanvasX,
      normCanvasY,
      cam.cameraX,
      cam.cameraY,
      cam.cameraZoom
    );
    return {
      x: Math.max(0.0, Math.min(1.0, vid.x)),
      y: Math.max(0.0, Math.min(1.0, vid.y)),
    };
  }

  /**
   * Exact forward transform mapping a normalized video UV `[0, 1]^2` to normalized
   * canvas screen UV `[0, 1]^2` (1:1 match with cursor/ripple shader math).
   */
  public sourceUvToCanvasPoint(
    vidX: number,
    vidY: number,
    outW: number,
    outH: number,
    srcW: number,
    srcH: number,
    cameraOverride?: CameraSnapshot
  ): { x: number; y: number } {
    if (!this.project) {
      return { x: vidX, y: vidY };
    }
    const cam = cameraOverride ?? this.getCameraSnapshot();
    const rect = computeWindowRect(
      outW,
      outH,
      srcW,
      srcH,
      this.project.frame.padding
    );
    return videoToScreen(
      rect,
      vidX,
      vidY,
      cam.cameraX,
      cam.cameraY,
      cam.cameraZoom
    );
  }

  private sampleFrameAt(tSec: number, out: FrameState): void {
    const n = this.frames.length;
    if (n === 0) {
      out.t_sec = tSec;
      out.camera_x = 0.5;
      out.camera_y = 0.5;
      out.camera_zoom = 1.0;
      out.camera_vx = 0;
      out.camera_vy = 0;
      out.camera_vzoom = 0;
      out.cursor_opacity = 0;
      out.ripple_progress = 0;
      out.active_ripples = [];
      out.raw_cursor_x = 0.5;
      out.raw_cursor_y = 0.5;
      out.camera_target_x = 0.5;
      out.camera_target_y = 0.5;
      out.active_zoom_id = null;
      out.trigger_reason = null;
      out.active_keystroke = null;
      return;
    }

    const fIdx = Math.max(0, tSec * this.cacheFps);
    const i0 = Math.min(n - 1, Math.floor(fIdx));
    const i1 = Math.min(n - 1, i0 + 1);
    const alpha = fIdx - i0;
    const a = this.frames[i0];
    const b = this.frames[i1];

    out.t_sec = tSec;
    out.camera_x = a.camera_x + (b.camera_x - a.camera_x) * alpha;
    out.camera_y = a.camera_y + (b.camera_y - a.camera_y) * alpha;
    out.camera_zoom = a.camera_zoom + (b.camera_zoom - a.camera_zoom) * alpha;
    out.camera_vx = a.camera_vx + (b.camera_vx - a.camera_vx) * alpha;
    out.camera_vy = a.camera_vy + (b.camera_vy - a.camera_vy) * alpha;
    out.camera_vzoom = a.camera_vzoom + (b.camera_vzoom - a.camera_vzoom) * alpha;
    out.cursor_x = a.cursor_x + (b.cursor_x - a.cursor_x) * alpha;
    out.cursor_y = a.cursor_y + (b.cursor_y - a.cursor_y) * alpha;
    out.cursor_vx = a.cursor_vx + (b.cursor_vx - a.cursor_vx) * alpha;
    out.cursor_vy = a.cursor_vy + (b.cursor_vy - a.cursor_vy) * alpha;
    out.cursor_scale = a.cursor_scale + (b.cursor_scale - a.cursor_scale) * alpha;
    out.cursor_tilt = a.cursor_tilt + (b.cursor_tilt - a.cursor_tilt) * alpha;
    out.cursor_opacity = a.cursor_opacity + (b.cursor_opacity - a.cursor_opacity) * alpha;
    out.cursor_kind = a.cursor_kind;
    out.ripple_progress = a.ripple_progress;
    out.ripple_x = a.ripple_x;
    out.ripple_y = a.ripple_y;
    out.active_ripples = a.active_ripples;

    const rawAx = a.raw_cursor_x ?? a.cursor_x;
    const rawAy = a.raw_cursor_y ?? a.cursor_y;
    const rawBx = b.raw_cursor_x ?? b.cursor_x;
    const rawBy = b.raw_cursor_y ?? b.cursor_y;
    out.raw_cursor_x = rawAx + (rawBx - rawAx) * alpha;
    out.raw_cursor_y = rawAy + (rawBy - rawAy) * alpha;

    const tgtAx = a.camera_target_x ?? a.camera_x;
    const tgtAy = a.camera_target_y ?? a.camera_y;
    const tgtBx = b.camera_target_x ?? b.camera_x;
    const tgtBy = b.camera_target_y ?? b.camera_y;
    out.camera_target_x = tgtAx + (tgtBx - tgtAx) * alpha;
    out.camera_target_y = tgtAy + (tgtBy - tgtAy) * alpha;

    out.active_zoom_id = a.active_zoom_id ?? null;
    out.trigger_reason = a.trigger_reason ?? null;
    out.active_keystroke = a.active_keystroke ?? null;
  }

  private speedAt(tSec: number): number {
    const segs = this.project?.speed_segments;
    if (!segs || segs.length === 0) {
      return 1.0;
    }
    for (let i = 0; i < segs.length; i++) {
      const s = segs[i];
      if (tSec >= s.start_sec && tSec <= s.end_sec) {
        return Math.max(0.5, Math.min(4.0, s.speed));
      }
    }
    return 1.0;
  }

  private applyPlaybackRateAt(tSec: number): void {
    const rate = this.speedAt(tSec);
    if (this.videoEl && Math.abs(this.videoEl.playbackRate - rate) > 0.01) {
      this.videoEl.playbackRate = rate;
    }
    for (const el of [this.systemAudioEl, this.micAudioEl]) {
      if (el && Math.abs(el.playbackRate - rate) > 0.01) {
        el.playbackRate = rate;
      }
    }
  }

  private effectiveTrim(): { inSec: number; outSec: number } {
    const inSec = Math.max(0, this.project?.trim.in_sec ?? 0);
    const rawOut = this.project?.trim.out_sec ?? this.durationSec;
    const outSec = rawOut > inSec + 0.05 ? Math.min(rawOut, this.durationSec) : this.durationSec;
    return { inSec, outSec: Math.max(inSec + 0.05, outSec) };
  }

  private startLoop(): void {
    if (this.rafId !== null) {
      return;
    }
    const tick = () => {
      if (!this.playing || !this.videoEl) {
        this.rafId = null;
        return;
      }

      const trim = this.effectiveTrim();
      let t = this.videoEl.currentTime;
      if (t >= trim.outSec || this.videoEl.ended) {
        // Loop cleanly back to trim in-point (do not fire clicks on wrap)
        t = trim.inSec;
        this.prevPlayTime = t;
        this.videoEl.currentTime = t;
        this.applyPlaybackRateAt(t);
        this.syncAudioElements(t, true);
        if (this.videoEl.paused) {
          void this.videoEl.play();
        }
      } else {
        this.applyPlaybackRateAt(t);
        this.syncAudioElements(t, false);
        // Zero-latency Web Audio Click + Zoom Whoosh triggers strictly on smooth forward playback
        if (
          !this.compareRaw &&
          this.prevPlayTime >= 0 &&
          t > this.prevPlayTime &&
          t - this.prevPlayTime < 0.25 &&
          this.project
        ) {
          const audio: AudioSettings = this.project.audio ?? {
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
          if (
            this.clickEvents.length > 0 &&
            audio.click_sfx_enabled &&
            audio.click_sfx_volume > 0.001
          ) {
            for (let i = 0; i < this.clickEvents.length; i++) {
              const c = this.clickEvents[i];
              if (c.t_sec > this.prevPlayTime && c.t_sec <= t) {
                clickSfxPlayer.triggerClick(i, c.kind === "double_click", audio);
              } else if (c.t_sec > t) {
                break;
              }
            }
          }
          if (
            audio.zoom_sfx_enabled &&
            (audio.zoom_sfx_volume ?? 0.2) > 0.001 &&
            this.project.zoom_segments.length > 0
          ) {
            for (let i = 0; i < this.project.zoom_segments.length; i++) {
              const seg = this.project.zoom_segments[i];
              if (seg.zoom <= 1.05) {
                continue;
              }
              if (seg.start_sec > this.prevPlayTime && seg.start_sec <= t) {
                clickSfxPlayer.triggerZoomWhoosh(true, audio, i);
              }
              if (seg.end_sec > this.prevPlayTime && seg.end_sec <= t) {
                clickSfxPlayer.triggerZoomWhoosh(false, audio, i);
              }
            }
          }
        }
        this.prevPlayTime = t;
      }

      this.currentTime = t;
      this.renderCurrentFrame();
      this.updateTimelineDom(t, false);
      this.rafId = requestAnimationFrame(tick);
    };
    this.rafId = requestAnimationFrame(tick);
  }

  private stopLoop(): void {
    if (this.rafId !== null) {
      cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
  }

  private playAudioElement(el: HTMLAudioElement | null, enabled: boolean): void {
    if (!el || !el.src) {
      return;
    }
    el.muted = !enabled;
    el.playbackRate = this.speedAt(this.currentTime);
    if (Number.isFinite(el.duration)) {
      el.currentTime = Math.min(this.currentTime, Math.max(0, el.duration - 0.01));
    }
    void el.play().catch(() => {});
  }

  private syncAudioElements(t: number, force: boolean): void {
    for (const el of [this.systemAudioEl, this.micAudioEl]) {
      if (!el || !el.src || !Number.isFinite(el.duration)) {
        continue;
      }
      const target = Math.min(t, Math.max(0, el.duration - 0.01));
      if (force || Math.abs(el.currentTime - target) > 0.09) {
        el.currentTime = target;
      }
    }
  }

  private updateTimelineDom(t: number, forceText: boolean): void {
    if (this.playheadEl && this.durationSec > 0) {
      const pct = Math.max(0, Math.min(100, (t / this.durationSec) * 100));
      const parentW = this.playheadEl.parentElement?.clientWidth ?? 0;
      if (parentW > 0) {
        this.playheadEl.style.transform = `translate3d(${(pct / 100) * parentW}px, 0, 0)`;
      }
    }
    if (this.timecodeEl) {
      const now = performance.now();
      if (forceText || now - this.lastTimecodeEmitMs >= 66) {
        this.lastTimecodeEmitMs = now;
        this.timecodeEl.textContent = formatTimecode(t);
      }
    }
  }

  private notifyPlayState(): void {
    for (const fn of this.playStateListeners) {
      fn(this.playing);
    }
  }

  private notifyFrameRender(frame: FrameState, compareRaw: boolean): void {
    for (const fn of this.frameRenderListeners) {
      fn(frame, compareRaw);
    }
  }
}

export const playbackEngine = new StudioPlaybackEngine();
