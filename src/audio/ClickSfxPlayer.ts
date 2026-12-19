import { readClickSfxBytes, readZoomSfxBytes } from "../api/tauri";
import type { AudioSettings } from "../types/project";

/**
 * Exact 1:1 TypeScript mirror of Rust `deterministic_click_variation` (`sfx_mixer.rs`)
 * so Live Preview and Exported MP4 have identical per-click micro-pitch and gain variation.
 */
export function deterministicClickVariation(
  clickIndex: number,
  isDouble: boolean,
  humanize: boolean,
  doubleAccent: boolean
): { pitch: number; gain: number } {
  let pitch = 1.0;
  let gain = 1.0;

  if (humanize) {
    const idx = clickIndex >>> 0;
    const h1 = mixHashU32((Math.imul(idx, 0x9e3779b9) + 1) >>> 0);
    const h2 = mixHashU32((Math.imul(idx, 0x85ebca6b) + 0x27d4eb2f) >>> 0);
    const u1 = (h1 & 0xffff) / 32767.5 - 1.0;
    const u2 = (h2 & 0xffff) / 32767.5 - 1.0;
    pitch = 1.0 + u1 * 0.03; // [0.97, 1.03]
    gain = 0.97 + u2 * 0.09; // [0.88, 1.06]
  }

  if (isDouble && doubleAccent) {
    pitch *= 1.025;
    gain *= 1.18;
  }

  return { pitch, gain };
}

function mixHashU32(x: number): number {
  let v = x >>> 0;
  v ^= v >>> 16;
  v = Math.imul(v, 0x7feb352d) >>> 0;
  v ^= v >>> 15;
  v = Math.imul(v, 0x846ca68b) >>> 0;
  v ^= v >>> 16;
  return v >>> 0;
}

const isTauriRuntime = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/**
 * Zero-latency Web Audio API Click SFX engine for 60fps Live Preview.
 * Pre-decodes the active Foley WAV (bundled preset or custom user `.wav`) into an
 * `AudioBuffer` so click triggers fire with sub-millisecond timing during playback.
 */
class StudioClickSfxPlayer {
  private ctx: AudioContext | null = null;
  private buffer: AudioBuffer | null = null;
  private loadedKey = "";
  private loadingKey = "";
  private loadingPromise: Promise<void> | null = null;
  private previewCounter = 0;

  // Zoom whoosh buffers (built-in warm studio air swell OR user custom WAV)
  private whooshInBuffer: AudioBuffer | null = null;
  private whooshOutBuffer: AudioBuffer | null = null;
  private whooshLoadedKey = "";
  private whooshLoadingKey = "";
  private whooshLoadingPromise: Promise<void> | null = null;
  private whooshCounter = 0;

  private ensureContext(): AudioContext | null {
    if (typeof window === "undefined") {
      return null;
    }
    if (!this.ctx) {
      const AudioCtx =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext?: typeof AudioContext })
          .webkitAudioContext;
      if (!AudioCtx) {
        return null;
      }
      this.ctx = new AudioCtx();
    }
    if (this.ctx.state === "suspended") {
      void this.ctx.resume().catch(() => {});
    }
    return this.ctx;
  }

  private cacheKey(audio: AudioSettings): string {
    return `${audio.click_sfx_preset ?? "default"}::${audio.click_sfx_path ?? ""}`;
  }

  /** Pre-loads & decodes the active WAV file into Web Audio memory. */
  public async preload(audio: AudioSettings): Promise<void> {
    const key = this.cacheKey(audio);
    if (key === this.loadedKey && this.buffer) {
      return;
    }
    if (key === this.loadingKey && this.loadingPromise) {
      return this.loadingPromise;
    }
    const ctx = this.ensureContext();
    if (!ctx) {
      return;
    }

    this.loadingKey = key;
    const task = (async () => {
      try {
        let decoded: AudioBuffer | null = null;
        if (isTauriRuntime()) {
          const bytes = await readClickSfxBytes(
            audio.click_sfx_preset ?? "default",
            audio.click_sfx_path ?? null
          );
          const arrayBuf = new Uint8Array(bytes).buffer;
          decoded = await ctx.decodeAudioData(arrayBuf);
        } else {
          // Non-Tauri browser preview fallback: crisp short synthesized tactile transient
          decoded = buildFallbackClickBuffer(ctx);
        }
        if (this.loadingKey === key) {
          this.buffer = decoded;
          this.loadedKey = key;
        }
      } catch (err) {
        console.error("Failed decoding Click SFX WAV:", err);
        if (this.loadingKey === key) {
          this.buffer = buildFallbackClickBuffer(ctx);
          this.loadedKey = key;
        }
      } finally {
        if (this.loadingKey === key) {
          this.loadingKey = "";
          this.loadingPromise = null;
        }
      }
    })();

    this.loadingPromise = task;
    return task;
  }

  /** Fires a zero-latency click sample using identical deterministic variation as export. */
  public triggerClick(
    clickIndex: number,
    isDouble: boolean,
    audio: AudioSettings
  ): void {
    if (!audio.click_sfx_enabled) {
      return;
    }
    const vol = Math.max(0, Math.min(1, audio.click_sfx_volume));
    if (vol <= 0.001) {
      return;
    }

    const ctx = this.ensureContext();
    if (!ctx) {
      return;
    }

    const key = this.cacheKey(audio);
    if (key !== this.loadedKey || !this.buffer) {
      void this.preload(audio);
      if (!this.buffer) {
        return;
      }
    }

    const { pitch, gain } = deterministicClickVariation(
      clickIndex,
      isDouble,
      audio.click_sfx_humanize,
      audio.click_sfx_double_accent ?? true
    );

    const src = ctx.createBufferSource();
    src.buffer = this.buffer;
    src.playbackRate.value = pitch;

    const gainNode = ctx.createGain();
    gainNode.gain.value = Math.min(0.89, vol * gain);

    src.connect(gainNode);
    gainNode.connect(ctx.destination);
    src.start(0);
  }

  /** Plays an immediate audition click (for the Inspector preview speaker & slider release). */
  public async preview(audio: AudioSettings): Promise<void> {
    const ctx = this.ensureContext();
    if (!ctx) {
      return;
    }
    await this.preload(audio);
    const idx = this.previewCounter++;
    this.triggerClick(idx, false, {
      ...audio,
      click_sfx_enabled: true,
    });
  }

  /** Pre-builds or decodes the active Zoom Whoosh Foley buffer into Web Audio memory. */
  public async preloadZoomWhoosh(audio: AudioSettings): Promise<void> {
    const key = audio.zoom_sfx_path?.trim() ?? "__synth__";
    if (key === this.whooshLoadedKey && this.whooshInBuffer && this.whooshOutBuffer) {
      return;
    }
    if (key === this.whooshLoadingKey && this.whooshLoadingPromise) {
      return this.whooshLoadingPromise;
    }
    const ctx = this.ensureContext();
    if (!ctx) {
      return;
    }

    this.whooshLoadingKey = key;
    const task = (async () => {
      try {
        if (key !== "__synth__" && isTauriRuntime()) {
          const bytes = await readZoomSfxBytes(audio.zoom_sfx_path ?? null);
          if (bytes && bytes.length > 0) {
            const decoded = await ctx.decodeAudioData(new Uint8Array(bytes).buffer);
            if (this.whooshLoadingKey === key) {
              this.whooshInBuffer = decoded;
              this.whooshOutBuffer = decoded;
              this.whooshLoadedKey = key;
            }
            return;
          }
        }
        const inBuf = synthesizeZoomWhooshBuffer(ctx, true);
        const outBuf = synthesizeZoomWhooshBuffer(ctx, false);
        if (this.whooshLoadingKey === key) {
          this.whooshInBuffer = inBuf;
          this.whooshOutBuffer = outBuf;
          this.whooshLoadedKey = key;
        }
      } catch (err) {
        console.error("Failed loading zoom whoosh SFX:", err);
        if (this.whooshLoadingKey === key) {
          this.whooshInBuffer = synthesizeZoomWhooshBuffer(ctx, true);
          this.whooshOutBuffer = synthesizeZoomWhooshBuffer(ctx, false);
          this.whooshLoadedKey = key;
        }
      } finally {
        if (this.whooshLoadingKey === key) {
          this.whooshLoadingKey = "";
          this.whooshLoadingPromise = null;
        }
      }
    })();

    this.whooshLoadingPromise = task;
    return task;
  }

  /** Fires a subtle organic zoom-in / zoom-out air whoosh matching Rust export 1:1. */
  public triggerZoomWhoosh(
    isZoomIn: boolean,
    audio: AudioSettings,
    index = 0
  ): void {
    if (!audio.zoom_sfx_enabled) {
      return;
    }
    const vol = Math.max(0, Math.min(1, audio.zoom_sfx_volume ?? 0.2));
    if (vol <= 0.001) {
      return;
    }
    const ctx = this.ensureContext();
    if (!ctx) {
      return;
    }

    const key = audio.zoom_sfx_path?.trim() ?? "__synth__";
    if (key !== this.whooshLoadedKey || !this.whooshInBuffer || !this.whooshOutBuffer) {
      if (key === "__synth__") {
        this.whooshInBuffer = synthesizeZoomWhooshBuffer(ctx, true);
        this.whooshOutBuffer = synthesizeZoomWhooshBuffer(ctx, false);
        this.whooshLoadedKey = key;
      } else {
        void this.preloadZoomWhoosh(audio);
        if (!this.whooshInBuffer || !this.whooshOutBuffer) {
          return;
        }
      }
    }

    const seedOffset = isZoomIn ? 1000 : 2000;
    const { pitch, gain } = deterministicClickVariation(
      index + seedOffset,
      false,
      true,
      false
    );

    const src = ctx.createBufferSource();
    src.buffer = isZoomIn ? this.whooshInBuffer : this.whooshOutBuffer;
    src.playbackRate.value = pitch;

    const gainNode = ctx.createGain();
    const outScale = isZoomIn ? 1.0 : 0.85;
    gainNode.gain.value = Math.min(0.89, vol * outScale * gain);

    src.connect(gainNode);
    gainNode.connect(ctx.destination);
    src.start(0);
  }

  /** Auditions the zoom-in air whoosh immediately (Inspector preview & slider commit). */
  public async previewZoomWhoosh(audio: AudioSettings): Promise<void> {
    const ctx = this.ensureContext();
    if (!ctx) {
      return;
    }
    await this.preloadZoomWhoosh(audio);
    const idx = this.whooshCounter++;
    this.triggerZoomWhoosh(
      true,
      {
        ...audio,
        zoom_sfx_enabled: true,
        zoom_sfx_volume: audio.zoom_sfx_volume ?? 0.2,
      },
      idx
    );
  }
}

/**
 * Pure TypeScript 1:1 mirror of Rust `synthesize_zoom_whoosh_stereo_48k`:
 * warm Paul Kellet pink-filtered noise swept through a resonant 2-pole LPF + 135Hz HPF
 * with smooth zero-click raised-cosine envelope (~220ms).
 */
function synthesizeZoomWhooshBuffer(
  ctx: AudioContext,
  isZoomIn: boolean
): AudioBuffer {
  const sr = ctx.sampleRate;
  const durationSec = isZoomIn ? 0.22 : 0.2;
  const frames = Math.max(64, Math.round(durationSec * sr));
  const buf = ctx.createBuffer(2, frames, sr);
  const left = buf.getChannelData(0);
  const right = buf.getChannelData(1);

  const twoPi = Math.PI * 2;
  let stateL = isZoomIn ? 0x6d2b79f5 : 0x3c6ef372;
  let stateR = isZoomIn ? 0xb5297a4d : 0x9e3779b9;

  const nextWhite = (isLeft: boolean): number => {
    let x = (isLeft ? stateL : stateR) >>> 0;
    x = (x ^ (x << 13)) >>> 0;
    x = (x ^ (x >>> 17)) >>> 0;
    x = (x ^ (x << 5)) >>> 0;
    if (isLeft) stateL = x;
    else stateR = x;
    return (x & 0x00ffffff) / 8388607.5 - 1.0;
  };

  let pL0 = 0, pL1 = 0, pL2 = 0;
  let pR0 = 0, pR1 = 0, pR2 = 0;
  let lp1L = 0, lp2L = 0, hpInL = 0, hpOutL = 0;
  let lp1R = 0, lp2R = 0, hpInR = 0, hpOutR = 0;

  const dt = 1.0 / sr;
  const hpRc = 1.0 / (twoPi * 135.0);
  const hpAlpha = hpRc / (hpRc + dt);

  let maxAbs = 1e-6;
  const denom = Math.max(1, frames - 1);

  for (let i = 0; i < frames; i++) {
    const u = i / denom;
    const shaped = Math.sin(Math.PI * Math.pow(u, isZoomIn ? 0.82 : 0.68));
    const env = shaped * shaped;

    const cutoffHz = isZoomIn
      ? 240 + 700 * Math.pow(Math.sin(Math.PI * Math.pow(u, 0.85)), 2)
      : 210 + 510 * Math.pow(1 - u, 1.35);
    const lpRc = 1.0 / (twoPi * cutoffHz);
    const lpAlpha = dt / (lpRc + dt);

    const wMid = nextWhite(true);
    const wSide = nextWhite(false);
    const wl = wMid * 0.78 + wSide * 0.22;
    const wr = wMid * 0.78 - wSide * 0.22;

    pL0 = 0.99765 * pL0 + wl * 0.099046;
    pL1 = 0.963 * pL1 + wl * 0.2965164;
    pL2 = 0.57 * pL2 + wl * 1.0526913;
    const pl = pL0 + pL1 + pL2 + wl * 0.1848;

    pR0 = 0.99765 * pR0 + wr * 0.099046;
    pR1 = 0.963 * pR1 + wr * 0.2965164;
    pR2 = 0.57 * pR2 + wr * 1.0526913;
    const pr = pR0 + pR1 + pR2 + wr * 0.1848;

    const hl = hpAlpha * (hpOutL + pl - hpInL);
    hpInL = pl;
    hpOutL = hl;

    const hr = hpAlpha * (hpOutR + pr - hpInR);
    hpInR = pr;
    hpOutR = hr;

    lp1L += lpAlpha * (hl - lp1L);
    lp2L += lpAlpha * (lp1L - lp2L);

    lp1R += lpAlpha * (hr - lp1R);
    lp2R += lpAlpha * (lp1R - lp2R);

    const sl = lp2L * env;
    const srVal = lp2R * env;
    left[i] = sl;
    right[i] = srVal;
    const a = Math.max(Math.abs(sl), Math.abs(srVal));
    if (a > maxAbs) maxAbs = a;
  }

  const targetPeak = isZoomIn ? 0.5 : 0.39;
  const norm = targetPeak / maxAbs;
  for (let i = 0; i < frames; i++) {
    left[i] *= norm;
    right[i] *= norm;
  }
  return buf;
}

function buildFallbackClickBuffer(ctx: AudioContext): AudioBuffer {
  const sr = ctx.sampleRate;
  const len = Math.floor(sr * 0.035);
  const buf = ctx.createBuffer(2, len, sr);
  for (let ch = 0; ch < 2; ch++) {
    const data = buf.getChannelData(ch);
    for (let i = 0; i < len; i++) {
      const t = i / sr;
      const env = Math.exp(-t * 170);
      const tone = Math.sin(2 * Math.PI * 1950 * t) * 0.45 + Math.sin(2 * Math.PI * 4200 * t) * 0.3;
      data[i] = tone * env * 0.65;
    }
  }
  return buf;
}

export const clickSfxPlayer = new StudioClickSfxPlayer();
