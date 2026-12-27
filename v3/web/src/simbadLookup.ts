/**
 * On-demand CDS SIMBAD TAP resolver for hover tooltips with memory + `localStorage` caching,
 * strict ADQL identifier validation, timeout/abort handling, and unreachable-server cooldown.
 */

export interface SimbadObjectInfo {
  /** Preferred common proper name (`NAME ...` alias stripped of prefix), if SIMBAD lists one. */
  commonName: string | null;
  /** Canonical SIMBAD `main_id` (e.g. `"* alf Ori"`, `"M  51"`, `"Sgr A*"`). */
  mainId: string;
  /** Measured MK spectral type (`sp_type`), when available. */
  spectralType: string | null;
  /** SIMBAD object classification code (`otype`, e.g. `"*"`, `"RG*"`, `"QSO"`, `"AGN"`). */
  objectType: string | null;
  source: "simbad";
}

export interface SimbadLookupTarget {
  id?: string | null;
  raDeg?: number;
  decDeg?: number;
}

const SIMBAD_PROXY_ENDPOINT = "/api/tap-proxy/simbad";
const SIMBAD_HTTPS_ENDPOINT = "https://simbad.cds.unistra.fr/simbad/sim-tap/sync";
const SIMBAD_CACHE_KEY = "uv3.simbadCache.v1";
const MAX_CACHE_ENTRIES = 500;
const DEFAULT_TIMEOUT_MS = 4_000;
const UNREACHABLE_COOLDOWN_MS = 60_000;
const CONE_RADIUS_DEG = 0.0028; // ~10 arcsec fallback cone for objects without usable ID.
const SAFE_IDENT_RE = /^[A-Za-z0-9 +\-_.*/[\]]{1,64}$/;

export type SimbadLookupStatus = "idle" | "ok" | "offline";

const memoryCache = new Map<string, SimbadObjectInfo | null>();
let cacheLoaded = false;
let cooldownUntilMs = 0;
let lastStatus: SimbadLookupStatus = "idle";

/** Reports whether CDS SIMBAD TAP is idle, reachable, or currently in unreachable cooldown. */
export function getSimbadStatus(): SimbadLookupStatus {
  if (Date.now() < cooldownUntilMs) {
    return "offline";
  }
  return lastStatus;
}

function isViteDevEnv(): boolean {
  return (
    typeof import.meta !== "undefined" &&
    Boolean((import.meta as ImportMeta & { env?: { DEV?: boolean } }).env?.DEV)
  );
}

function loadPersistentCache(): void {
  if (cacheLoaded) return;
  cacheLoaded = true;
  try {
    if (typeof window === "undefined" || !window.localStorage) return;
    const raw = window.localStorage.getItem(SIMBAD_CACHE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw) as Record<string, SimbadObjectInfo | null>;
    if (!parsed || typeof parsed !== "object") return;
    for (const [k, v] of Object.entries(parsed)) {
      if (v === null) continue;
      if (v && typeof v === "object" && typeof v.mainId === "string") {
        memoryCache.set(k, v);
      }
    }
  } catch {
    // Ignore storage access or parse failures in restricted contexts.
  }
}

function persistCache(): void {
  try {
    if (typeof window === "undefined" || !window.localStorage) return;
    const entries: Record<string, SimbadObjectInfo> = {};
    const pairs = Array.from(memoryCache.entries()).filter(
      (entry): entry is [string, SimbadObjectInfo] => entry[1] !== null,
    );
    for (const [k, v] of pairs.slice(-MAX_CACHE_ENTRIES)) {
      entries[k] = v;
    }
    window.localStorage.setItem(SIMBAD_CACHE_KEY, JSON.stringify(entries));
  } catch {
    // Ignore storage quota errors in restricted contexts.
  }
}

function normalizeSimbadIdentifier(rawId: string | null | undefined): string | null {
  if (!rawId) return null;
  const trimmed = rawId.trim().replace(/\s+/g, " ");
  if (!trimmed || !SAFE_IDENT_RE.test(trimmed)) return null;

  // Bare 1..6 digit numeric ID -> Hipparcos convention (`HIP N`).
  if (/^\d{1,6}$/.test(trimmed)) {
    return `HIP ${trimmed}`;
  }
  const hipPrefix = trimmed.match(/^HIP\s*(\d{1,6})$/i);
  if (hipPrefix) {
    return `HIP ${hipPrefix[1]}`;
  }
  // Long numeric ID (>= 15 digits) -> Gaia DR3 source_id.
  if (/^\d{15,20}$/.test(trimmed)) {
    return `Gaia DR3 ${trimmed}`;
  }
  const messier = trimmed.match(/^M\s*(\d{1,3})$/i);
  if (messier) {
    return `M ${messier[1]}`;
  }
  if (/^(?:NGC|IC|HD|HR|BD|TYC|2MASS|SDSS|QSO|PG|3C|Gaia DR3)\b/i.test(trimmed)) {
    return trimmed;
  }
  return null;
}

/**
 * Builds an ADQL SIMBAD TAP URL for either an exact identifier match (preferred) or a tight
 * ~10" cone search fallback around `(raDeg, decDeg)`. Returns `null` if neither is usable.
 */
export function buildSimbadQueryUrl(
  target: SimbadLookupTarget,
  isDev = isViteDevEnv(),
): { key: string; url: string } | null {
  const endpoint = isDev ? SIMBAD_PROXY_ENDPOINT : SIMBAD_HTTPS_ENDPOINT;
  const ident = normalizeSimbadIdentifier(target.id);
  if (ident) {
    const escaped = ident.replaceAll("'", "''");
    const sql =
      `SELECT TOP 25 b.main_id, b.sp_type, b.otype, i.id AS alias ` +
      `FROM basic AS b JOIN ident AS i ON b.oid = i.oidref ` +
      `WHERE b.oid IN (SELECT oidref FROM ident WHERE id = '${escaped}')`;
    return {
      key: `id:${ident}`,
      url: `${endpoint}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY=${encodeURIComponent(sql)}`,
    };
  }
  if (
    typeof target.raDeg === "number" &&
    Number.isFinite(target.raDeg) &&
    typeof target.decDeg === "number" &&
    Number.isFinite(target.decDeg)
  ) {
    const normRa = ((target.raDeg % 360) + 360) % 360;
    const dec = Math.max(-90, Math.min(90, target.decDeg));
    const sql =
      `SELECT TOP 25 b.main_id, b.sp_type, b.otype, i.id AS alias ` +
      `FROM basic AS b LEFT JOIN ident AS i ON b.oid = i.oidref ` +
      `WHERE CONTAINS(POINT('ICRS', b.ra, b.dec), CIRCLE('ICRS', ${normRa.toFixed(5)}, ${dec.toFixed(5)}, ${CONE_RADIUS_DEG})) = 1`;
    return {
      key: `pos:${normRa.toFixed(3)},${dec.toFixed(3)}`,
      url: `${endpoint}?REQUEST=doQuery&LANG=ADQL&FORMAT=csv&QUERY=${encodeURIComponent(sql)}`,
    };
  }
  return null;
}

function splitCsvLine(line: string): string[] {
  const cells: string[] = [];
  let cur = "";
  let inQuotes = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (inQuotes) {
      if (ch === '"' && line[i + 1] === '"') {
        cur += '"';
        i += 1;
      } else if (ch === '"') {
        inQuotes = false;
      } else {
        cur += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === ",") {
      cells.push(cur.trim());
      cur = "";
    } else {
      cur += ch;
    }
  }
  cells.push(cur.trim());
  return cells;
}

/** Parses a SIMBAD TAP CSV response, preferring `NAME ...` aliases over `main_id`. */
export function parseSimbadCsvResponse(csv: string): SimbadObjectInfo | null {
  const lines = csv
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l.length > 0 && !l.startsWith("#"));
  if (lines.length < 2) return null;

  const header = splitCsvLine(lines[0]).map((h) => h.toLowerCase());
  const mainIdx = header.indexOf("main_id");
  const spIdx = header.indexOf("sp_type");
  const otypeIdx = header.indexOf("otype");
  const aliasIdx = header.indexOf("alias");
  if (mainIdx < 0) return null;

  let mainId = "";
  let spectralType: string | null = null;
  let objectType: string | null = null;
  let commonName: string | null = null;

  for (let r = 1; r < lines.length; r += 1) {
    const cols = splitCsvLine(lines[r]);
    const rowMain = (cols[mainIdx] ?? "").replace(/\s+/g, " ").trim();
    if (!mainId && rowMain) {
      mainId = rowMain;
    }
    if (rowMain !== mainId && mainId) {
      // Stick to the first matched object when a cone query returns neighbors.
      continue;
    }
    if (!spectralType && spIdx >= 0 && cols[spIdx]) {
      spectralType = cols[spIdx].trim();
    }
    if (!objectType && otypeIdx >= 0 && cols[otypeIdx]) {
      objectType = cols[otypeIdx].trim();
    }
    if (!commonName && aliasIdx >= 0 && cols[aliasIdx]) {
      const alias = cols[aliasIdx].replace(/\s+/g, " ").trim();
      if (/^NAME\s+/i.test(alias)) {
        commonName = alias.replace(/^NAME\s+/i, "").trim() || null;
      }
    }
  }

  if (!mainId) return null;
  return {
    commonName,
    mainId,
    spectralType,
    objectType,
    source: "simbad",
  };
}

/**
 * Resolves an astronomical object dynamically against CDS SIMBAD TAP.
 * Fails softly (returns `null`) on abort, timeout, HTTP error, or unreachable-server cooldown.
 */
export async function lookupSimbadObject(
  target: SimbadLookupTarget,
  options?: {
    signal?: AbortSignal;
    timeoutMs?: number;
    fetchFn?: typeof fetch;
    isDev?: boolean;
  },
): Promise<SimbadObjectInfo | null> {
  loadPersistentCache();
  const query = buildSimbadQueryUrl(target, options?.isDev);
  if (!query) return null;
  if (memoryCache.has(query.key)) {
    return memoryCache.get(query.key) ?? null;
  }
  if (Date.now() < cooldownUntilMs) {
    return null;
  }
  if (options?.signal?.aborted) {
    return null;
  }

  const controller = new AbortController();
  const timeoutMs = options?.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  let timedOut = false;
  const timer = setTimeout(() => {
    timedOut = true;
    controller.abort();
  }, timeoutMs);
  const onAbort = (): void => controller.abort();
  options?.signal?.addEventListener("abort", onAbort, { once: true });

  try {
    const fn = options?.fetchFn ?? fetch;
    const res = await fn(query.url, { signal: controller.signal });
    if (!res.ok) {
      if (res.status >= 500 || res.status === 429) {
        cooldownUntilMs = Date.now() + UNREACHABLE_COOLDOWN_MS;
        lastStatus = "offline";
      }
      return null;
    }
    const text = await res.text();
    const trimmed = text.trimStart();
    if (trimmed.startsWith("<") || trimmed.includes("QUERY_STATUS=ERROR")) {
      cooldownUntilMs = Date.now() + UNREACHABLE_COOLDOWN_MS;
      lastStatus = "offline";
      return null;
    }
    const parsed = parseSimbadCsvResponse(text);
    lastStatus = "ok";
    memoryCache.set(query.key, parsed);
    if (parsed !== null) {
      persistCache();
    }
    return parsed;
  } catch {
    if (!options?.signal?.aborted && (timedOut || !controller.signal.aborted)) {
      cooldownUntilMs = Date.now() + UNREACHABLE_COOLDOWN_MS;
      lastStatus = "offline";
    }
    return null;
  } finally {
    clearTimeout(timer);
    options?.signal?.removeEventListener("abort", onAbort);
  }
}

/** Clears memory cache, cooldown timer, and persistent storage (for tests). */
export function resetSimbadCache(): void {
  memoryCache.clear();
  cacheLoaded = false;
  cooldownUntilMs = 0;
  lastStatus = "idle";
  try {
    if (typeof window !== "undefined" && window.localStorage) {
      window.localStorage.removeItem(SIMBAD_CACHE_KEY);
    }
  } catch {
    // Ignore storage failures.
  }
}
