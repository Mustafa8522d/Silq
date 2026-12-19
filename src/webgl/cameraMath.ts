/**
 * Canonical 1:1 mirror of Rust `WindowRect` (`src-tauri/src/motion/spring.rs`),
 * `composite.wgsl`, and `composite.frag.glsl`.
 *
 * Guarantees exact round-trip parity (`< 1e-6`) between `video_uv`, `scene_uv`,
 * and `screen_uv` across all aspect ratios (`16:9`, `4:3`, `1:1`, `9:16`, `native`)
 * and all `padding` values.
 */
export interface WindowRect {
  winMinX: number;
  winMinY: number;
  winSizeX: number;
  winSizeY: number;
}

export interface Point2D {
  x: number;
  y: number;
}

export function computeWindowRect(
  outWidth: number,
  outHeight: number,
  srcWidth: number,
  srcHeight: number,
  padding: number
): WindowRect {
  const ow = Math.max(2, outWidth);
  const oh = Math.max(2, outHeight);
  const minDim = Math.min(ow, oh);
  const padPx = Math.max(0, Math.min(0.25, padding)) * minDim;
  const availW = Math.max(2, ow - 2 * padPx);
  const availH = Math.max(2, oh - 2 * padPx);

  const srcAspect = Math.max(1, srcWidth) / Math.max(1, srcHeight);
  const availAspect = availW / availH;

  let cardW: number;
  let cardH: number;
  if (availAspect > srcAspect) {
    cardH = availH;
    cardW = availH * srcAspect;
  } else {
    cardW = availW;
    cardH = availW / srcAspect;
  }

  const winSizeX = Math.max(1e-5, Math.min(1, cardW / ow));
  const winSizeY = Math.max(1e-5, Math.min(1, cardH / oh));
  const winMinX = 0.5 - winSizeX * 0.5;
  const winMinY = 0.5 - winSizeY * 0.5;

  return { winMinX, winMinY, winSizeX, winSizeY };
}

export function videoToScene(
  rect: WindowRect,
  vidX: number,
  vidY: number
): Point2D {
  return {
    x: rect.winMinX + vidX * rect.winSizeX,
    y: rect.winMinY + vidY * rect.winSizeY,
  };
}

export function sceneToVideo(
  rect: WindowRect,
  sceneX: number,
  sceneY: number
): Point2D {
  return {
    x: (sceneX - rect.winMinX) / Math.max(1e-6, rect.winSizeX),
    y: (sceneY - rect.winMinY) / Math.max(1e-6, rect.winSizeY),
  };
}

export function cameraPivotScene(
  rect: WindowRect,
  camVidX: number,
  camVidY: number,
  zoom: number
): Point2D {
  const z = Math.max(1, zoom);
  const half = Math.max(0, Math.min(0.5, 0.5 / z));
  const clampedCamX = Math.max(0, Math.min(1, camVidX));
  const clampedCamY = Math.max(0, Math.min(1, camVidY));
  const scene = videoToScene(rect, clampedCamX, clampedCamY);
  return {
    x: Math.max(half, Math.min(1 - half, scene.x)),
    y: Math.max(half, Math.min(1 - half, scene.y)),
  };
}

/** Forward transform: normalized video UV -> normalized canvas screen UV `[0, 1]^2`. */
export function videoToScreen(
  rect: WindowRect,
  vidX: number,
  vidY: number,
  camVidX: number,
  camVidY: number,
  zoom: number
): Point2D {
  const z = Math.max(1, zoom);
  const piv = cameraPivotScene(rect, camVidX, camVidY, z);
  const s = videoToScene(rect, vidX, vidY);
  return {
    x: (s.x - piv.x) * z + 0.5,
    y: (s.y - piv.y) * z + 0.5,
  };
}

/** Inverse transform: normalized canvas screen UV -> normalized video UV `[0, 1]^2`. */
export function screenToVideo(
  rect: WindowRect,
  screenX: number,
  screenY: number,
  camVidX: number,
  camVidY: number,
  zoom: number
): Point2D {
  const z = Math.max(1, zoom);
  const piv = cameraPivotScene(rect, camVidX, camVidY, z);
  const sceneX = (screenX - 0.5) / z + piv.x;
  const sceneY = (screenY - 0.5) / z + piv.y;
  return sceneToVideo(rect, sceneX, sceneY);
}
