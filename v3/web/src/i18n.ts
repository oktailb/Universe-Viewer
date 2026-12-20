/**
 * Lightweight external i18n resolver backed by `v3/config/i18n/fr.json`.
 */

import frCatalog from "../../config/i18n/fr.json";

export interface I18nCatalog {
  locale: string;
  messages: Record<string, string>;
}

const activeCatalog: I18nCatalog = frCatalog;

/**
 * Resolves a stable English i18n key to its localized string with optional `{name}` interpolation.
 * Falls back to the key itself if missing so untranslated keys are immediately visible.
 */
export function t(key: string, params?: Record<string, string | number>): string {
  const template = activeCatalog.messages[key] ?? key;
  if (!params) {
    return template;
  }
  return template.replace(/\{([a-zA-Z0-9_]+)\}/g, (match, name: string) => {
    const val = params[name];
    return val === undefined ? match : String(val);
  });
}

/** Returns the active locale identifier (e.g. `"fr"`). */
export function activeLocale(): string {
  return activeCatalog.locale;
}
