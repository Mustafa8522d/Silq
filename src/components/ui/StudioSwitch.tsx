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
      className={`relative inline-flex h-[20px] w-[36px] shrink-0 cursor-pointer items-center rounded-full border transition-colors duration-140 ease-[cubic-bezier(0.2,0,0,1)] ${
        checked
          ? "border-[#244B91] bg-[#1B3A73]"
          : "border-[rgba(216,226,240,0.14)] bg-[#050B18]"
      }`}
    >
      <span
        className={`inline-block h-[14px] w-[14px] rounded-full transition-transform duration-140 ease-[cubic-bezier(0.2,0,0,1)] ${
          checked
            ? "translate-x-[18px] bg-[#D8E2F0]"
            : "translate-x-[2px] bg-[#B9BFCB]/75"
        }`}
      />
    </button>
  );
}

interface StudioToggleRowProps {
  label: string;
  description?: string;
  icon?: LucideIcon;
  checked: boolean;
  onToggle: () => void;
  title?: string;
}

/**
 * Clean native desktop toggle row with optional plain-language description.
 */
export function StudioToggleRow({
  label,
  description,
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
      className={`-mx-1.5 flex cursor-pointer items-center justify-between gap-2.5 rounded-[8px] px-2 text-start transition-colors duration-140 hover:bg-[rgba(216,226,240,0.05)] ${
        description ? "py-2" : "h-9"
      }`}
    >
      <div className="flex min-w-0 items-center gap-2.5">
        {Icon && (
          <Icon
            className={`h-[15px] w-[15px] shrink-0 transition-colors duration-140 ${
              checked ? "text-[#D8E2F0]" : "text-[#B9BFCB]/65"
            }`}
            strokeWidth={1.65}
          />
        )}
        <div className="min-w-0">
          <div
            className={`truncate text-[12.5px] font-medium tracking-[-0.01em] transition-colors duration-140 ${
              checked ? "text-[#D8E2F0]" : "text-[#B9BFCB]"
            }`}
          >
            {label}
          </div>
          {description && (
            <div className="mt-0.5 truncate text-[11px] text-[rgba(185,191,203,0.68)]">
              {description}
            </div>
          )}
        </div>
      </div>
      <StudioSwitch checked={checked} onChange={onToggle} ariaLabel={label} />
    </div>
  );
}
