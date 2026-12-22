/**
 * Multi-locale external i18n resolver backed by `v3/config/i18n/{fr,en,es,de}.json`.
 * Supports immediate runtime locale switching with `localStorage` persistence and
 * listener notifications.
 */

import deCatalog from "../../config/i18n/de.json";
import enCatalog from "../../config/i18n/en.json";
import esCatalog from "../../config/i18n/es.json";
import frCatalog from "../../config/i18n/fr.json";

export const SUPPORTED_LOCALES = ["fr", "en", "es", "de"] as const;
export type LocaleCode = (typeof SUPPORTED_LOCALES)[number];

export interface I18nCatalog {
  locale: string;
  messages: Record<string, string>;
}

const LOCALE_STORAGE_KEY = "uv3.locale";
const DEFAULT_LOCALE: LocaleCode = "fr";

const CATALOGS: Record<LocaleCode, I18nCatalog> = {
  fr: frCatalog,
  en: enCatalog,
  es: esCatalog,
  de: deCatalog,
};

const listeners = new Set<() => void>();

export function isLocaleCode(value: string): value is LocaleCode {
  return (SUPPORTED_LOCALES as readonly string[]).includes(value);
}

/**
 * Detects the best locale from an explicit `?lang=` query parameter or browser language list,
 * keeping automated test browsers deterministic (`DEFAULT_LOCALE`) when no override is given.
 */
export function detectPreferredLocale(
  languages?: readonly string[],
  urlSearch = "",
  isAutomatedBrowser = false,
): LocaleCode {
  if (urlSearch) {
    const queryLang = new URLSearchParams(urlSearch).get("lang")?.trim().toLowerCase();
    if (queryLang && isLocaleCode(queryLang)) {
      return queryLang;
    }
  }
  if (isAutomatedBrowser) {
    return DEFAULT_LOCALE;
  }
  const candidates = languages ?? [];
  for (const rawTag of candidates) {
    const base = rawTag.trim().toLowerCase().split(/[-_]/)[0];
    if (base && isLocaleCode(base)) {
      return base;
    }
  }
  return DEFAULT_LOCALE;
}

function loadSavedLocale(): LocaleCode {
  const search = typeof window !== "undefined" ? window.location.search : "";
  if (search) {
    const queryLang = new URLSearchParams(search).get("lang")?.trim().toLowerCase();
    if (queryLang && isLocaleCode(queryLang)) {
      return queryLang;
    }
  }
  try {
    if (typeof window !== "undefined" && window.localStorage) {
      const saved = window.localStorage.getItem(LOCALE_STORAGE_KEY);
      if (saved && isLocaleCode(saved)) {
        return saved;
      }
    }
  } catch {
    // Ignore storage access errors in private/restricted browser contexts.
  }
  if (typeof window === "undefined" || typeof navigator === "undefined") {
    return DEFAULT_LOCALE;
  }
  const navLangs =
    Array.isArray(navigator.languages) && navigator.languages.length > 0
      ? navigator.languages
      : navigator.language
        ? [navigator.language]
        : [];
  return detectPreferredLocale(navLangs, search, Boolean(navigator.webdriver));
}

let activeCode: LocaleCode = loadSavedLocale();

/**
 * Resolves a stable English i18n key to its localized string with optional `{name}` interpolation.
 * Falls back to `en` and then to the raw key if missing so untranslated keys remain visible.
 */
export function t(key: string, params?: Record<string, string | number>): string {
  const catalog = CATALOGS[activeCode];
  const template = catalog.messages[key] ?? CATALOGS.en.messages[key] ?? key;
  if (!params) {
    return template;
  }
  return template.replace(/\{([a-zA-Z0-9_]+)\}/g, (match, name: string) => {
    const val = params[name];
    return val === undefined ? match : String(val);
  });
}

/** Returns the active locale identifier (e.g. `"fr"`, `"en"`, `"es"`, `"de"`). */
export function activeLocale(): LocaleCode {
  return activeCode;
}

/**
 * Switches the active locale immediately, persists it in `localStorage`, updates document
 * metadata, and notifies all subscribed UI listeners.
 */
export function setLocale(locale: LocaleCode): void {
  if (!isLocaleCode(locale) || locale === activeCode) {
    return;
  }
  activeCode = locale;
  try {
    if (typeof window !== "undefined" && window.localStorage) {
      window.localStorage.setItem(LOCALE_STORAGE_KEY, locale);
    }
  } catch {
    // Ignore storage errors in restricted contexts.
  }
  if (typeof document !== "undefined") {
    document.documentElement.lang = locale;
    document.title = t("ui.app.title");
  }
  for (const listener of listeners) {
    listener();
  }
}

/** Registers a callback invoked immediately after `setLocale(...)` changes the active language. */
export function onLocaleChange(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Resolves a thrown WASM error (bare i18n key, `{ key, params }` DTO, or `Error`) into text. */
export function formatErrorMessage(err: unknown): string {
  if (typeof err === "object" && err !== null && "key" in err) {
    const dto = err as { key: unknown; params?: Record<string, string | number> };
    if (typeof dto.key === "string") {
      return t(dto.key, dto.params);
    }
  }
  if (err instanceof Error) {
    return t(err.message);
  }
  return t(String(err));
}
