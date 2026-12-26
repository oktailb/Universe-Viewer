/**
 * Offline + remote-hydrated common star/Messier name resolver backed by
 * `v3/config/object_names.json` (built-in instant fallback) and optionally hydrated from
 * `https://oktail.org/astro/object_names.json` (full IAU Catalog of Star Names, 24h cache),
 * plus a Ballesteros (2012) effective-temperature and Harvard spectral class estimator.
 */

import objectNamesData from "../../config/object_names.json";

interface ObjectNamesConfig {
  version: number;
  source: string;
  hip: Record<string, string>;
  messier: Record<string, string>;
}

const REMOTE_OBJECT_NAMES_URL = "https://oktail.org/astro/object_names.json";
const STORAGE_CACHE_KEY = "uv3.objectNames.v1";
const CACHE_TTL_MS = 24 * 60 * 60 * 1000;
const FETCH_TIMEOUT_MS = 5_000;

const baseCatalog = objectNamesData as ObjectNamesConfig;
let activeSource = baseCatalog.source;
const hipMap: Record<string, string> = { ...baseCatalog.hip };
const messierMap: Record<string, string> = { ...baseCatalog.messier };
let hydrationStarted = false;

function mergeCatalog(data: Partial<ObjectNamesConfig>): boolean {
  let added = false;
  if (data.hip && typeof data.hip === "object") {
    for (const [k, v] of Object.entries(data.hip)) {
      if (typeof v === "string" && v.trim()) {
        hipMap[k] = v.trim();
        added = true;
      }
    }
  }
  if (data.messier && typeof data.messier === "object") {
    for (const [k, v] of Object.entries(data.messier)) {
      if (typeof v === "string" && v.trim()) {
        messierMap[k] = v.trim();
        added = true;
      }
    }
  }
  if (added && typeof data.source === "string" && data.source.trim()) {
    activeSource = data.source.trim();
  }
  return added;
}

/** Metadata note describing the currently active offline/hydrated names catalog. */
export function getOfflineNamesSource(): string {
  return activeSource;
}

/**
 * Hydrates `hip` and `messier` names once from the static `oktail.org/astro` mirror
 * (cached 24h in `localStorage`). Fails silently so offline mode keeps using the built-in config.
 */
export async function hydrateRemoteObjectNames(
  url = REMOTE_OBJECT_NAMES_URL,
  options?: { fetchFn?: typeof fetch; force?: boolean },
): Promise<boolean> {
  if (hydrationStarted && !options?.force) {
    return Object.keys(hipMap).length > Object.keys(baseCatalog.hip).length;
  }
  hydrationStarted = true;

  try {
    if (typeof window !== "undefined" && window.localStorage && !options?.force) {
      const raw = window.localStorage.getItem(STORAGE_CACHE_KEY);
      if (raw) {
        const cached = JSON.parse(raw) as { savedAt: number; payload: Partial<ObjectNamesConfig> };
        if (cached && Date.now() - cached.savedAt < CACHE_TTL_MS && cached.payload) {
          return mergeCatalog(cached.payload);
        }
      }
    }
  } catch {
    // Ignore storage failures.
  }

  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), FETCH_TIMEOUT_MS);
  try {
    const fn = options?.fetchFn ?? fetch;
    const res = await fn(url, { signal: controller.signal });
    if (!res.ok) return false;
    const payload = (await res.json()) as Partial<ObjectNamesConfig>;
    const ok = mergeCatalog(payload);
    if (ok) {
      try {
        if (typeof window !== "undefined" && window.localStorage) {
          window.localStorage.setItem(
            STORAGE_CACHE_KEY,
            JSON.stringify({ savedAt: Date.now(), payload }),
          );
        }
      } catch {
        // Ignore storage quota failures.
      }
    }
    return ok;
  } catch {
    return false;
  } finally {
    clearTimeout(timer);
  }
}

/**
 * Resolves a human-readable common name for a Hipparcos numeric/HIP identifier or Messier code.
 * Returns `null` when no offline/hydrated entry exists.
 */
export function resolveCommonObjectName(rawId: string | null | undefined): string | null {
  if (!rawId) return null;
  const trimmed = rawId.trim();
  if (!trimmed) return null;

  const hipMatch = trimmed.match(/^(?:HIP\s*)?(\d{1,6})$/i);
  if (hipMatch) {
    return hipMap[hipMatch[1]] ?? null;
  }

  const messierMatch = trimmed.match(/^M\s*(\d{1,3})$/i);
  if (messierMatch) {
    return messierMap[`M${messierMatch[1]}`] ?? null;
  }

  return null;
}

export interface SpectralEstimate {
  /** Coarse Harvard spectral class (`O`, `B`, `A`, `F`, `G`, `K`, `M`). */
  spectralClass: string;
  /** Approximate effective temperature in Kelvin (rounded to nearest 50 K). */
  teffK: number;
}

/**
 * Estimates stellar effective temperature and Harvard spectral class from a photometric color
 * index (`B-V` directly, or `BP-RP` as first-order proxy) using Ballesteros (2012):
 * `T_eff = 4600 * (1 / (0.92 c + 1.7) + 1 / (0.92 c + 0.62))`.
 */
export function estimateSpectralInfo(colorIndex: number): SpectralEstimate | null {
  if (!Number.isFinite(colorIndex)) return null;
  const c = Math.max(-0.4, Math.min(2.5, colorIndex));
  const rawT = 4600 * (1 / (0.92 * c + 1.7) + 1 / (0.92 * c + 0.62));
  if (!Number.isFinite(rawT) || rawT <= 0) return null;
  const teffK = Math.round(rawT / 50) * 50;
  let spectralClass = "M";
  if (teffK >= 30_000) spectralClass = "O";
  else if (teffK >= 10_000) spectralClass = "B";
  else if (teffK >= 7_500) spectralClass = "A";
  else if (teffK >= 6_000) spectralClass = "F";
  else if (teffK >= 5_200) spectralClass = "G";
  else if (teffK >= 3_700) spectralClass = "K";
  return { spectralClass, teffK };
}
