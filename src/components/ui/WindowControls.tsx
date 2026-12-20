import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useI18n } from "../../i18n";

const isTauriRuntime = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function WindowControls() {
  const { t } = useI18n();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }
    const win = getCurrentWindow();
    let unlisten: (() => void) | null = null;

    const sync = async () => {
      try {
        setMaximized(await win.isMaximized());
      } catch {
        // Ignore
      }
    };
    void sync();
    void win.onResized(() => void sync()).then((fn) => {
      unlisten = fn;
    });

    return () => {
      unlisten?.();
    };
  }, []);

  const handleMinimize = () => {
    if (isTauriRuntime()) {
      void getCurrentWindow().minimize();
    }
  };

  const handleToggleMaximize = () => {
    if (isTauriRuntime()) {
      void getCurrentWindow().toggleMaximize();
    }
  };

  const handleClose = () => {
    if (isTauriRuntime()) {
      void getCurrentWindow().close();
    }
  };

  return (
    <div
      dir="ltr"
      className="flex shrink-0 items-center"
      onMouseDown={(e) => e.stopPropagation()}
    >
      <button
        type="button"
        onClick={handleMinimize}
        aria-label={t("window.minimize")}
        className="inline-flex h-[28px] w-[32px] cursor-pointer items-center justify-center rounded-[6px] text-[#B9BFCB]/70 transition-colors duration-140 hover:bg-[rgba(216,226,240,0.07)] hover:text-[#D8E2F0]"
      >
        <Minus className="h-[12px] w-[12px]" strokeWidth={1.65} />
      </button>
      <button
        type="button"
        onClick={handleToggleMaximize}
        aria-label={maximized ? t("window.restore") : t("window.maximize")}
        className="inline-flex h-[28px] w-[32px] cursor-pointer items-center justify-center rounded-[6px] text-[#B9BFCB]/70 transition-colors duration-140 hover:bg-[rgba(216,226,240,0.07)] hover:text-[#D8E2F0]"
      >
        {maximized ? (
          <Copy className="h-[11px] w-[11px] rotate-180" strokeWidth={1.65} />
        ) : (
          <Square className="h-[10.5px] w-[10.5px]" strokeWidth={1.65} />
        )}
      </button>
      <button
        type="button"
        onClick={handleClose}
        aria-label={t("window.close")}
        className="inline-flex h-[28px] w-[32px] cursor-pointer items-center justify-center rounded-[6px] text-[#B9BFCB]/70 transition-colors duration-140 hover:bg-[#DC2626]/75 hover:text-[#D8E2F0]"
      >
        <X className="h-[12px] w-[12px]" strokeWidth={1.7} />
      </button>
    </div>
  );
}
