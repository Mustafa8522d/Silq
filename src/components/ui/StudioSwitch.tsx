import type { LucideIcon } from "lucide-react";

interface StudioSwitchProps {
  checked: boolean;
  onChange: () => void;
  ariaLabel?: string;
}

export function StudioSwitch({
  checked,
  onChange,
  ariaLabel,
}: StudioSwitchProps) {
  return (
    <button
      type="button"
      dir="ltr"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      onClick={(e) => {
        e.stopPropagation();
        onChange();
      }}
      className={`relative inline-flex h-[18px] w-[32px] shrink-0 cursor-pointer items-center rounded-full border transition-colors duration-140 ease-[cubic-bezier(0.2,0,0,1)] ${
        checked
          ? "border-[#244B91] bg-[#1B3A73]"
          : "border-[rgba(216,226,240,0.10)] bg-[#050B18]"
      }`}
    >
      <span
        className={`inline-block h-[12px] w-[12px] rounded-full transition-transform duration-140 ease-[cubic-bezier(0.2,0,0,1)] ${
          checked
            ? "translate-x-[16px] bg-[#D8E2F0]"
            : "translate-x-[2px] bg-[#B9BFCB]/70"
        }`}
      />
    </button>
  );
}

interface StudioToggleRowProps {
  label: string;
  icon?: LucideIcon;
  checked: boolean;
  onToggle: () => void;
  title?: string;
}

/**
 * Clean, flat native desktop toggle row — zero nested card borders, zero explanatory clutter.
 */
export function StudioToggleRow({
  label,
  icon: Icon,
  checked,
  onToggle,
  title,
}: StudioToggleRowProps) {
  return (
    <div
      role="button"
      tabIndex={0}
      title={title}
      onClick={onToggle}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onToggle();
        }
      }}
      className="-mx-1.5 flex h-8 cursor-pointer items-center justify-between gap-2.5 rounded-[7px] px-1.5 text-start transition-colors duration-140 hover:bg-[rgba(216,226,240,0.04)]"
    >
      <div className="flex min-w-0 items-center gap-2">
        {Icon && (
          <Icon
            className={`h-[14px] w-[14px] shrink-0 transition-colors duration-140 ${
              checked ? "text-[#D8E2F0]" : "text-[#B9BFCB]/55"
            }`}
            strokeWidth={1.65}
          />
        )}
        <span
          className={`truncate text-[12px] font-medium tracking-[-0.01em] transition-colors duration-140 ${
            checked ? "text-[#D8E2F0]" : "text-[#B9BFCB]"
          }`}
        >
          {label}
        </span>
      </div>
      <StudioSwitch checked={checked} onChange={onToggle} ariaLabel={label} />
    </div>
  );
}
