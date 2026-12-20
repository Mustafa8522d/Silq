import { useCallback, useEffect, useRef, useState } from "react";
import { Check, X } from "lucide-react";
import {
  cancelRegionSelection,
  confirmRegionSelection,
  getVirtualScreenBounds,
} from "../../api/tauri";
import { useI18n } from "../../i18n";
import type { CaptureBounds } from "../../types/capture";

type AspectLock = "free" | "16:9" | "1:1" | "9:16";
type DragMode =
  | { kind: "draw"; startX: number; startY: number }
  | { kind: "move"; startX: number; startY: number; orig: Rect }
  | {
      kind: "resize";
      corner: "nw" | "ne" | "sw" | "se";
      anchorX: number;
      anchorY: number;
    };

interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

function aspectRatioFor(lock: AspectLock): number | null {
  switch (lock) {
    case "16:9":
      return 16 / 9;
    case "1:1":
      return 1;
    case "9:16":
      return 9 / 16;
    default:
      return null;
  }
}

function buildConstrainedRect(
  ax: number,
  ay: number,
  cx: number,
  cy: number,
  ratio: number | null,
  vw: number,
  vh: number
): Rect {
  const clampedX = Math.max(0, Math.min(vw, cx));
  const clampedY = Math.max(0, Math.min(vh, cy));
  let dx = clampedX - ax;
  let dy = clampedY - ay;

  if (ratio !== null && (Math.abs(dx) > 1 || Math.abs(dy) > 1)) {
    const sx = dx >= 0 ? 1 : -1;
    const sy = dy >= 0 ? 1 : -1;
    const absW = Math.abs(dx);
    const absH = Math.abs(dy);

    let w = absW;
    let h = w / ratio;
    if (h > absH && absH > 4) {
      h = absH;
      w = h * ratio;
    }

    // Clamp to viewport while keeping ratio intact
    const maxW = sx > 0 ? vw - ax : ax;
    const maxH = sy > 0 ? vh - ay : ay;
    if (w > maxW) {
      w = maxW;
      h = w / ratio;
    }
    if (h > maxH) {
      h = maxH;
      w = h * ratio;
    }

    dx = sx * w;
    dy = sy * h;
  }

  return {
    x: Math.min(ax, ax + dx),
    y: Math.min(ay, ay + dy),
    w: Math.abs(dx),
    h: Math.abs(dy),
  };
}

function parseInitialVirtualBounds(): CaptureBounds {
  const params = new URLSearchParams(window.location.search);
  const vx = Number(params.get("vx"));
  const vy = Number(params.get("vy"));
  const vw = Number(params.get("vw"));
  const vh = Number(params.get("vh"));
  if (Number.isFinite(vx) && Number.isFinite(vy) && vw > 0 && vh > 0) {
    return { x: vx, y: vy, width: vw, height: vh };
  }
  return {
    x: 0,
    y: 0,
    width: Math.round(window.innerWidth * window.devicePixelRatio),
    height: Math.round(window.innerHeight * window.devicePixelRatio),
  };
}

export function RegionSelectorOverlay() {
  const { t, isRtl } = useI18n();
  const [virtualBounds, setVirtualBounds] = useState<CaptureBounds>(
    parseInitialVirtualBounds
  );
  const [rect, setRect] = useState<Rect | null>(null);
  const [aspectLock, setAspectLock] = useState<AspectLock>("free");
  const [modifierLock, setModifierLock] = useState<AspectLock | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const dragRef = useRef<DragMode | null>(null);

  const effectiveLock: AspectLock = modifierLock ?? aspectLock;

  useEffect(() => {
    void getVirtualScreenBounds()
      .then((b) => {
        if (b.width > 0 && b.height > 0) {
          setVirtualBounds(b);
        }
      })
      .catch(() => {});
  }, []);

  /**
   * Maps CSS overlay coordinates cleanly into physical virtual-desktop pixels
   * (`SM_XVIRTUALSCREEN..SM_CYVIRTUALSCREEN`), remaining immune to mixed-DPI scaling.
   */
  const toPhysicalBounds = useCallback(
    (r: Rect): CaptureBounds => {
      const vw = Math.max(1, window.innerWidth);
      const vh = Math.max(1, window.innerHeight);
      const scaleX = virtualBounds.width / vw;
      const scaleY = virtualBounds.height / vh;
      const rawW = Math.round(r.w * scaleX);
      const rawH = Math.round(r.h * scaleY);
      const evenW = Math.max(32, rawW - (rawW % 2));
      const evenH = Math.max(32, rawH - (rawH % 2));
      return {
        x: Math.round(virtualBounds.x + r.x * scaleX),
        y: Math.round(virtualBounds.y + r.y * scaleY),
        width: evenW,
        height: evenH,
      };
    },
    [virtualBounds]
  );

  const handleCancel = useCallback(() => {
    void cancelRegionSelection();
  }, []);

  const handleConfirm = useCallback(async () => {
    if (!rect || rect.w < 16 || rect.h < 16 || submitting) {
      return;
    }
    setSubmitting(true);
    setErrorMsg(null);
    try {
      const phys = toPhysicalBounds(rect);
      await confirmRegionSelection(phys);
    } catch (err) {
      setErrorMsg(String(err));
      setSubmitting(false);
    }
  }, [rect, submitting, toPhysicalBounds]);

  const applyAspectToCurrentRect = useCallback((nextLock: AspectLock) => {
    setAspectLock(nextLock);
    const ratio = aspectRatioFor(nextLock);
    if (ratio === null) {
      return;
    }
    setRect((prev) => {
      if (!prev || prev.w < 16 || prev.h < 16) {
        return prev;
      }
      const cx = prev.x + prev.w / 2;
      const cy = prev.y + prev.h / 2;
      let w = prev.w;
      let h = w / ratio;
      if (h > window.innerHeight - 24) {
        h = window.innerHeight - 24;
        w = h * ratio;
      }
      if (w > window.innerWidth - 24) {
        w = window.innerWidth - 24;
        h = w / ratio;
      }
      const x = Math.max(0, Math.min(window.innerWidth - w, cx - w / 2));
      const y = Math.max(0, Math.min(window.innerHeight - h, cy - h / 2));
      return { x, y, w, h };
    });
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        handleCancel();
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        void handleConfirm();
        return;
      }
      if (e.shiftKey) {
        setModifierLock("16:9");
      } else if (e.altKey) {
        setModifierLock("1:1");
      }
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.shiftKey) {
        setModifierLock("16:9");
      } else if (e.altKey) {
        setModifierLock("1:1");
      } else {
        setModifierLock(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [handleCancel, handleConfirm]);

  const onBackdropPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) {
      return;
    }
    e.currentTarget.setPointerCapture(e.pointerId);
    setErrorMsg(null);
    dragRef.current = { kind: "draw", startX: e.clientX, startY: e.clientY };
    setRect({ x: e.clientX, y: e.clientY, w: 0, h: 0 });
  };

  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) {
      return;
    }
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const ratio = aspectRatioFor(
      e.shiftKey ? "16:9" : e.altKey ? "1:1" : aspectLock
    );

    if (drag.kind === "draw") {
      setRect(
        buildConstrainedRect(
          drag.startX,
          drag.startY,
          e.clientX,
          e.clientY,
          ratio,
          vw,
          vh
        )
      );
    } else if (drag.kind === "move") {
      const dx = e.clientX - drag.startX;
      const dy = e.clientY - drag.startY;
      setRect({
        x: Math.max(0, Math.min(vw - drag.orig.w, drag.orig.x + dx)),
        y: Math.max(0, Math.min(vh - drag.orig.h, drag.orig.y + dy)),
        w: drag.orig.w,
        h: drag.orig.h,
      });
    } else if (drag.kind === "resize") {
      setRect(
        buildConstrainedRect(
          drag.anchorX,
          drag.anchorY,
          e.clientX,
          e.clientY,
          ratio,
          vw,
          vh
        )
      );
    }
  };

  const onPointerUp = () => {
    dragRef.current = null;
  };

  const startMove = (e: React.PointerEvent) => {
    if (e.button !== 0 || !rect) {
      return;
    }
    e.stopPropagation();
    dragRef.current = {
      kind: "move",
      startX: e.clientX,
      startY: e.clientY,
      orig: { ...rect },
    };
  };

  const startResize = (
    corner: "nw" | "ne" | "sw" | "se",
    e: React.PointerEvent
  ) => {
    if (e.button !== 0 || !rect) {
      return;
    }
    e.stopPropagation();
    const anchorX = corner === "nw" || corner === "sw" ? rect.x + rect.w : rect.x;
    const anchorY = corner === "nw" || corner === "ne" ? rect.y + rect.h : rect.y;
    dragRef.current = { kind: "resize", corner, anchorX, anchorY };
  };

  const hasValidRect = rect !== null && rect.w >= 16 && rect.h >= 16;
  const phys = hasValidRect && rect ? toPhysicalBounds(rect) : null;

  // Position floating action pill cleanly below (or inside bottom if near screen bottom)
  const pillTop =
    hasValidRect && rect
      ? rect.y + rect.h + 52 < window.innerHeight
        ? rect.y + rect.h + 12
        : Math.max(14, rect.y - 48)
      : 0;
  const pillLeft =
    hasValidRect && rect
      ? Math.max(16, Math.min(window.innerWidth - 360, rect.x + rect.w / 2 - 172))
      : 0;

  const aspectOptions: { value: AspectLock; label: string }[] = [
    { value: "free", label: t("overlay.free") },
    { value: "16:9", label: "16:9" },
    { value: "1:1", label: "1:1" },
    { value: "9:16", label: "9:16" },
  ];

  return (
    <div
      dir="ltr"
      onPointerDown={onBackdropPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      className="fixed inset-0 cursor-crosshair select-none overflow-hidden"
    >
      {/* Dimmed #050B18/55 scrim with crystal-clear unobstructed cutout */}
      <svg className="pointer-events-none fixed inset-0 h-full w-full">
        <defs>
          <mask id="silq-region-cutout">
            <rect x="0" y="0" width="100%" height="100%" fill="white" />
            {hasValidRect && rect && (
              <rect
                x={rect.x}
                y={rect.y}
                width={rect.w}
                height={rect.h}
                rx="2"
                fill="black"
              />
            )}
          </mask>
        </defs>
        <rect
          x="0"
          y="0"
          width="100%"
          height="100%"
          fill="rgba(5, 11, 24, 0.55)"
          mask="url(#silq-region-cutout)"
        />
      </svg>

      {/* Initial quiet prompt before first drag */}
      {!hasValidRect && (
        <div
          dir={isRtl ? "rtl" : "ltr"}
          onPointerDown={(e) => e.stopPropagation()}
          className="fixed top-7 left-1/2 -translate-x-1/2 flex items-center gap-3 rounded-[10px] border border-[rgba(216,226,240,0.14)] bg-[#0A1631]/92 px-3.5 py-2 text-[12px] text-[#D8E2F0] shadow-[0_14px_36px_rgba(2,6,16,0.65)] backdrop-blur-md"
        >
          <span className="font-medium">{t("overlay.dragRegion")}</span>
          <span className="h-3.5 w-px bg-[rgba(216,226,240,0.12)]" />
          <span className="font-mono-time text-[11px] text-[#B9BFCB]">
            {t("overlay.regionKeys")}
          </span>
          <button
            type="button"
            onClick={handleCancel}
            className="ms-1 inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded-[6px] text-[#B9BFCB] transition-colors hover:bg-[rgba(216,226,240,0.08)] hover:text-[#D8E2F0]"
            aria-label={t("common.cancel")}
          >
            <X className="h-3.5 w-3.5" strokeWidth={1.75} />
          </button>
        </div>
      )}

      {/* Active Marquee Selection Frame */}
      {hasValidRect && rect && phys && (
        <>
          <div
            onPointerDown={startMove}
            style={{
              left: rect.x,
              top: rect.y,
              width: rect.w,
              height: rect.h,
            }}
            className="fixed cursor-move border-[1.5px] border-[#D8E2F0] shadow-[0_0_0_1px_rgba(5,11,24,0.75)]"
          >
            {/* Corner resize handles */}
            {(
              [
                ["nw", "-top-1.5 -left-1.5 cursor-nwse-resize"],
                ["ne", "-top-1.5 -right-1.5 cursor-nesw-resize"],
                ["sw", "-bottom-1.5 -left-1.5 cursor-nesw-resize"],
                ["se", "-bottom-1.5 -right-1.5 cursor-nwse-resize"],
              ] as const
            ).map(([corner, posClass]) => (
              <div
                key={corner}
                onPointerDown={(e) => startResize(corner, e)}
                className={`absolute h-3 w-3 rounded-[2px] border border-[#0A1631] bg-[#D8E2F0] ${posClass}`}
              />
            ))}
          </div>

          {/* Crisp Live Monospace Physical Dimensions Pill */}
          <div
            style={{
              left: Math.max(10, Math.min(window.innerWidth - 150, rect.x)),
              top: rect.y >= 34 ? rect.y - 30 : rect.y + 8,
            }}
            className="font-mono-time pointer-events-none fixed rounded-[6px] border border-[rgba(216,226,240,0.16)] bg-[#0A1631]/92 px-2 py-0.5 text-[11px] font-medium text-[#D8E2F0] shadow-[0_8px_20px_rgba(2,6,16,0.55)] backdrop-blur-md"
          >
            {phys.width} × {phys.height}
            {effectiveLock !== "free" ? ` · ${effectiveLock}` : ""}
          </div>

          {/* Quiet Floating Aspect & Confirm/Cancel Pill */}
          <div
            onPointerDown={(e) => e.stopPropagation()}
            style={{ left: pillLeft, top: pillTop }}
            className="fixed flex items-center gap-1.5 rounded-[10px] border border-[rgba(216,226,240,0.14)] bg-[#0A1631]/94 p-1.5 shadow-[0_14px_38px_rgba(2,6,16,0.68)] backdrop-blur-md"
          >
            <div className="flex items-center rounded-[7px] bg-[#050B18] p-[2px]">
              {aspectOptions.map((opt) => {
                const active = effectiveLock === opt.value;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    onClick={() => applyAspectToCurrentRect(opt.value)}
                    className={`font-mono-time cursor-pointer rounded-[5px] px-2 py-1 text-[10.5px] font-medium transition-colors duration-140 ${
                      active
                        ? "bg-[#1B3A73] text-[#D8E2F0]"
                        : "text-[#B9BFCB]/75 hover:text-[#D8E2F0]"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>

            <span className="h-4 w-px bg-[rgba(216,226,240,0.1)]" />

            <button
              type="button"
              onClick={handleCancel}
              className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-[7px] px-2.5 text-[11.5px] font-medium text-[#B9BFCB] transition-colors duration-140 hover:bg-[rgba(216,226,240,0.08)] hover:text-[#D8E2F0]"
            >
              <X className="h-3.5 w-3.5" strokeWidth={1.7} />
              <span>{t("common.cancel")}</span>
            </button>

            <button
              type="button"
              disabled={submitting}
              onClick={() => void handleConfirm()}
              className="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-[7px] bg-[#D8E2F0] px-3 text-[11.5px] font-semibold text-[#0A1631] transition-colors duration-140 hover:bg-[#E7EEF8] disabled:opacity-50"
            >
              <Check className="h-3.5 w-3.5" strokeWidth={2.2} />
              <span>{t("common.confirm")}</span>
            </button>
          </div>

          {errorMsg && (
            <div
              onPointerDown={(e) => e.stopPropagation()}
              style={{ left: pillLeft, top: pillTop + 48 }}
              className="fixed rounded-[8px] border border-[#DC2626]/40 bg-[#0A1631]/95 px-3 py-1.5 text-[11px] text-[#FCA5A5]"
            >
              {errorMsg}
            </div>
          )}
        </>
      )}
    </div>
  );
}
