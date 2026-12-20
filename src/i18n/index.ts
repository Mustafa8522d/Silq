import { create } from "zustand";
import { setLanguageDefault } from "../api/tauri";
import {
  isRtlLocale,
  isValidLocale,
  LOCALES,
  TRANSLATIONS,
  type Locale,
  type TranslationKey,
} from "./translations";

export { isRtlLocale, isValidLocale, LOCALES, type Locale, type TranslationKey };

const STORAGE_KEY = "silq_locale";

function detectInitialLocale(): Locale {
  if (typeof window === "undefined") {
    return "en";
  }
  const urlLang = new URLSearchParams(window.location.search).get("lang");
  if (isValidLocale(urlLang)) {
    return urlLang;
  }
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    if (isValidLocale(saved)) {
      return saved;
    }
  } catch {
    // Ignore storage access errors in restricted webviews
  }
  return "en";
}

export function applyDocumentLocale(locale: Locale): void {
  if (typeof document === "undefined") {
    return;
  }
  const root = document.documentElement;
  root.lang = locale === "zh" ? "zh-CN" : locale;
  root.dir = isRtlLocale(locale) ? "rtl" : "ltr";
}

export function translate(
  locale: Locale,
  key: TranslationKey,
  vars?: Record<string, string | number>
): string {
  const dict = TRANSLATIONS[locale] ?? TRANSLATIONS.en;
  let text = dict[key] ?? TRANSLATIONS.en[key] ?? key;
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      text = text.replaceAll(`{${k}}`, String(v));
    }
  }
  return text;
}

interface I18nStore {
  locale: Locale;
  setLocale: (locale: Locale, persist?: boolean) => void;
  hydrateLocale: (locale: string | null | undefined) => void;
}

const initialLocale = detectInitialLocale();
applyDocumentLocale(initialLocale);

export const useI18nStore = create<I18nStore>((set) => ({
  locale: initialLocale,
  setLocale: (locale, persist = true) => {
    applyDocumentLocale(locale);
    set({ locale });
    if (typeof window !== "undefined") {
      try {
        window.localStorage.setItem(STORAGE_KEY, locale);
      } catch {
        // Ignore
      }
      if (persist && "__TAURI_INTERNALS__" in window) {
        void setLanguageDefault(locale).catch(() => {});
      }
    }
  },
  hydrateLocale: (raw) => {
    // URL ?lang= override wins during QA inspection
    if (typeof window !== "undefined") {
      const urlLang = new URLSearchParams(window.location.search).get("lang");
      if (isValidLocale(urlLang)) {
        applyDocumentLocale(urlLang);
        set({ locale: urlLang });
        return;
      }
    }
    if (isValidLocale(raw)) {
      applyDocumentLocale(raw);
      set({ locale: raw });
      try {
        window.localStorage.setItem(STORAGE_KEY, raw);
      } catch {
        // Ignore
      }
    }
  },
}));

export function useI18n() {
  const locale = useI18nStore((s) => s.locale);
  const setLocale = useI18nStore((s) => s.setLocale);
  const isRtl = isRtlLocale(locale);

  const t = (key: TranslationKey, vars?: Record<string, string | number>) =>
    translate(locale, key, vars);

  return { locale, isRtl, setLocale, t };
}
