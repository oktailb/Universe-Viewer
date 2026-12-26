/**
 * Offline lookup table of well-known Hipparcos (HIP) stars and iconic Messier landmarks,
 * plus a lightweight Ballesteros (2012) effective-temperature and Harvard spectral class estimator.
 */

const HIP_COMMON_NAMES: Readonly<Record<string, string>> = {
  "1067": "Algenib (γ Peg)",
  "7588": "Achernar (α Eri)",
  "8102": "Tau Ceti (τ Cet)",
  "11767": "Polaris (α UMi)",
  "16537": "Epsilon Eridani (ε Eri)",
  "21421": "Aldebaran (α Tau)",
  "24436": "Rigel (β Ori)",
  "24608": "Capella (α Aur)",
  "25336": "Bellatrix (γ Ori)",
  "25428": "Elnath (β Tau)",
  "26311": "Alnilam (ε Ori)",
  "26727": "Alnitak (ζ Ori)",
  "27989": "Betelgeuse (α Ori)",
  "30438": "Canopus (α Car)",
  "32349": "Sirius (α CMa)",
  "33579": "Adhara (ε CMa)",
  "34444": "Wezen (δ CMa)",
  "36850": "Castor (α Gem)",
  "37279": "Procyon (α CMi)",
  "37826": "Pollux (β Gem)",
  "49669": "Regulus (α Leo)",
  "54061": "Dubhe (α UMa)",
  "60718": "Acrux (α Cru)",
  "61084": "Gacrux (γ Cru)",
  "62434": "Mimosa (β Cru)",
  "62956": "Alioth (ε UMa)",
  "65474": "Spica (α Vir)",
  "67301": "Alkaid (η UMa)",
  "68702": "Hadar (β Cen)",
  "69673": "Arcturus (α Boo)",
  "70890": "Proxima Centauri (α Cen C)",
  "71681": "Toliman / α Cen B",
  "71683": "Rigil Kentaurus / α Cen A",
  "80763": "Antares (α Sco)",
  "85927": "Shaula (λ Sco)",
  "87937": "Barnard's Star",
  "91262": "Vega (α Lyr)",
  "97649": "Altair (α Aql)",
  "102098": "Deneb (α Cyg)",
  "107315": "Enif (ε Peg)",
  "109268": "Alnair (α Gru)",
  "113368": "Fomalhaut (α PsA)",
  "113881": "Scheat (β Peg)",
  "113963": "Markab (α Peg)",
};

const MESSIER_COMMON_NAMES: Readonly<Record<string, string>> = {
  M1: "Crab Nebula",
  M13: "Hercules Globular Cluster",
  M31: "Andromeda Galaxy",
  M33: "Triangulum Galaxy",
  M42: "Orion Nebula",
  M45: "Pleiades",
  M51: "Whirlpool Galaxy",
  M57: "Ring Nebula",
  M64: "Black Eye Galaxy",
  M81: "Bode's Galaxy",
  M82: "Cigar Galaxy",
  M87: "Virgo A",
  M101: "Pinwheel Galaxy",
  M104: "Sombrero Galaxy",
};

/**
 * Resolves a human-readable common name for a Hipparcos numeric/HIP identifier or Messier code.
 * Returns `null` when no offline alias exists.
 */
export function resolveCommonObjectName(rawId: string | null | undefined): string | null {
  if (!rawId) return null;
  const trimmed = rawId.trim();
  if (!trimmed) return null;

  const hipMatch = trimmed.match(/^(?:HIP\s*)?(\d{1,6})$/i);
  if (hipMatch) {
    return HIP_COMMON_NAMES[hipMatch[1]] ?? null;
  }

  const messierMatch = trimmed.match(/^M\s*(\d{1,3})$/i);
  if (messierMatch) {
    return MESSIER_COMMON_NAMES[`M${messierMatch[1]}`] ?? null;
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
