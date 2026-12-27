/**
 * Perceptual colormap LUT generation, robust scalar bounds, and appearance configuration
 * shared across the WebGL2 3D renderer, Canvas 2D fallback, Six-Views grid, and UI legend.
 */

export type ColorByMode =
  | "solid"
  | "redshift"
  | "distance"
  | "magnitude"
  | "abs_magnitude"
  | "color_index"
  | "ab_diff";

export type ColormapPreset =
  | "spectrum"
  | "viridis"
  | "plasma"
  | "thermal"
  | "doppler"
  | "stellar_bv";
export type ColorScaleMode = "linear" | "log";

export interface RenderAppearance {
  colorBy: ColorByMode;
  colormap: ColormapPreset;
  scale: ColorScaleMode;
  pointSizePx: number;
  opacity: number;
  additive: boolean;
  sizeByMagnitude?: boolean;
}

export const DEFAULT_RENDER_APPEARANCE: RenderAppearance = {
  colorBy: "solid",
  colormap: "spectrum",
  scale: "linear",
  pointSizePx: 2.6,
  opacity: 0.85,
  additive: false,
  sizeByMagnitude: false,
};

const VALID_COLOR_BY: ReadonlySet<string> = new Set([
  "solid",
  "redshift",
  "distance",
  "magnitude",
  "abs_magnitude",
  "color_index",
  "ab_diff",
]);
const VALID_COLORMAPS: ReadonlySet<string> = new Set([
  "spectrum",
  "viridis",
  "plasma",
  "thermal",
  "doppler",
  "stellar_bv",
]);
const VALID_SCALES: ReadonlySet<string> = new Set(["linear", "log"]);

/** Validates and clamps arbitrary deserialized appearance data against safe UI bounds. */
export function sanitizeRenderAppearance(raw: unknown): RenderAppearance {
  if (!raw || typeof raw !== "object") {
    return { ...DEFAULT_RENDER_APPEARANCE };
  }
  const obj = raw as Record<string, unknown>;
  const colorBy =
    typeof obj.colorBy === "string" && VALID_COLOR_BY.has(obj.colorBy)
      ? (obj.colorBy as ColorByMode)
      : DEFAULT_RENDER_APPEARANCE.colorBy;
  const colormap =
    typeof obj.colormap === "string" && VALID_COLORMAPS.has(obj.colormap)
      ? (obj.colormap as ColormapPreset)
      : DEFAULT_RENDER_APPEARANCE.colormap;
  const scale =
    typeof obj.scale === "string" && VALID_SCALES.has(obj.scale)
      ? (obj.scale as ColorScaleMode)
      : DEFAULT_RENDER_APPEARANCE.scale;
  const pt =
    typeof obj.pointSizePx === "number" && Number.isFinite(obj.pointSizePx)
      ? Math.max(0.8, Math.min(6.0, obj.pointSizePx))
      : DEFAULT_RENDER_APPEARANCE.pointSizePx;
  const op =
    typeof obj.opacity === "number" && Number.isFinite(obj.opacity)
      ? Math.max(0.05, Math.min(1.0, obj.opacity))
      : DEFAULT_RENDER_APPEARANCE.opacity;
  const additive =
    typeof obj.additive === "boolean" ? obj.additive : DEFAULT_RENDER_APPEARANCE.additive;
  const sizeByMagnitude =
    typeof obj.sizeByMagnitude === "boolean"
      ? obj.sizeByMagnitude
      : DEFAULT_RENDER_APPEARANCE.sizeByMagnitude;
  return {
    colorBy,
    colormap,
    scale,
    pointSizePx: pt,
    opacity: op,
    additive,
    sizeByMagnitude,
  };
}

/**
 * Computes exact (unclipped min/max) apparent-magnitude sizing bounds across all finite entries.
 * Unlike `computeScalarBounds` (which uses p2..p98), true extrema keep bright naked-eye beacons
 * (Sirius, Vega, Rigel, Betelgeuse) distinct instead of clamping them to the same maximum size.
 */
export function computeMagnitudeSizingBounds(mags: Float32Array): ScalarBounds {
  const totalCount = mags.length;
  let min = Infinity;
  let max = -Infinity;
  let validCount = 0;
  for (let i = 0; i < totalCount; i += 1) {
    const v = mags[i];
    if (!Number.isFinite(v)) continue;
    validCount += 1;
    if (v < min) min = v;
    if (v > max) max = v;
  }
  if (validCount === 0) {
    return { min: 0, max: 1, validCount: 0, totalCount, useLog: false, invert: true };
  }
  if (max - min < MIN_SPAN_EPSILON) {
    max = min + MIN_SPAN_EPSILON;
  }
  return { min, max, validCount, totalCount, useLog: false, invert: true };
}

/** Computes a point-size multiplier from apparent magnitude matching the WebGL2 PSF shader (`b^2.5`). */
export function computeMagnitudeSizeMultiplier(mag: number, bounds: ScalarBounds): number {
  if (!Number.isFinite(mag) || bounds.validCount === 0) {
    return 1;
  }
  const span = Math.max(bounds.max - bounds.min, 0.5);
  const b = Math.max(0, Math.min(1, (bounds.max - mag) / span));
  return 0.55 + 4.4 * b * b * Math.sqrt(b);
}

export interface ScalarBounds {
  min: number;
  max: number;
  validCount: number;
  totalCount: number;
  useLog: boolean;
  invert: boolean;
}

const LUT_SIZE = 256;
const PERCENTILE_LOW = 0.02;
const PERCENTILE_HIGH = 0.98;
const MAX_SAMPLE_FOR_PERCENTILES = 16_384;
const MIN_SPAN_EPSILON = 1e-6;
export const MISSING_SCALAR_RGB: readonly [number, number, number] = [120, 130, 148];

const COLORMAP_STOPS: Record<ColormapPreset, readonly (readonly [number, number, number])[]> = {
  spectrum: [
    [59, 130, 246],
    [34, 211, 238],
    [248, 250, 252],
    [250, 204, 21],
    [239, 68, 68],
  ],
  viridis: [
    [68, 1, 84],
    [59, 82, 139],
    [33, 145, 140],
    [94, 201, 98],
    [253, 231, 37],
  ],
  plasma: [
    [13, 8, 135],
    [126, 3, 168],
    [204, 71, 120],
    [248, 149, 64],
    [240, 249, 33],
  ],
  thermal: [
    [30, 27, 75],
    [124, 45, 18],
    [234, 88, 12],
    [250, 204, 21],
    [254, 249, 195],
  ],
  doppler: [
    [37, 99, 235],
    [96, 165, 250],
    [241, 245, 249],
    [245, 158, 11],
    [220, 38, 38],
  ],
  stellar_bv: [
    [155, 176, 255],
    [202, 215, 255],
    [255, 244, 234],
    [255, 210, 161],
    [255, 123, 74],
  ],
};

function sampleStops(
  stops: readonly (readonly [number, number, number])[],
  t: number,
): [number, number, number] {
  const clamped = Math.max(0, Math.min(1, t));
  const scaled = clamped * (stops.length - 1);
  const idx = Math.min(stops.length - 2, Math.floor(scaled));
  const frac = scaled - idx;
  const a = stops[idx];
  const b = stops[idx + 1];
  return [
    Math.round(a[0] + (b[0] - a[0]) * frac),
    Math.round(a[1] + (b[1] - a[1]) * frac),
    Math.round(a[2] + (b[2] - a[2]) * frac),
  ];
}

/** Generates a 256×1 RGBA lookup table (`1024` bytes) for WebGL2 and CPU LUT indexing. */
export function buildColormapLutRgba(preset: ColormapPreset, size = LUT_SIZE): Uint8Array {
  const stops = COLORMAP_STOPS[preset] ?? COLORMAP_STOPS.spectrum;
  const out = new Uint8Array(size * 4);
  for (let i = 0; i < size; i += 1) {
    const t = size > 1 ? i / (size - 1) : 0;
    const [r, g, b] = sampleStops(stops, t);
    const off = i * 4;
    out[off] = r;
    out[off + 1] = g;
    out[off + 2] = b;
    out[off + 3] = 255;
  }
  return out;
}

/** Builds a CSS `linear-gradient(...)` string matching the colormap preset. */
export function buildColormapGradientCss(preset: ColormapPreset): string {
  const stops = COLORMAP_STOPS[preset] ?? COLORMAP_STOPS.spectrum;
  const parts = stops.map(([r, g, b], i) => {
    const pct = Math.round((i / (stops.length - 1)) * 100);
    return `rgb(${r}, ${g}, ${b}) ${pct}%`;
  });
  return `linear-gradient(to right, ${parts.join(", ")})`;
}

/** Computes robust p2..p98 display bounds in O(16k) bounded time even on 600k+ objects. */
export function computeScalarBounds(
  scalars: Float32Array,
  scale: ColorScaleMode,
  colorBy: ColorByMode,
  preset?: ColormapPreset,
): ScalarBounds {
  const totalCount = scalars.length;
  const invert = colorBy === "magnitude" || colorBy === "abs_magnitude";
  if (totalCount === 0) {
    return { min: 0, max: 1, validCount: 0, totalCount: 0, useLog: false, invert };
  }

  const stride = Math.max(1, Math.floor(totalCount / MAX_SAMPLE_FOR_PERCENTILES));
  const samples: number[] = [];
  let minAll = Infinity;
  let maxAll = -Infinity;
  let validCount = 0;

  for (let i = 0; i < totalCount; i += stride) {
    const v = scalars[i];
    if (!Number.isFinite(v)) continue;
    validCount += 1;
    samples.push(v);
    if (v < minAll) minAll = v;
    if (v > maxAll) maxAll = v;
  }

  if (samples.length === 0) {
    return { min: 0, max: 1, validCount: 0, totalCount, useLog: false, invert };
  }

  samples.sort((a, b) => a - b);
  const loIdx = Math.min(samples.length - 1, Math.floor(samples.length * PERCENTILE_LOW));
  const hiIdx = Math.max(loIdx, Math.min(samples.length - 1, Math.ceil(samples.length * PERCENTILE_HIGH) - 1));
  let min = samples[loIdx];
  let max = samples[hiIdx];
  if (max - min < MIN_SPAN_EPSILON) {
    min = minAll;
    max = maxAll;
  }
  if (max - min < MIN_SPAN_EPSILON) {
    max = min + MIN_SPAN_EPSILON;
  }

  if (preset === "doppler" && colorBy === "redshift") {
    const maxAbs = Math.max(Math.abs(min), Math.abs(max), MIN_SPAN_EPSILON);
    return {
      min: -maxAbs,
      max: maxAbs,
      validCount:
        stride === 1
          ? validCount
          : Math.round((validCount / Math.ceil(totalCount / stride)) * totalCount),
      totalCount,
      useLog: false,
      invert: false,
    };
  }

  const useLog = scale === "log" && min > 0 && max > min;
  return {
    min,
    max,
    validCount: stride === 1 ? validCount : Math.round((validCount / Math.ceil(totalCount / stride)) * totalCount),
    totalCount,
    useLog,
    invert,
  };
}

/** Normalizes a scalar into `[0, 1]` using bounds, returning `null` for non-finite values. */
export function normalizeScalarToT(value: number, bounds: ScalarBounds): number | null {
  if (!Number.isFinite(value)) {
    return null;
  }
  let t: number;
  if (bounds.useLog && bounds.min > 0 && value > 0) {
    const lmin = Math.log(bounds.min);
    const lmax = Math.log(bounds.max);
    t = (Math.log(value) - lmin) / Math.max(lmax - lmin, MIN_SPAN_EPSILON);
  } else if (bounds.useLog && bounds.min > 0 && value <= 0) {
    t = 0;
  } else {
    t = (value - bounds.min) / Math.max(bounds.max - bounds.min, MIN_SPAN_EPSILON);
  }
  t = Math.max(0, Math.min(1, t));
  return bounds.invert ? 1 - t : t;
}

/** Maps a normalized `[0, 1]` parameter or `null` into an RGB triple from `lutRgba`. */
export function sampleLutRgbBytes(
  lutRgba: Uint8Array,
  t: number | null,
): readonly [number, number, number] {
  if (t === null || lutRgba.length < 4) {
    return MISSING_SCALAR_RGB;
  }
  const bins = Math.floor(lutRgba.length / 4);
  const idx = Math.max(0, Math.min(bins - 1, Math.round(t * (bins - 1)))) * 4;
  return [lutRgba[idx], lutRgba[idx + 1], lutRgba[idx + 2]];
}
