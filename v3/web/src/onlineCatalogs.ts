/**
 * Account-free online astronomical catalog query planners and chunked asynchronous fetchers.
 *
 * - **SDSS DR17 SkyServer** (`skyserver.sdss.org`): direct browser CORS (`*`), no account required.
 * - **CDS TAPVizieR** (`tapvizier.cds.unistra.fr`): direct browser CORS (`*`) for Milliquas v8,
 *   GLADE+, 2MRS, 6dFGS DR3, and 2dFGRS without any proxy or account.
 * - **ESA Gaia DR3 Archive**, **NOIRLab DESI DR1**, and **CDS SIMBAD TAP**: anonymous IVOA TAP
 *   endpoints routed via Vite dev proxy (`/api/tap-proxy/{gaia,datalab,simbad}`) during local dev.
 */

export type OnlineSourceId =
  | "sdss_qso"
  | "sdss_galaxy"
  | "milliquas_qso"
  | "glade_plus"
  | "twomrs_galaxy"
  | "sixdfgs_galaxy"
  | "twodfgrs_galaxy"
  | "desi_dr1_galaxy"
  | "desi_dr1_qso"
  | "simbad_extragal"
  | "gaia_qso"
  | "hipparcos_stars"
  | "gaia_dr3_stars"
  | "globular_clusters";
export type SliceStrategy = "auto" | "sky" | "redshift";

/** Returns `true` when `source` serves heliocentric stellar/cluster parallaxes (`Plx` in mas). */
export function isStellarSource(source: OnlineSourceId): boolean {
  return (
    source === "hipparcos_stars" ||
    source === "gaia_dr3_stars" ||
    source === "globular_clusters"
  );
}

export interface OnlineSourceMeta {
  id: OnlineSourceId;
  labelKey: string;
  requiresDevProxy: boolean;
  serverMaxSlice: number;
}

export const ONLINE_CATALOG_SOURCES: readonly OnlineSourceMeta[] = [
  {
    id: "sdss_qso",
    labelKey: "ui.online.source.sdss_qso",
    requiresDevProxy: false,
    serverMaxSlice: 50000,
  },
  {
    id: "sdss_galaxy",
    labelKey: "ui.online.source.sdss_galaxy",
    requiresDevProxy: false,
    serverMaxSlice: 50000,
  },
  {
    id: "milliquas_qso",
    labelKey: "ui.online.source.milliquas_qso",
    requiresDevProxy: false,
    serverMaxSlice: 50000,
  },
  {
    id: "glade_plus",
    labelKey: "ui.online.source.glade_plus",
    requiresDevProxy: false,
    serverMaxSlice: 50000,
  },
  {
    id: "twomrs_galaxy",
    labelKey: "ui.online.source.twomrs_galaxy",
    requiresDevProxy: false,
    serverMaxSlice: 50000,
  },
  {
    id: "sixdfgs_galaxy",
    labelKey: "ui.online.source.sixdfgs_galaxy",
    requiresDevProxy: false,
    serverMaxSlice: 50000,
  },
  {
    id: "twodfgrs_galaxy",
    labelKey: "ui.online.source.twodfgrs_galaxy",
    requiresDevProxy: false,
    serverMaxSlice: 50000,
  },
  {
    id: "desi_dr1_galaxy",
    labelKey: "ui.online.source.desi_dr1_galaxy",
    requiresDevProxy: true,
    serverMaxSlice: 50000,
  },
  {
    id: "desi_dr1_qso",
    labelKey: "ui.online.source.desi_dr1_qso",
    requiresDevProxy: true,
    serverMaxSlice: 50000,
  },
  {
    id: "simbad_extragal",
    labelKey: "ui.online.source.simbad_extragal",
    requiresDevProxy: true,
    serverMaxSlice: 50000,
  },
  {
    id: "gaia_qso",
    labelKey: "ui.online.source.gaia_qso",
    requiresDevProxy: true,
    serverMaxSlice: 50000,
  },
  {
    id: "hipparcos_stars",
    labelKey: "ui.online.source.hipparcos_stars",
    requiresDevProxy: false,
    serverMaxSlice: 50000,
  },
  {
    id: "gaia_dr3_stars",
    labelKey: "ui.online.source.gaia_dr3_stars",
    requiresDevProxy: false,
    serverMaxSlice: 50000,
  },
  {
    id: "globular_clusters",
    labelKey: "ui.online.source.globular_clusters",
    requiresDevProxy: false,
    serverMaxSlice: 5000,
  },
];

export interface OnlineQueryParams {
  source: OnlineSourceId;
  raDeg: number;
  decDeg: number;
  radiusDeg: number;
  zMin: number;
  zMax: number;
  limit: number;
  sliceSize?: number;
  delayMs?: number;
  timeoutSec?: number;
  sliceMode?: SliceStrategy;
  hipsBaseUrl?: string;
  mirror?: string;
  /** Optional upper apparent magnitude cutoff (e.g. `10.5` for gap-free Gaia DR3 cones; `>= 30` = disabled). */
  magMax?: number;
}

export const OKTAIL_MIRROR_BASE_URL = "https://oktail.org/astro";

export const STELLAR_MIRROR_OPTIONS: readonly {
  id: string;
  label: string;
  gaiaOnly?: boolean;
}[] = [
  { id: "auto", label: "Auto" },
  { id: "oktail-mirror", label: "oktail.org (miroir statique CORS)" },
  { id: "esa-gaia", label: "ESA Gaia Archive", gaiaOnly: true },
  { id: "ari-heidelberg", label: "ARI Heidelberg", gaiaOnly: true },
  { id: "gaia-aip", label: "AIP Potsdam (Gaia)", gaiaOnly: true },
  { id: "vizier-cfa", label: "CfA Harvard (VizieR)" },
  { id: "vizier-idia", label: "IDIA Afrique du Sud (VizieR)" },
  { id: "vizier-iucaa", label: "IUCAA Inde (VizieR)" },
  { id: "vizier-china", label: "China-VO (VizieR)" },
  { id: "vizier-naoj", label: "NAOJ Japon HTTP (VizieR)" },
  { id: "vizier-cds-http", label: "CDS Strasbourg (HTTP)" },
  { id: "vizier-cds-https", label: "CDS Strasbourg (HTTPS)" },
];

export const DEFAULT_SLICE_SIZE = 5000;
export const DEFAULT_SLICE_DELAY_MS = 350;
export const DEFAULT_SLICE_TIMEOUT_SEC = 25;
export const MAX_SLICE_SIZE = 50_000;
export const MIN_SLICE_SIZE = 50;

export const DEFAULT_ONLINE_QUERY_PARAMS: Required<OnlineQueryParams> = {
  source: "sdss_qso",
  raDeg: 180,
  decDeg: 0,
  radiusDeg: 30,
  zMin: 0.1,
  zMax: 3.5,
  limit: 20000,
  sliceSize: DEFAULT_SLICE_SIZE,
  delayMs: DEFAULT_SLICE_DELAY_MS,
  timeoutSec: DEFAULT_SLICE_TIMEOUT_SEC,
  sliceMode: "auto",
  hipsBaseUrl: "",
  mirror: "auto",
  magMax: 99,
};

export interface OnlineQuerySpec {
  url: string;
  sql: string;
  format: "csv";
  requiresDevProxy: boolean;
  sliceIndex: number;
  totalSlices: number;
}

export interface ChunkProgressEvent {
  sliceIndex: number;
  totalSlices: number;
  loadedObjects: number;
  targetObjects: number;
  phase: "fetching" | "waiting" | "done" | "cancelled";
  mirror?: string;
}

export interface ChunkFetchResult {
  loadedObjects: number;
  slicesCompleted: number;
  totalSlices: number;
  nextCoarseSliceIndex?: number;
  cancelled: boolean;
  partialErrorKey?: string;
  partialErrorParams?: Record<string, string | number>;
}

export interface OnlineSyncState {
  version: 1;
  params: Required<OnlineQueryParams>;
  completedSlices: number;
  totalSlices: number;
  resumeSliceIndex?: number;
  loadedObjects: number;
  savedAtIso: string;
}

const SYNC_HEADER_PREFIX = "# uv-sync: ";

/** Serializes online chunk sync metadata as a CSV `#` comment header preserved on re-import. */
export function serializeSyncHeader(state: OnlineSyncState): string {
  return `${SYNC_HEADER_PREFIX}${JSON.stringify(state)}\n`;
}

/** Extracts `# uv-sync:` metadata from the head of a downloaded CSV file, or `null` if absent. */
export function extractSyncStateFromText(headText: string): OnlineSyncState | null {
  const lines = headText.slice(0, 4096).split(/\r?\n/, 6);
  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (!line.startsWith(SYNC_HEADER_PREFIX)) {
      continue;
    }
    try {
      const parsed = JSON.parse(line.slice(SYNC_HEADER_PREFIX.length)) as Partial<OnlineSyncState>;
      if (
        parsed.version !== 1 ||
        !parsed.params ||
        typeof parsed.completedSlices !== "number" ||
        typeof parsed.totalSlices !== "number"
      ) {
        return null;
      }
      const normParams = normalizeParams(parsed.params);
      const totalSlices = Math.max(1, Math.round(parsed.totalSlices));
      const completedSlices = Math.max(0, Math.min(totalSlices, Math.round(parsed.completedSlices)));
      const resumeSliceIndex =
        typeof parsed.resumeSliceIndex === "number" && Number.isFinite(parsed.resumeSliceIndex)
          ? Math.max(0, Math.round(parsed.resumeSliceIndex))
          : undefined;
      return {
        version: 1,
        params: normParams,
        completedSlices,
        totalSlices,
        resumeSliceIndex,
        loadedObjects: Math.max(0, Math.round(parsed.loadedObjects ?? 0)),
        savedAtIso: typeof parsed.savedAtIso === "string" ? parsed.savedAtIso : "",
      };
    } catch {
      return null;
    }
  }
  return null;
}

export class OnlineCatalogError extends Error {
  readonly key: string;
  readonly params?: Record<string, string | number>;

  constructor(key: string, params?: Record<string, string | number>) {
    super(key);
    this.name = "OnlineCatalogError";
    this.key = key;
    this.params = params;
  }
}

const SDSS_ENDPOINT = "https://skyserver.sdss.org/dr17/SkyServerWS/SearchTools/SqlSearch";
const VIZIER_TAP_ENDPOINT = "https://tapvizier.cds.unistra.fr/TAPVizieR/tap/sync";
const VIZIER_TAP_HTTP_ENDPOINT = "http://tapvizier.cds.unistra.fr/TAPVizieR/tap/sync";
const VIZIER_PROXY_ENDPOINT = "/api/tap-proxy/vizier";
const VIZIER_CFA_PROXY_ENDPOINT = "/api/tap-proxy/vizier-cfa";
const VIZIER_IDIA_PROXY_ENDPOINT = "/api/tap-proxy/vizier-idia";
const VIZIER_IUCAA_PROXY_ENDPOINT = "/api/tap-proxy/vizier-iucaa";
const VIZIER_CHINA_PROXY_ENDPOINT = "/api/tap-proxy/vizier-china";
const VIZIER_NAOJ_PROXY_ENDPOINT = "/api/tap-proxy/vizier-naoj";
const GAIA_PROXY_ENDPOINT = "/api/tap-proxy/gaia";
const GAIA_ARI_PROXY_ENDPOINT = "/api/tap-proxy/gaia-ari";
const GAIA_AIP_PROXY_ENDPOINT = "/api/tap-proxy/gaia-aip";
const DATALAB_PROXY_ENDPOINT = "/api/tap-proxy/datalab";
const SIMBAD_PROXY_ENDPOINT = "/api/tap-proxy/simbad";
const SPEED_OF_LIGHT_KM_S = "299792.458";
const MIRROR_PROBE_TIMEOUT_MS = 15_000;

export interface MirrorCandidate {
  label: string;
  url: string;
  format: "csv" | "asu_tsv";
}

// Sticky session flags so follow-up slices go straight to the first mirror that answered.
let vizierUseFallback = false;
const activeStellarMirror = new Map<OnlineSourceId, string>();

/** Strips `#` comments, the VizieR units row, and `---` separators from an `asu-tsv` response. */
export function normalizeAsuTsv(raw: string): string {
  const lines = raw.split(/\r?\n/);
  const out: string[] = [];
  let seenHeader = false;
  let skippedUnits = false;
  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.startsWith("#")) {
      continue;
    }
    if (!seenHeader) {
      out.push(trimmed);
      seenHeader = true;
      continue;
    }
    if (/^[-\s\t]+$/.test(trimmed)) {
      skippedUnits = true;
      continue;
    }
    // VizieR emits one units row immediately after the column header (e.g. "\tdeg\tdeg\tmas").
    if (!skippedUnits) {
      skippedUnits = true;
      continue;
    }
    out.push(trimmed);
  }
  return out.length >= 2 ? out.join("\n") : out.join("\n");
}

function isViteDevEnv(): boolean {
  return (
    typeof import.meta !== "undefined" &&
    Boolean((import.meta as ImportMeta & { env?: { DEV?: boolean } }).env?.DEV)
  );
}

/** Computes a safe fallback URL when HTTPS TAPVizieR fails (dev proxy or `http:` origins only). */
export function resolveVizierFallbackUrl(
  primaryUrl: string,
  options?: { isDev?: boolean; pageProtocol?: string },
): string | null {
  if (!primaryUrl.startsWith(VIZIER_TAP_ENDPOINT)) {
    return null;
  }
  const suffix = primaryUrl.slice(VIZIER_TAP_ENDPOINT.length);
  const isDev = options?.isDev ?? isViteDevEnv();
  if (isDev) {
    return `${VIZIER_PROXY_ENDPOINT}${suffix}`;
  }
  const protocol =
    options?.pageProtocol ?? (typeof window !== "undefined" ? window.location?.protocol : undefined);
  if (protocol === "http:") {
    return `${VIZIER_TAP_HTTP_ENDPOINT}${suffix}`;
  }
  return null;
}

/** Builds ordered mirror candidates for stellar catalogs (ESA/ARI + CfA Harvard + NAOJ + CDS). */
export function buildStellarMirrorCandidates(
  params: Required<OnlineQueryParams>,
  range: SliceRange,
  topLimit: number,
  primaryUrl: string,
  isDev = isViteDevEnv(),
): MirrorCandidate[] {
  if (!isStellarSource(params.source)) {
    return [{ label: "primary", url: primaryUrl, format: "csv" }];
  }
  const normRa = ((params.raDeg % 360) + 360) % 360;
  const raStr = normRa.toFixed(5);
  const decSign = params.decDeg >= 0 ? "%2B" : "-";
  const decAbsStr = Math.abs(params.decDeg).toFixed(5);
  const zLo = range.kind === "z" ? range.lo : params.zMin;
  const zHi = range.kind === "z" ? range.hi : params.zMax;
  const dLo = Math.max(0.01, zLo);
  const dHi = Math.max(dLo + 0.01, zHi);
  const plxLoStr = formatRangeBound(1000 / dHi, 5, 8);
  const plxHiStr = formatRangeBound(1000 / dLo, 5, 8);
  const useHalfOpen = range.kind === "z" && !range.inclusiveEnd;

  const buildAsuUrl = (proxyBase: string): string => {
    const isGaia = params.source === "gaia_dr3_stars";
    const sourceTable = isGaia ? "I/355/gaiadr3" : "I/239/hip_main";
    const cols = isGaia
      ? ["-out=Source", "-out=RA_ICRS", "-out=DE_ICRS", "-out=Plx", "-out=Gmag", "-out=BP-RP"]
      : ["-out=HIP", "-out=RAICRS", "-out=DEICRS", "-out=Plx", "-out=Vmag", "-out=B-V"];
    const parts = [`-source=${sourceTable}`, ...cols, `-out.max=${topLimit}`];
    if (params.radiusDeg < FULL_SKY_RADIUS_DEG) {
      parts.push(`-c=${raStr}${decSign}${decAbsStr}`, `-c.rd=${params.radiusDeg.toFixed(4)}`);
    }
    parts.push(`Plx=${plxLoStr}..${plxHiStr}`);
    if (params.magMax < 30) {
      const magCol = isGaia ? "Gmag" : "Vmag";
      parts.push(`${magCol}=..${params.magMax.toFixed(2)}`);
    }
    if (range.kind === "ra") {
      const raCol = isGaia ? "RA_ICRS" : "RAICRS";
      parts.push(`${raCol}=${formatRangeBound(range.lo, 5, 7)}..${formatRangeBound(range.hi, 5, 7)}`);
    }
    return `${proxyBase}?${parts.join("&")}`;
  };

  const buildGaiaTapUrl = (endpoint: string, table: string, colorExpr: string): string => {
    const coneClause =
      params.radiusDeg < FULL_SKY_RADIUS_DEG
        ? ` AND CONTAINS(POINT('ICRS', ra, dec), CIRCLE('ICRS', ${raStr}, ${params.decDeg.toFixed(5)}, ${params.radiusDeg.toFixed(4)})) = 1`
        : "";
    const plxClause = useHalfOpen
      ? `parallax >= ${plxLoStr} AND parallax < ${plxHiStr}`
      : `parallax BETWEEN ${plxLoStr} AND ${plxHiStr}`;
    const raClause =
      range.kind === "ra"
        ? range.inclusiveEnd
          ? ` AND ra >= ${formatRangeBound(range.lo, 5, 7)} AND ra <= ${formatRangeBound(range.hi, 5, 7)}`
          : ` AND ra >= ${formatRangeBound(range.lo, 5, 7)} AND ra < ${formatRangeBound(range.hi, 5, 7)}`
        : "";
    const magClause = params.magMax < 30 ? ` AND phot_g_mean_mag <= ${params.magMax.toFixed(2)}` : "";
    const sql =
      `SELECT TOP ${topLimit} source_id AS id, ra, dec, parallax AS plx, phot_g_mean_mag AS mag, ${colorExpr} AS color_index ` +
      `FROM ${table} WHERE parallax IS NOT NULL AND ${plxClause}${magClause}${coneClause}${raClause}`;
    return `${endpoint}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY=${encodeURIComponent(sql)}`;
  };

  const candidates: MirrorCandidate[] = [];
  if (isDev) {
    if (params.source === "gaia_dr3_stars") {
      candidates.push(
        {
          label: "esa-gaia",
          url: buildGaiaTapUrl(GAIA_PROXY_ENDPOINT, "gaiadr3.gaia_source", "bp_rp"),
          format: "csv",
        },
        {
          label: "ari-heidelberg",
          url: buildGaiaTapUrl(
            GAIA_ARI_PROXY_ENDPOINT,
            "gaiadr3.gaia_source_lite",
            "(phot_bp_mean_mag - phot_rp_mean_mag)",
          ),
          format: "csv",
        },
        {
          label: "gaia-aip",
          url: buildGaiaTapUrl(
            GAIA_AIP_PROXY_ENDPOINT,
            "gaiadr3.gaia_source",
            "bp_rp",
          ),
          format: "csv",
        },
      );
    }
    candidates.push(
      { label: "vizier-cfa", url: buildAsuUrl(VIZIER_CFA_PROXY_ENDPOINT), format: "asu_tsv" },
      { label: "vizier-idia", url: buildAsuUrl(VIZIER_IDIA_PROXY_ENDPOINT), format: "asu_tsv" },
      { label: "vizier-iucaa", url: buildAsuUrl(VIZIER_IUCAA_PROXY_ENDPOINT), format: "asu_tsv" },
      { label: "vizier-china", url: buildAsuUrl(VIZIER_CHINA_PROXY_ENDPOINT), format: "asu_tsv" },
      { label: "vizier-naoj", url: buildAsuUrl(VIZIER_NAOJ_PROXY_ENDPOINT), format: "asu_tsv" },
    );
    const cdsHttp = resolveVizierFallbackUrl(primaryUrl, { isDev: true });
    if (cdsHttp) {
      candidates.push({ label: "vizier-cds-http", url: cdsHttp, format: "csv" });
    }
  }
  candidates.push({ label: "vizier-cds-https", url: primaryUrl, format: "csv" });
  const chosenMirror = (params.mirror ?? "auto").trim();
  if (chosenMirror && chosenMirror !== "auto") {
    const exact = candidates.filter((c) => c.label === chosenMirror);
    if (exact.length > 0) {
      return exact;
    }
  }
  return candidates;
}

/** Resets sticky mirror fallback states (useful in tests). */
export function resetVizierFallbackState(): void {
  vizierUseFallback = false;
  activeStellarMirror.clear();
}

type VizierSourceId =
  | "milliquas_qso"
  | "glade_plus"
  | "twomrs_galaxy"
  | "sixdfgs_galaxy"
  | "twodfgrs_galaxy"
  | "hipparcos_stars"
  | "gaia_dr3_stars"
  | "globular_clusters";

type ProxyTapSourceId = "desi_dr1_galaxy" | "desi_dr1_qso" | "simbad_extragal";

interface AdqlTableSpec {
  endpoint: string;
  table: string;
  selectCols: string;
  raCol: string;
  decCol: string;
  zExpr: string;
  extraWhere: string;
  requiresDevProxy: boolean;
  isParallax?: boolean;
}

const ADQL_TABLE_SPECS: Readonly<Record<VizierSourceId | ProxyTapSourceId, AdqlTableSpec>> = {
  milliquas_qso: {
    endpoint: VIZIER_TAP_ENDPOINT,
    table: '"VII/294/catalog"',
    selectCols: "Name AS id, RAJ2000 AS ra, DEJ2000 AS dec, z, Rmag AS mag",
    raCol: "RAJ2000",
    decCol: "DEJ2000",
    zExpr: "z",
    extraWhere: "",
    requiresDevProxy: false,
  },
  glade_plus: {
    endpoint: VIZIER_TAP_ENDPOINT,
    table: '"VII/291/gladep"',
    selectCols: "recno AS id, RAJ2000 AS ra, DEJ2000 AS dec, zcmb AS z, Bmag AS mag",
    raCol: "RAJ2000",
    decCol: "DEJ2000",
    zExpr: "zcmb",
    extraWhere: "",
    requiresDevProxy: false,
  },
  twomrs_galaxy: {
    endpoint: VIZIER_TAP_ENDPOINT,
    table: '"J/ApJS/199/26/table3"',
    selectCols: `ID AS id, RAJ2000 AS ra, DEJ2000 AS dec, (cz / ${SPEED_OF_LIGHT_KM_S}) AS z, Ktmag AS mag`,
    raCol: "RAJ2000",
    decCol: "DEJ2000",
    zExpr: `(cz / ${SPEED_OF_LIGHT_KM_S})`,
    extraWhere: " AND cz IS NOT NULL",
    requiresDevProxy: false,
  },
  sixdfgs_galaxy: {
    endpoint: VIZIER_TAP_ENDPOINT,
    table: '"VII/259/spectra"',
    selectCols: `targetname AS id, RAJ2000 AS ra, DEJ2000 AS dec, (cz / ${SPEED_OF_LIGHT_KM_S}) AS z`,
    raCol: "RAJ2000",
    decCol: "DEJ2000",
    zExpr: `(cz / ${SPEED_OF_LIGHT_KM_S})`,
    extraWhere: " AND q_cz >= 3 AND cz IS NOT NULL",
    requiresDevProxy: false,
  },
  twodfgrs_galaxy: {
    endpoint: VIZIER_TAP_ENDPOINT,
    table: '"VII/250/2dfgrs"',
    selectCols: "seqnum AS id, RAJ2000 AS ra, DEJ2000 AS dec, z, bjmag AS mag",
    raCol: "RAJ2000",
    decCol: "DEJ2000",
    zExpr: "z",
    extraWhere: " AND q_z >= 3",
    requiresDevProxy: false,
  },
  desi_dr1_galaxy: {
    endpoint: DATALAB_PROXY_ENDPOINT,
    table: "desi_dr1.zpix",
    selectCols: "targetid AS id, mean_fiber_ra AS ra, mean_fiber_dec AS dec, z",
    raCol: "mean_fiber_ra",
    decCol: "mean_fiber_dec",
    zExpr: "z",
    extraWhere: " AND survey = 'main' AND main_primary = TRUE AND zwarn = 0 AND spectype = 'GALAXY'",
    requiresDevProxy: true,
  },
  desi_dr1_qso: {
    endpoint: DATALAB_PROXY_ENDPOINT,
    table: "desi_dr1.zpix",
    selectCols: "targetid AS id, mean_fiber_ra AS ra, mean_fiber_dec AS dec, z",
    raCol: "mean_fiber_ra",
    decCol: "mean_fiber_dec",
    zExpr: "z",
    extraWhere: " AND survey = 'main' AND main_primary = TRUE AND zwarn = 0 AND spectype = 'QSO'",
    requiresDevProxy: true,
  },
  simbad_extragal: {
    endpoint: SIMBAD_PROXY_ENDPOINT,
    table: "basic",
    selectCols: "main_id AS id, ra, dec, rvz_redshift AS z",
    raCol: "ra",
    decCol: "dec",
    zExpr: "rvz_redshift",
    extraWhere: "",
    requiresDevProxy: true,
  },
  hipparcos_stars: {
    endpoint: VIZIER_TAP_ENDPOINT,
    table: '"I/239/hip_main"',
    selectCols: 'HIP AS id, RAICRS AS ra, DEICRS AS dec, Plx, Vmag AS mag, "B-V" AS color_index',
    raCol: "RAICRS",
    decCol: "DEICRS",
    zExpr: "Plx",
    extraWhere: " AND Plx > 0",
    requiresDevProxy: false,
    isParallax: true,
  },
  gaia_dr3_stars: {
    endpoint: VIZIER_TAP_ENDPOINT,
    table: '"I/355/gaiadr3"',
    selectCols:
      "Source AS id, RA_ICRS AS ra, DE_ICRS AS dec, Plx, Gmag AS mag, (BPmag - RPmag) AS color_index",
    raCol: "RA_ICRS",
    decCol: "DE_ICRS",
    zExpr: "Plx",
    extraWhere: " AND Plx > 0",
    requiresDevProxy: false,
    isParallax: true,
  },
  globular_clusters: {
    endpoint: VIZIER_TAP_ENDPOINT,
    table: '"VII/202/catalog"',
    selectCols:
      'ID AS id, RAJ2000 AS ra, DEJ2000 AS dec, (1.0 / Rsun) AS Plx, Vt AS mag, "B-V" AS color_index',
    raCol: "RAJ2000",
    decCol: "DEJ2000",
    zExpr: "(1.0 / Rsun)",
    extraWhere: " AND Rsun > 0",
    requiresDevProxy: false,
    isParallax: true,
  },
};
const FULL_SKY_RADIUS_DEG = 180;
const ARCMIN_PER_DEG = 60;
const MS_PER_SEC = 1000;
const MAX_DELAY_MS = 10_000;
const MIN_TIMEOUT_SEC = 5;
const MAX_TIMEOUT_SEC = 120;
const MAX_SLICE_RETRIES = 3;
const MIN_RETRY_BACKOFF_MS = 300;
const MAX_RETRY_BACKOFF_MS = 5_000;
const RETRYABLE_HTTP_STATUS = new Set([429, 502, 503, 504]);
// Upper inclusive bound of Gaia DR3 HEALPix-encoded 64-bit `source_id` space (12 base faces * 2^59).
const GAIA_MAX_SOURCE_ID = 6_917_529_027_641_081_856n;

function isSafeHttpUrl(rawUrl: string): boolean {
  const trimmed = rawUrl.trim();
  if (!trimmed) return false;
  if (trimmed.startsWith("/") && !trimmed.startsWith("//")) return true;
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === "https:" || parsed.protocol === "http:";
  } catch {
    return false;
  }
}

function normalizeParams(raw: OnlineQueryParams): Required<OnlineQueryParams> {
  const normalized: Required<OnlineQueryParams> = {
    source: raw.source,
    raDeg: raw.raDeg,
    decDeg: raw.decDeg,
    radiusDeg: raw.radiusDeg,
    zMin: raw.zMin,
    zMax: raw.zMax,
    limit: raw.limit,
    sliceSize: raw.sliceSize ?? DEFAULT_SLICE_SIZE,
    delayMs: raw.delayMs ?? DEFAULT_SLICE_DELAY_MS,
    timeoutSec: raw.timeoutSec ?? DEFAULT_SLICE_TIMEOUT_SEC,
    sliceMode: raw.sliceMode ?? "auto",
    hipsBaseUrl: (raw.hipsBaseUrl ?? "").trim(),
    mirror: (raw.mirror ?? "auto").trim() || "auto",
    magMax: typeof raw.magMax === "number" && Number.isFinite(raw.magMax) ? raw.magMax : 99,
  };
  if (
    !Number.isFinite(normalized.raDeg) ||
    !Number.isFinite(normalized.decDeg) ||
    !Number.isFinite(normalized.radiusDeg) ||
    !Number.isFinite(normalized.zMin) ||
    !Number.isFinite(normalized.zMax) ||
    !Number.isFinite(normalized.limit) ||
    !Number.isFinite(normalized.sliceSize) ||
    !Number.isFinite(normalized.delayMs) ||
    !Number.isFinite(normalized.timeoutSec) ||
    normalized.decDeg < -90 ||
    normalized.decDeg > 90 ||
    normalized.radiusDeg <= 0 ||
    normalized.radiusDeg > FULL_SKY_RADIUS_DEG ||
    normalized.zMin < 0 ||
    normalized.zMax <= normalized.zMin ||
    normalized.limit < 1 ||
    normalized.sliceSize < MIN_SLICE_SIZE ||
    normalized.delayMs < 0 ||
    normalized.timeoutSec < MIN_TIMEOUT_SEC ||
    (normalized.hipsBaseUrl !== "" && !isSafeHttpUrl(normalized.hipsBaseUrl))
  ) {
    throw new OnlineCatalogError("error.online.invalid_params");
  }
  const sourceMeta = ONLINE_CATALOG_SOURCES.find((s) => s.id === normalized.source);
  const serverCap = sourceMeta?.serverMaxSlice ?? MAX_SLICE_SIZE;
  normalized.limit = Math.max(1, Math.round(normalized.limit));
  normalized.sliceSize = Math.min(serverCap, MAX_SLICE_SIZE, Math.max(MIN_SLICE_SIZE, Math.round(normalized.sliceSize)));
  normalized.delayMs = Math.min(MAX_DELAY_MS, Math.max(0, Math.round(normalized.delayMs)));
  normalized.timeoutSec = Math.min(MAX_TIMEOUT_SEC, Math.max(MIN_TIMEOUT_SEC, Math.round(normalized.timeoutSec)));
  return normalized;
}

function resolveStrategy(params: Required<OnlineQueryParams>): Exclude<SliceStrategy, "auto"> {
  if (params.sliceMode === "sky") {
    return params.radiusDeg >= FULL_SKY_RADIUS_DEG ? "sky" : "redshift";
  }
  if (params.sliceMode === "redshift") {
    return "redshift";
  }
  return params.radiusDeg >= FULL_SKY_RADIUS_DEG ? "sky" : "redshift";
}

function formatRangeBound(val: number, minDecimals = 5, maxDecimals = 8): string {
  if (!Number.isFinite(val)) {
    throw new OnlineCatalogError("error.online.invalid_params");
  }
  const raw = val.toFixed(maxDecimals);
  const dot = raw.indexOf(".");
  if (dot < 0) return raw;
  const intPart = raw.slice(0, dot + 1);
  let frac = raw.slice(dot + 1);
  while (frac.length > minDecimals && frac.endsWith("0")) {
    frac = frac.slice(0, -1);
  }
  return `${intPart}${frac}`;
}

type SliceRange =
  | { kind: "z"; lo: number; hi: number; inclusiveEnd: boolean; coarseIdx?: number }
  | { kind: "ra"; lo: number; hi: number; inclusiveEnd: boolean; coarseIdx?: number }
  | { kind: "gaia_id"; lo: bigint; hi: bigint; inclusiveEnd: boolean; coarseIdx?: number };

const MIN_Z_SPLIT_SPAN = 2e-6;
const MIN_RA_SPLIT_SPAN = 2e-5;

function canSplitSliceRange(range: SliceRange): boolean {
  if (range.kind === "z") {
    return range.hi - range.lo >= MIN_Z_SPLIT_SPAN;
  }
  if (range.kind === "ra") {
    return range.hi - range.lo >= MIN_RA_SPLIT_SPAN;
  }
  return range.hi - range.lo >= 2n;
}

function splitSliceRange(range: SliceRange): [SliceRange, SliceRange] {
  if (range.kind === "z") {
    const mid = 0.5 * (range.lo + range.hi);
    return [
      { kind: "z", lo: range.lo, hi: mid, inclusiveEnd: false, coarseIdx: range.coarseIdx },
      {
        kind: "z",
        lo: mid,
        hi: range.hi,
        inclusiveEnd: range.inclusiveEnd,
        coarseIdx: range.coarseIdx,
      },
    ];
  }
  if (range.kind === "ra") {
    const mid = 0.5 * (range.lo + range.hi);
    return [
      { kind: "ra", lo: range.lo, hi: mid, inclusiveEnd: false, coarseIdx: range.coarseIdx },
      {
        kind: "ra",
        lo: mid,
        hi: range.hi,
        inclusiveEnd: range.inclusiveEnd,
        coarseIdx: range.coarseIdx,
      },
    ];
  }
  const mid = (range.lo + range.hi) / 2n;
  return [
    { kind: "gaia_id", lo: range.lo, hi: mid, inclusiveEnd: false, coarseIdx: range.coarseIdx },
    {
      kind: "gaia_id",
      lo: mid,
      hi: range.hi,
      inclusiveEnd: range.inclusiveEnd,
      coarseIdx: range.coarseIdx,
    },
  ];
}

function buildInitialSliceRanges(
  params: Required<OnlineQueryParams>,
  totalSlices: number,
  strategy: Exclude<SliceStrategy, "auto">,
): SliceRange[] {
  const ranges: SliceRange[] = [];
  for (let i = 0; i < totalSlices; i += 1) {
    const isFinal = i === totalSlices - 1;
    if (totalSlices > 1 && strategy === "sky") {
      if (params.source === "gaia_qso") {
        const step = GAIA_MAX_SOURCE_ID / BigInt(totalSlices);
        const lo = step * BigInt(i);
        const hi = isFinal ? GAIA_MAX_SOURCE_ID : step * BigInt(i + 1);
        ranges.push({ kind: "gaia_id", lo, hi, inclusiveEnd: isFinal, coarseIdx: i });
      } else {
        const raStep = 360 / totalSlices;
        const lo = raStep * i;
        const hi = isFinal ? 360 : raStep * (i + 1);
        ranges.push({ kind: "ra", lo, hi, inclusiveEnd: isFinal, coarseIdx: i });
      }
    } else if (totalSlices > 1) {
      const dz = (params.zMax - params.zMin) / totalSlices;
      const lo = params.zMin + dz * i;
      const hi = isFinal ? params.zMax : params.zMin + dz * (i + 1);
      ranges.push({ kind: "z", lo, hi, inclusiveEnd: isFinal, coarseIdx: i });
    } else {
      ranges.push({ kind: "z", lo: params.zMin, hi: params.zMax, inclusiveEnd: true, coarseIdx: i });
    }
  }
  return ranges;
}

function buildRangeSliceSpec(
  params: Required<OnlineQueryParams>,
  range: SliceRange,
  sliceIndex: number,
  totalSlices: number,
  topLimit: number,
): OnlineQuerySpec {
  const normRa = ((params.raDeg % 360) + 360) % 360;
  const raStr = normRa.toFixed(5);
  const decStr = params.decDeg.toFixed(5);

  let zLo = params.zMin;
  let zHi = params.zMax;
  let useHalfOpenZ = false;
  let extraSql = "";

  if (range.kind === "z") {
    zLo = range.lo;
    zHi = range.hi;
    useHalfOpenZ = !range.inclusiveEnd;
  } else if (range.kind === "gaia_id") {
    extraSql = range.inclusiveEnd
      ? ` AND q.source_id BETWEEN ${range.lo} AND ${range.hi}`
      : ` AND q.source_id >= ${range.lo} AND q.source_id < ${range.hi}`;
  } else {
    const raCol =
      params.source in ADQL_TABLE_SPECS
        ? ADQL_TABLE_SPECS[params.source as VizierSourceId | ProxyTapSourceId].raCol
        : "ra";
    const raStart = formatRangeBound(range.lo, 5, 7);
    const raEnd = formatRangeBound(range.hi, 5, 7);
    extraSql = range.inclusiveEnd
      ? ` AND ${raCol} >= ${raStart} AND ${raCol} <= ${raEnd}`
      : ` AND ${raCol} >= ${raStart} AND ${raCol} < ${raEnd}`;
  }

  const zLoStr = formatRangeBound(zLo, 5, 8);
  const zHiStr = formatRangeBound(zHi, 5, 8);

  if (params.source === "sdss_qso" || params.source === "sdss_galaxy") {
    const objClass = params.source === "sdss_qso" ? "QSO" : "GALAXY";
    const radiusArcmin = (params.radiusDeg * ARCMIN_PER_DEG).toFixed(3);
    const coneClause =
      params.radiusDeg < FULL_SKY_RADIUS_DEG
        ? ` AND dbo.fDistanceArcMinEq(${raStr}, ${decStr}, ra, dec) <= ${radiusArcmin}`
        : "";
    const zClause = useHalfOpenZ
      ? `z >= ${zLoStr} AND z < ${zHiStr}`
      : `z BETWEEN ${zLoStr} AND ${zHiStr}`;
    const sql =
      `SELECT TOP ${topLimit} specObjID AS objid, ra, dec, z FROM SpecObj ` +
      `WHERE class = '${objClass}' AND zWarning = 0 AND ${zClause}${coneClause}${extraSql}`;
    return {
      url: `${SDSS_ENDPOINT}?format=csv&cmd=${encodeURIComponent(sql)}`,
      sql,
      format: "csv",
      requiresDevProxy: false,
      sliceIndex,
      totalSlices,
    };
  }

  if (params.source in ADQL_TABLE_SPECS) {
    const spec = ADQL_TABLE_SPECS[params.source as VizierSourceId | ProxyTapSourceId];
    const radiusStr = params.radiusDeg.toFixed(4);
    const coneClause =
      params.radiusDeg < FULL_SKY_RADIUS_DEG
        ? ` AND CONTAINS(POINT('ICRS', ${spec.raCol}, ${spec.decCol}), CIRCLE('ICRS', ${raStr}, ${decStr}, ${radiusStr})) = 1`
        : "";
    let rangeClause: string;
    if (spec.isParallax) {
      const dLo = Math.max(0.01, zLo);
      const dHi = Math.max(dLo + 0.01, zHi);
      const plxLoStr = formatRangeBound(1000 / dHi, 5, 8);
      const plxHiStr = formatRangeBound(1000 / dLo, 5, 8);
      rangeClause = useHalfOpenZ
        ? `Plx >= ${plxLoStr} AND Plx < ${plxHiStr}`
        : `Plx BETWEEN ${plxLoStr} AND ${plxHiStr}`;
    } else {
      rangeClause = useHalfOpenZ
        ? `${spec.zExpr} >= ${zLoStr} AND ${spec.zExpr} < ${zHiStr}`
        : `${spec.zExpr} BETWEEN ${zLoStr} AND ${zHiStr}`;
    }
    const magClause =
      spec.isParallax && params.magMax < 30
        ? ` AND ${params.source === "gaia_dr3_stars" ? "Gmag" : "Vmag"} <= ${params.magMax.toFixed(2)}`
        : "";
    const sql =
      `SELECT TOP ${topLimit} ${spec.selectCols} FROM ${spec.table} ` +
      `WHERE ${spec.zExpr} IS NOT NULL AND ${rangeClause}${magClause}${spec.extraWhere}${coneClause}${extraSql}`;
    return {
      url: `${spec.endpoint}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY=${encodeURIComponent(sql)}`,
      sql,
      format: "csv",
      requiresDevProxy: spec.requiresDevProxy,
      sliceIndex,
      totalSlices,
    };
  }

  const radiusStr = params.radiusDeg.toFixed(4);
  const coneClause =
    params.radiusDeg < FULL_SKY_RADIUS_DEG
      ? ` AND CONTAINS(POINT('ICRS', g.ra, g.dec), CIRCLE('ICRS', ${raStr}, ${decStr}, ${radiusStr})) = 1`
      : "";
  const zClause = useHalfOpenZ
    ? `q.redshift_qsoc >= ${zLoStr} AND q.redshift_qsoc < ${zHiStr}`
    : `q.redshift_qsoc BETWEEN ${zLoStr} AND ${zHiStr}`;
  const sql =
    `SELECT TOP ${topLimit} g.source_id, g.ra, g.dec, q.redshift_qsoc AS z, g.phot_g_mean_mag AS mag ` +
    `FROM gaiadr3.qso_candidates AS q JOIN gaiadr3.gaia_source AS g ON q.source_id = g.source_id ` +
    `WHERE ${zClause}${coneClause}${extraSql}`;
  return {
    url: `${GAIA_PROXY_ENDPOINT}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY=${encodeURIComponent(sql)}`,
    sql,
    format: "csv",
    requiresDevProxy: true,
    sliceIndex,
    totalSlices,
  };
}

/** Computes a deterministic filter fingerprint so tile caches separate distinct filter domains. */
export function computeOnlineFiltersHash(raw: OnlineQueryParams): string {
  const params = normalizeParams(raw);
  const token = `${params.source}|${params.zMin.toFixed(4)}|${params.zMax.toFixed(4)}|${params.sliceSize}`;
  let h = 2166136261 >>> 0;
  for (let i = 0; i < token.length; i += 1) {
    h ^= token.charCodeAt(i);
    h = Math.imul(h, 16777619) >>> 0;
  }
  return `f${h.toString(16)}`;
}

/** Builds a sky-cone + redshift-shell SQL/ADQL query specification for a single HEALPix tile. */
export function buildTileQuerySpec(
  raw: OnlineQueryParams,
  cone: { ra_deg: number; dec_deg: number; cone_radius_deg: number; z_lo: number; z_hi: number },
  topLimit?: number,
): OnlineQuerySpec {
  const params = normalizeParams(raw);
  if (
    !Number.isFinite(cone.ra_deg) ||
    !Number.isFinite(cone.dec_deg) ||
    !Number.isFinite(cone.cone_radius_deg) ||
    !Number.isFinite(cone.z_lo) ||
    !Number.isFinite(cone.z_hi) ||
    (topLimit !== undefined && !Number.isFinite(topLimit))
  ) {
    throw new OnlineCatalogError("error.online.invalid_params");
  }
  const clampedLimit = Math.max(
    MIN_SLICE_SIZE,
    Math.min(params.sliceSize, Math.floor(topLimit ?? params.sliceSize)),
  );
  const zLo = Math.max(params.zMin, cone.z_lo);
  const zHi = Math.min(params.zMax, cone.z_hi);
  if (zHi <= zLo) {
    throw new OnlineCatalogError("error.online.invalid_params");
  }
  return buildRangeSliceSpec(
    {
      ...params,
      raDeg: cone.ra_deg,
      decDeg: Math.max(-90, Math.min(90, cone.dec_deg)),
      radiusDeg: Math.max(0.1, Math.min(180, cone.cone_radius_deg)),
    },
    {
      kind: "z",
      lo: zLo,
      hi: zHi,
      inclusiveEnd: false,
    },
    0,
    1,
    clampedLimit,
  );
}

/**
 * Fetches an arbitrary HTTP byte slice (`Range: bytes=start-end`) for partial out-of-core
 * reads on static columnar (`UVC1` / `ARROW1`) archives without downloading full multi-GB files.
 */
export async function fetchHttpByteRange(
  url: string,
  startByte: number,
  endByte: number,
  timeoutMs = DEFAULT_SLICE_TIMEOUT_SEC * MS_PER_SEC,
  userSignal?: AbortSignal,
): Promise<Uint8Array> {
  if (!isSafeHttpUrl(url)) {
    throw new OnlineCatalogError("error.online.invalid_params");
  }
  const controller = new AbortController();
  let timedOut = false;
  const timer = setTimeout(() => {
    timedOut = true;
    controller.abort();
  }, timeoutMs);
  const onUserAbort = () => controller.abort();
  userSignal?.addEventListener("abort", onUserAbort, { once: true });

  try {
    const headers = new Headers({
      Range: `bytes=${Math.max(0, Math.floor(startByte))}-${Math.max(0, Math.floor(endByte))}`,
    });
    const res = await fetch(url, { headers, signal: controller.signal });
    if (!res.ok) {
      throw new OnlineCatalogError("error.online.http", { status: res.status });
    }
    return new Uint8Array(await res.arrayBuffer());
  } catch (err) {
    if (err instanceof OnlineCatalogError) {
      throw err;
    }
    if (userSignal?.aborted) {
      throw err;
    }
    if (timedOut) {
      throw new OnlineCatalogError("error.online.timeout");
    }
    throw new OnlineCatalogError("error.online.network");
  } finally {
    clearTimeout(timer);
    userSignal?.removeEventListener("abort", onUserAbort);
  }
}

/**
 * Attempts to fetch a binary pre-tiled static columnar file (`Norder{o}/Dir{d}/Npix{p}_z{s}.uvc`
 * or `.arrow`) when `hipsBaseUrl` is configured, returning `null` if unavailable.
 */
export async function fetchPreTiledBinaryTile(
  hipsBaseUrl: string,
  tileKey: { healpix_order: number; pix_id: number; z_shell_idx: number },
  timeoutMs: number,
  userSignal?: AbortSignal,
): Promise<Uint8Array | null> {
  const base = hipsBaseUrl.trim().replace(/\/+$/, "");
  if (!base || !isSafeHttpUrl(base)) {
    return null;
  }
  const dir = Math.floor(tileKey.pix_id / 10000) * 10000;
  for (const ext of ["uvc", "arrow"] as const) {
    if (userSignal?.aborted) {
      throw new DOMException("Aborted", "AbortError");
    }
    const url = `${base}/Norder${tileKey.healpix_order}/Dir${dir}/Npix${tileKey.pix_id}_z${tileKey.z_shell_idx}.${ext}`;
    try {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), timeoutMs);
      const onAbort = () => controller.abort();
      userSignal?.addEventListener("abort", onAbort, { once: true });
      try {
        const res = await fetch(url, { signal: controller.signal });
        if (res.ok) {
          return new Uint8Array(await res.arrayBuffer());
        }
      } finally {
        clearTimeout(timer);
        userSignal?.removeEventListener("abort", onAbort);
      }
    } catch (err) {
      if (userSignal?.aborted || (err instanceof DOMException && err.name === "AbortError")) {
        throw err;
      }
    }
  }
  return null;
}

/** Fetches a single SQL/ADQL query CSV (or optional pre-tiled static HiPS tile URL) with retries. */
export async function fetchTileCsvWithRetry(
  rawParams: OnlineQueryParams,
  tileKey: { healpix_order: number; pix_id: number; z_shell_idx: number },
  cone: { ra_deg: number; dec_deg: number; cone_radius_deg: number; z_lo: number; z_hi: number },
  signal?: AbortSignal,
): Promise<string> {
  const params = normalizeParams(rawParams);
  const timeoutMs = params.timeoutSec * MS_PER_SEC;
  if (params.hipsBaseUrl) {
    const base = params.hipsBaseUrl.replace(/\/+$/, "");
    const dir = Math.floor(tileKey.pix_id / 10000) * 10000;
    const hipsUrl = `${base}/Norder${tileKey.healpix_order}/Dir${dir}/Npix${tileKey.pix_id}_z${tileKey.z_shell_idx}.csv`;
    try {
      return await fetchSliceCsv(
        {
          url: hipsUrl,
          sql: "",
          format: "csv",
          requiresDevProxy: false,
          sliceIndex: 0,
          totalSlices: 1,
        },
        timeoutMs,
        signal,
      );
    } catch (err) {
      if (signal?.aborted || (err instanceof DOMException && err.name === "AbortError")) {
        throw err;
      }
      // Fall back transparently to TAP/SQL if static pre-tiled mirror lacks this tile.
    }
  }
  const spec = buildTileQuerySpec(params, cone);
  return fetchSliceCsvWithRetry(spec, timeoutMs, params.delayMs, signal);
}

/**
 * Fetches an independent full-sky stratified diagnostic sample across `strataCount` uniform
 * redshift intervals so global statistics ($N(z), V/V_{\max}, \xi(r)$) stay decoupled from
 * biased camera FoV/LOD render tiles.
 */
export async function fetchAllSkyStratifiedSampleCsv(
  rawParams: OnlineQueryParams,
  strataCount = 6,
  perStratumLimit = 1200,
  signal?: AbortSignal,
): Promise<string> {
  const params = normalizeParams(rawParams);
  const strata = Math.max(1, Math.min(16, Math.round(strataCount)));
  const topPerStratum = Math.max(MIN_SLICE_SIZE, Math.min(params.sliceSize, perStratumLimit));
  const dz = (params.zMax - params.zMin) / strata;
  const timeoutMs = params.timeoutSec * MS_PER_SEC;
  const linesOut: string[] = [];
  let headerWritten = false;

  for (let i = 0; i < strata; i += 1) {
    if (signal?.aborted) {
      throw new DOMException("Aborted", "AbortError");
    }
    const zLo = params.zMin + i * dz;
    const zHi = i === strata - 1 ? params.zMax : params.zMin + (i + 1) * dz;
    const spec = buildRangeSliceSpec(
      { ...params, raDeg: 180, decDeg: 0, radiusDeg: FULL_SKY_RADIUS_DEG },
      { kind: "z", lo: zLo, hi: zHi, inclusiveEnd: i === strata - 1 },
      i,
      strata,
      topPerStratum,
    );
    const csv = await fetchSliceCsvWithRetry(spec, timeoutMs, params.delayMs, signal);
    const rawLines = csv
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l.length > 0 && !l.startsWith("#"));
    if (rawLines.length === 0) {
      continue;
    }
    if (!headerWritten) {
      linesOut.push(rawLines[0]);
      headerWritten = true;
    }
    for (let r = 1; r < rawLines.length; r += 1) {
      linesOut.push(rawLines[r]);
    }
  }
  return linesOut.join("\n");
}

/** Validates parameters and builds a single representative SQL/ADQL query specification. */
export function buildOnlineQuerySpec(raw: OnlineQueryParams): OnlineQuerySpec {
  const params = normalizeParams(raw);
  const top = Math.min(params.limit, params.sliceSize);
  return buildRangeSliceSpec(
    params,
    { kind: "z", lo: params.zMin, hi: params.zMax, inclusiveEnd: true },
    0,
    1,
    top,
  );
}

/** Plans an ordered sequence of independent slice queries covering the requested catalog domain. */
export function buildOnlineQueryPlan(raw: OnlineQueryParams): OnlineQuerySpec[] {
  const params = normalizeParams(raw);
  const strategy = resolveStrategy(params);
  const totalSlices = Math.max(1, Math.ceil(params.limit / params.sliceSize));
  const ranges = buildInitialSliceRanges(params, totalSlices, strategy);
  const plan: OnlineQuerySpec[] = [];
  for (let i = 0; i < totalSlices; i += 1) {
    const remainingNominal = params.limit - i * params.sliceSize;
    const topLimit = Math.min(params.sliceSize, Math.max(1, remainingNominal));
    plan.push(buildRangeSliceSpec(params, ranges[i], i, totalSlices, topLimit));
  }
  return plan;
}

/** Counts actual non-comment, non-header CSV data rows returned by an online endpoint. */
export function countCsvDataRows(csv: string): number {
  let seenHeader = false;
  let count = 0;
  for (const rawLine of csv.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) {
      continue;
    }
    if (!seenHeader) {
      seenHeader = true;
      continue;
    }
    count += 1;
  }
  return count;
}

function createSliceSignal(timeoutMs: number, userSignal?: AbortSignal): {
  signal: AbortSignal;
  isTimedOut: () => boolean;
  cleanup: () => void;
} {
  const controller = new AbortController();
  let timedOut = false;
  const timer = setTimeout(() => {
    timedOut = true;
    controller.abort();
  }, timeoutMs);
  const onUserAbort = (): void => controller.abort();
  if (userSignal) {
    if (userSignal.aborted) {
      controller.abort();
    } else {
      userSignal.addEventListener("abort", onUserAbort, { once: true });
    }
  }
  return {
    signal: controller.signal,
    isTimedOut: () => timedOut,
    cleanup: () => {
      clearTimeout(timer);
      userSignal?.removeEventListener("abort", onUserAbort);
    },
  };
}

function sleepAbortable(ms: number, signal?: AbortSignal): Promise<void> {
  if (ms <= 0) {
    return Promise.resolve();
  }
  if (signal?.aborted) {
    return Promise.reject(new DOMException("Aborted", "AbortError"));
  }
  return new Promise((resolve, reject) => {
    const onAbort = (): void => {
      clearTimeout(timer);
      reject(new DOMException("Aborted", "AbortError"));
    };
    const timer = setTimeout(() => {
      signal?.removeEventListener("abort", onAbort);
      resolve();
    }, ms);
    signal?.addEventListener("abort", onAbort, { once: true });
  });
}

const RA_HEADER_ALIASES: ReadonlySet<string> = new Set([
  "ra",
  "ra_deg",
  "ra_rad",
  "_raj2000",
  "raj2000",
  "ra_icrs",
  "raicrs",
]);

function hasValidCatalogHeader(decoded: string): boolean {
  const firstLine = decoded
    .split(/\r?\n/)
    .map((l) => l.trim().replace(/^\uFEFF/, ""))
    .find((l) => l.length > 0 && !l.startsWith("#"));
  if (!firstLine) {
    return true;
  }
  const delim = firstLine.includes("\t")
    ? "\t"
    : firstLine.includes(",")
      ? ","
      : firstLine.includes(";")
        ? ";"
        : /\s+/;
  const cols = firstLine
    .split(delim)
    .map((c) => c.trim().replace(/^"|"$/g, "").toLowerCase());
  return cols.some((c) => RA_HEADER_ALIASES.has(c));
}

async function fetchSliceCsv(
  spec: OnlineQuerySpec,
  timeoutMs: number,
  userSignal?: AbortSignal,
  candidates?: MirrorCandidate[],
  sourceId?: OnlineSourceId,
  onMirrorAttempt?: (mirrorLabel: string) => void,
): Promise<string> {
  const attemptFetch = async (url: string, reqTimeoutMs = timeoutMs): Promise<Response> => {
    const { signal, isTimedOut, cleanup } = createSliceSignal(reqTimeoutMs, userSignal);
    try {
      return await fetch(url, { signal });
    } catch (err) {
      if (userSignal?.aborted) {
        throw new DOMException("Aborted", "AbortError");
      }
      if (isTimedOut()) {
        throw new OnlineCatalogError("error.online.timeout");
      }
      if (err instanceof DOMException && err.name === "AbortError") {
        throw err;
      }
      throw new OnlineCatalogError(
        spec.requiresDevProxy ? "error.online.proxy_unavailable" : "error.online.network",
      );
    } finally {
      cleanup();
    }
  };

  const validateAndDecode = async (
    res: Response,
    cand: MirrorCandidate,
  ): Promise<string> => {
    if (!res.ok) {
      const errSnippet = await res
        .text()
        .then((txt) => txt.trim().slice(0, 400))
        .catch(() => "");
      console.warn("[onlineCatalogs] HTTP error from mirror", {
        mirror: cand.label,
        status: res.status,
        url: cand.url,
        snippet: errSnippet,
      });
      if (spec.requiresDevProxy && (res.status === 404 || res.status === 405)) {
        throw new OnlineCatalogError("error.online.proxy_unavailable");
      }
      throw new OnlineCatalogError("error.online.http", { status: res.status });
    }
    const rawBody = await res.text();
    const trimmed = rawBody.trimStart();
    const lowerHead = trimmed.slice(0, 64).toLowerCase();
    if (
      lowerHead.startsWith("<!") ||
      lowerHead.startsWith("<html") ||
      lowerHead.startsWith("<?xml") ||
      lowerHead.startsWith("<votable")
    ) {
      console.warn("[onlineCatalogs] Unexpected non-CSV response", {
        mirror: cand.label,
        url: cand.url,
        status: res.status,
        snippet: trimmed.slice(0, 400),
      });
      throw new OnlineCatalogError(
        spec.requiresDevProxy && lowerHead.startsWith("<!")
          ? "error.online.proxy_unavailable"
          : "error.online.http",
        { status: res.status },
      );
    }
    if (/#INFO\s+QUERY_STATUS=ERROR\b/i.test(rawBody)) {
      console.warn("[onlineCatalogs] Mirror reported QUERY_STATUS=ERROR", {
        mirror: cand.label,
        url: cand.url,
        status: res.status,
        snippet: trimmed.slice(0, 600),
      });
      throw new OnlineCatalogError("error.online.http", { status: res.status });
    }
    const decoded = cand.format === "asu_tsv" ? normalizeAsuTsv(rawBody) : rawBody;
    if (!hasValidCatalogHeader(decoded)) {
      console.warn("[onlineCatalogs] Response missing RA column header, failing over", {
        mirror: cand.label,
        url: cand.url,
        status: res.status,
        snippet: trimmed.slice(0, 400),
      });
      throw new OnlineCatalogError("error.online.http", { status: res.status });
    }
    return decoded;
  };

  if (candidates && candidates.length > 0 && sourceId) {
    const stickyLabel = activeStellarMirror.get(sourceId);
    const ordered = stickyLabel
      ? [
          ...candidates.filter((c) => c.label === stickyLabel),
          ...candidates.filter((c) => c.label !== stickyLabel),
        ]
      : candidates;
    let lastErr: unknown = null;
    for (let i = 0; i < ordered.length; i += 1) {
      const cand = ordered[i];
      onMirrorAttempt?.(cand.label);
      const hasMore = i < ordered.length - 1;
      const candTimeout = hasMore ? Math.min(timeoutMs, MIRROR_PROBE_TIMEOUT_MS) : timeoutMs;
      try {
        const res = await attemptFetch(cand.url, candTimeout);
        const decoded = await validateAndDecode(res, cand);
        activeStellarMirror.set(sourceId, cand.label);
        return decoded;
      } catch (err) {
        if (userSignal?.aborted || (err instanceof DOMException && err.name === "AbortError")) {
          throw err;
        }
        console.warn(`[onlineCatalogs] Mirror ${cand.label} failed, trying next`, err);
        lastErr = err;
      }
    }
    throw lastErr ?? new OnlineCatalogError("error.online.network");
  }

  const fallbackUrl = resolveVizierFallbackUrl(spec.url);
  const activeUrl = vizierUseFallback && fallbackUrl ? fallbackUrl : spec.url;

  let res: Response;
  try {
    const initialTimeoutMs =
      !vizierUseFallback && fallbackUrl ? Math.min(timeoutMs, 6000) : timeoutMs;
    res = await attemptFetch(activeUrl, initialTimeoutMs);
  } catch (err) {
    if (
      !vizierUseFallback &&
      fallbackUrl &&
      err instanceof OnlineCatalogError &&
      (err.key === "error.online.network" || err.key === "error.online.timeout")
    ) {
      res = await attemptFetch(fallbackUrl, timeoutMs);
      vizierUseFallback = true;
    } else {
      throw err;
    }
  }
  return validateAndDecode(res, { label: "primary", url: activeUrl, format: "csv" });
}

async function fetchSliceCsvWithRetry(
  spec: OnlineQuerySpec,
  timeoutMs: number,
  delayMs: number,
  userSignal?: AbortSignal,
  candidates?: MirrorCandidate[],
  sourceId?: OnlineSourceId,
  onMirrorAttempt?: (mirrorLabel: string) => void,
): Promise<string> {
  // Multi-mirror failover already tries every server once; avoid repeating the entire chain 4x.
  const maxRetries = candidates && candidates.length > 1 ? 0 : MAX_SLICE_RETRIES;
  for (let attempt = 0; attempt <= maxRetries; attempt += 1) {
    try {
      return await fetchSliceCsv(
        spec,
        timeoutMs,
        userSignal,
        candidates,
        sourceId,
        onMirrorAttempt,
      );
    } catch (err) {
      if (userSignal?.aborted || (err instanceof DOMException && err.name === "AbortError")) {
        throw err;
      }
      const isRetryable =
        err instanceof OnlineCatalogError &&
        (err.key === "error.online.timeout" ||
          err.key === "error.online.network" ||
          (err.key === "error.online.http" &&
            typeof err.params?.status === "number" &&
            RETRYABLE_HTTP_STATUS.has(err.params.status)));
      if (!isRetryable || attempt >= maxRetries) {
        throw err;
      }
      const waitMs = Math.min(
        MAX_RETRY_BACKOFF_MS,
        Math.max(MIN_RETRY_BACKOFF_MS, delayMs) * (attempt + 1),
      );
      await sleepAbortable(waitMs, userSignal);
    }
  }
  throw new OnlineCatalogError("error.online.network");
}

export const OKTAIL_EXTRAGAL_DATASETS: Readonly<Partial<Record<OnlineSourceId, string>>> = {
  twomrs_galaxy: "twomrs",
  sixdfgs_galaxy: "sixdfgs",
  twodfgrs_galaxy: "twodfgrs",
  milliquas_qso: "milliquas",
  sdss_qso: "sdss_qso",
  sdss_galaxy: "sdss_galaxy",
  gaia_qso: "gaia_qso",
  glade_plus: "glade_plus",
  desi_dr1_galaxy: "desi_dr1_galaxy",
  desi_dr1_qso: "desi_dr1_qso",
};

/** Returns `true` when `source` can be fetched from the static `oktail.org/astro` mirror. */
export function hasOktailMirrorSource(source: OnlineSourceId): boolean {
  return isStellarSource(source) || Boolean(OKTAIL_EXTRAGAL_DATASETS[source]);
}

interface OktailDatasetMeta {
  path?: string;
  prefix?: string;
  profile?: string;
  buckets?: number;
  partitionsDone?: number;
  partitionsTotal?: number;
  stripsDone?: number;
  stripsTotal?: number;
  shards?: number;
  rows?: number;
  complete?: boolean;
}

interface OktailManifest {
  baseUrl?: string;
  datasets?: Record<string, OktailDatasetMeta | undefined>;
}

async function inflateSingleGzipMember(chunk: Uint8Array): Promise<string> {
  const stream = new Blob([chunk.slice().buffer])
    .stream()
    .pipeThrough(new DecompressionStream("gzip"));
  return await new Response(stream).text();
}

function looksLikeGzipHeader(bytes: Uint8Array, pos: number): boolean {
  if (pos + 10 >= bytes.length) return false;
  if (bytes[pos] !== 0x1f || bytes[pos + 1] !== 0x8b || bytes[pos + 2] !== 0x08) {
    return false;
  }
  const flg = bytes[pos + 3];
  if ((flg & 0xe0) !== 0) return false;
  const xfl = bytes[pos + 8];
  if (xfl !== 0 && xfl !== 2 && xfl !== 4) return false;
  const os = bytes[pos + 9];
  return os <= 13 || os === 255;
}

/**
 * Decompresses raw gzip bytes (magic `0x1f 0x8b`), supporting both single-member and
 * concatenated multi-member RFC 1952 archives (as produced by `gzip.open(..., "ab")`),
 * or decodes plain UTF-8 if the server already inflated the response.
 */
export async function decodeMaybeGzipBytes(bytes: Uint8Array): Promise<string> {
  if (bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b) {
    if (typeof DecompressionStream !== "function" || typeof Blob !== "function") {
      throw new OnlineCatalogError("error.online.network");
    }
    try {
      return await inflateSingleGzipMember(bytes);
    } catch {
      // Fall back to RFC 1952 multi-member splitting: each member must pass deflate + CRC32 + ISIZE.
      const candidates: number[] = [];
      for (let i = 10; i < bytes.length - 10; i += 1) {
        if (looksLikeGzipHeader(bytes, i)) {
          candidates.push(i);
        }
      }
      candidates.push(bytes.length);

      const parts: string[] = [];
      let pos = 0;
      let candIdx = 0;
      while (pos < bytes.length) {
        let matched = false;
        for (let j = candIdx; j < candidates.length; j += 1) {
          const end = candidates[j];
          if (end <= pos + 18) continue;
          try {
            parts.push(await inflateSingleGzipMember(bytes.subarray(pos, end)));
            pos = end;
            candIdx = j + 1;
            matched = true;
            break;
          } catch {
            // Keep scanning candidate boundaries until deflate + CRC32 + ISIZE pass cleanly.
          }
        }
        if (!matched) {
          throw new OnlineCatalogError("error.online.network");
        }
      }
      return parts.join("");
    }
  }
  return new TextDecoder().decode(bytes);
}

function computeOverlappingRaBuckets(
  raDeg: number,
  decDeg: number,
  radiusDeg: number,
  buckets: number,
): number[] {
  const n = Math.max(1, Math.floor(buckets));
  if (radiusDeg >= FULL_SKY_RADIUS_DEG || Math.abs(decDeg) + radiusDeg >= 90) {
    return Array.from({ length: n }, (_, i) => i);
  }
  const cosDec = Math.max(1e-6, Math.cos((decDeg * Math.PI) / 180));
  const sinRad = Math.sin((radiusDeg * Math.PI) / 180);
  const ratio = sinRad / cosDec;
  if (ratio >= 1) {
    return Array.from({ length: n }, (_, i) => i);
  }
  const halfSpanDeg = (Math.asin(ratio) * 180) / Math.PI;
  const normRa = ((raDeg % 360) + 360) % 360;
  const out = new Set<number>();
  const step = 360 / n;
  for (let i = 0; i < n; i += 1) {
    const lo = i * step;
    const hi = (i + 1) * step;
    const mid = 0.5 * (lo + hi);
    const diff = Math.abs((((mid - normRa + 540) % 360) - 180));
    if (diff <= halfSpanDeg + 0.5 * step) {
      out.add(i);
    }
  }
  return Array.from(out).sort((a, b) => a - b);
}

function selectDistributedBuckets(bucketIds: number[], radiusDeg: number, targetCap: number): number[] {
  if (radiusDeg < FULL_SKY_RADIUS_DEG || bucketIds.length <= 64) {
    return bucketIds;
  }
  const desired = Math.min(bucketIds.length, Math.max(64, Math.ceil(targetCap / 20_000)));
  if (desired >= bucketIds.length) {
    return bucketIds;
  }
  const out: number[] = [];
  for (let i = 0; i < desired; i += 1) {
    out.push(bucketIds[Math.floor((i * bucketIds.length) / desired)]);
  }
  return out;
}

/** Deterministic O(N) reservoir collector keeping up to `maxKeep` uniformly distributed rows. */
function makeDeterministicReservoir(maxKeep: number): {
  push: (row: string) => void;
  items: () => string[];
} {
  const buf: string[] = [];
  let seen = 0;
  let state = 0x9e3779b9;
  const nextRand = (bound: number): number => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state % bound;
  };
  return {
    push: (row: string) => {
      seen += 1;
      if (buf.length < maxKeep) {
        buf.push(row);
      } else {
        const j = nextRand(seen);
        if (j < maxKeep) {
          buf[j] = row;
        }
      }
    },
    items: () => buf,
  };
}

/**
 * Filters a compact 6-column stellar CSV (`id,ra,dec,plx,mag,color_index`) client-side against
 * cone geometry, heliocentric parallax distance bounds (`zMin..zMax` in pc), and `magMax`.
 * Uses deterministic reservoir sampling when more than `maxKeep` rows match so large shards
 * stay uniformly represented across all declinations.
 */
export function filterStellarCsv(
  csv: string,
  params: Required<OnlineQueryParams>,
  maxKeep: number,
): { csv: string; count: number } {
  if (maxKeep <= 0) return { csv: "", count: 0 };
  const lines = csv.split(/\r?\n/);
  if (lines.length < 2) return { csv: "", count: 0 };
  const header = lines[0].trim();
  const cols = header.split(",").map((c) => c.trim().toLowerCase());
  const raIdx = cols.indexOf("ra");
  const decIdx = cols.indexOf("dec");
  const plxIdx = cols.indexOf("plx");
  const magIdx = cols.indexOf("mag");
  if (raIdx < 0 || decIdx < 0 || plxIdx < 0) return { csv: "", count: 0 };

  const dMin = Math.max(0.01, params.zMin);
  const dMax = Math.max(dMin + 0.01, params.zMax);
  const useCone = params.radiusDeg < FULL_SKY_RADIUS_DEG;
  const deg2rad = Math.PI / 180;
  const cosMaxAngle = Math.cos(params.radiusDeg * deg2rad);
  const ra0 = params.raDeg * deg2rad;
  const dec0 = params.decDeg * deg2rad;
  const sinDec0 = Math.sin(dec0);
  const cosDec0 = Math.cos(dec0);
  const useMagMax = params.magMax < 30 && magIdx >= 0;

  const reservoir = makeDeterministicReservoir(maxKeep);
  for (let i = 1; i < lines.length; i += 1) {
    const raw = lines[i].trim();
    if (!raw) continue;
    const parts = raw.split(",");
    const plx = Number(parts[plxIdx]);
    if (!Number.isFinite(plx) || plx <= 0) continue;
    const dPc = 1000 / plx;
    if (dPc < dMin || dPc > dMax) continue;
    if (useMagMax && parts[magIdx]) {
      const mag = Number(parts[magIdx]);
      if (Number.isFinite(mag) && mag > params.magMax) continue;
    }
    if (useCone) {
      const ra = Number(parts[raIdx]) * deg2rad;
      const dec = Number(parts[decIdx]) * deg2rad;
      if (!Number.isFinite(ra) || !Number.isFinite(dec)) continue;
      const cosAng =
        sinDec0 * Math.sin(dec) + cosDec0 * Math.cos(dec) * Math.cos(ra - ra0);
      if (cosAng < cosMaxAngle) continue;
    }
    reservoir.push(raw);
  }
  const rows = reservoir.items();
  return { csv: rows.length > 0 ? [header, ...rows].join("\n") : "", count: rows.length };
}

/**
 * Filters a compact extragalactic CSV (`id,ra,dec,z,mag`) client-side against cone geometry,
 * redshift bounds (`zMin..zMax`), optional `magMax`, and deterministic reservoir cap `maxKeep`.
 */
export function filterExtragalacticCsv(
  csv: string,
  params: Required<OnlineQueryParams>,
  maxKeep: number,
): { csv: string; count: number } {
  if (maxKeep <= 0) return { csv: "", count: 0 };
  const lines = csv.split(/\r?\n/);
  if (lines.length < 2) return { csv: "", count: 0 };
  const header = lines[0].trim();
  const cols = header.split(",").map((c) => c.trim().toLowerCase());
  const raIdx = cols.indexOf("ra");
  const decIdx = cols.indexOf("dec");
  const zIdx = cols.indexOf("z");
  const magIdx = cols.indexOf("mag");
  if (raIdx < 0 || decIdx < 0 || zIdx < 0) return { csv: "", count: 0 };

  const zMin = Math.min(params.zMin, params.zMax);
  const zMax = Math.max(params.zMin, params.zMax);
  const useCone = params.radiusDeg < FULL_SKY_RADIUS_DEG;
  const deg2rad = Math.PI / 180;
  const cosMaxAngle = Math.cos(params.radiusDeg * deg2rad);
  const ra0 = params.raDeg * deg2rad;
  const dec0 = params.decDeg * deg2rad;
  const sinDec0 = Math.sin(dec0);
  const cosDec0 = Math.cos(dec0);
  const useMagMax = params.magMax < 30 && magIdx >= 0;

  const reservoir = makeDeterministicReservoir(maxKeep);
  for (let i = 1; i < lines.length; i += 1) {
    const raw = lines[i].trim();
    if (!raw) continue;
    const parts = raw.split(",");
    // Handle quoted IDs that may contain commas by reading from the tail when needed.
    const offset = parts.length - cols.length;
    if (offset < 0) continue;
    const zVal = Number(parts[zIdx + offset]);
    if (!Number.isFinite(zVal) || zVal < zMin || zVal > zMax) continue;
    if (useMagMax && parts[magIdx + offset]) {
      const mag = Number(parts[magIdx + offset]);
      if (Number.isFinite(mag) && mag > params.magMax) continue;
    }
    if (useCone) {
      const ra = Number(parts[raIdx + offset]) * deg2rad;
      const dec = Number(parts[decIdx + offset]) * deg2rad;
      if (!Number.isFinite(ra) || !Number.isFinite(dec)) continue;
      const cosAng =
        sinDec0 * Math.sin(dec) + cosDec0 * Math.cos(dec) * Math.cos(ra - ra0);
      if (cosAng < cosMaxAngle) continue;
    }
    reservoir.push(raw);
  }
  const rows = reservoir.items();
  return { csv: rows.length > 0 ? [header, ...rows].join("\n") : "", count: rows.length };
}

async function tryFetchOktailStaticMirror(
  params: Required<OnlineQueryParams>,
  handlers: {
    onSliceCsv: (csv: string, isFirstSlice: boolean, dedup?: boolean) => number | Promise<number>;
    onProgress?: (event: ChunkProgressEvent) => void;
  },
  mergeMode: boolean,
  initialLoaded: number,
  timeoutMs: number,
  signal?: AbortSignal,
  baseUrl = OKTAIL_MIRROR_BASE_URL,
): Promise<ChunkFetchResult | null> {
  if (!hasOktailMirrorSource(params.source)) return null;
  const chosen = (params.mirror ?? "auto").trim();
  const explicit = chosen === "oktail-mirror";
  if (isStellarSource(params.source)) {
    if (chosen !== "auto" && !explicit) return null;
  } else if (!explicit) {
    return null;
  }

  const base = baseUrl.replace(/\/+$/, "");
  let loadedObjects = initialLoaded;
  let isFirstLoaded = !mergeMode;

  const fetchBytes = async (
    url: string,
    reqTimeoutMs: number,
    allowSoftFail = false,
    noCache = false,
  ): Promise<Response | null> => {
    const sig = createSliceSignal(reqTimeoutMs, signal);
    try {
      return await fetch(url, {
        signal: sig.signal,
        ...(noCache ? { cache: "no-cache" as const } : {}),
      });
    } catch (err) {
      if (signal?.aborted) throw new DOMException("Aborted", "AbortError");
      console.warn("[onlineCatalogs] oktail-mirror fetch failed", { url, err });
      if (allowSoftFail || !explicit) {
        return null;
      }
      throw new OnlineCatalogError("error.online.network");
    } finally {
      sig.cleanup();
    }
  };

  if (params.source === "hipparcos_stars" || params.source === "globular_clusters") {
    const isGlobular = params.source === "globular_clusters";
    const relPath = isGlobular
      ? "reference/globular_clusters.csv.gz"
      : "hipparcos/hipparcos_full.csv.gz";
    handlers.onProgress?.({
      sliceIndex: 1,
      totalSlices: 1,
      loadedObjects,
      targetObjects: params.limit,
      phase: "fetching",
      mirror: "oktail-mirror",
    });
    const res = await fetchBytes(`${base}/${relPath}`, Math.min(timeoutMs, 20_000));
    if (!res || !res.ok) {
      if (explicit) throw new OnlineCatalogError("error.online.http", { status: res?.status ?? 0 });
      return null;
    }
    const text = await decodeMaybeGzipBytes(new Uint8Array(await res.arrayBuffer()));
    const remaining = Math.max(0, params.limit - (mergeMode ? initialLoaded : 0));
    const filtered = filterStellarCsv(text, params, remaining);
    if (filtered.count > 0) {
      loadedObjects = await handlers.onSliceCsv(filtered.csv, isFirstLoaded, mergeMode);
    } else if (!explicit) {
      return null;
    }
    if (loadedObjects === 0) {
      throw new OnlineCatalogError("error.online.empty_result");
    }
    handlers.onProgress?.({
      sliceIndex: 1,
      totalSlices: 1,
      loadedObjects,
      targetObjects: params.limit,
      phase: "done",
      mirror: "oktail-mirror",
    });
    return { loadedObjects, slicesCompleted: 1, totalSlices: 1, cancelled: false };
  }

  const extragalKey = OKTAIL_EXTRAGAL_DATASETS[params.source];
  if (extragalKey) {
    const manRes = await fetchBytes(`${base}/manifest.json`, Math.min(timeoutMs, 8_000), false, true);
    if (!manRes || !manRes.ok) {
      throw new OnlineCatalogError("error.online.http", { status: manRes?.status ?? 0 });
    }
    const manifest = (await manRes.json().catch(() => null)) as OktailManifest | null;
    const meta = manifest?.datasets?.[extragalKey];
    if (!meta || !meta.path) {
      throw new OnlineCatalogError("error.online.empty_result");
    }
    const targetCap = mergeMode ? initialLoaded + params.limit : params.limit;
    if (meta.path.endsWith(".csv.gz")) {
      handlers.onProgress?.({
        sliceIndex: 1,
        totalSlices: 1,
        loadedObjects,
        targetObjects: params.limit,
        phase: "fetching",
        mirror: "oktail-mirror",
      });
      const res = await fetchBytes(`${base}/${meta.path.replace(/^\/+/, "")}`, Math.min(timeoutMs, 30_000));
      if (!res || !res.ok) {
        throw new OnlineCatalogError("error.online.http", { status: res?.status ?? 0 });
      }
      const text = await decodeMaybeGzipBytes(new Uint8Array(await res.arrayBuffer()));
      const remaining = Math.max(0, targetCap - loadedObjects);
      const filtered = filterExtragalacticCsv(text, params, remaining);
      if (filtered.count > 0) {
        loadedObjects = await handlers.onSliceCsv(filtered.csv, isFirstLoaded, mergeMode);
      }
      if (loadedObjects === 0) {
        throw new OnlineCatalogError("error.online.empty_result");
      }
      handlers.onProgress?.({
        sliceIndex: 1,
        totalSlices: 1,
        loadedObjects,
        targetObjects: params.limit,
        phase: "done",
        mirror: "oktail-mirror",
      });
      return { loadedObjects, slicesCompleted: 1, totalSlices: 1, cancelled: false };
    }

    const bucketCount = Math.max(1, Number(meta.buckets ?? meta.shards ?? 16));
    const prefix = meta.prefix ?? `${extragalKey}_ra_`;
    const dirPath = meta.path.replace(/^\/+|\/+$/g, "");
    const bucketIds = selectDistributedBuckets(
      computeOverlappingRaBuckets(
        params.raDeg,
        params.decDeg,
        params.radiusDeg,
        bucketCount,
      ),
      params.radiusDeg,
      targetCap,
    );
    const totalSlices = Math.max(1, bucketIds.length);
    let slicesCompleted = 0;
    const isComplete = Boolean(meta.complete);
    const shardTimeoutMs = Math.min(Math.max(timeoutMs, 45_000), 120_000);
    const tag =
      typeof meta.stripsDone === "number" && typeof meta.stripsTotal === "number"
        ? `oktail-mirror (${meta.stripsDone}/${meta.stripsTotal})`
        : "oktail-mirror";

    for (let i = 0; i < bucketIds.length; i += 1) {
      if (signal?.aborted) {
        return { loadedObjects, slicesCompleted, totalSlices, cancelled: true };
      }
      const remaining = Math.max(0, targetCap - loadedObjects);
      if (remaining <= 0) {
        slicesCompleted = totalSlices;
        break;
      }
      const remainingShards = Math.max(1, bucketIds.length - i);
      const perShardCap = Math.max(1, Math.ceil(remaining / remainingShards));
      const shardName = `${prefix}${String(bucketIds[i]).padStart(3, "0")}.csv.gz`;
      handlers.onProgress?.({
        sliceIndex: i + 1,
        totalSlices,
        loadedObjects,
        targetObjects: params.limit,
        phase: "fetching",
        mirror: tag,
      });
      const shardRes = await fetchBytes(
        `${base}/${dirPath}/${shardName}`,
        shardTimeoutMs,
        true,
        !isComplete,
      );
      if (shardRes && shardRes.ok) {
        try {
          const text = await decodeMaybeGzipBytes(new Uint8Array(await shardRes.arrayBuffer()));
          const filtered = filterExtragalacticCsv(text, params, perShardCap);
          if (filtered.count > 0) {
            loadedObjects = await handlers.onSliceCsv(filtered.csv, isFirstLoaded, mergeMode);
            isFirstLoaded = false;
          }
        } catch (err) {
          console.warn("[onlineCatalogs] oktail-mirror shard decode skipped", { shardName, err });
        }
      }
      slicesCompleted += 1;
    }

    if (loadedObjects === 0) {
      throw new OnlineCatalogError("error.online.empty_result");
    }
    handlers.onProgress?.({
      sliceIndex: totalSlices,
      totalSlices,
      loadedObjects,
      targetObjects: params.limit,
      phase: "done",
      mirror: "oktail-mirror",
    });
    return { loadedObjects, slicesCompleted, totalSlices, cancelled: false };
  }

  // Gaia DR3: inspect manifest.json first so `auto` only switches when all partitions are mirrored.
  const manRes = await fetchBytes(`${base}/manifest.json`, Math.min(timeoutMs, 8_000), false, true);
  if (!manRes || !manRes.ok) {
    if (explicit) throw new OnlineCatalogError("error.online.http", { status: manRes?.status ?? 0 });
    return null;
  }
  const manifest = (await manRes.json().catch(() => null)) as OktailManifest | null;
  const gaiaMeta = manifest?.datasets?.gaia_dr3;
  if (!gaiaMeta || !gaiaMeta.partitionsDone) {
    if (explicit) throw new OnlineCatalogError("error.online.empty_result");
    return null;
  }
  const isComplete =
    typeof gaiaMeta.partitionsTotal === "number" &&
    gaiaMeta.partitionsTotal > 0 &&
    gaiaMeta.partitionsDone >= gaiaMeta.partitionsTotal;
  if (!explicit && !isComplete) {
    return null;
  }

  const targetCap = mergeMode ? initialLoaded + params.limit : params.limit;
  const bucketMatch = gaiaMeta.profile?.match(/buckets=(\d+)/);
  const bucketCount = bucketMatch ? Math.max(1, Number(bucketMatch[1])) : 64;
  const bucketIds = selectDistributedBuckets(
    computeOverlappingRaBuckets(
      params.raDeg,
      params.decDeg,
      params.radiusDeg,
      bucketCount,
    ),
    params.radiusDeg,
    targetCap,
  );
  const totalSlices = Math.max(1, bucketIds.length);
  const shardTimeoutMs = Math.min(Math.max(timeoutMs, 45_000), 120_000);
  let slicesCompleted = 0;

  for (let i = 0; i < bucketIds.length; i += 1) {
    if (signal?.aborted) {
      return { loadedObjects, slicesCompleted, totalSlices, cancelled: true };
    }
    const remaining = Math.max(0, targetCap - loadedObjects);
    if (remaining <= 0) {
      slicesCompleted = totalSlices;
      break;
    }
    const remainingShards = Math.max(1, bucketIds.length - i);
    const perShardCap = Math.max(1, Math.ceil(remaining / remainingShards));
    const bId = bucketIds[i];
    const shardName = `gaia_ra_${String(bId).padStart(3, "0")}.csv.gz`;
    handlers.onProgress?.({
      sliceIndex: i + 1,
      totalSlices,
      loadedObjects,
      targetObjects: params.limit,
      phase: "fetching",
      mirror: `oktail-mirror (${gaiaMeta.partitionsDone}/${gaiaMeta.partitionsTotal ?? "?"})`,
    });
    const shardRes = await fetchBytes(
      `${base}/gaia_dr3/${shardName}`,
      shardTimeoutMs,
      true,
      !isComplete,
    );
    if (shardRes && shardRes.ok) {
      try {
        const text = await decodeMaybeGzipBytes(new Uint8Array(await shardRes.arrayBuffer()));
        const filtered = filterStellarCsv(text, params, perShardCap);
        if (filtered.count > 0) {
          loadedObjects = await handlers.onSliceCsv(filtered.csv, isFirstLoaded, mergeMode);
          isFirstLoaded = false;
        }
      } catch (err) {
        console.warn("[onlineCatalogs] oktail-mirror shard decode skipped", { shardName, err });
      }
    }
    slicesCompleted += 1;
  }

  if (loadedObjects === 0) {
    throw new OnlineCatalogError("error.online.empty_result");
  }
  handlers.onProgress?.({
    sliceIndex: totalSlices,
    totalSlices,
    loadedObjects,
    targetObjects: params.limit,
    phase: "done",
    mirror: "oktail-mirror",
  });
  return { loadedObjects, slicesCompleted, totalSlices, cancelled: false };
}

/**
 * Executes an asynchronous chunked catalog import with adaptive slice bisection (zero dropped
 * objects when any coarse slice saturates `sliceSize`), inter-slice breathing delay, automatic retry
 * on 429/502/503/504, timeout, live progress notifications, partial-result preservation, and abort.
 */
export async function fetchOnlineCatalogChunked(
  raw: OnlineQueryParams,
  handlers: {
    onSliceCsv: (csv: string, isFirstSlice: boolean, dedup?: boolean) => number | Promise<number>;
    onProgress?: (event: ChunkProgressEvent) => void;
  },
  signal?: AbortSignal,
  options?: {
    startSliceIndex?: number;
    initialLoadedObjects?: number;
    mergeExisting?: boolean;
  },
): Promise<ChunkFetchResult> {
  const params = normalizeParams(raw);
  const strategy = resolveStrategy(params);
  const baseTotalSlices = Math.max(1, Math.ceil(params.limit / params.sliceSize));
  const initialRanges = buildInitialSliceRanges(params, baseTotalSlices, strategy);
  const timeoutMs = params.timeoutSec * MS_PER_SEC;

  const startIndex = Math.max(0, Math.min(baseTotalSlices, Math.round(options?.startSliceIndex ?? 0)));
  const mergeMode = Boolean(options?.mergeExisting || startIndex > 0);
  let loadedObjects = Math.max(0, Math.round(options?.initialLoadedObjects ?? 0));

  if (
    startIndex === 0 &&
    (isStellarSource(params.source) ||
      ((params.mirror ?? "auto").trim() === "oktail-mirror" && hasOktailMirrorSource(params.source)))
  ) {
    try {
      const oktailResult = await tryFetchOktailStaticMirror(
        params,
        handlers,
        mergeMode,
        loadedObjects,
        timeoutMs,
        signal,
      );
      if (oktailResult) {
        return oktailResult;
      }
    } catch (err) {
      if (signal?.aborted || (err instanceof DOMException && err.name === "AbortError")) {
        return {
          loadedObjects,
          slicesCompleted: 0,
          totalSlices: 1,
          cancelled: true,
        };
      }
      if ((params.mirror ?? "auto").trim() === "oktail-mirror") {
        throw err;
      }
      console.warn("[onlineCatalogs] oktail-mirror unavailable, falling back to TAP/VizieR", err);
    }
  }
  let slicesCompleted = startIndex;
  let dynamicTotalSlices = baseTotalSlices;
  let isFirstLoaded = !mergeMode;

  const waitBetweenRequests = async (sliceIdxForProgress: number): Promise<boolean> => {
    if (params.delayMs <= 0) {
      return true;
    }
    handlers.onProgress?.({
      sliceIndex: sliceIdxForProgress,
      totalSlices: dynamicTotalSlices,
      loadedObjects,
      targetObjects: params.limit,
      phase: "waiting",
    });
    try {
      await sleepAbortable(params.delayMs, signal);
      return true;
    } catch {
      handlers.onProgress?.({
        sliceIndex: sliceIdxForProgress,
        totalSlices: dynamicTotalSlices,
        loadedObjects,
        targetObjects: params.limit,
        phase: "cancelled",
      });
      return false;
    }
  };

  // Stack processed LIFO so sub-slices execute in contiguous ascending domain order.
  const stack: SliceRange[] = initialRanges.slice(startIndex).reverse();
  let nextCoarseSliceIndex = startIndex;

  while (stack.length > 0) {
    if (signal?.aborted) {
      handlers.onProgress?.({
        sliceIndex: slicesCompleted,
        totalSlices: dynamicTotalSlices,
        loadedObjects,
        targetObjects: params.limit,
        phase: "cancelled",
      });
      return {
        loadedObjects,
        slicesCompleted,
        totalSlices: dynamicTotalSlices,
        nextCoarseSliceIndex,
        cancelled: true,
      };
    }

    const remaining = params.limit - loadedObjects;
    if (remaining <= 0) {
      slicesCompleted = dynamicTotalSlices;
      nextCoarseSliceIndex = baseTotalSlices;
      break;
    }

    const range = stack.pop()!;
    const sliceLimit = Math.min(params.sliceSize, remaining);
    const displaySliceIndex = Math.min(dynamicTotalSlices, slicesCompleted + 1);
    const spec = buildRangeSliceSpec(params, range, slicesCompleted, dynamicTotalSlices, sliceLimit);

    handlers.onProgress?.({
      sliceIndex: displaySliceIndex,
      totalSlices: dynamicTotalSlices,
      loadedObjects,
      targetObjects: params.limit,
      phase: "fetching",
    });

    let saturatedSplit = false;
    try {
      const stellarMirrors = isStellarSource(params.source)
        ? buildStellarMirrorCandidates(params, range, sliceLimit, spec.url)
        : undefined;
      const csv = await fetchSliceCsvWithRetry(
        spec,
        timeoutMs,
        params.delayMs,
        signal,
        stellarMirrors,
        isStellarSource(params.source) ? params.source : undefined,
        (mirrorLabel) => {
          handlers.onProgress?.({
            sliceIndex: displaySliceIndex,
            totalSlices: dynamicTotalSlices,
            loadedObjects,
            targetObjects: params.limit,
            phase: "fetching",
            mirror: mirrorLabel,
          });
        },
      );
      const rowCount = countCsvDataRows(csv);
      // If the query hit the full sliceSize cap and the range can still be split, discard this
      // truncated sample and bisect the interval so no objects in dense shells are skipped.
      // Stellar surveys (Gaia DR3 / Hipparcos) can hold millions of stars per shell, so accept
      // disjoint slices immediately instead of discarding everything at 0 loaded objects.
      const allowSaturatedSplit = !isStellarSource(params.source);
      if (
        allowSaturatedSplit &&
        rowCount >= sliceLimit &&
        sliceLimit >= params.sliceSize &&
        canSplitSliceRange(range)
      ) {
        const [left, right] = splitSliceRange(range);
        stack.push(right, left);
        dynamicTotalSlices += 1;
        saturatedSplit = true;
      } else {
        if (rowCount > 0) {
          loadedObjects = await handlers.onSliceCsv(csv, isFirstLoaded, mergeMode);
          isFirstLoaded = false;
        }
        slicesCompleted += 1;
        if (
          typeof range.coarseIdx === "number" &&
          !stack.some((pending) => pending.coarseIdx === range.coarseIdx)
        ) {
          nextCoarseSliceIndex = Math.max(nextCoarseSliceIndex, range.coarseIdx + 1);
        }
      }
    } catch (err) {
      if (
        signal?.aborted ||
        (err instanceof DOMException && err.name === "AbortError")
      ) {
        handlers.onProgress?.({
          sliceIndex: displaySliceIndex,
          totalSlices: dynamicTotalSlices,
          loadedObjects,
          targetObjects: params.limit,
          phase: "cancelled",
        });
        return {
          loadedObjects,
          slicesCompleted,
          totalSlices: dynamicTotalSlices,
          nextCoarseSliceIndex,
          cancelled: true,
        };
      }
      // Preserve partial objects already loaded in WASM rather than throwing them away on 503.
      if (loadedObjects > 0 && err instanceof OnlineCatalogError) {
        return {
          loadedObjects,
          slicesCompleted,
          totalSlices: dynamicTotalSlices,
          nextCoarseSliceIndex,
          cancelled: false,
          partialErrorKey: err.key,
          partialErrorParams: err.params,
        };
      }
      throw err;
    }

    if ((stack.length > 0 && (saturatedSplit || loadedObjects < params.limit))) {
      const ok = await waitBetweenRequests(saturatedSplit ? slicesCompleted : slicesCompleted);
      if (!ok) {
        return {
          loadedObjects,
          slicesCompleted,
          totalSlices: dynamicTotalSlices,
          nextCoarseSliceIndex,
          cancelled: true,
        };
      }
    }
  }

  if (loadedObjects === 0) {
    throw new OnlineCatalogError("error.online.empty_result");
  }

  handlers.onProgress?.({
    sliceIndex: dynamicTotalSlices,
    totalSlices: dynamicTotalSlices,
    loadedObjects,
    targetObjects: params.limit,
    phase: "done",
  });

  return {
    loadedObjects,
    slicesCompleted,
    totalSlices: dynamicTotalSlices,
    nextCoarseSliceIndex: baseTotalSlices,
    cancelled: false,
  };
}
