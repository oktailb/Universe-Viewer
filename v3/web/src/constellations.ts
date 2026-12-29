/**
 * Loads the 88 IAU constellation stick-figure polylines (`reference/constellations.json` from
 * `oktail.org/astro`, sourced from `d3-celestial`) and projects them onto a distant Galactic
 * celestial sphere using the exact ESA/Hipparcos ICRS->Galactic matrix from `uv-core`.
 */

const REMOTE_CONSTELLATIONS_URL = "https://oktail.org/astro/reference/constellations.json";
const CONSTELLATIONS_CACHE_KEY = "uv3.constellations.v1";
const CACHE_TTL_MS = 7 * 24 * 60 * 60 * 1000;
const FETCH_TIMEOUT_MS = 8_000;
export const CONSTELLATION_SPHERE_PC = 100_000;

/** Orthogonal ICRS (J2000) to Galactic rotation matrix (matches `uv_core::galactic::R_ICRS_TO_GAL`). */
const R_ICRS_TO_GAL: readonly (readonly [number, number, number])[] = [
  [-0.054_875_560_416_215_4, -0.873_437_090_234_885, -0.483_835_015_548_713_2],
  [0.494_109_427_875_583_7, -0.444_829_629_960_011_2, 0.746_982_244_497_219],
  [-0.867_666_149_019_004_7, -0.198_076_373_431_201_5, 0.455_983_776_175_066_9],
];

export interface ConstellationGeoJsonFeature {
  id?: string;
  geometry?: {
    type?: string;
    coordinates?: number[][][];
  };
}

export interface ConstellationsPayload {
  lines?: {
    features?: ConstellationGeoJsonFeature[];
  };
  features?: ConstellationGeoJsonFeature[];
}

function icrsDegToGalacticPc(raDeg: number, decDeg: number, radiusPc: number): [number, number, number] {
  const deg2rad = Math.PI / 180;
  const normRa = (((raDeg % 360) + 360) % 360) * deg2rad;
  const dec = Math.max(-90, Math.min(90, decDeg)) * deg2rad;
  const cosDec = Math.cos(dec);
  const eq0 = cosDec * Math.cos(normRa);
  const eq1 = cosDec * Math.sin(normRa);
  const eq2 = Math.sin(dec);
  return [
    (R_ICRS_TO_GAL[0][0] * eq0 + R_ICRS_TO_GAL[0][1] * eq1 + R_ICRS_TO_GAL[0][2] * eq2) * radiusPc,
    (R_ICRS_TO_GAL[1][0] * eq0 + R_ICRS_TO_GAL[1][1] * eq1 + R_ICRS_TO_GAL[1][2] * eq2) * radiusPc,
    (R_ICRS_TO_GAL[2][0] * eq0 + R_ICRS_TO_GAL[2][1] * eq1 + R_ICRS_TO_GAL[2][2] * eq2) * radiusPc,
  ];
}

/**
 * Converts `d3-celestial` GeoJSON `MultiLineString` constellation segments into flat
 * `GL_LINES` vertex pairs `[x0, y0, z0, x1, y1, z1, ...]` in Galactic Cartesian parsecs.
 */
export function buildConstellationVerticesPc(
  payload: ConstellationsPayload,
  radiusPc = CONSTELLATION_SPHERE_PC,
): Float32Array {
  const features = payload.lines?.features ?? payload.features ?? [];
  const coordsOut: number[] = [];
  for (const feat of features) {
    const geom = feat?.geometry;
    if (!geom || geom.type !== "MultiLineString" || !Array.isArray(geom.coordinates)) {
      continue;
    }
    for (const polyline of geom.coordinates) {
      if (!Array.isArray(polyline) || polyline.length < 2) continue;
      for (let i = 0; i + 1 < polyline.length; i += 1) {
        const a = polyline[i];
        const b = polyline[i + 1];
        if (
          !Array.isArray(a) ||
          !Array.isArray(b) ||
          a.length < 2 ||
          b.length < 2 ||
          !Number.isFinite(a[0]) ||
          !Number.isFinite(a[1]) ||
          !Number.isFinite(b[0]) ||
          !Number.isFinite(b[1])
        ) {
          continue;
        }
        const pa = icrsDegToGalacticPc(a[0], a[1], radiusPc);
        const pb = icrsDegToGalacticPc(b[0], b[1], radiusPc);
        coordsOut.push(pa[0], pa[1], pa[2], pb[0], pb[1], pb[2]);
      }
    }
  }
  return new Float32Array(coordsOut);
}

let cachedVertices: Float32Array | null = null;

/**
 * Fetches and caches the 88 IAU constellation stick figures from `oktail.org/astro`,
 * returning `GL_LINES` Galactic Cartesian vertices (or `null` when unavailable offline).
 */
export async function loadConstellationVerticesPc(
  url = REMOTE_CONSTELLATIONS_URL,
  options?: { fetchFn?: typeof fetch; force?: boolean; radiusPc?: number },
): Promise<Float32Array | null> {
  if (cachedVertices && !options?.force && options?.radiusPc === undefined) {
    return cachedVertices;
  }

  try {
    if (typeof window !== "undefined" && window.localStorage && !options?.force) {
      const raw = window.localStorage.getItem(CONSTELLATIONS_CACHE_KEY);
      if (raw) {
        const cached = JSON.parse(raw) as { savedAt: number; payload: ConstellationsPayload };
        if (cached && Date.now() - cached.savedAt < CACHE_TTL_MS && cached.payload) {
          const verts = buildConstellationVerticesPc(cached.payload, options?.radiusPc);
          if (verts.length > 0) {
            cachedVertices = verts;
            return verts;
          }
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
    if (!res.ok) return null;
    const payload = (await res.json()) as ConstellationsPayload;
    const verts = buildConstellationVerticesPc(payload, options?.radiusPc);
    if (verts.length === 0) return null;
    cachedVertices = verts;
    try {
      if (typeof window !== "undefined" && window.localStorage) {
        window.localStorage.setItem(
          CONSTELLATIONS_CACHE_KEY,
          JSON.stringify({ savedAt: Date.now(), payload }),
        );
      }
    } catch {
      // Ignore storage quota errors.
    }
    return verts;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}
