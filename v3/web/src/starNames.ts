/**
 * Offline common star/Messier name resolver backed by `v3/config/object_names.json`
 * (replaceable with the full official IAU Catalog of Star Names via `v3/scripts/update_iau_csn.py`),
 * plus a Ballesteros (2012) effective-temperature and Harvard spectral class estimator.
 */

import objectNamesData from "../../config/object_names.json";

interface ObjectNamesConfig {
  version: number;
  source: string;
  hip: Record<string, string>;
  messier: Record<string, string>;
}

const CATALOG = objectNamesData as ObjectNamesConfig;

/** Metadata note describing the currently loaded offline names catalog. */
export function getOfflineNamesSource(): string {
  return CATALOG.source;
}

/**
 * Resolves a human-readable common name for a Hipparcos numeric/HIP identifier or Messier code
 * from `v3/config/object_names.json`. Returns `null` when no offline entry exists.
 */
export function resolveCommonObjectName(rawId: string | null | undefined): string | null {
  if (!rawId) return null;
  const trimmed = rawId.trim();
  if (!trimmed) return null;

  const hipMatch = trimmed.match(/^(?:HIP\s*)?(\d{1,6})$/i);
  if (hipMatch) {
    return CATALOG.hip[hipMatch[1]] ?? null;
  }

  const messierMatch = trimmed.match(/^M\s*(\d{1,3})$/i);
  if (messierMatch) {
    return CATALOG.messier[`M${messierMatch[1]}`] ?? null;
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
