/**
 * Account-free online astronomical catalog query builders and TAP/SkyServer fetchers.
 *
 * - **SDSS DR17 SkyServer** (`skyserver.sdss.org`): direct browser CORS (`*`), no account required.
 * - **ESA Gaia DR3 Archive** (`gea.esac.esa.int`): anonymous IVOA TAP endpoint routed via Vite dev
 *   proxy (`/api/tap-proxy/gaia`) to bypass missing browser CORS headers during local development.
 */

export type OnlineSourceId = "sdss_qso" | "sdss_galaxy" | "gaia_qso";

export interface OnlineSourceMeta {
  id: OnlineSourceId;
  labelKey: string;
  requiresDevProxy: boolean;
}

export const ONLINE_CATALOG_SOURCES: readonly OnlineSourceMeta[] = [
  { id: "sdss_qso", labelKey: "ui.online.source.sdss_qso", requiresDevProxy: false },
  { id: "sdss_galaxy", labelKey: "ui.online.source.sdss_galaxy", requiresDevProxy: false },
  { id: "gaia_qso", labelKey: "ui.online.source.gaia_qso", requiresDevProxy: true },
];

export interface OnlineQueryParams {
  source: OnlineSourceId;
  raDeg: number;
  decDeg: number;
  radiusDeg: number;
  zMin: number;
  zMax: number;
  limit: number;
}

export const DEFAULT_ONLINE_QUERY_PARAMS: OnlineQueryParams = {
  source: "sdss_qso",
  raDeg: 180,
  decDeg: 0,
  radiusDeg: 30,
  zMin: 0.1,
  zMax: 3.5,
  limit: 2000,
};

export interface OnlineQuerySpec {
  url: string;
  sql: string;
  format: "csv";
  requiresDevProxy: boolean;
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
const GAIA_PROXY_ENDPOINT = "/api/tap-proxy/gaia";
const MAX_LIMIT = 20000;
const FULL_SKY_RADIUS_DEG = 180;
const ARCMIN_PER_DEG = 60;

/** Validates user query parameters and generates a normalized SQL/ADQL query URL. */
export function buildOnlineQuerySpec(raw: OnlineQueryParams): OnlineQuerySpec {
  const { source, raDeg, decDeg, radiusDeg, zMin, zMax, limit } = raw;
  if (
    !Number.isFinite(raDeg) ||
    !Number.isFinite(decDeg) ||
    !Number.isFinite(radiusDeg) ||
    !Number.isFinite(zMin) ||
    !Number.isFinite(zMax) ||
    !Number.isFinite(limit) ||
    decDeg < -90 ||
    decDeg > 90 ||
    radiusDeg <= 0 ||
    radiusDeg > FULL_SKY_RADIUS_DEG ||
    zMin < 0 ||
    zMax <= zMin ||
    limit < 1
  ) {
    throw new OnlineCatalogError("error.online.invalid_params");
  }

  const normRa = ((raDeg % 360) + 360) % 360;
  const clampedLimit = Math.min(MAX_LIMIT, Math.max(1, Math.round(limit)));
  const raStr = normRa.toFixed(5);
  const decStr = decDeg.toFixed(5);
  const zMinStr = zMin.toFixed(4);
  const zMaxStr = zMax.toFixed(4);

  if (source === "sdss_qso" || source === "sdss_galaxy") {
    const objClass = source === "sdss_qso" ? "QSO" : "GALAXY";
    const radiusArcmin = (radiusDeg * ARCMIN_PER_DEG).toFixed(3);
    const coneClause =
      radiusDeg < FULL_SKY_RADIUS_DEG
        ? ` AND dbo.fDistanceArcMinEq(${raStr}, ${decStr}, ra, dec) <= ${radiusArcmin}`
        : "";
    const sql =
      `SELECT TOP ${clampedLimit} specObjID AS objid, ra, dec, z FROM SpecObj ` +
      `WHERE class = '${objClass}' AND zWarning = 0 AND z BETWEEN ${zMinStr} AND ${zMaxStr}${coneClause}`;
    return {
      url: `${SDSS_ENDPOINT}?format=csv&cmd=${encodeURIComponent(sql)}`,
      sql,
      format: "csv",
      requiresDevProxy: false,
    };
  }

  const radiusStr = radiusDeg.toFixed(4);
  const coneClause =
    radiusDeg < FULL_SKY_RADIUS_DEG
      ? ` AND CONTAINS(POINT('ICRS', g.ra, g.dec), CIRCLE('ICRS', ${raStr}, ${decStr}, ${radiusStr})) = 1`
      : "";
  const sql =
    `SELECT TOP ${clampedLimit} g.source_id, g.ra, g.dec, q.redshift_qsoc AS z, g.phot_g_mean_mag AS mag ` +
    `FROM gaiadr3.qso_candidates AS q JOIN gaiadr3.gaia_source AS g ON q.source_id = g.source_id ` +
    `WHERE q.redshift_qsoc BETWEEN ${zMinStr} AND ${zMaxStr}${coneClause}`;
  return {
    url: `${GAIA_PROXY_ENDPOINT}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY=${encodeURIComponent(sql)}`,
    sql,
    format: "csv",
    requiresDevProxy: true,
  };
}

/** Counts actual non-comment, non-header CSV data rows returned by an online endpoint. */
function hasCsvDataRows(csv: string): boolean {
  let seenHeader = false;
  for (const rawLine of csv.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) {
      continue;
    }
    if (!seenHeader) {
      seenHeader = true;
      continue;
    }
    return true;
  }
  return false;
}

/** Executes a live catalog query against the configured astronomical service and returns CSV text. */
export async function fetchOnlineCatalogCsv(params: OnlineQueryParams): Promise<string> {
  const spec = buildOnlineQuerySpec(params);
  let res: Response;
  try {
    res = await fetch(spec.url);
  } catch {
    throw new OnlineCatalogError(
      spec.requiresDevProxy ? "error.online.proxy_unavailable" : "error.online.network",
    );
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
  if (!hasCsvDataRows(body)) {
    throw new OnlineCatalogError("error.online.empty_result");
  }
  return body;
}
