/**
 * Shared geometry, observer-basis projection, and pixel-compositing helpers for `SixViewsGridRenderer`.
 */

import type { ScalarBounds } from "./colormap.js";
import { hexToRgb01 } from "./types.js";

export const STRIDE_XYZT = 4;
export const IS_LITTLE_ENDIAN = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;

export type HypercubeAxis = "x" | "y" | "z" | "t";

/** Observer-basis axis pair `(axisX, axisY)` for each of the 6 historical projections. */
export const VIEW_AXES: readonly (readonly [HypercubeAxis, HypercubeAxis])[] = [
  ["x", "t"], // Edge 1 (P, T)
  ["y", "t"], // Edge 2 (Q, T)
  ["z", "t"], // Edge 3 (R, T)
  ["x", "z"], // Front 1 (P, R)
  ["x", "y"], // Front 2 (P, Q)
  ["y", "z"], // Front 3 (Q, R)
];

/** Component offset pair `[ax, ay]` in `[px, py, pz, pt]` for each of the 6 views. */
export const VIEW_AXIS_INDICES: readonly (readonly [number, number])[] = [
  [0, 3], // Edge 1 (px, pt)
  [1, 3], // Edge 2 (py, pt)
  [2, 3], // Edge 3 (pz, pt)
  [0, 2], // Front 1 (px, pz)
  [0, 1], // Front 2 (px, py)
  [1, 2], // Front 3 (py, pz)
];

export interface AxisBoxSelection {
  axisX: HypercubeAxis;
  axisY: HypercubeAxis;
  minX: number;
  maxX: number;
  minY: number;
  maxY: number;
}

export interface ViewTransform {
  cx: number;
  cy: number;
  yCenter: number;
  scaleX: number;
  scaleY: number;
}

export interface GlobalBounds4D {
  maxAbs: [number, number, number, number];
  minY: [number, number, number, number];
  maxY: [number, number, number, number];
}

export interface FrameDeltaDeg {
  dRaDeg: number;
  dDecDeg: number;
  dBetaDeg: number;
  rawDxDeg?: number;
  rawDyDeg?: number;
}

export function packRgbaU32(r: number, g: number, b: number, a: number): number {
  if (IS_LITTLE_ENDIAN) {
    return ((a & 0xff) << 24) | ((b & 0xff) << 16) | ((g & 0xff) << 8) | (r & 0xff);
  }
  return ((r & 0xff) << 24) | ((g & 0xff) << 16) | ((b & 0xff) << 8) | (a & 0xff);
}

export function hexToRgbBytes(hex: string): [number, number, number] {
  const [rf, gf, bf] = hexToRgb01(hex);
  return [Math.round(rf * 255), Math.round(gf * 255), Math.round(bf * 255)];
}

export function compositeOverOpaqueU32(
  fgR: number,
  fgG: number,
  fgB: number,
  alpha: number,
  bgR: number,
  bgG: number,
  bgB: number,
): number {
  const inv = 1 - alpha;
  return packRgbaU32(
    Math.round(bgR * inv + fgR * alpha),
    Math.round(bgG * inv + fgG * alpha),
    Math.round(bgB * inv + fgB * alpha),
    255,
  );
}

export function blendOverExistingU32(
  dst: number,
  fgR: number,
  fgG: number,
  fgB: number,
  alpha255: number,
): number {
  const dstR = IS_LITTLE_ENDIAN ? dst & 0xff : (dst >>> 24) & 0xff;
  const dstG = IS_LITTLE_ENDIAN ? (dst >>> 8) & 0xff : (dst >>> 16) & 0xff;
  const dstB = IS_LITTLE_ENDIAN ? (dst >>> 16) & 0xff : (dst >>> 8) & 0xff;
  const inv = 255 - alpha255;
  const r = (dstR * inv + fgR * alpha255) >> 8;
  const g = (dstG * inv + fgG * alpha255) >> 8;
  const b = (dstB * inv + fgB * alpha255) >> 8;
  return packRgbaU32(r, g, b, 255);
}

export function blendColorParts(hex: string, alpha: number): [number, number, number, number] {
  const [r, g, b] = hexToRgbBytes(hex);
  return [r, g, b, Math.round(Math.max(0, Math.min(1, alpha)) * 255)];
}

export function addOverExistingU32(
  dst: number,
  fgR: number,
  fgG: number,
  fgB: number,
  alpha255: number,
): number {
  const dstR = IS_LITTLE_ENDIAN ? dst & 0xff : (dst >>> 24) & 0xff;
  const dstG = IS_LITTLE_ENDIAN ? (dst >>> 8) & 0xff : (dst >>> 16) & 0xff;
  const dstB = IS_LITTLE_ENDIAN ? (dst >>> 16) & 0xff : (dst >>> 8) & 0xff;
  const r = Math.min(255, dstR + ((fgR * alpha255) >> 8));
  const g = Math.min(255, dstG + ((fgG * alpha255) >> 8));
  const b = Math.min(255, dstB + ((fgB * alpha255) >> 8));
  return packRgbaU32(r, g, b, 255);
}

export interface ScalarRasterContext {
  scalars: Float32Array;
  bounds: ScalarBounds;
  lutU32: Uint32Array;
  lutRgba: Uint8Array;
  missingU32: number;
  alpha255: number;
  missingAlpha255: number;
  directBlend: boolean;
  additive: boolean;
}

/**
 * Rotates `[x, y, z, t, ...]` 4D coordinates into observer basis `[px, py, pz, pt, ...]`
 * using `basis = [Px, Py, Pz, Qx, Qy, Qz, Rx, Ry, Rz, tScale]`, accumulating global
 * per-axis bounds in one linear pass.
 */
export function projectXyztToBasis(
  xyzt: Float32Array,
  basis: Float32Array,
  out: Float32Array,
  bounds?: GlobalBounds4D,
): void {
  const n = Math.floor(xyzt.length / STRIDE_XYZT);
  if (basis.length < 10 || out.length < n * STRIDE_XYZT) {
    return;
  }
  const px0 = basis[0];
  const px1 = basis[1];
  const px2 = basis[2];
  const qx0 = basis[3];
  const qx1 = basis[4];
  const qx2 = basis[5];
  const rx0 = basis[6];
  const rx1 = basis[7];
  const rx2 = basis[8];
  const tScale = basis[9];

  let m0 = 1e-6;
  let m1 = 1e-6;
  let m2 = 1e-6;
  let m3 = 1e-6;
  let min0 = Infinity;
  let min1 = Infinity;
  let min2 = Infinity;
  let min3 = Infinity;
  let max0 = -Infinity;
  let max1 = -Infinity;
  let max2 = -Infinity;
  let max3 = -Infinity;

  for (let i = 0; i < n; i += 1) {
    const off = i * STRIDE_XYZT;
    const x = xyzt[off];
    const y = xyzt[off + 1];
    const z = xyzt[off + 2];
    const tVal = xyzt[off + 3] * tScale;
    const px = x * px0 + y * px1 + z * px2;
    const py = x * qx0 + y * qx1 + z * qx2;
    const pz = x * rx0 + y * rx1 + z * rx2;

    out[off] = px;
    out[off + 1] = py;
    out[off + 2] = pz;
    out[off + 3] = tVal;

    const apx = px < 0 ? -px : px;
    const apy = py < 0 ? -py : py;
    const apz = pz < 0 ? -pz : pz;
    const apt = tVal < 0 ? -tVal : tVal;
    if (apx > m0) m0 = apx;
    if (apy > m1) m1 = apy;
    if (apz > m2) m2 = apz;
    if (apt > m3) m3 = apt;
    if (px < min0) min0 = px;
    if (px > max0) max0 = px;
    if (py < min1) min1 = py;
    if (py > max1) max1 = py;
    if (pz < min2) min2 = pz;
    if (pz > max2) max2 = pz;
    if (tVal < min3) min3 = tVal;
    if (tVal > max3) max3 = tVal;
  }

  if (bounds) {
    if (m0 > bounds.maxAbs[0]) bounds.maxAbs[0] = m0;
    if (m1 > bounds.maxAbs[1]) bounds.maxAbs[1] = m1;
    if (m2 > bounds.maxAbs[2]) bounds.maxAbs[2] = m2;
    if (m3 > bounds.maxAbs[3]) bounds.maxAbs[3] = m3;
    if (min0 < bounds.minY[0]) bounds.minY[0] = min0;
    if (min1 < bounds.minY[1]) bounds.minY[1] = min1;
    if (min2 < bounds.minY[2]) bounds.minY[2] = min2;
    if (min3 < bounds.minY[3]) bounds.minY[3] = min3;
    if (max0 > bounds.maxY[0]) bounds.maxY[0] = max0;
    if (max1 > bounds.maxY[1]) bounds.maxY[1] = max1;
    if (max2 > bounds.maxY[2]) bounds.maxY[2] = max2;
    if (max3 > bounds.maxY[3]) bounds.maxY[3] = max3;
  }
}

export function createEmptyBounds4D(): GlobalBounds4D {
  return {
    maxAbs: [1e-6, 1e-6, 1e-6, 1e-6],
    minY: [Infinity, Infinity, Infinity, Infinity],
    maxY: [-Infinity, -Infinity, -Infinity, -Infinity],
  };
}
