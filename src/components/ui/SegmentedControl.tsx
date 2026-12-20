import type { LucideIcon } from "lucide-react";
import { useI18n } from "../../i18n";

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  icon?: LucideIcon;
}

interface SegmentedControlProps<T extends string> {
  options: readonly SegmentedOption<T>[];
  value: T;
  onChange: (value: T) => void;
  size?: "sm" | "md";
  mono?: boolean;
  fullWidth?: boolean;
  stacked?: boolean;
  ltr?: boolean;
}

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  size = "md",
  mono = false,
  fullWidth = true,
  stacked = false,
  ltr = false,
}: SegmentedControlProps<T>) {
  const { isRtl } = useI18n();
  const effectiveRtl = !ltr && isRtl;
  const activeIdx = Math.max(
    0,
    options.findIndex((o) => o.value === value)
  );
  const count = Math.max(1, options.length);
  const shiftPct = effectiveRtl ? -activeIdx * 100 : activeIdx * 100;

  return (
    <div
      dir={ltr ? "ltr" : undefined}
      className={`relative grid rounded-[8px] border border-[rgba(216,226,240,0.07)] bg-[#050B18] p-[2px] ${
        fullWidth ? "w-full" : "inline-grid"
      }`}
      style={{ gridTemplateColumns: `repeat(${count}, minmax(0, 1fr))` }}
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute top-[2px] bottom-[2px] start-[2px] rounded-[6px] bg-[#1B3A73] transition-transform duration-140 ease-[cubic-bezier(0.2,0,0,1)]"
        style={{
          width: `calc((100% - 4px) / ${count})`,
          transform: `translate3d(${shiftPct}%, 0, 0)`,
        }}
      />

      {options.map((opt) => {
        const Icon = opt.icon;
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            onClick={() => onChange(opt.value)}
            className={`relative z-10 flex cursor-pointer items-center justify-center rounded-[6px] transition-colors duration-140 ${
              stacked
                ? "flex-col gap-0.5 px-1 py-1 text-[10.5px] leading-tight"
                : size === "sm"
                  ? "gap-1.5 px-2 py-1 text-[11px]"
                  : "gap-1.5 px-2.5 py-1.5 text-[12px]"
            } ${mono ? "font-mono-time" : "font-medium tracking-[-0.01em]"} ${
              active
                ? "text-[#D8E2F0]"
                : "text-[#B9BFCB]/70 hover:text-[#D8E2F0]"
            }`}
          >
            {Icon && (
              <Icon
                className="h-[13px] w-[13px] shrink-0"
                strokeWidth={1.65}
              />
            )}
            <span className="whitespace-nowrap">{opt.label}</span>
          </button>
        );
      })}
    </div>
  );
}
