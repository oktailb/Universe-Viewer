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
  | "gaia_qso";
export type SliceStrategy = "auto" | "sky" | "redshift";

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
}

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
}

export interface ChunkFetchResult {
  loadedObjects: number;
  slicesCompleted: number;
  totalSlices: number;
  cancelled: boolean;
  partialErrorKey?: string;
  partialErrorParams?: Record<string, string | number>;
}

export interface OnlineSyncState {
  version: 1;
  params: Required<OnlineQueryParams>;
  completedSlices: number;
  totalSlices: number;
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
      return {
        version: 1,
        params: normParams,
        completedSlices,
        totalSlices,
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
const GAIA_PROXY_ENDPOINT = "/api/tap-proxy/gaia";
const DATALAB_PROXY_ENDPOINT = "/api/tap-proxy/datalab";
const SIMBAD_PROXY_ENDPOINT = "/api/tap-proxy/simbad";
const SPEED_OF_LIGHT_KM_S = "299792.458";

type VizierSourceId =
  | "milliquas_qso"
  | "glade_plus"
  | "twomrs_galaxy"
  | "sixdfgs_galaxy"
  | "twodfgrs_galaxy";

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
};
const FULL_SKY_RADIUS_DEG = 180;
const ARCMIN_PER_DEG = 60;
const MS_PER_SEC = 1000;
const MAX_DELAY_MS = 10_000;
const MIN_TIMEOUT_SEC = 5;
const MAX_TIMEOUT_SEC = 120;
const MAX_SLICE_RETRIES = 2;
const MIN_RETRY_BACKOFF_MS = 800;
const RETRYABLE_HTTP_STATUS = new Set([429, 502, 503, 504]);
// Upper inclusive bound of Gaia DR3 HEALPix-encoded 64-bit `source_id` space (12 base faces * 2^59).
const GAIA_MAX_SOURCE_ID = 6_917_529_027_641_081_856n;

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
    normalized.timeoutSec < MIN_TIMEOUT_SEC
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

function buildSingleSliceSpec(
  params: Required<OnlineQueryParams>,
  sliceIndex: number,
  totalSlices: number,
  topLimit: number,
  strategy: Exclude<SliceStrategy, "auto">,
): OnlineQuerySpec {
  const normRa = ((params.raDeg % 360) + 360) % 360;
  const raStr = normRa.toFixed(5);
  const decStr = params.decDeg.toFixed(5);
  const isFinal = sliceIndex === totalSlices - 1;

  let zLo = params.zMin;
  let zHi = params.zMax;
  let extraSql = "";
  let useHalfOpenZ = false;

  if (totalSlices > 1 && strategy === "redshift") {
    const dz = (params.zMax - params.zMin) / totalSlices;
    zLo = params.zMin + dz * sliceIndex;
    zHi = isFinal ? params.zMax : params.zMin + dz * (sliceIndex + 1);
    useHalfOpenZ = !isFinal;
  } else if (totalSlices > 1 && strategy === "sky") {
    if (params.source === "gaia_qso") {
      const step = GAIA_MAX_SOURCE_ID / BigInt(totalSlices);
      const idStart = step * BigInt(sliceIndex);
      const idEnd = isFinal ? GAIA_MAX_SOURCE_ID : step * BigInt(sliceIndex + 1);
      extraSql = isFinal
        ? ` AND q.source_id BETWEEN ${idStart} AND ${idEnd}`
        : ` AND q.source_id >= ${idStart} AND q.source_id < ${idEnd}`;
    } else if (params.source in ADQL_TABLE_SPECS) {
      const raCol = ADQL_TABLE_SPECS[params.source as VizierSourceId | ProxyTapSourceId].raCol;
      const raStep = 360 / totalSlices;
      const raStart = (raStep * sliceIndex).toFixed(5);
      const raEnd = (isFinal ? 360 : raStep * (sliceIndex + 1)).toFixed(5);
      extraSql = isFinal
        ? ` AND ${raCol} >= ${raStart} AND ${raCol} <= ${raEnd}`
        : ` AND ${raCol} >= ${raStart} AND ${raCol} < ${raEnd}`;
    } else {
      const raStep = 360 / totalSlices;
      const raStart = (raStep * sliceIndex).toFixed(5);
      const raEnd = (isFinal ? 360 : raStep * (sliceIndex + 1)).toFixed(5);
      extraSql = isFinal
        ? ` AND ra >= ${raStart} AND ra <= ${raEnd}`
        : ` AND ra >= ${raStart} AND ra < ${raEnd}`;
    }
  }

  const zLoStr = zLo.toFixed(5);
  const zHiStr = zHi.toFixed(5);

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
    const zClause = useHalfOpenZ
      ? `${spec.zExpr} >= ${zLoStr} AND ${spec.zExpr} < ${zHiStr}`
      : `${spec.zExpr} BETWEEN ${zLoStr} AND ${zHiStr}`;
    const sql =
      `SELECT TOP ${topLimit} ${spec.selectCols} FROM ${spec.table} ` +
      `WHERE ${spec.zExpr} IS NOT NULL AND ${zClause}${spec.extraWhere}${coneClause}${extraSql}`;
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

/** Validates parameters and builds a single representative SQL/ADQL query specification. */
export function buildOnlineQuerySpec(raw: OnlineQueryParams): OnlineQuerySpec {
  const params = normalizeParams(raw);
  const top = Math.min(params.limit, params.sliceSize);
  const strategy = resolveStrategy(params);
  return buildSingleSliceSpec(params, 0, 1, top, strategy);
}

/** Plans an ordered sequence of independent slice queries covering the requested catalog domain. */
export function buildOnlineQueryPlan(raw: OnlineQueryParams): OnlineQuerySpec[] {
  const params = normalizeParams(raw);
  const strategy = resolveStrategy(params);
  const totalSlices = Math.max(1, Math.ceil(params.limit / params.sliceSize));
  const plan: OnlineQuerySpec[] = [];
  for (let i = 0; i < totalSlices; i += 1) {
    const remainingNominal = params.limit - i * params.sliceSize;
    const topLimit = Math.min(params.sliceSize, Math.max(1, remainingNominal));
    plan.push(buildSingleSliceSpec(params, i, totalSlices, topLimit, strategy));
  }
  return plan;
}

/** Counts actual non-comment, non-header CSV data rows returned by an online endpoint. */
function countCsvDataRows(csv: string): number {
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

async function fetchSliceCsv(
  spec: OnlineQuerySpec,
  timeoutMs: number,
  userSignal?: AbortSignal,
): Promise<string> {
  const { signal, isTimedOut, cleanup } = createSliceSignal(timeoutMs, userSignal);
  let res: Response;
  try {
    res = await fetch(spec.url, { signal });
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

  if (!res.ok) {
    if (spec.requiresDevProxy && (res.status === 404 || res.status === 405)) {
      throw new OnlineCatalogError("error.online.proxy_unavailable");
    }
    throw new OnlineCatalogError("error.online.http", { status: res.status });
  }

  const body = await res.text();
  const trimmed = body.trimStart();
  if (trimmed.startsWith("<!") || trimmed.startsWith("<html") || trimmed.startsWith("<VOTABLE")) {
    throw new OnlineCatalogError(
      spec.requiresDevProxy && !trimmed.startsWith("<VOTABLE")
        ? "error.online.proxy_unavailable"
        : "error.online.http",
      { status: res.status },
    );
  }
  return body;
}

async function fetchSliceCsvWithRetry(
  spec: OnlineQuerySpec,
  timeoutMs: number,
  delayMs: number,
  userSignal?: AbortSignal,
): Promise<string> {
  for (let attempt = 0; attempt <= MAX_SLICE_RETRIES; attempt += 1) {
    try {
      return await fetchSliceCsv(spec, timeoutMs, userSignal);
    } catch (err) {
      if (userSignal?.aborted || (err instanceof DOMException && err.name === "AbortError")) {
        throw err;
      }
      const isRetryable =
        err instanceof OnlineCatalogError &&
        (err.key === "error.online.timeout" ||
          (err.key === "error.online.http" &&
            typeof err.params?.status === "number" &&
            RETRYABLE_HTTP_STATUS.has(err.params.status)));
      if (!isRetryable || attempt >= MAX_SLICE_RETRIES) {
        throw err;
      }
      const waitMs = Math.max(MIN_RETRY_BACKOFF_MS, delayMs * (attempt + 1));
      await sleepAbortable(waitMs, userSignal);
    }
  }
  throw new OnlineCatalogError("error.online.network");
}

/**
 * Executes an asynchronous chunked catalog import with configurable slice limits,
 * inter-slice breathing delay, automatic retry on 429/502/503/504, timeout,
 * live progress notifications, partial-result preservation, and abort support.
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
  const totalSlices = Math.max(1, Math.ceil(params.limit / params.sliceSize));
  const timeoutMs = params.timeoutSec * MS_PER_SEC;

  const startIndex = Math.max(0, Math.min(totalSlices, Math.round(options?.startSliceIndex ?? 0)));
  const mergeMode = Boolean(options?.mergeExisting || startIndex > 0);
  let loadedObjects = Math.max(0, Math.round(options?.initialLoadedObjects ?? 0));
  let slicesCompleted = startIndex;
  let isFirstLoaded = !mergeMode;

  for (let i = startIndex; i < totalSlices; i += 1) {
    if (signal?.aborted) {
      handlers.onProgress?.({
        sliceIndex: i,
        totalSlices,
        loadedObjects,
        targetObjects: params.limit,
        phase: "cancelled",
      });
      return { loadedObjects, slicesCompleted, totalSlices, cancelled: true };
    }

    const remaining = params.limit - loadedObjects;
    if (remaining <= 0) {
      slicesCompleted = totalSlices;
      break;
    }

    const sliceLimit = Math.min(params.sliceSize, remaining);
    const spec = buildSingleSliceSpec(params, i, totalSlices, sliceLimit, strategy);

    handlers.onProgress?.({
      sliceIndex: i + 1,
      totalSlices,
      loadedObjects,
      targetObjects: params.limit,
      phase: "fetching",
    });

    try {
      const csv = await fetchSliceCsvWithRetry(spec, timeoutMs, params.delayMs, signal);
      const rowCount = countCsvDataRows(csv);
      if (rowCount > 0) {
        loadedObjects = await handlers.onSliceCsv(csv, isFirstLoaded, mergeMode);
        isFirstLoaded = false;
      }
      slicesCompleted = i + 1;
    } catch (err) {
      if (
        signal?.aborted ||
        (err instanceof DOMException && err.name === "AbortError")
      ) {
        handlers.onProgress?.({
          sliceIndex: i + 1,
          totalSlices,
          loadedObjects,
          targetObjects: params.limit,
          phase: "cancelled",
        });
        return { loadedObjects, slicesCompleted, totalSlices, cancelled: true };
      }
      // Preserve partial objects already loaded in WASM rather than throwing them away on 503.
      if (loadedObjects > 0 && err instanceof OnlineCatalogError) {
        return {
          loadedObjects,
          slicesCompleted,
          totalSlices,
          cancelled: false,
          partialErrorKey: err.key,
          partialErrorParams: err.params,
        };
      }
      throw err;
    }

    if (i + 1 < totalSlices && loadedObjects < params.limit && params.delayMs > 0) {
      handlers.onProgress?.({
        sliceIndex: i + 1,
        totalSlices,
        loadedObjects,
        targetObjects: params.limit,
        phase: "waiting",
      });
      try {
        await sleepAbortable(params.delayMs, signal);
      } catch {
        handlers.onProgress?.({
          sliceIndex: i + 1,
          totalSlices,
          loadedObjects,
          targetObjects: params.limit,
          phase: "cancelled",
        });
        return { loadedObjects, slicesCompleted, totalSlices, cancelled: true };
      }
    }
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
  });

  return {
    loadedObjects,
    slicesCompleted,
    totalSlices,
    cancelled: false,
  };
}
