import { useEffect, useRef, useState } from "react";
import { Check, Globe } from "lucide-react";
import { LOCALES, useI18n } from "../../i18n";

export function LanguageSwitcher() {
  const { locale, setLocale, t } = useI18n();
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement | null>(null);

  const activeMeta = LOCALES.find((item) => item.code === locale) ?? LOCALES[0];

  useEffect(() => {
    if (!open) {
      return;
    }
    const onPointerDown = (e: MouseEvent) => {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  return (
    <div
      ref={containerRef}
      className="relative shrink-0"
      onMouseDown={(e) => e.stopPropagation()}
    >
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        title={t("common.language")}
        aria-label={t("common.language")}
        aria-expanded={open}
        className={`inline-flex h-[26px] cursor-pointer items-center gap-1 rounded-[6px] px-2 text-[11px] font-medium transition-colors duration-140 ${
          open
            ? "bg-[#1B3A73]/80 text-[#D8E2F0]"
            : "text-[#B9BFCB]/80 hover:bg-[rgba(216,226,240,0.07)] hover:text-[#D8E2F0]"
        }`}
      >
        <Globe className="h-[12.5px] w-[12.5px] shrink-0" strokeWidth={1.65} />
        <span className="font-mono-time text-[10.5px]">{activeMeta.shortLabel}</span>
      </button>

      {open && (
        <div
          role="menu"
          className="absolute end-0 top-[calc(100%+6px)] z-50 w-[144px] rounded-[9px] border border-[rgba(216,226,240,0.12)] bg-[#0A1631] p-1 shadow-[0_14px_38px_rgba(2,6,16,0.72)]"
        >
          {LOCALES.map((item) => {
            const selected = item.code === locale;
            return (
              <button
                key={item.code}
                type="button"
                role="menuitemradio"
                aria-checked={selected}
                onClick={() => {
                  setLocale(item.code);
                  setOpen(false);
                }}
                className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-[6px] px-2.5 py-1.5 text-start text-[12px] transition-colors duration-140 ${
                  selected
                    ? "bg-[#1B3A73]/80 font-medium text-[#D8E2F0]"
                    : "text-[#B9BFCB] hover:bg-[rgba(216,226,240,0.06)] hover:text-[#D8E2F0]"
                }`}
              >
                <span className="truncate">{item.nativeName}</span>
                {selected ? (
                  <Check className="h-3 w-3 shrink-0 text-[#D8E2F0]" strokeWidth={2.1} />
                ) : (
                  <span className="font-mono-time text-[10px] text-[rgba(185,191,203,0.45)]">
                    {item.shortLabel}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
