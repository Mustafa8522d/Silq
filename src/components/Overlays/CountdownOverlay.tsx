import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useI18n } from "../../i18n";
import { COUNTDOWN_TICK_EVENT, type CountdownTick } from "../../types/capture";

export function CountdownOverlay() {
  const { t } = useI18n();
  const [tick, setTick] = useState<CountdownTick>({ remaining: 3, total: 3 });

  useEffect(() => {
    const isTauri =
      typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    if (!isTauri) {
      return;
    }
    let unlisten: (() => void) | null = null;
    void listen<CountdownTick>(COUNTDOWN_TICK_EVENT, (ev) => {
      setTick(ev.payload);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  const radius = 58;
  const circumference = 2 * Math.PI * radius;
  const progress = Math.max(0, Math.min(1, tick.remaining / Math.max(1, tick.total)));
  const dashOffset = circumference * (1 - progress);

  return (
    <div className="pointer-events-none flex h-full w-full items-center justify-center select-none">
      <div className="relative flex h-[152px] w-[152px] flex-col items-center justify-center rounded-[36px] border border-[rgba(216,226,240,0.18)] bg-[#0A1631]/90 shadow-[0_20px_54px_rgba(2,6,16,0.72)] backdrop-blur-md">
        <svg
          className="pointer-events-none absolute inset-0 h-full w-full -rotate-90"
          viewBox="0 0 152 152"
        >
          <circle
            cx="76"
            cy="76"
            r={radius}
            fill="none"
            stroke="rgba(216,226,240,0.08)"
            strokeWidth="2.5"
          />
          <circle
            cx="76"
            cy="76"
            r={radius}
            fill="none"
            stroke="#D8E2F0"
            strokeWidth="2.5"
            strokeLinecap="round"
            strokeDasharray={circumference}
            strokeDashoffset={dashOffset}
            style={{
              transition: "stroke-dashoffset 280ms cubic-bezier(0.2, 0, 0, 1)",
            }}
          />
        </svg>

        <span
          key={tick.remaining}
          className="font-mono-time animate-countdown-pop text-[62px] leading-none font-semibold tracking-[-0.04em] text-[#D8E2F0]"
        >
          {tick.remaining}
        </span>

        <span className="font-mono-time mt-1.5 text-[10px] tracking-[0.06em] text-[rgba(185,191,203,0.58)] uppercase">
          {t("overlay.escCancel")}
        </span>
      </div>
    </div>
  );
}
