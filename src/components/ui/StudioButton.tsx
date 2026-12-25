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
    "bg-[#D8E2F0] text-[#0A1631] font-semibold border border-[rgba(255,255,255,0.35)] hover:bg-[#E7EEF8]",
  sapphire:
    "bg-[#1B3A73] text-[#D8E2F0] font-medium border border-[rgba(216,226,240,0.18)] hover:bg-[#244B91]",
  surface:
    "bg-[#0E1C3D] text-[#D8E2F0] font-medium border border-[rgba(216,226,240,0.11)] hover:bg-[#14264F] hover:border-[rgba(216,226,240,0.20)]",
  ghost:
    "bg-transparent text-[#B9BFCB] font-medium border border-transparent hover:bg-[rgba(216,226,240,0.07)] hover:text-[#D8E2F0]",
  record:
    "bg-[#B91C1C] text-white font-semibold border border-[rgba(255,255,255,0.18)] shadow-[0_6px_18px_rgba(185,28,28,0.32)] hover:bg-[#991B1B]",
  "danger-subtle":
    "bg-[#DC2626]/14 text-[#FCA5A5] font-medium border border-[#DC2626]/30 hover:bg-[#DC2626]/24 hover:text-[#D8E2F0]",
};

const SIZE_CLASSES: Record<StudioButtonSize, string> = {
  icon: "h-[30px] w-[30px] p-0 rounded-[7px]",
  xs: "h-[30px] px-2.5 text-[12px] rounded-[7px] gap-1.5",
  sm: "h-[32px] px-3 text-[12px] rounded-[8px] gap-1.5",
  md: "h-[38px] px-4 text-[12.5px] rounded-[9px] gap-2",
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
