import { useRef, useState } from "react";
import { useI18n } from "../../i18n";

interface StudioSliderProps {
  label: string;
  valueLabel: string;
  min: number;
  max: number;
  step: number;
  value: number;
  defaultValue?: number;
  onChange: (value: number) => void;
  onCommit?: (value: number) => void;
  compact?: boolean;
}

export function StudioSlider({
  label,
  valueLabel,
  min,
  max,
  step,
  value,
  defaultValue,
  onChange,
  onCommit,
  compact = false,
}: StudioSliderProps) {
  const { t } = useI18n();
  const trackRef = useRef<HTMLDivElement | null>(null);
  const lastValueRef = useRef<number>(value);
  lastValueRef.current = value;

  const scrubRef = useRef<{
    active: boolean;
    startX: number;
    startValue: number;
  }>({ active: false, startX: 0, startValue: value });

  const [dragging, setDragging] = useState(false);
  const [scrubbing, setScrubbing] = useState(false);

  const span = Math.max(1e-6, max - min);
  const clamped = Math.max(min, Math.min(max, value));
  const pct = ((clamped - min) / span) * 100;

  const snapValue = (raw: number) => {
    const stepped = Math.round((raw - min) / step) * step + min;
    const bounded = Math.max(min, Math.min(max, stepped));
    return Number(bounded.toFixed(6));
  };

  const updateFromClientX = (clientX: number): number => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) {
      return lastValueRef.current;
    }
    const frac = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    const next = snapValue(min + frac * span);
    lastValueRef.current = next;
    onChange(next);
    return next;
  };

  const handleTrackPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    setDragging(true);
    updateFromClientX(e.clientX);
  };

  const handleTrackPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) {
      return;
    }
    updateFromClientX(e.clientX);
  };

  const handleTrackPointerUp = () => {
    if (dragging) {
      setDragging(false);
      onCommit?.(lastValueRef.current);
    }
  };

  // Figma / After Effects style horizontal value scrubbing (hold Shift for 5× fine precision)
  const handleScrubPointerDown = (e: React.PointerEvent<HTMLSpanElement>) => {
    if (e.button !== 0) {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    scrubRef.current = {
      active: true,
      startX: e.clientX,
      startValue: clamped,
    };
    setScrubbing(true);
  };

  const handleScrubPointerMove = (e: React.PointerEvent<HTMLSpanElement>) => {
    if (!scrubRef.current.active) {
      return;
    }
    const dx = e.clientX - scrubRef.current.startX;
    // Full range across ~160px; Shift slows sensitivity 5× for sub-unit precision
    const sensitivity = e.shiftKey ? 800 : 160;
    const next = snapValue(scrubRef.current.startValue + (dx / sensitivity) * span);
    if (next !== lastValueRef.current) {
      lastValueRef.current = next;
      onChange(next);
    }
  };

  const handleScrubPointerUp = () => {
    if (scrubRef.current.active) {
      scrubRef.current.active = false;
      setScrubbing(false);
      onCommit?.(lastValueRef.current);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const mult = e.shiftKey ? 5 : 1;
    if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
      e.preventDefault();
      const next = snapValue(clamped - step * mult);
      onChange(next);
      onCommit?.(next);
    } else if (e.key === "ArrowRight" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = snapValue(clamped + step * mult);
      onChange(next);
      onCommit?.(next);
    } else if (e.key === "Home") {
      e.preventDefault();
      onChange(min);
      onCommit?.(min);
    } else if (e.key === "End") {
      e.preventDefault();
      onChange(max);
      onCommit?.(max);
    }
  };

  const handleDoubleClick = () => {
    if (defaultValue !== undefined) {
      const next = snapValue(defaultValue);
      lastValueRef.current = next;
      onChange(next);
      onCommit?.(next);
    }
  };

  const scrubReadout = (
    <span
      dir="ltr"
      onPointerDown={handleScrubPointerDown}
      onPointerMove={handleScrubPointerMove}
      onPointerUp={handleScrubPointerUp}
      onPointerCancel={handleScrubPointerUp}
      onDoubleClick={handleDoubleClick}
      title={t("slider.scrubTooltip")}
      className={`font-mono-time shrink-0 cursor-ew-resize rounded-[5px] px-1.5 py-0.5 text-[11px] transition-colors duration-140 select-none ${
        scrubbing
          ? "bg-[#1B3A73] text-[#D8E2F0]"
          : "text-[#B9BFCB]/85 hover:bg-[#0E1C3D] hover:text-[#D8E2F0]"
      }`}
    >
      {valueLabel}
    </span>
  );

  if (compact && !label) {
    return (
      <div dir="ltr" className="flex items-center gap-2">
        <div
          ref={trackRef}
          role="slider"
          tabIndex={0}
          aria-label="Zoom depth"
          aria-valuemin={min}
          aria-valuemax={max}
          aria-valuenow={clamped}
          onPointerDown={handleTrackPointerDown}
          onPointerMove={handleTrackPointerMove}
          onPointerUp={handleTrackPointerUp}
          onPointerCancel={handleTrackPointerUp}
          onDoubleClick={handleDoubleClick}
          onKeyDown={handleKeyDown}
          className="group relative flex h-4 flex-1 cursor-pointer items-center outline-none select-none"
        >
          <div className="relative h-[3px] w-full overflow-hidden rounded-full bg-[#050B18]">
            <div
              className="absolute inset-y-0 left-0 rounded-full bg-[#1B3A73]"
              style={{ width: `${pct}%` }}
            />
          </div>
          <div
            style={{ left: `${pct}%` }}
            className={`pointer-events-none absolute top-1/2 h-[11px] w-[11px] -translate-x-1/2 -translate-y-1/2 rounded-full border border-[#0A1631] bg-[#D8E2F0] transition-opacity duration-140 ${
              dragging ? "opacity-100 ring-2 ring-[#1B3A73]" : "opacity-90 group-hover:opacity-100"
            }`}
          />
        </div>
        {scrubReadout}
      </div>
    );
  }

  return (
    <div className={compact ? "space-y-1" : "space-y-1.5"}>
      <div className="flex items-center justify-between gap-2">
        <span className="text-[12px] font-medium tracking-[-0.01em] text-[#B9BFCB]">
          {label}
        </span>
        {scrubReadout}
      </div>

      <div
        ref={trackRef}
        dir="ltr"
        role="slider"
        tabIndex={0}
        aria-label={label}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={clamped}
        onPointerDown={handleTrackPointerDown}
        onPointerMove={handleTrackPointerMove}
        onPointerUp={handleTrackPointerUp}
        onPointerCancel={handleTrackPointerUp}
        onDoubleClick={handleDoubleClick}
        onKeyDown={handleKeyDown}
        title={defaultValue !== undefined ? t("slider.resetTooltip") : undefined}
        className="group relative flex h-4 w-full cursor-pointer items-center outline-none select-none"
      >
        <div className="relative h-[3px] w-full overflow-hidden rounded-full bg-[#050B18]">
          <div
            className="absolute inset-y-0 left-0 rounded-full"
            style={{
              width: `${pct}%`,
              background:
                "linear-gradient(90deg, #1B3A73 0%, #244B91 78%, rgba(216, 226, 240, 0.78) 100%)",
            }}
          />
        </div>

        <div
          style={{ left: `${pct}%` }}
          className={`pointer-events-none absolute top-1/2 h-[12px] w-[12px] -translate-x-1/2 -translate-y-1/2 rounded-full border-[1.5px] border-[#0A1631] bg-[#D8E2F0] transition-shadow duration-140 ${
            dragging
              ? "ring-2 ring-[#1B3A73]"
              : "group-hover:ring-2 group-hover:ring-[#1B3A73]/60"
          }`}
        />
      </div>
    </div>
  );
}
