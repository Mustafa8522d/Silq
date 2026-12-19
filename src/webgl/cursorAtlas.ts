/**
 * Exact TypeScript mirror of `src-tauri/src/render/cursor_atlas.rs`.
 * Generates the identical 384x128 (3 tiles x 128x128) 4x4 supersampled
 * premultiplied linear RGBA8 vector cursor atlas for WebGL2 live preview parity.
 */
export const CURSOR_ATLAS_TILE_SIZE = 128;
export const CURSOR_ATLAS_WIDTH = CURSOR_ATLAS_TILE_SIZE * 3;
export const CURSOR_ATLAS_HEIGHT = CURSOR_ATLAS_TILE_SIZE;

const ARROW_VERTS: readonly [number, number][] = [
  [0.14, 0.1],
  [0.14, 0.78],
  [0.3, 0.63],
  [0.42, 0.86],
  [0.51, 0.81],
  [0.39, 0.59],
  [0.62, 0.59],
];

function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = Math.max(0.0, Math.min(1.0, (x - edge0) / (edge1 - edge0)));
  return t * t * (3.0 - 2.0 * t);
}

function smin(a: number, b: number, k: number): number {
  const h = Math.max(0.0, k - Math.abs(a - b)) / k;
  return Math.min(a, b) - h * h * k * 0.25;
}

function sdCapsule(
  px: number,
  py: number,
  ax: number,
  ay: number,
  bx: number,
  by: number,
  r: number
): number {
  const pax = px - ax;
  const pay = py - ay;
  const bax = bx - ax;
  const bay = by - ay;
  const denom = Math.max(1e-8, bax * bax + bay * bay);
  const h = Math.max(0.0, Math.min(1.0, (pax * bax + pay * bay) / denom));
  return Math.hypot(pax - bax * h, pay - bay * h) - r;
}

function sdRoundedBox(
  px: number,
  py: number,
  bx: number,
  by: number,
  r: number
): number {
  const qx = Math.abs(px) - bx + r;
  const qy = Math.abs(py) - by + r;
  return Math.hypot(Math.max(qx, 0.0), Math.max(qy, 0.0)) + Math.min(Math.max(qx, qy), 0.0) - r;
}

function sdPolygon(px: number, py: number, verts: readonly [number, number][]): number {
  const n = verts.length;
  let d = (px - verts[0][0]) ** 2 + (py - verts[0][1]) ** 2;
  let sign = 1.0;

  let j = n - 1;
  for (let i = 0; i < n; i++) {
    const vi = verts[i];
    const vj = verts[j];
    const ex = vj[0] - vi[0];
    const ey = vj[1] - vi[1];
    const wx = px - vi[0];
    const wy = py - vi[1];
    const denom = Math.max(1e-8, ex * ex + ey * ey);
    const t = Math.max(0.0, Math.min(1.0, (wx * ex + wy * ey) / denom));
    const bx = wx - ex * t;
    const by = wy - ey * t;
    d = Math.min(d, bx * bx + by * by);

    const c1 = py >= vi[1];
    const c2 = py < vj[1];
    const c3 = ex * wy > ey * wx;
    if ((c1 && c2 && c3) || (!c1 && !c2 && !c3)) {
      sign = -sign;
    }
    j = i;
  }

  return sign * Math.sqrt(d);
}

function shadeCursorSdf(
  d: number,
  dShadow: number,
  strokeW: number,
  shadowSigma: number,
  out: [number, number, number, number]
): void {
  const aa = 0.0045;
  const shadowDist = Math.max(0.0, dShadow - strokeW);
  const shadowA = Math.exp(-((shadowDist / shadowSigma) ** 1.6)) * 0.42;

  const outlineA = 1.0 - smoothstep(strokeW - aa, strokeW + aa, d);
  const fillA = 1.0 - smoothstep(-aa, aa, d);

  const fillLin = 0.008;
  const whiteLin = 0.98;
  const bodyC = whiteLin * (1.0 - fillA) + fillLin * fillA;

  const inv = 1.0 - outlineA;
  out[0] = bodyC * outlineA + 0.005 * shadowA * inv;
  out[1] = bodyC * outlineA + 0.007 * shadowA * inv;
  out[2] = bodyC * outlineA + 0.012 * shadowA * inv;
  out[3] = outlineA + shadowA * inv;
}

function evalPointerSdf(x: number, y: number): number {
  const index = sdCapsule(x, y, 0.36, 0.16, 0.36, 0.52, 0.052);
  const middle = sdCapsule(x, y, 0.475, 0.34, 0.475, 0.54, 0.049);
  const ring = sdCapsule(x, y, 0.585, 0.38, 0.585, 0.56, 0.047);
  const pinky = sdCapsule(x, y, 0.69, 0.44, 0.69, 0.6, 0.044);
  const thumb = sdCapsule(x, y, 0.2, 0.47, 0.33, 0.63, 0.05);
  const palm = sdRoundedBox(x - 0.485, y - 0.65, 0.215, 0.155, 0.11);

  const f1 = smin(index, middle, 0.025);
  const f2 = smin(ring, pinky, 0.025);
  const fingers = smin(f1, f2, 0.025);
  const withPalm = smin(fingers, palm, 0.035);
  return smin(withPalm, thumb, 0.035);
}

function evalTextBeamSdf(x: number, y: number): number {
  const stem = sdCapsule(x, y, 0.5, 0.18, 0.5, 0.82, 0.024);
  const topBar = sdCapsule(x, y, 0.37, 0.16, 0.63, 0.16, 0.022);
  const botBar = sdCapsule(x, y, 0.37, 0.84, 0.63, 0.84, 0.022);
  return Math.min(stem, topBar, botBar);
}

let cachedAtlas: Uint8Array | null = null;

export function buildCursorAtlasRgba(): Uint8Array {
  if (cachedAtlas) {
    return cachedAtlas;
  }

  const w = CURSOR_ATLAS_WIDTH;
  const h = CURSOR_ATLAS_HEIGHT;
  const tile = CURSOR_ATLAS_TILE_SIZE;
  const pixels = new Uint8Array(w * h * 4);
  const sample: [number, number, number, number] = [0, 0, 0, 0];

  const sub = 4;
  const invSamples = 1.0 / (sub * sub);

  for (let tileIdx = 0; tileIdx < 3; tileIdx++) {
    for (let py = 0; py < tile; py++) {
      for (let px = 0; px < tile; px++) {
        let accR = 0;
        let accG = 0;
        let accB = 0;
        let accA = 0;

        for (let sy = 0; sy < sub; sy++) {
          for (let sx = 0; sx < sub; sx++) {
            const u = (px + (sx + 0.5) / sub) / tile;
            const v = (py + (sy + 0.5) / sub) / tile;

            if (tileIdx === 0) {
              const d = sdPolygon(u, v, ARROW_VERTS);
              const ds = sdPolygon(u - 0.018, v - 0.038, ARROW_VERTS);
              shadeCursorSdf(d, ds, 0.036, 0.055, sample);
            } else if (tileIdx === 1) {
              const d = evalPointerSdf(u, v);
              const ds = evalPointerSdf(u - 0.018, v - 0.038);
              shadeCursorSdf(d, ds, 0.032, 0.055, sample);
            } else {
              const d = evalTextBeamSdf(u, v);
              const ds = evalTextBeamSdf(u - 0.014, v - 0.03);
              shadeCursorSdf(d, ds, 0.024, 0.048, sample);
            }

            accR += sample[0];
            accG += sample[1];
            accB += sample[2];
            accA += sample[3];
          }
        }

        const dstX = tileIdx * tile + px;
        const idx = (py * w + dstX) * 4;
        pixels[idx] = Math.round(Math.max(0, Math.min(1, accR * invSamples)) * 255);
        pixels[idx + 1] = Math.round(Math.max(0, Math.min(1, accG * invSamples)) * 255);
        pixels[idx + 2] = Math.round(Math.max(0, Math.min(1, accB * invSamples)) * 255);
        pixels[idx + 3] = Math.round(Math.max(0, Math.min(1, accA * invSamples)) * 255);
      }
    }
  }

  cachedAtlas = pixels;
  return pixels;
}
