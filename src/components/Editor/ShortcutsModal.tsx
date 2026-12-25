import { X } from "lucide-react";
import { type TranslationKey, useI18n } from "../../i18n";
import { StudioButton } from "../ui/StudioButton";

interface ShortcutsModalProps {
  onClose: () => void;
}

const SHORTCUT_ITEMS: readonly { keys: string[]; labelKey: TranslationKey }[] = [
  { keys: ["Ctrl", "Shift", "R"], labelKey: "shortcuts.recordToggle" },
  { keys: ["Space"], labelKey: "shortcuts.playPause" },
  { keys: ["←", "→"], labelKey: "shortcuts.stepFrame" },
  { keys: ["I", "O"], labelKey: "shortcuts.trimInOut" },
  { keys: ["Tab"], labelKey: "shortcuts.compareRaw" },
  { keys: ["Del"], labelKey: "shortcuts.deleteZoom" },
  { keys: ["Ctrl", "E"], labelKey: "shortcuts.exportDialog" },
  { keys: ["D"], labelKey: "shortcuts.debugOverlay" },
  { keys: ["Esc"], labelKey: "shortcuts.cancelOverlay" },
] as const;

export function ShortcutsModal({ onClose }: ShortcutsModalProps) {
  const { t } = useI18n();

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[rgba(5,11,24,0.72)] p-4 backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-[440px] rounded-2xl border border-[rgba(216,226,240,0.16)] bg-[#0A1631] p-5 shadow-[0_28px_80px_rgba(2,6,16,0.85)]"
      >
        <div className="mb-4 flex items-center justify-between gap-3">
          <h2 className="text-[14.5px] font-semibold tracking-[-0.015em] text-[#D8E2F0]">
            {t("editor.shortcutsTitle")}
          </h2>
          <StudioButton
            variant="ghost"
            size="icon"
            onClick={onClose}
            aria-label={t("window.close")}
          >
            <X className="h-4 w-4" strokeWidth={1.7} />
          </StudioButton>
        </div>

        <div className="divide-y divide-[rgba(216,226,240,0.08)] rounded-xl border border-[rgba(216,226,240,0.09)] bg-[#050B18]/65">
          {SHORTCUT_ITEMS.map((item) => (
            <div
              key={item.labelKey}
              className="flex items-center justify-between gap-4 px-3.5 py-2.5 text-[12.5px]"
            >
              <span className="text-[#B9BFCB]">{t(item.labelKey)}</span>
              <div dir="ltr" className="flex shrink-0 items-center gap-1">
                {item.keys.map((k, idx) => (
                  <span key={`${k}-${idx}`} className="inline-flex items-center gap-1">
                    <kbd className="font-mono-time rounded-md border border-[rgba(216,226,240,0.18)] bg-[#0E1C3D] px-2 py-0.5 text-[11px] font-medium text-[#D8E2F0]">
                      {k}
                    </kbd>
                    {idx + 1 < item.keys.length &&
                      (item.keys.length === 3 || item.keys[0] === "Ctrl") && (
                        <span className="font-mono-time text-[10px] text-[rgba(185,191,203,0.55)]">
                          +
                        </span>
                      )}
                  </span>
                ))}
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
