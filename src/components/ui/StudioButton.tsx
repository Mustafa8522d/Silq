import type { ButtonHTMLAttributes } from "react";

export type StudioButtonVariant =
  | "primary"
  | "sapphire"
  | "surface"
  | "ghost"
  | "record"
  | "danger-subtle";

export type StudioButtonSize = "icon" | "xs" | "sm" | "md";

interface StudioButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: StudioButtonVariant;
  size?: StudioButtonSize;
}

const VARIANT_CLASSES: Record<StudioButtonVariant, string> = {
  primary:
    "bg-[#D8E2F0] text-[#0A1631] font-medium border border-[rgba(255,255,255,0.35)] hover:bg-[#E7EEF8]",
  sapphire:
    "bg-[#1B3A73] text-[#D8E2F0] font-medium border border-[rgba(216,226,240,0.14)] hover:bg-[#244B91]",
  surface:
    "bg-[#0E1C3D] text-[#D8E2F0] font-medium border border-[rgba(216,226,240,0.08)] hover:bg-[#14264F] hover:border-[rgba(216,226,240,0.14)]",
  ghost:
    "bg-transparent text-[#B9BFCB] font-medium border border-transparent hover:bg-[rgba(216,226,240,0.06)] hover:text-[#D8E2F0]",
  record:
    "bg-[#DC2626] text-[#D8E2F0] font-medium border border-[rgba(255,255,255,0.14)] hover:bg-[#B91C1C]",
  "danger-subtle":
    "bg-[#DC2626]/14 text-[#FCA5A5] font-medium border border-[#DC2626]/28 hover:bg-[#DC2626]/22 hover:text-[#D8E2F0]",
};

const SIZE_CLASSES: Record<StudioButtonSize, string> = {
  icon: "h-[26px] w-[26px] p-0 rounded-[6px]",
  xs: "h-[26px] px-2 text-[11.5px] rounded-[6px] gap-1.5",
  sm: "h-[28px] px-2.5 text-[12px] rounded-[7px] gap-1.5",
  md: "h-[32px] px-3.5 text-[12px] rounded-[8px] gap-2",
};

export function StudioButton({
  variant = "surface",
  size = "sm",
  className = "",
  type = "button",
  ...props
}: StudioButtonProps) {
  return (
    <button
      type={type}
      className={`inline-flex shrink-0 cursor-pointer items-center justify-center tracking-[-0.01em] transition-colors duration-140 ease-[cubic-bezier(0.2,0,0,1)] disabled:pointer-events-none disabled:opacity-35 ${VARIANT_CLASSES[variant]} ${SIZE_CLASSES[size]} ${className}`}
      {...props}
    />
  );
}
