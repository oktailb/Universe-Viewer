/**
 * GPU renderer contract and WebGL2 implementation (with 2D canvas fallback).
 *
 * Supports smooth continuous GPU morphing between two flat `[x, y, z, ...]`
 * comoving coordinate buffers (Model A and Model B), per-object scalar colormap
 * LUT shading, additive density blending, and orbit rotation/zoom.
 */

import {
  MISSING_SCALAR_RGB,
  DEFAULT_RENDER_APPEARANCE,
  buildColormapLutRgba,
  computeMagnitudeSizeMultiplier,
  computeMagnitudeSizingBounds,
  computeScalarBounds,
  normalizeScalarToT,
  sampleLutRgbBytes,
  type RenderAppearance,
  type ScalarBounds,
} from "./colormap.js";
import {
  MAX_VECTOR_POINTS_PER_VIEW,
  SVG_HEADER_HEIGHT_PX,
  escapeSvgText,
  renderMetadataCartoucheSvg,
  resolveSvgTheme,
  rgbBytesToHex,
  type ExportMetadataHeader,
  type SvgTheme,
} from "../svgExport.js";

import {
  DEFAULT_DISPLAY_PALETTE,
  computeCrossfadeAlphas,
  hexToRgb01,
  hexToRgbaCss,
  type CameraFrustumSnapshot,
  type CosmographyRenderer,
  type DisplayPalette,
  type FrameDragCallback,
  type GpuRenderStats,
  type HoverHit,
  type Projection3DMode,
  type ViewMode,
} from "./types.js";
import {
  FRAGMENT_SHADER_SRC,
  INSTANCED_FRAGMENT_SHADER_SRC,
  INSTANCED_VERTEX_SHADER_SRC,
  QUAD_STRIP_VERTICES,
  VERTEX_SHADER_SRC,
  compileShader,
} from "./shaders.js";
import {
  FAR_CLIP_MPC,
  FOV_Y_RAD,
  MAX_OBSERVER_FOV_RAD,
  MIN_OBSERVER_FOV_RAD,
  OBSERVER_NEAR_CLIP_MPC,
  buildMvpMatrix,
  buildObserverMvpMatrix,
  computeCameraBasis,
  computeClipPlanes,
  computeObserverBasis,
  computeTileLodStride,
  extractFrustumPlanes,
  sphereIntersectsFrustum,
  type CameraBasis,
} from "./frustum.js";

export {
  DEFAULT_DISPLAY_PALETTE,
  computeCrossfadeAlphas,
  hexToRgb01,
  hexToRgbaCss,
  sanitizeDisplayPalette,
  type CameraFrustumSnapshot,
  type CosmographyRenderer,
  type DisplayPalette,
  type FrameDragCallback,
  type GpuRenderStats,
  type HoverHit,
  type Projection3DMode,
  type ViewMode,
} from "./types.js";
export {
  buildMvpMatrix,
  buildObserverMvpMatrix,
  computeCameraBasis,
  computeClipPlanes,
  computeObserverBasis,
  computeTileLodStride,
  extractFrustumPlanes,
  sphereIntersectsFrustum,
  type CameraBasis,
} from "./frustum.js";
const POSITION_STRIDE = 3;
export const DEFAULT_CAMERA_DISTANCE_MPC = 12000;
export const MIN_CAMERA_DISTANCE_MPC = 5;
export const MAX_CAMERA_DISTANCE_MPC = 1000000;
const CAMERA_ZOOM_STEP = 1.12;
const ORBIT_SENSITIVITY_RAD_PER_PX = 0.008;
const WHEEL_PX_PER_LINE = 16;
const WHEEL_PX_PER_STEP = 100;
const MAX_WHEEL_STEPS = 3;
const MAX_PITCH_RAD = Math.PI / 2 - 0.02;
const POINT_SIZE_PX = 2.6;
const BASE_POINT_ALPHA = 0.85;
const ISOTROPIC_POINT_ALPHA = 0.78;
const ISOTROPIC_POINT_SIZE_BONUS_PX = 0.6;
const MIN_VISIBLE_ALPHA = 0.005;
const MAX_DEVICE_PIXEL_RATIO = 3;
const SELECTED_POINT_SIZE_BONUS_PX = 1.6;
const SELECTION_POINT_ALPHA = 0.96;
const RAD_TO_DEG = 180 / Math.PI;
const RULER_PICK_RADIUS_PX = 14;
const RULER_CLICK_DRAG_TOLERANCE_PX = 5;
const RULER_POINT_SIZE_PX = 7.5;
const COLOR_RULER: readonly [number, number, number] = [1.0, 0.82, 0.4];
const EARTH_POINT_SIZE_PX = 9.0;
const COLOR_EARTH_MARKER: readonly [number, number, number] = [0.3, 0.9, 0.66];
const EARTH_MARKER_HEX = "#4de6a8";
export const OOB_WARNING_HEX = "#ff3b5c";
const COLOR_OOB_WARNING: readonly [number, number, number] = [1.0, 0.23, 0.36];
const OOB_POINT_SIZE_BONUS_PX = 1.4;
const OOB_POINT_ALPHA = 0.94;
const OOB_HORIZON_ALPHA = 0.38;
const EPOCH_DIM_ALPHA_FACTOR = 0.08;
const TOPOLOGY_REPLICA_ALPHA_FACTOR = 0.22;
const TOPOLOGY_FRAME_HEX = "#38bdf8";
const COLOR_TOPOLOGY_FRAME: readonly [number, number, number] = [0.22, 0.74, 0.97];
const TOPOLOGY_FRAME_ALPHA = 0.52;
const CONSTELLATION_LINE_HEX = "#7cb4ff";
const COLOR_CONSTELLATIONS: readonly [number, number, number] = [0.49, 0.71, 1.0];
const CONSTELLATION_LINE_ALPHA = 0.30;
const SGR_A_POINT_SIZE_PX = 10.0;
const SGR_A_HEX = "#fbbf24";
const COLOR_SGR_A: readonly [number, number, number] = [0.98, 0.75, 0.14];
const SGR_A_LINE_ALPHA = 0.45;
const HORIZON_SEGMENTS = 72;

export function isPickableObjectIndex(
  index: number,
  isolatedSelection: boolean,
  selectionMask: Uint8Array | null,
  isolateEpoch: boolean,
  epochMask: Uint8Array | null,
  oobMask: Uint8Array | null,
): boolean {
  if (oobMask && index < oobMask.length && oobMask[index] === 1) {
    return false;
  }
  if (isolateEpoch && epochMask && index < epochMask.length && epochMask[index] !== 1) {
    return false;
  }
  if (isolatedSelection && (!selectionMask || index >= selectionMask.length || selectionMask[index] !== 1)) {
    return false;
  }
  return true;
}

/**
 * Normalizes a DOM wheel event (`deltaY`, `deltaMode`) into a proportional zoom multiplier so
 * discrete mouse wheel notches step by `zoomStep` and smooth trackpad scrolls scale gently.
 */
export function normalizeWheelZoomFactor(
  deltaY: number,
  deltaMode: number,
  zoomStep: number,
  pageHeightPx = 800,
): number {
  if (!Number.isFinite(deltaY) || deltaY === 0) {
    return 1;
  }
  let px = deltaY;
  if (deltaMode === 1) {
    px *= WHEEL_PX_PER_LINE;
  } else if (deltaMode === 2) {
    px *= Math.max(100, pageHeightPx);
  }
  const steps = Math.max(-MAX_WHEEL_STEPS, Math.min(MAX_WHEEL_STEPS, px / WHEEL_PX_PER_STEP));
  return Math.pow(Math.max(1.005, zoomStep), steps);
}

/**
 * Computes yaw/pitch angular deltas (rad) for pointer drag in standard 3D camera frames.
 * - Rotates screen deltas by `-roll` so dragging stays aligned with the screen axes.
 * - In first-person observer mode (inside the celestial sphere), horizontal yaw is inverted
 *   relative to orbit mode so dragging right pulls the sky rightward, scaled by active FOV
 *   and `1 / cos(pitch)` so stars keep tracking the cursor even near high latitudes.
 */
export function computeCameraDragDeltas(
  dx: number,
  dy: number,
  observerMode: boolean,
  observerFovRad = FOV_Y_RAD,
  pitchRad = 0,
  rollRad = 0,
): { dYawRad: number; dPitchRad: number } {
  const cr = Math.cos(rollRad);
  const sr = Math.sin(rollRad);
  const scrDx = dx * cr + dy * sr;
  const scrDy = -dx * sr + dy * cr;
  if (observerMode) {
    const fovScale = Math.tan(observerFovRad / 2) / Math.tan(FOV_Y_RAD / 2);
    const sens = ORBIT_SENSITIVITY_RAD_PER_PX * Math.max(0.05, Math.min(2.0, fovScale));
    const cosPitch = Math.max(0.18, Math.cos(pitchRad));
    return {
      dYawRad: (scrDx * sens) / cosPitch,
      dPitchRad: scrDy * sens,
    };
  }
  return {
    dYawRad: -scrDx * ORBIT_SENSITIVITY_RAD_PER_PX,
    dPitchRad: scrDy * ORBIT_SENSITIVITY_RAD_PER_PX,
  };
}

/**
 * Computes an orbit-target world shift `(dx, dy, dz)` on the focal plane so zooming from
 * `oldDistance` to `newDistance` keeps the point beneath `(ndcX, ndcY)` anchored under the cursor.
 */
export function computeOrbitCursorZoomShift(
  yaw: number,
  pitch: number,
  roll: number,
  oldDistance: number,
  newDistance: number,
  ndcX: number,
  ndcY: number,
  aspect: number,
): [number, number, number] {
  if (!Number.isFinite(oldDistance) || oldDistance <= 0) {
    return [0, 0, 0];
  }
  const { rx, ry, rz, ux, uy, uz } = computeCameraBasis(yaw, pitch, roll, oldDistance);
  const halfH = oldDistance * Math.tan(FOV_Y_RAD / 2);
  const halfW = halfH * Math.max(0.1, aspect);
  const scaleShift = 1 - newDistance / oldDistance;
  const offR = ndcX * halfW * scaleShift;
  const offU = ndcY * halfH * scaleShift;
  return [rx * offR + ux * offU, ry * offR + uy * offU, rz * offR + uz * offU];
}

/**
 * Computes updated `(yaw, pitch)` in first-person observer mode using an exact spherical
 * rotation toward the cursor ray so zooming from `oldFovRad` to `newFovRad` keeps the sky
 * direction under `(ndcX, ndcY)` anchored with zero drift when clamped (`oldFovRad === newFovRad`).
 */
export function computeObserverCursorZoomAngles(
  yaw: number,
  pitch: number,
  roll: number,
  oldFovRad: number,
  newFovRad: number,
  ndcX: number,
  ndcY: number,
  aspect: number,
): { yaw: number; pitch: number } {
  if (
    !Number.isFinite(oldFovRad) ||
    !Number.isFinite(newFovRad) ||
    Math.abs(newFovRad - oldFovRad) < 1e-12
  ) {
    return { yaw, pitch };
  }
  const safeAspect = Math.max(0.1, aspect);
  const oldTan = Math.tan(oldFovRad / 2);
  const newTan = Math.tan(newFovRad / 2);
  const ax = ndcX * safeAspect * oldTan;
  const ay = ndcY * oldTan;
  const rhoOld = Math.hypot(ax, ay);
  if (rhoOld < 1e-12) {
    return { yaw, pitch };
  }
  const rhoNew = Math.hypot(ndcX * safeAspect * newTan, ndcY * newTan);
  const dTheta = Math.atan(rhoOld) - Math.atan(rhoNew);
  if (Math.abs(dTheta) < 1e-12) {
    return { yaw, pitch };
  }
  const { fx, fy, fz, rx, ry, rz, ux, uy, uz } = computeObserverBasis(yaw, pitch, roll);
  // Unit tangent vector orthogonal to forward pointing toward the cursor ray.
  const tx = (ax * rx + ay * ux) / rhoOld;
  const ty = (ax * ry + ay * uy) / rhoOld;
  const tz = (ax * rz + ay * uz) / rhoOld;
  const c = Math.cos(dTheta);
  const s = Math.sin(dTheta);
  const nfx = fx * c + tx * s;
  const nfy = fy * c + ty * s;
  const nfz = fz * c + tz * s;
  const nfLen = Math.hypot(nfx, nfy, nfz) || 1;
  const nextPitch = Math.max(
    -MAX_PITCH_RAD,
    Math.min(MAX_PITCH_RAD, Math.asin(Math.max(-1, Math.min(1, nfz / nfLen)))),
  );
  return { yaw: Math.atan2(nfy / nfLen, nfx / nfLen), pitch: nextPitch };
}

/**
 * Computes first-person observer `(yaw, pitch)` looking from `eye` toward `target`.
 * Returns `null` when the two positions coincide.
 */
export function computeLookAtAngles(
  eye: readonly [number, number, number],
  target: readonly [number, number, number],
): { yaw: number; pitch: number } | null {
  const dx = target[0] - eye[0];
  const dy = target[1] - eye[1];
  const dz = target[2] - eye[2];
  const len = Math.hypot(dx, dy, dz);
  if (!Number.isFinite(len) || len <= 1e-6) {
    return null;
  }
  const pitch = Math.max(
    -MAX_PITCH_RAD,
    Math.min(MAX_PITCH_RAD, Math.asin(Math.max(-1, Math.min(1, dz / len)))),
  );
  return { yaw: Math.atan2(dy, dx), pitch };
}

function extractMaskedPositions(
  src: Float32Array,
  mask: Uint8Array | null,
  excludeMask: Uint8Array | null = null,
): Float32Array {
  if (!mask || src.length < POSITION_STRIDE) {
    return new Float32Array(0);
  }
  const count = Math.min(mask.length, Math.floor(src.length / POSITION_STRIDE));
  const hasExcl = excludeMask !== null && excludeMask.length >= count;
  let selectedCount = 0;
  for (let i = 0; i < count; i += 1) {
    if (mask[i] === 1 && (!hasExcl || excludeMask[i] !== 1)) {
      selectedCount += 1;
    }
  }
  if (selectedCount === 0) {
    return new Float32Array(0);
  }
  const out = new Float32Array(selectedCount * POSITION_STRIDE);
  let writeIdx = 0;
  for (let i = 0; i < count; i += 1) {
    if (mask[i] !== 1 || (hasExcl && excludeMask[i] === 1)) {
      continue;
    }
    const readIdx = i * POSITION_STRIDE;
    out[writeIdx] = src[readIdx];
    out[writeIdx + 1] = src[readIdx + 1];
    out[writeIdx + 2] = src[readIdx + 2];
    writeIdx += POSITION_STRIDE;
  }
  return out;
}

function buildHorizonSphereVertices(radius: number): Float32Array {
  if (!Number.isFinite(radius) || radius <= 0) {
    return new Float32Array(0);
  }
  const out: number[] = [];
  const stepAngle = (Math.PI * 2) / HORIZON_SEGMENTS;
  for (let plane = 0; plane < 3; plane += 1) {
    for (let k = 0; k < HORIZON_SEGMENTS; k += 2) {
      const a0 = k * stepAngle;
      const a1 = (k + 1) * stepAngle;
      const c0 = radius * Math.cos(a0);
      const s0 = radius * Math.sin(a0);
      const c1 = radius * Math.cos(a1);
      const s1 = radius * Math.sin(a1);
      if (plane === 0) {
        out.push(c0, s0, 0, c1, s1, 0);
      } else if (plane === 1) {
        out.push(c0, 0, s0, c1, 0, s1);
      } else {
        out.push(0, c0, s0, 0, c1, s1);
      }
    }
  }
  return new Float32Array(out);
}

function extractSelectedScalars(src: Float32Array, mask: Uint8Array | null): Float32Array {
  if (!mask || src.length === 0) {
    return new Float32Array(0);
  }
  const count = Math.min(mask.length, src.length);
  let selectedCount = 0;
  for (let i = 0; i < count; i += 1) {
    if (mask[i] === 1) {
      selectedCount += 1;
    }
  }
  if (selectedCount === 0) {
    return new Float32Array(0);
  }
  const out = new Float32Array(selectedCount);
  let writeIdx = 0;
  for (let i = 0; i < count; i += 1) {
    if (mask[i] !== 1) {
      continue;
    }
    out[writeIdx] = src[i];
    writeIdx += 1;
  }
  return out;
}

function getDisplayDpr(): number {
  return Math.max(1, Math.min(MAX_DEVICE_PIXEL_RATIO, window.devicePixelRatio || 1));
}

function syncCanvasBackingSize(canvas: HTMLCanvasElement): { width: number; height: number; dpr: number } {
  const dpr = getDisplayDpr();
  const rect = canvas.getBoundingClientRect();
  const targetWidth = Math.max(1, Math.round(rect.width * dpr));
  const targetHeight = Math.max(1, Math.round(rect.height * dpr));
  if (canvas.width !== targetWidth || canvas.height !== targetHeight) {
    canvas.width = targetWidth;
    canvas.height = targetHeight;
  }
  return { width: canvas.width, height: canvas.height, dpr };
}

/** Deep observatory background color (RGBA in [0, 1]). */
const CLEAR_COLOR_RGBA: readonly [number, number, number, number] = [0.03, 0.04, 0.07, 1.0];
/** Model A accent color (cyan-blue). */
const COLOR_MODEL_A: readonly [number, number, number] = [0.35, 0.78, 1.0];
/** Model B accent color (amber). */
const COLOR_MODEL_B: readonly [number, number, number] = [1.0, 0.65, 0.25];
/** Isotropic reference overlay color (translucent emerald). */
const COLOR_ISOTROPIC: readonly [number, number, number] = [0.28, 0.96, 0.6];



interface GpuTileEntry {
  tileId: string;
  revision: number;
  lodTier: number;
  pointCount: number;
  boundingSphere: [number, number, number, number];
  positions: Float32Array;
  scalars: Float32Array;
  posBuf: WebGLBuffer | null;
  scalarBuf: WebGLBuffer | null;
  instVao: WebGLVertexArrayObject | null;
  boundStride: number;
}



/**
 * Interactive WebGL2 point-cloud renderer supporting GPU morphing between models A and B.
 * Falls back gracefully to a blank Canvas 2D projection if WebGL2 is unavailable.
 */
export class WebGl2CosmographyRenderer implements CosmographyRenderer {
  private canvas: HTMLCanvasElement | null = null;
  private gl: WebGL2RenderingContext | null = null;
  private ctx2d: CanvasRenderingContext2D | null = null;
  private program: WebGLProgram | null = null;
  private bufA: WebGLBuffer | null = null;
  private bufB: WebGLBuffer | null = null;
  private bufIso: WebGLBuffer | null = null;
  private bufSelA: WebGLBuffer | null = null;
  private bufSelB: WebGLBuffer | null = null;
  private bufOobA: WebGLBuffer | null = null;
  private bufOobB: WebGLBuffer | null = null;
  private bufDimA: WebGLBuffer | null = null;
  private bufDimB: WebGLBuffer | null = null;
  private bufTopoRepA: WebGLBuffer | null = null;
  private bufTopoRepB: WebGLBuffer | null = null;
  private bufTopoFrameA: WebGLBuffer | null = null;
  private bufTopoFrameB: WebGLBuffer | null = null;
  private bufHorizonA: WebGLBuffer | null = null;
  private bufHorizonB: WebGLBuffer | null = null;
  private bufRulerA: WebGLBuffer | null = null;
  private bufRulerB: WebGLBuffer | null = null;
  private bufEarth: WebGLBuffer | null = null;
  private bufConstellations: WebGLBuffer | null = null;
  private bufGalCenterLines: WebGLBuffer | null = null;
  private bufGalCenterMarker: WebGLBuffer | null = null;
  private vaoA: WebGLVertexArrayObject | null = null;
  private vaoB: WebGLVertexArrayObject | null = null;
  private vaoIso: WebGLVertexArrayObject | null = null;
  private vaoSelA: WebGLVertexArrayObject | null = null;
  private vaoSelB: WebGLVertexArrayObject | null = null;
  private vaoOobA: WebGLVertexArrayObject | null = null;
  private vaoOobB: WebGLVertexArrayObject | null = null;
  private vaoDimA: WebGLVertexArrayObject | null = null;
  private vaoDimB: WebGLVertexArrayObject | null = null;
  private vaoTopoRepA: WebGLVertexArrayObject | null = null;
  private vaoTopoRepB: WebGLVertexArrayObject | null = null;
  private vaoTopoFrameA: WebGLVertexArrayObject | null = null;
  private vaoTopoFrameB: WebGLVertexArrayObject | null = null;
  private vaoHorizonA: WebGLVertexArrayObject | null = null;
  private vaoHorizonB: WebGLVertexArrayObject | null = null;
  private vaoRulerA: WebGLVertexArrayObject | null = null;
  private vaoRulerB: WebGLVertexArrayObject | null = null;
  private vaoEarth: WebGLVertexArrayObject | null = null;
  private vaoConstellations: WebGLVertexArrayObject | null = null;
  private vaoGalCenterLines: WebGLVertexArrayObject | null = null;
  private vaoGalCenterMarker: WebGLVertexArrayObject | null = null;
  private bufScalarA: WebGLBuffer | null = null;
  private bufScalarB: WebGLBuffer | null = null;
  private bufScalarSelA: WebGLBuffer | null = null;
  private bufScalarSelB: WebGLBuffer | null = null;
  private bufMagA: WebGLBuffer | null = null;
  private bufMagB: WebGLBuffer | null = null;
  private lutTexture: WebGLTexture | null = null;
  private uMvp: WebGLUniformLocation | null = null;
  private uPointSize: WebGLUniformLocation | null = null;
  private uSizeByMag: WebGLUniformLocation | null = null;
  private uIsLine: WebGLUniformLocation | null = null;
  private uMagMin: WebGLUniformLocation | null = null;
  private uMagMax: WebGLUniformLocation | null = null;
  private uColor: WebGLUniformLocation | null = null;
  private uUseScalarMap: WebGLUniformLocation | null = null;
  private uLut: WebGLUniformLocation | null = null;
  private uMinVal: WebGLUniformLocation | null = null;
  private uMaxVal: WebGLUniformLocation | null = null;
  private uUseLog: WebGLUniformLocation | null = null;
  private uInvertScale: WebGLUniformLocation | null = null;
  private uAlpha: WebGLUniformLocation | null = null;
  private uMissingColor: WebGLUniformLocation | null = null;

  private instProgram: WebGLProgram | null = null;
  private quadBuf: WebGLBuffer | null = null;
  private iuMvp: WebGLUniformLocation | null = null;
  private iuPointSize: WebGLUniformLocation | null = null;
  private iuViewportSize: WebGLUniformLocation | null = null;
  private iuColor: WebGLUniformLocation | null = null;
  private iuUseScalarMap: WebGLUniformLocation | null = null;
  private iuLut: WebGLUniformLocation | null = null;
  private iuMinVal: WebGLUniformLocation | null = null;
  private iuMaxVal: WebGLUniformLocation | null = null;
  private iuUseLog: WebGLUniformLocation | null = null;
  private iuInvertScale: WebGLUniformLocation | null = null;
  private iuAlpha: WebGLUniformLocation | null = null;
  private iuMissingColor: WebGLUniformLocation | null = null;
  private readonly gpuTilesA = new Map<string, GpuTileEntry>();
  private readonly gpuTilesB = new Map<string, GpuTileEntry>();
  private lastGpuStats: GpuRenderStats = {
    residentTiles: 0,
    drawnTiles: 0,
    culledTiles: 0,
    drawnPoints: 0,
    totalTilePoints: 0,
    instancedLodActive: false,
  };

  private posA: Float32Array = new Float32Array(0);
  private posB: Float32Array = new Float32Array(0);
  private scalarsA: Float32Array = new Float32Array(0);
  private scalarsB: Float32Array = new Float32Array(0);
  private magsA: Float32Array = new Float32Array(0);
  private magsB: Float32Array = new Float32Array(0);
  private renderPosA: Float32Array = new Float32Array(0);
  private renderPosB: Float32Array = new Float32Array(0);
  private renderScalarsA: Float32Array = new Float32Array(0);
  private renderScalarsB: Float32Array = new Float32Array(0);
  private renderMagsA: Float32Array = new Float32Array(0);
  private renderMagsB: Float32Array = new Float32Array(0);
  private magBoundsA: ScalarBounds = computeMagnitudeSizingBounds(new Float32Array(0));
  private magBoundsB: ScalarBounds = computeMagnitudeSizingBounds(new Float32Array(0));
  private renderMagBoundsA: ScalarBounds = computeMagnitudeSizingBounds(new Float32Array(0));
  private renderMagBoundsB: ScalarBounds = computeMagnitudeSizingBounds(new Float32Array(0));
  private dimPosA: Float32Array = new Float32Array(0);
  private dimPosB: Float32Array = new Float32Array(0);
  private posTopoRepA: Float32Array = new Float32Array(0);
  private posTopoRepB: Float32Array = new Float32Array(0);
  private topoFrameA: Float32Array = new Float32Array(0);
  private topoFrameB: Float32Array = new Float32Array(0);
  private displayCap = 0;
  private zoomStep = CAMERA_ZOOM_STEP;
  private scalarSelA: Float32Array = new Float32Array(0);
  private scalarSelB: Float32Array = new Float32Array(0);
  private boundsA: ScalarBounds = computeScalarBounds(new Float32Array(0), "linear", "solid");
  private boundsB: ScalarBounds = computeScalarBounds(new Float32Array(0), "linear", "solid");
  private appearance: RenderAppearance = { ...DEFAULT_RENDER_APPEARANCE };
  private lutRgba: Uint8Array = buildColormapLutRgba(DEFAULT_RENDER_APPEARANCE.colormap);
  private posIso: Float32Array = new Float32Array(0);
  private posSelA: Float32Array = new Float32Array(0);
  private posSelB: Float32Array = new Float32Array(0);
  private posOobA: Float32Array = new Float32Array(0);
  private posOobB: Float32Array = new Float32Array(0);
  private horizonA: Float32Array = new Float32Array(0);
  private horizonB: Float32Array = new Float32Array(0);
  private oobMaskA: Uint8Array | null = null;
  private oobMaskB: Uint8Array | null = null;
  private epochMask: Uint8Array | null = null;
  private isolateEpoch = false;
  private oobRadiusA = 0;
  private oobRadiusB = 0;
  private posRulerA: Float32Array = new Float32Array(0);
  private posRulerB: Float32Array = new Float32Array(0);
  private constellationVerts: Float32Array = new Float32Array(0);
  private constellationsVisible = false;
  private galCenterLines: Float32Array = new Float32Array(0);
  private galCenterMarker: Float32Array = new Float32Array(0);
  private galCenterVisible = false;
  private selectionMask: Uint8Array | null = null;
  private isolateSelection = false;
  private rulerMode = false;
  private rulerIndices: [number | null, number | null] = [null, null];
  private onObjectPick: ((index: number) => void) | null = null;
  private hoverPickEnabled = false;
  private onObjectHover:
    | ((hit: HoverHit | null, clientX: number, clientY: number) => void)
    | null = null;
  private onObjectClick:
    | ((hit: HoverHit | null, clientX: number, clientY: number) => void)
    | null = null;
  private lastHoverTimeMs = 0;
  private earthVisible = false;
  private earthPosA: [number, number, number] = [0, 0, 0];
  private earthPosB: [number, number, number] = [0, 0, 0];
  private isoVisible = false;
  private abEnabled = false;
  private viewMode: ViewMode = "morph";
  private morph = 0;
  private colorA: [number, number, number] = [...COLOR_MODEL_A];
  private colorB: [number, number, number] = [...COLOR_MODEL_B];
  private colorHypercube: [number, number, number] = hexToRgb01(DEFAULT_DISPLAY_PALETTE.hypercube);
  private clearColor: [number, number, number, number] = [...CLEAR_COLOR_RGBA];
  private bgHex = DEFAULT_DISPLAY_PALETTE.background;
  private yaw = 0.6;
  private pitch = 0.35;
  private roll = 0;
  private targetX = 0;
  private targetY = 0;
  private targetZ = 0;
  private onFrameDrag: FrameDragCallback | null = null;
  private onFrameSync: ((raDeg: number, decDeg: number, betaDeg: number) => void) | null = null;
  private onCameraChange: (() => void) | null = null;
  private distance = DEFAULT_CAMERA_DISTANCE_MPC;
  private observerEyeMode = false;
  private observerEyePos: [number, number, number] = [0, 0, 0];
  private observerFovRad = FOV_Y_RAD;
  private dragging = false;
  private panDragging = false;
  private movedSinceDown = false;
  private downClientX = 0;
  private downClientY = 0;
  private lastX = 0;
  private lastY = 0;
  private resizeObserver: ResizeObserver | null = null;
  private currentDpr = 1;

  private readonly onPointerDown = (e: PointerEvent): void => {
    if (e.button === 1) {
      e.preventDefault();
    }
    this.dragging = true;
    this.onObjectHover?.(null, 0, 0);
    this.panDragging = e.button === 2 || e.button === 1 || e.ctrlKey || e.metaKey;
    this.movedSinceDown = false;
    this.downClientX = e.clientX;
    this.downClientY = e.clientY;
    this.lastX = e.clientX;
    this.lastY = e.clientY;
    if (this.canvas && this.panDragging) {
      this.canvas.style.cursor = "move";
    }
    this.canvas?.setPointerCapture(e.pointerId);
  };

  private readonly onPointerLeave = (): void => {
    this.onObjectHover?.(null, 0, 0);
  };

  private readonly onPointerMove = (e: PointerEvent): void => {
    if (!this.dragging) {
      if (this.hoverPickEnabled && this.onObjectHover) {
        const now = typeof performance !== "undefined" ? performance.now() : Date.now();
        if (now - this.lastHoverTimeMs >= 80) {
          this.lastHoverTimeMs = now;
          const hit = this.pickHoverTargetAtClientPos(e.clientX, e.clientY);
          this.onObjectHover(hit, e.clientX, e.clientY);
        }
      }
      return;
    }
    if (
      !this.movedSinceDown &&
      Math.hypot(e.clientX - this.downClientX, e.clientY - this.downClientY) >=
        RULER_CLICK_DRAG_TOLERANCE_PX
    ) {
      this.movedSinceDown = true;
    }
    const dx = e.clientX - this.lastX;
    const dy = e.clientY - this.lastY;
    this.lastX = e.clientX;
    this.lastY = e.clientY;
    if (!this.movedSinceDown) {
      return;
    }
    if (this.panDragging) {
      if (this.observerEyeMode) {
        return;
      }
      const viewHeightPx = Math.max(1, this.canvas?.clientHeight ?? 600);
      const worldPerPx = (2 * this.distance * Math.tan(FOV_Y_RAD / 2)) / viewHeightPx;
      const { rx, ry, rz, ux, uy, uz } = computeCameraBasis(
        this.yaw,
        this.pitch,
        this.roll,
        this.distance,
      );
      const stepR = -dx * worldPerPx;
      const stepU = dy * worldPerPx;
      const nx = this.targetX + rx * stepR + ux * stepU;
      const ny = this.targetY + ry * stepR + uy * stepU;
      const nz = this.targetZ + rz * stepR + uz * stepU;
      const clampTarget = (v: number): number =>
        Math.max(-MAX_CAMERA_DISTANCE_MPC, Math.min(MAX_CAMERA_DISTANCE_MPC, v));
      this.targetX = clampTarget(nx);
      this.targetY = clampTarget(ny);
      this.targetZ = clampTarget(nz);
      this.render();
      this.onCameraChange?.();
      return;
    }
    const { dYawRad, dPitchRad } = computeCameraDragDeltas(
      dx,
      dy,
      this.observerEyeMode,
      this.observerFovRad,
      this.pitch,
      this.roll,
    );
    const rollDeltaRad = -dx * ORBIT_SENSITIVITY_RAD_PER_PX;
    if (this.onFrameDrag) {
      const rawDxDeg = dYawRad * RAD_TO_DEG;
      const rawDyDeg = dPitchRad * RAD_TO_DEG;
      if (e.shiftKey) {
        this.onFrameDrag(0, 0, rollDeltaRad * RAD_TO_DEG, rawDxDeg, rawDyDeg);
      } else {
        this.onFrameDrag(rawDxDeg, rawDyDeg, 0, rawDxDeg, rawDyDeg);
      }
      this.onCameraChange?.();
      return;
    }
    if (e.shiftKey) {
      this.roll += rollDeltaRad;
    } else {
      this.yaw += dYawRad;
      this.pitch = Math.max(-MAX_PITCH_RAD, Math.min(MAX_PITCH_RAD, this.pitch + dPitchRad));
    }
    this.render();
    this.onCameraChange?.();
  };

  private readonly onPointerUp = (e: PointerEvent): void => {
    if (
      e.type === "pointerup" &&
      this.dragging &&
      !this.panDragging &&
      !this.movedSinceDown
    ) {
      if (this.rulerMode && this.onObjectPick) {
        const picked = this.pickObjectAtClientPos(e.clientX, e.clientY);
        if (picked !== null) {
          this.onObjectPick(picked);
        }
      } else if (!this.rulerMode && this.onObjectClick) {
        const hit = this.pickHoverTargetAtClientPos(e.clientX, e.clientY);
        this.onObjectClick(hit, e.clientX, e.clientY);
      }
    }
    this.dragging = false;
    this.panDragging = false;
    if (this.canvas) {
      this.canvas.style.cursor = this.rulerMode ? "crosshair" : "";
    }
  };

  private readonly onWheel = (e: WheelEvent): void => {
    e.preventDefault();
    const rect = this.canvas?.getBoundingClientRect();
    const pageH = rect && rect.height > 0 ? rect.height : 800;
    const factor = normalizeWheelZoomFactor(e.deltaY, e.deltaMode, this.zoomStep, pageH);
    if (Math.abs(factor - 1) < 1e-12) {
      return;
    }
    let ndcX = 0;
    let ndcY = 0;
    let aspect = 1;
    if (rect && rect.width > 0 && rect.height > 0) {
      const localX = e.clientX - rect.left;
      const localY = e.clientY - rect.top;
      const isSplit = this.viewMode === "split";
      const vpW = isSplit ? rect.width / 2 : rect.width;
      const vpX = isSplit && localX >= rect.width / 2 ? localX - rect.width / 2 : localX;
      ndcX = Math.max(-1, Math.min(1, (vpX / Math.max(1, vpW)) * 2 - 1));
      ndcY = Math.max(-1, Math.min(1, 1 - (localY / Math.max(1, rect.height)) * 2));
      aspect = vpW / Math.max(1, rect.height);
    }
    if (this.observerEyeMode) {
      const oldFov = this.observerFovRad;
      const newFov = Math.max(
        MIN_OBSERVER_FOV_RAD,
        Math.min(MAX_OBSERVER_FOV_RAD, oldFov * factor),
      );
      if (Math.abs(newFov - oldFov) < 1e-12) {
        return;
      }
      const next = computeObserverCursorZoomAngles(
        this.yaw,
        this.pitch,
        this.roll,
        oldFov,
        newFov,
        ndcX,
        ndcY,
        aspect,
      );
      this.observerFovRad = newFov;
      this.yaw = next.yaw;
      this.pitch = next.pitch;
      this.onFrameSync?.(
        this.yaw * RAD_TO_DEG,
        this.pitch * RAD_TO_DEG,
        this.roll * RAD_TO_DEG,
      );
    } else {
      const oldDist = this.distance;
      const newDist = Math.max(
        MIN_CAMERA_DISTANCE_MPC,
        Math.min(MAX_CAMERA_DISTANCE_MPC, oldDist * factor),
      );
      if (Math.abs(newDist - oldDist) < 1e-9) {
        return;
      }
      const [sx, sy, sz] = computeOrbitCursorZoomShift(
        this.yaw,
        this.pitch,
        this.roll,
        oldDist,
        newDist,
        ndcX,
        ndcY,
        aspect,
      );
      const clampTarget = (v: number): number =>
        Math.max(-MAX_CAMERA_DISTANCE_MPC, Math.min(MAX_CAMERA_DISTANCE_MPC, v));
      this.distance = newDist;
      this.targetX = clampTarget(this.targetX + sx);
      this.targetY = clampTarget(this.targetY + sy);
      this.targetZ = clampTarget(this.targetZ + sz);
    }
    this.render();
    this.onCameraChange?.();
  };

  private readonly onContextMenu = (e: MouseEvent): void => {
    e.preventDefault();
  };

  private readonly onDoubleClick = (): void => {
    if (this.rulerMode) {
      return;
    }
    this.onObjectClick?.(null, 0, 0);
    this.resetView();
  };

  resetView(): void {
    this.observerEyeMode = false;
    this.observerFovRad = FOV_Y_RAD;
    this.targetX = 0;
    this.targetY = 0;
    this.targetZ = 0;
    this.distance = DEFAULT_CAMERA_DISTANCE_MPC;
    this.render();
    this.onCameraChange?.();
  }

  focusTarget(target: readonly [number, number, number] | null): void {
    this.observerEyeMode = false;
    this.observerFovRad = FOV_Y_RAD;
    if (!target) {
      this.resetView();
      return;
    }
    const clampTarget = (v: number): number =>
      Math.max(-MAX_CAMERA_DISTANCE_MPC, Math.min(MAX_CAMERA_DISTANCE_MPC, v));
    this.targetX = clampTarget(target[0]);
    this.targetY = clampTarget(target[1]);
    this.targetZ = clampTarget(target[2]);
    this.render();
    this.onCameraChange?.();
  }

  getObjectWorldPosition(hit: HoverHit): [number, number, number] | null {
    const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
    const preferB = this.viewMode !== "split" && alphaB > alphaA;
    if (hit.kind === "catalog") {
      const buf =
        preferB && this.posB.length >= POSITION_STRIDE
          ? this.posB
          : this.posA.length >= POSITION_STRIDE
            ? this.posA
            : this.posB;
      const base = hit.index * POSITION_STRIDE;
      if (hit.index < 0 || base + 2 >= buf.length) {
        return null;
      }
      const x = buf[base];
      const y = buf[base + 1];
      const z = buf[base + 2];
      return Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z) ? [x, y, z] : null;
    }
    const primaryMap = preferB && this.gpuTilesB.size > 0 ? this.gpuTilesB : this.gpuTilesA;
    const secondaryMap = primaryMap === this.gpuTilesA ? this.gpuTilesB : this.gpuTilesA;
    const tile = primaryMap.get(hit.tileId) ?? secondaryMap.get(hit.tileId);
    if (!tile) {
      return null;
    }
    const base = hit.index * POSITION_STRIDE;
    if (hit.index < 0 || base + 2 >= tile.positions.length) {
      return null;
    }
    const x = tile.positions[base];
    const y = tile.positions[base + 1];
    const z = tile.positions[base + 2];
    return Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z) ? [x, y, z] : null;
  }

  lookAtPoint(target: readonly [number, number, number], zoomIn = true): void {
    const safeTarget: [number, number, number] = [
      Math.max(-MAX_CAMERA_DISTANCE_MPC, Math.min(MAX_CAMERA_DISTANCE_MPC, target[0])),
      Math.max(-MAX_CAMERA_DISTANCE_MPC, Math.min(MAX_CAMERA_DISTANCE_MPC, target[1])),
      Math.max(-MAX_CAMERA_DISTANCE_MPC, Math.min(MAX_CAMERA_DISTANCE_MPC, target[2])),
    ];
    if (this.observerEyeMode) {
      const angles = computeLookAtAngles(this.observerEyePos, safeTarget);
      if (angles) {
        this.yaw = angles.yaw;
        this.pitch = angles.pitch;
        this.onFrameSync?.(
          this.yaw * RAD_TO_DEG,
          this.pitch * RAD_TO_DEG,
          this.roll * RAD_TO_DEG,
        );
      }
      if (zoomIn) {
        const searchFovRad = (25 * Math.PI) / 180;
        this.observerFovRad = Math.min(this.observerFovRad, searchFovRad);
      }
    } else {
      this.targetX = safeTarget[0];
      this.targetY = safeTarget[1];
      this.targetZ = safeTarget[2];
      if (zoomIn) {
        const distFromOrigin = Math.hypot(safeTarget[0], safeTarget[1], safeTarget[2]);
        const suggested =
          distFromOrigin > 0
            ? Math.max(MIN_CAMERA_DISTANCE_MPC, distFromOrigin * 0.6)
            : Math.max(MIN_CAMERA_DISTANCE_MPC, this.distance * 0.25);
        this.distance = Math.max(
          MIN_CAMERA_DISTANCE_MPC,
          Math.min(MAX_CAMERA_DISTANCE_MPC, Math.min(this.distance, suggested)),
        );
      }
    }
    this.render();
    this.onCameraChange?.();
  }

  setObserverEyeMode(enabled: boolean, eyePos?: readonly [number, number, number]): void {
    this.observerEyeMode = enabled;
    if (enabled && eyePos) {
      this.observerEyePos = [
        Number.isFinite(eyePos[0]) ? eyePos[0] : 0,
        Number.isFinite(eyePos[1]) ? eyePos[1] : 0,
        Number.isFinite(eyePos[2]) ? eyePos[2] : 0,
      ];
      this.observerFovRad = FOV_Y_RAD;
    } else if (!enabled) {
      this.observerFovRad = FOV_Y_RAD;
    }
    this.render();
    this.onCameraChange?.();
  }

  getObserverEyeMode(): boolean {
    return this.observerEyeMode;
  }

  private computeActiveMvp(aspect: number): Float32Array {
    if (this.observerEyeMode) {
      const far = Math.max(FAR_CLIP_MPC, this.distance * 4);
      return buildObserverMvpMatrix(
        this.yaw,
        this.pitch,
        this.roll,
        this.observerEyePos[0],
        this.observerEyePos[1],
        this.observerEyePos[2],
        aspect,
        this.observerFovRad,
        OBSERVER_NEAR_CLIP_MPC,
        far,
      );
    }
    const clip = computeClipPlanes(this.distance);
    return buildMvpMatrix(
      this.yaw,
      this.pitch,
      this.roll,
      this.distance,
      aspect,
      this.targetX,
      this.targetY,
      this.targetZ,
      clip.near,
      clip.far,
    );
  }

  setOnCameraChange(cb: (() => void) | null): void {
    this.onCameraChange = cb;
  }

  getCameraFrustumState(): CameraFrustumSnapshot {
    const w = this.canvas?.width ?? 1280;
    const h = Math.max(1, this.canvas?.height ?? 720);
    if (this.observerEyeMode) {
      const { fx, fy, fz } = computeObserverBasis(this.yaw, this.pitch, this.roll);
      const [ox, oy, oz] = this.observerEyePos;
      const refDist = DEFAULT_CAMERA_DISTANCE_MPC;
      return {
        target: [ox + fx * refDist, oy + fy * refDist, oz + fz * refDist],
        eye: [ox, oy, oz],
        distance: refDist,
        fovYRad: this.observerFovRad,
        aspect: w / h,
      };
    }
    const { ex, ey, ez } = computeCameraBasis(this.yaw, this.pitch, this.roll, this.distance);
    return {
      target: [this.targetX, this.targetY, this.targetZ],
      eye: [this.targetX + ex, this.targetY + ey, this.targetZ + ez],
      distance: this.distance,
      fovYRad: FOV_Y_RAD,
      aspect: w / h,
    };
  }

  getCameraViewState(): {
    distance: number;
    zoomFactor: number;
    target: [number, number, number];
    observerMode: boolean;
    fovDeg: number;
  } {
    if (this.observerEyeMode) {
      return {
        distance: 0,
        zoomFactor: Math.tan(FOV_Y_RAD / 2) / Math.tan(this.observerFovRad / 2),
        target: [...this.observerEyePos],
        observerMode: true,
        fovDeg: this.observerFovRad * RAD_TO_DEG,
      };
    }
    return {
      distance: this.distance,
      zoomFactor: DEFAULT_CAMERA_DISTANCE_MPC / Math.max(MIN_CAMERA_DISTANCE_MPC, this.distance),
      target: [this.targetX, this.targetY, this.targetZ],
      observerMode: false,
      fovDeg: FOV_Y_RAD * RAD_TO_DEG,
    };
  }

  attach(canvas: HTMLCanvasElement): void {
    this.canvas = canvas;
    canvas.addEventListener("pointerdown", this.onPointerDown);
    canvas.addEventListener("pointermove", this.onPointerMove);
    canvas.addEventListener("pointerleave", this.onPointerLeave);
    canvas.addEventListener("pointerup", this.onPointerUp);
    canvas.addEventListener("pointercancel", this.onPointerUp);
    canvas.addEventListener("wheel", this.onWheel, { passive: false });
    canvas.addEventListener("contextmenu", this.onContextMenu);
    canvas.addEventListener("dblclick", this.onDoubleClick);

    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => {
        this.render();
      });
      this.resizeObserver.observe(canvas);
    }

    const gl = canvas.getContext("webgl2", { antialias: true });
    if (!gl) {
      this.ctx2d = canvas.getContext("2d");
      this.render();
      return;
    }

    this.gl = gl;
    const vs = compileShader(gl, gl.VERTEX_SHADER, VERTEX_SHADER_SRC);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, FRAGMENT_SHADER_SRC);
    const program = gl.createProgram();
    if (!program) {
      throw new Error("error.renderer.program_create");
    }
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      const log = gl.getProgramInfoLog(program) ?? "link failed";
      gl.deleteProgram(program);
      throw new Error(`error.renderer.program_link: ${log}`);
    }
    this.program = program;

    this.uMvp = gl.getUniformLocation(program, "u_mvp");
    this.uPointSize = gl.getUniformLocation(program, "u_pointSize");
    this.uSizeByMag = gl.getUniformLocation(program, "u_sizeByMag");
    this.uIsLine = gl.getUniformLocation(program, "u_isLine");
    this.uMagMin = gl.getUniformLocation(program, "u_magMin");
    this.uMagMax = gl.getUniformLocation(program, "u_magMax");
    this.uColor = gl.getUniformLocation(program, "u_color");
    this.uUseScalarMap = gl.getUniformLocation(program, "u_useScalarMap");
    this.uLut = gl.getUniformLocation(program, "u_lut");
    this.uMinVal = gl.getUniformLocation(program, "u_minVal");
    this.uMaxVal = gl.getUniformLocation(program, "u_maxVal");
    this.uUseLog = gl.getUniformLocation(program, "u_useLog");
    this.uInvertScale = gl.getUniformLocation(program, "u_invertScale");
    this.uAlpha = gl.getUniformLocation(program, "u_alpha");
    this.uMissingColor = gl.getUniformLocation(program, "u_missingColor");

    const ivs = compileShader(gl, gl.VERTEX_SHADER, INSTANCED_VERTEX_SHADER_SRC);
    const ifs = compileShader(gl, gl.FRAGMENT_SHADER, INSTANCED_FRAGMENT_SHADER_SRC);
    const instProg = gl.createProgram();
    if (!instProg) {
      throw new Error("error.renderer.program_create");
    }
    gl.attachShader(instProg, ivs);
    gl.attachShader(instProg, ifs);
    gl.linkProgram(instProg);
    gl.deleteShader(ivs);
    gl.deleteShader(ifs);
    this.instProgram = instProg;
    this.iuMvp = gl.getUniformLocation(instProg, "u_mvp");
    this.iuPointSize = gl.getUniformLocation(instProg, "u_pointSize");
    this.iuViewportSize = gl.getUniformLocation(instProg, "u_viewportSize");
    this.iuColor = gl.getUniformLocation(instProg, "u_color");
    this.iuUseScalarMap = gl.getUniformLocation(instProg, "u_useScalarMap");
    this.iuLut = gl.getUniformLocation(instProg, "u_lut");
    this.iuMinVal = gl.getUniformLocation(instProg, "u_minVal");
    this.iuMaxVal = gl.getUniformLocation(instProg, "u_maxVal");
    this.iuUseLog = gl.getUniformLocation(instProg, "u_useLog");
    this.iuInvertScale = gl.getUniformLocation(instProg, "u_invertScale");
    this.iuAlpha = gl.getUniformLocation(instProg, "u_alpha");
    this.iuMissingColor = gl.getUniformLocation(instProg, "u_missingColor");

    const quadBuf = gl.createBuffer();
    if (quadBuf) {
      gl.bindBuffer(gl.ARRAY_BUFFER, quadBuf);
      gl.bufferData(gl.ARRAY_BUFFER, QUAD_STRIP_VERTICES, gl.STATIC_DRAW);
      this.quadBuf = quadBuf;
    }
    for (const tileMap of [this.gpuTilesA, this.gpuTilesB]) {
      for (const entry of tileMap.values()) {
        this.initGpuTileBuffers(gl, entry);
      }
    }

    const createPointVao = (
      withScalar: boolean,
      withMag = false,
    ): {
      vao: WebGLVertexArrayObject | null;
      buf: WebGLBuffer | null;
      scalarBuf: WebGLBuffer | null;
      magBuf: WebGLBuffer | null;
    } => {
      const vao = gl.createVertexArray();
      const buf = gl.createBuffer();
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, POSITION_STRIDE, gl.FLOAT, false, 0, 0);
      let scalarBuf: WebGLBuffer | null = null;
      if (withScalar) {
        scalarBuf = gl.createBuffer();
        gl.bindBuffer(gl.ARRAY_BUFFER, scalarBuf);
        gl.vertexAttribPointer(1, 1, gl.FLOAT, false, 0, 0);
        gl.disableVertexAttribArray(1);
      }
      let magBuf: WebGLBuffer | null = null;
      if (withMag) {
        magBuf = gl.createBuffer();
        gl.bindBuffer(gl.ARRAY_BUFFER, magBuf);
        gl.vertexAttribPointer(2, 1, gl.FLOAT, false, 0, 0);
        gl.disableVertexAttribArray(2);
      }
      return { vao, buf, scalarBuf, magBuf };
    };

    const a = createPointVao(true, true);
    this.vaoA = a.vao;
    this.bufA = a.buf;
    this.bufScalarA = a.scalarBuf;
    this.bufMagA = a.magBuf;
    const b = createPointVao(true, true);
    this.vaoB = b.vao;
    this.bufB = b.buf;
    this.bufScalarB = b.scalarBuf;
    this.bufMagB = b.magBuf;
    const iso = createPointVao(false);
    this.vaoIso = iso.vao;
    this.bufIso = iso.buf;
    const selA = createPointVao(true);
    this.vaoSelA = selA.vao;
    this.bufSelA = selA.buf;
    this.bufScalarSelA = selA.scalarBuf;
    const selB = createPointVao(true);
    this.vaoSelB = selB.vao;
    this.bufSelB = selB.buf;
    this.bufScalarSelB = selB.scalarBuf;
    const oobA = createPointVao(false);
    this.vaoOobA = oobA.vao;
    this.bufOobA = oobA.buf;
    const oobB = createPointVao(false);
    this.vaoOobB = oobB.buf ? oobB.vao : null;
    this.bufOobB = oobB.buf;
    const dimA = createPointVao(false);
    this.vaoDimA = dimA.vao;
    this.bufDimA = dimA.buf;
    const dimB = createPointVao(false);
    this.vaoDimB = dimB.vao;
    this.bufDimB = dimB.buf;
    const trA = createPointVao(false);
    this.vaoTopoRepA = trA.vao;
    this.bufTopoRepA = trA.buf;
    const trB = createPointVao(false);
    this.vaoTopoRepB = trB.vao;
    this.bufTopoRepB = trB.buf;
    const tfA = createPointVao(false);
    this.vaoTopoFrameA = tfA.vao;
    this.bufTopoFrameA = tfA.buf;
    const tfB = createPointVao(false);
    this.vaoTopoFrameB = tfB.vao;
    this.bufTopoFrameB = tfB.buf;
    const horA = createPointVao(false);
    this.vaoHorizonA = horA.vao;
    this.bufHorizonA = horA.buf;
    const horB = createPointVao(false);
    this.vaoHorizonB = horB.vao;
    this.bufHorizonB = horB.buf;
    const rulerA = createPointVao(false);
    this.vaoRulerA = rulerA.vao;
    this.bufRulerA = rulerA.buf;
    const rulerB = createPointVao(false);
    this.vaoRulerB = rulerB.vao;
    this.bufRulerB = rulerB.buf;
    const earth = createPointVao(false);
    this.vaoEarth = earth.vao;
    this.bufEarth = earth.buf;
    const constellations = createPointVao(false);
    this.vaoConstellations = constellations.vao;
    this.bufConstellations = constellations.buf;
    const galLines = createPointVao(false);
    this.vaoGalCenterLines = galLines.vao;
    this.bufGalCenterLines = galLines.buf;
    const galMarker = createPointVao(false);
    this.vaoGalCenterMarker = galMarker.vao;
    this.bufGalCenterMarker = galMarker.buf;

    const lutTex = gl.createTexture();
    if (lutTex) {
      this.lutTexture = lutTex;
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, lutTex);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      this.uploadLutTexture();
    }

    gl.bindVertexArray(null);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    this.uploadBuffer(this.bufA, this.renderPosA);
    this.uploadBuffer(this.bufB, this.renderPosB);
    this.uploadBuffer(this.bufDimA, this.dimPosA);
    this.uploadBuffer(this.bufDimB, this.dimPosB);
    this.uploadBuffer(this.bufTopoRepA, this.posTopoRepA);
    this.uploadBuffer(this.bufTopoRepB, this.posTopoRepB);
    this.uploadBuffer(this.bufTopoFrameA, this.topoFrameA);
    this.uploadBuffer(this.bufTopoFrameB, this.topoFrameB);
    this.uploadBuffer(this.bufScalarA, this.renderScalarsA);
    this.uploadBuffer(this.bufScalarB, this.renderScalarsB);
    this.uploadBuffer(this.bufMagA, this.renderMagsA);
    this.uploadBuffer(this.bufMagB, this.renderMagsB);
    this.uploadBuffer(this.bufIso, this.posIso);
    this.rebuildSelectionBuffers();
    this.rebuildOutOfDomainBuffers();
    this.rebuildRulerBuffers();
    this.render();
  }

  private uploadLutTexture(): void {
    if (!this.gl || !this.lutTexture) {
      return;
    }
    this.gl.activeTexture(this.gl.TEXTURE0);
    this.gl.bindTexture(this.gl.TEXTURE_2D, this.lutTexture);
    this.gl.texImage2D(
      this.gl.TEXTURE_2D,
      0,
      this.gl.RGBA,
      256,
      1,
      0,
      this.gl.RGBA,
      this.gl.UNSIGNED_BYTE,
      this.lutRgba,
    );
  }

  private uploadBuffer(buf: WebGLBuffer | null, data: Float32Array): void {
    if (this.gl && buf) {
      this.gl.bindBuffer(this.gl.ARRAY_BUFFER, buf);
      this.gl.bufferData(this.gl.ARRAY_BUFFER, data, this.gl.STATIC_DRAW);
    }
  }

  private extractRulerVertices(src: Float32Array): Float32Array {
    const out: number[] = [];
    const total = Math.floor(src.length / POSITION_STRIDE);
    for (const idx of this.rulerIndices) {
      if (idx === null || idx < 0 || idx >= total) continue;
      const base = idx * POSITION_STRIDE;
      out.push(src[base], src[base + 1], src[base + 2]);
    }
    return new Float32Array(out);
  }

  private rebuildRulerBuffers(): void {
    this.posRulerA = this.extractRulerVertices(this.posA);
    this.posRulerB = this.extractRulerVertices(this.posB);
    this.uploadBuffer(this.bufRulerA, this.posRulerA);
    this.uploadBuffer(this.bufRulerB, this.posRulerB);
  }

  private rebuildSelectionBuffers(): void {
    const useTiledA = this.posA.length === 0 && this.gpuTilesA.size > 0;
    const useTiledB = this.posB.length === 0 && this.gpuTilesB.size > 0;
    if (useTiledA) {
      const { posSel, scalarSel } = this.extractTiledSelection(this.gpuTilesA);
      this.posSelA = posSel;
      this.scalarSelA = scalarSel;
    } else {
      this.posSelA = extractMaskedPositions(this.posA, this.selectionMask);
      this.scalarSelA = extractSelectedScalars(this.scalarsA, this.selectionMask);
    }
    if (useTiledB) {
      const { posSel, scalarSel } = this.extractTiledSelection(this.gpuTilesB);
      this.posSelB = posSel;
      this.scalarSelB = scalarSel;
    } else {
      this.posSelB = extractMaskedPositions(this.posB, this.selectionMask);
      this.scalarSelB = extractSelectedScalars(this.scalarsB, this.selectionMask);
    }
    this.uploadBuffer(this.bufSelA, this.posSelA);
    this.uploadBuffer(this.bufSelB, this.posSelB);
    this.uploadBuffer(this.bufScalarSelA, this.scalarSelA);
    this.uploadBuffer(this.bufScalarSelB, this.scalarSelB);
  }

  private extractTiledSelection(tileMap: Map<string, GpuTileEntry>): {
    posSel: Float32Array;
    scalarSel: Float32Array;
  } {
    const mask = this.selectionMask;
    if (!mask || mask.length === 0 || tileMap.size === 0) {
      return { posSel: new Float32Array(0), scalarSel: new Float32Array(0) };
    }
    const sortedIds = Array.from(tileMap.keys()).sort();
    let totalPoints = 0;
    let selectedCount = 0;
    for (const id of sortedIds) {
      const tile = tileMap.get(id)!;
      for (let i = 0; i < tile.pointCount; i += 1) {
        if (totalPoints + i < mask.length && mask[totalPoints + i] === 1) {
          selectedCount += 1;
        }
      }
      totalPoints += tile.pointCount;
    }
    if (selectedCount === 0) {
      return { posSel: new Float32Array(0), scalarSel: new Float32Array(0) };
    }
    const posSel = new Float32Array(selectedCount * POSITION_STRIDE);
    const scalarSel = new Float32Array(selectedCount);
    let globalIdx = 0;
    let writeIdx = 0;
    for (const id of sortedIds) {
      const tile = tileMap.get(id)!;
      const hasTileScalars = tile.scalars.length >= tile.pointCount;
      for (let i = 0; i < tile.pointCount; i += 1) {
        if (globalIdx < mask.length && mask[globalIdx] === 1) {
          const srcBase = i * POSITION_STRIDE;
          const dstBase = writeIdx * POSITION_STRIDE;
          posSel[dstBase] = tile.positions[srcBase];
          posSel[dstBase + 1] = tile.positions[srcBase + 1];
          posSel[dstBase + 2] = tile.positions[srcBase + 2];
          scalarSel[writeIdx] = hasTileScalars ? tile.scalars[i] : Number.NaN;
          writeIdx += 1;
        }
        globalIdx += 1;
      }
    }
    return { posSel, scalarSel };
  }

  private rebuildOutOfDomainBuffers(): void {
    this.posOobA = extractMaskedPositions(this.posA, this.oobMaskA);
    this.posOobB = extractMaskedPositions(this.posB, this.oobMaskB);
    this.horizonA =
      this.posOobA.length >= POSITION_STRIDE && this.oobRadiusA > 0
        ? buildHorizonSphereVertices(this.oobRadiusA)
        : new Float32Array(0);
    this.horizonB =
      this.posOobB.length >= POSITION_STRIDE && this.oobRadiusB > 0
        ? buildHorizonSphereVertices(this.oobRadiusB)
        : new Float32Array(0);
    this.uploadBuffer(this.bufOobA, this.posOobA);
    this.uploadBuffer(this.bufOobB, this.posOobB);
    this.uploadBuffer(this.bufHorizonA, this.horizonA);
    this.uploadBuffer(this.bufHorizonB, this.horizonB);
  }

  private syncDisplaySlot(slot: "A" | "B"): void {
    const pos = slot === "A" ? this.posA : this.posB;
    const scalars = slot === "A" ? this.scalarsA : this.scalarsB;
    const mags = slot === "A" ? this.magsA : this.magsB;
    const oobMask = slot === "A" ? this.oobMaskA : this.oobMaskB;
    const count = Math.floor(pos.length / POSITION_STRIDE);
    const hasScalars = scalars.length >= count;
    const hasMags = mags.length >= count;
    const hasOob = oobMask !== null && oobMask.length >= count;
    const hasEpoch = this.epochMask !== null && this.epochMask.length >= count;
    const epochMask = hasEpoch ? this.epochMask : null;
    let validCount = count;
    let dimCount = 0;
    if (hasOob || epochMask) {
      validCount = 0;
      for (let i = 0; i < count; i += 1) {
        if (hasOob && oobMask && oobMask[i] === 1) continue;
        if (epochMask && epochMask[i] !== 1) {
          dimCount += 1;
        } else {
          validCount += 1;
        }
      }
    }
    const step =
      this.displayCap > 0 && validCount > this.displayCap
        ? Math.ceil(validCount / this.displayCap)
        : 1;
    let outPos = pos;
    let outScalars = scalars;
    let outMags = mags;
    if (hasOob || epochMask || step > 1) {
      const capEstimate = Math.ceil(validCount / step);
      outPos = new Float32Array(capEstimate * POSITION_STRIDE);
      outScalars = hasScalars ? new Float32Array(capEstimate) : new Float32Array(0);
      outMags = hasMags ? new Float32Array(capEstimate) : new Float32Array(0);
      let w = 0;
      let validSeen = 0;
      for (let i = 0; i < count; i += 1) {
        if (hasOob && oobMask && oobMask[i] === 1) continue;
        if (epochMask && epochMask[i] !== 1) continue;
        if (step > 1 && validSeen % step !== 0) {
          validSeen += 1;
          continue;
        }
        validSeen += 1;
        const rp = i * POSITION_STRIDE;
        const wp = w * POSITION_STRIDE;
        outPos[wp] = pos[rp];
        outPos[wp + 1] = pos[rp + 1];
        outPos[wp + 2] = pos[rp + 2];
        if (hasScalars) {
          outScalars[w] = scalars[i];
        }
        if (hasMags) {
          outMags[w] = mags[i];
        }
        w += 1;
      }
      if (w !== capEstimate) {
        outPos = outPos.subarray(0, w * POSITION_STRIDE);
        if (hasScalars) {
          outScalars = outScalars.subarray(0, w);
        }
        if (hasMags) {
          outMags = outMags.subarray(0, w);
        }
      }
    }

    let dimPos: Float32Array = new Float32Array(0);
    if (epochMask && !this.isolateEpoch && dimCount > 0) {
      const dimStep =
        this.displayCap > 0 && dimCount > this.displayCap
          ? Math.ceil(dimCount / this.displayCap)
          : 1;
      const dimCap = Math.ceil(dimCount / dimStep);
      dimPos = new Float32Array(dimCap * POSITION_STRIDE);
      let wd = 0;
      let dimSeen = 0;
      for (let i = 0; i < count; i += 1) {
        if (hasOob && oobMask && oobMask[i] === 1) continue;
        if (epochMask[i] === 1) continue;
        if (dimStep > 1 && dimSeen % dimStep !== 0) {
          dimSeen += 1;
          continue;
        }
        dimSeen += 1;
        const rp = i * POSITION_STRIDE;
        const wp = wd * POSITION_STRIDE;
        dimPos[wp] = pos[rp];
        dimPos[wp + 1] = pos[rp + 1];
        dimPos[wp + 2] = pos[rp + 2];
        wd += 1;
      }
      if (wd !== dimCap) {
        dimPos = dimPos.subarray(0, wd * POSITION_STRIDE);
      }
    }

    const activeMagBounds =
      hasMags && (hasOob || epochMask)
        ? computeMagnitudeSizingBounds(outMags)
        : slot === "A"
          ? this.magBoundsA
          : this.magBoundsB;

    if (slot === "A") {
      this.renderPosA = outPos;
      this.renderScalarsA = outScalars;
      this.renderMagsA = outMags;
      this.renderMagBoundsA = activeMagBounds;
      this.dimPosA = dimPos;
      this.uploadBuffer(this.bufA, outPos);
      this.uploadBuffer(this.bufScalarA, outScalars);
      this.uploadBuffer(this.bufMagA, outMags);
      this.uploadBuffer(this.bufDimA, dimPos);
    } else {
      this.renderPosB = outPos;
      this.renderScalarsB = outScalars;
      this.renderMagsB = outMags;
      this.renderMagBoundsB = activeMagBounds;
      this.dimPosB = dimPos;
      this.uploadBuffer(this.bufB, outPos);
      this.uploadBuffer(this.bufScalarB, outScalars);
      this.uploadBuffer(this.bufMagB, outMags);
      this.uploadBuffer(this.bufDimB, dimPos);
    }
  }

  private initGpuTileBuffers(gl: WebGL2RenderingContext, entry: GpuTileEntry): void {
    entry.posBuf = gl.createBuffer();
    if (entry.posBuf) {
      gl.bindBuffer(gl.ARRAY_BUFFER, entry.posBuf);
      gl.bufferData(gl.ARRAY_BUFFER, entry.positions, gl.STATIC_DRAW);
    }
    entry.scalarBuf = gl.createBuffer();
    if (entry.scalarBuf) {
      gl.bindBuffer(gl.ARRAY_BUFFER, entry.scalarBuf);
      gl.bufferData(gl.ARRAY_BUFFER, entry.scalars, gl.STATIC_DRAW);
    }
    entry.instVao = gl.createVertexArray();
    entry.boundStride = 0;
  }

  private disposeGpuTileEntry(gl: WebGL2RenderingContext | null, entry: GpuTileEntry): void {
    if (!gl) return;
    if (entry.posBuf) gl.deleteBuffer(entry.posBuf);
    if (entry.scalarBuf) gl.deleteBuffer(entry.scalarBuf);
    if (entry.instVao) gl.deleteVertexArray(entry.instVao);
    entry.posBuf = null;
    entry.scalarBuf = null;
    entry.instVao = null;
  }

  private recomputeGpuTileBounds(slot: "A" | "B"): void {
    const map = slot === "A" ? this.gpuTilesA : this.gpuTilesB;
    const hasStdCloud = (slot === "A" ? this.posA : this.posB).length > 0;
    if (map.size === 0 && hasStdCloud) {
      return;
    }
    const invert =
      this.appearance.colorBy === "magnitude" || this.appearance.colorBy === "abs_magnitude";
    const emptyBounds: ScalarBounds = {
      min: 0,
      max: 1,
      validCount: 0,
      totalCount: 0,
      useLog: this.appearance.scale === "log",
      invert,
    };
    if (map.size === 0 || this.appearance.colorBy === "solid") {
      if (slot === "A") this.boundsA = emptyBounds;
      else this.boundsB = emptyBounds;
      return;
    }
    let min = Infinity;
    let max = -Infinity;
    let validCount = 0;
    let totalCount = 0;
    for (const tile of map.values()) {
      totalCount += tile.pointCount;
      for (let i = 0; i < tile.scalars.length; i += 1) {
        const v = tile.scalars[i];
        if (!Number.isFinite(v)) continue;
        if (this.appearance.scale === "log" && v <= 0) continue;
        validCount += 1;
        if (v < min) min = v;
        if (v > max) max = v;
      }
    }
    if (Number.isFinite(min) && Number.isFinite(max)) {
      const isDopplerZ =
        this.appearance.colormap === "doppler" && this.appearance.colorBy === "redshift";
      const bounds: ScalarBounds = isDopplerZ
        ? (() => {
            const maxAbs = Math.max(Math.abs(min), Math.abs(max), 1e-6);
            return {
              min: -maxAbs,
              max: maxAbs,
              validCount,
              totalCount,
              useLog: false,
              invert: false,
            };
          })()
        : {
            min,
            max: max <= min ? min + 1e-3 : max,
            validCount,
            totalCount,
            useLog: this.appearance.scale === "log",
            invert,
          };
      if (slot === "A") this.boundsA = bounds;
      else this.boundsB = bounds;
    } else {
      if (slot === "A") this.boundsA = { ...emptyBounds, totalCount };
      else this.boundsB = { ...emptyBounds, totalCount };
    }
  }

  upsertGpuTile(
    slot: "A" | "B",
    tileId: string,
    positions: Float32Array,
    scalars: Float32Array,
    boundingSphere: readonly [number, number, number, number],
    revision: number,
    lodTier: number,
  ): void {
    const map = slot === "A" ? this.gpuTilesA : this.gpuTilesB;
    const prev = map.get(tileId);
    const pointCount = Math.floor(positions.length / POSITION_STRIDE);
    if (prev) {
      prev.positions = positions;
      prev.scalars = scalars;
      prev.pointCount = pointCount;
      prev.boundingSphere = [boundingSphere[0], boundingSphere[1], boundingSphere[2], boundingSphere[3]];
      prev.revision = revision;
      prev.lodTier = lodTier;
      prev.boundStride = 0;
      if (this.gl) {
        this.uploadBuffer(prev.posBuf, positions);
        this.uploadBuffer(prev.scalarBuf, scalars);
      }
    } else {
      const entry: GpuTileEntry = {
        tileId,
        revision,
        lodTier,
        pointCount,
        boundingSphere: [boundingSphere[0], boundingSphere[1], boundingSphere[2], boundingSphere[3]],
        positions,
        scalars,
        posBuf: null,
        scalarBuf: null,
        instVao: null,
        boundStride: 0,
      };
      if (this.gl) {
        this.initGpuTileBuffers(this.gl, entry);
      }
      map.set(tileId, entry);
    }
    this.recomputeGpuTileBounds(slot);
    if (this.selectionMask) {
      this.rebuildSelectionBuffers();
    }
    this.render();
  }

  syncGpuTiles(slot: "A" | "B", keepTileIds: readonly string[]): void {
    const map = slot === "A" ? this.gpuTilesA : this.gpuTilesB;
    const keep = new Set(keepTileIds);
    let removed = false;
    for (const [id, entry] of map.entries()) {
      if (!keep.has(id)) {
        this.disposeGpuTileEntry(this.gl, entry);
        map.delete(id);
        removed = true;
      }
    }
    if (removed) {
      this.recomputeGpuTileBounds(slot);
      if (this.selectionMask) {
        this.rebuildSelectionBuffers();
      }
      this.render();
    }
  }

  clearGpuTiles(slot?: "A" | "B"): void {
    const targets = slot ? [slot] : (["A", "B"] as const);
    for (const s of targets) {
      const map = s === "A" ? this.gpuTilesA : this.gpuTilesB;
      for (const entry of map.values()) {
        this.disposeGpuTileEntry(this.gl, entry);
      }
      map.clear();
    }
    this.render();
  }

  getGpuRenderStats(): GpuRenderStats {
    return { ...this.lastGpuStats };
  }

  getGpuScalarBounds(slot: "A" | "B"): ScalarBounds | null {
    const map = slot === "A" ? this.gpuTilesA : this.gpuTilesB;
    if (map.size === 0 || this.appearance.colorBy === "solid") {
      return null;
    }
    return slot === "A" ? this.boundsA : this.boundsB;
  }

  setZoomStep(step: number): void {
    if (Number.isFinite(step) && step > 1.005) {
      this.zoomStep = Math.min(3.0, step);
    }
  }

  setDisplayCap(cap: number): void {
    const next = Math.max(0, Math.round(cap));
    if (this.displayCap === next) {
      return;
    }
    this.displayCap = next;
    this.syncDisplaySlot("A");
    this.syncDisplaySlot("B");
    this.render();
  }

  setScalarsA(scalars: Float32Array): void {
    this.scalarsA = scalars;
    this.boundsA = computeScalarBounds(
      scalars,
      this.appearance.scale,
      this.appearance.colorBy,
      this.appearance.colormap,
    );
    this.syncDisplaySlot("A");
    this.scalarSelA = extractSelectedScalars(this.scalarsA, this.selectionMask);
    this.uploadBuffer(this.bufScalarSelA, this.scalarSelA);
    this.render();
  }

  setScalarsB(scalars: Float32Array): void {
    this.scalarsB = scalars;
    this.boundsB = computeScalarBounds(
      scalars,
      this.appearance.scale,
      this.appearance.colorBy,
      this.appearance.colormap,
    );
    this.syncDisplaySlot("B");
    this.scalarSelB = extractSelectedScalars(this.scalarsB, this.selectionMask);
    this.uploadBuffer(this.bufScalarSelB, this.scalarSelB);
    this.render();
  }

  setMagnitudesA(mags: Float32Array): void {
    this.magsA = mags;
    this.magBoundsA = computeMagnitudeSizingBounds(mags);
    this.syncDisplaySlot("A");
    this.render();
  }

  setMagnitudesB(mags: Float32Array): void {
    this.magsB = mags;
    this.magBoundsB = computeMagnitudeSizingBounds(mags);
    this.syncDisplaySlot("B");
    this.render();
  }

  setAppearance(appearance: RenderAppearance): void {
    const cmapChanged = this.appearance.colormap !== appearance.colormap;
    this.appearance = { ...appearance };
    if (cmapChanged) {
      this.lutRgba = buildColormapLutRgba(appearance.colormap);
      this.uploadLutTexture();
    }
    this.boundsA = computeScalarBounds(
      this.scalarsA,
      appearance.scale,
      appearance.colorBy,
      appearance.colormap,
    );
    this.boundsB = computeScalarBounds(
      this.scalarsB,
      appearance.scale,
      appearance.colorBy,
      appearance.colormap,
    );
    if (this.gpuTilesA.size > 0) {
      this.recomputeGpuTileBounds("A");
    }
    if (this.gpuTilesB.size > 0) {
      this.recomputeGpuTileBounds("B");
    }
    this.render();
  }

  setPositionsA(positions: Float32Array): void {
    this.posA = positions;
    this.syncDisplaySlot("A");
    if (this.abEnabled && this.posB.length === 0) {
      this.posB = positions;
      this.syncDisplaySlot("B");
    }
    this.rebuildSelectionBuffers();
    this.rebuildOutOfDomainBuffers();
    this.rebuildRulerBuffers();
    this.render();
  }

  setAbEnabled(enabled: boolean): void {
    if (this.abEnabled === enabled) {
      return;
    }
    this.abEnabled = enabled;
    if (!enabled) {
      this.posB = new Float32Array(0);
      this.scalarsB = new Float32Array(0);
      this.renderPosB = new Float32Array(0);
      this.renderScalarsB = new Float32Array(0);
      this.dimPosB = new Float32Array(0);
      this.scalarSelB = new Float32Array(0);
      this.uploadBuffer(this.bufB, this.renderPosB);
      this.uploadBuffer(this.bufScalarB, this.renderScalarsB);
      this.uploadBuffer(this.bufDimB, this.dimPosB);
      this.uploadBuffer(this.bufScalarSelB, this.scalarSelB);
      this.render();
    }
  }

  setPositionsB(positions: Float32Array): void {
    this.posB = positions;
    this.syncDisplaySlot("B");
    this.rebuildSelectionBuffers();
    this.rebuildOutOfDomainBuffers();
    this.rebuildRulerBuffers();
    this.render();
  }

  setIsotropicPositions(positions: Float32Array): void {
    this.posIso = positions;
    this.uploadBuffer(this.bufIso, positions);
    this.render();
  }

  setSelectionMask(mask: Uint8Array | null): void {
    this.selectionMask = mask;
    this.rebuildSelectionBuffers();
    this.render();
  }

  setEpochMask(mask: Uint8Array | null, isolate: boolean): void {
    this.epochMask = mask;
    this.isolateEpoch = isolate;
    this.syncDisplaySlot("A");
    this.syncDisplaySlot("B");
    this.render();
  }

  setTopologyGeometry(
    repA: Float32Array,
    repB: Float32Array,
    frameA: Float32Array,
    frameB: Float32Array,
  ): void {
    this.posTopoRepA = repA;
    this.posTopoRepB = repB;
    this.topoFrameA = frameA;
    this.topoFrameB = frameB;
    this.uploadBuffer(this.bufTopoRepA, repA);
    this.uploadBuffer(this.bufTopoRepB, repB);
    this.uploadBuffer(this.bufTopoFrameA, frameA);
    this.uploadBuffer(this.bufTopoFrameB, frameB);
    this.render();
  }

  setOutOfDomainMasks(
    maskA: Uint8Array | null,
    maskB: Uint8Array | null,
    boundaryRadiusA: number,
    boundaryRadiusB: number,
  ): void {
    this.oobMaskA = maskA && maskA.length > 0 ? maskA : null;
    this.oobMaskB = maskB && maskB.length > 0 ? maskB : null;
    this.oobRadiusA = Number.isFinite(boundaryRadiusA) ? boundaryRadiusA : 0;
    this.oobRadiusB = Number.isFinite(boundaryRadiusB) ? boundaryRadiusB : 0;
    this.syncDisplaySlot("A");
    this.syncDisplaySlot("B");
    this.rebuildOutOfDomainBuffers();
    this.render();
  }

  setIsolateSelection(isolated: boolean): void {
    this.isolateSelection = isolated;
    this.render();
  }

  setRulerMode(enabled: boolean): void {
    this.rulerMode = enabled;
    if (this.canvas) {
      this.canvas.style.cursor = enabled ? "crosshair" : "";
    }
  }

  setRulerIndices(indexA: number | null, indexB: number | null): void {
    this.rulerIndices = [indexA, indexB];
    this.rebuildRulerBuffers();
    this.render();
  }

  setOnObjectPick(cb: ((index: number) => void) | null): void {
    this.onObjectPick = cb;
  }

  setHoverPickEnabled(enabled: boolean): void {
    this.hoverPickEnabled = enabled;
    if (!enabled) {
      this.onObjectHover?.(null, 0, 0);
    }
  }

  setOnObjectHover(
    cb: ((hit: HoverHit | null, clientX: number, clientY: number) => void) | null,
  ): void {
    this.onObjectHover = cb;
  }

  setOnObjectClick(
    cb: ((hit: HoverHit | null, clientX: number, clientY: number) => void) | null,
  ): void {
    this.onObjectClick = cb;
  }

  private pickHoverTargetAtClientPos(clientX: number, clientY: number): HoverHit | null {
    const canvas = this.canvas;
    if (!canvas) {
      return null;
    }
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      return null;
    }
    const localX = clientX - rect.left;
    const localY = clientY - rect.top;
    const isSplit = this.viewMode === "split";
    const rightHalf = isSplit && localX >= rect.width / 2;
    const vpWidth = isSplit ? rect.width / 2 : rect.width;
    const vpOriginX = rightHalf ? rect.width / 2 : 0;
    const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
    const useB = isSplit ? rightHalf : alphaB > alphaA;

    const stdBuf = useB ? this.posB : this.posA;
    if (stdBuf.length >= POSITION_STRIDE) {
      const idx = this.pickObjectAtClientPos(clientX, clientY);
      return idx !== null ? { kind: "catalog", index: idx } : null;
    }

    const tileMap = useB && this.gpuTilesB.size > 0 ? this.gpuTilesB : this.gpuTilesA;
    if (tileMap.size === 0) {
      return null;
    }
    const aspect = vpWidth / Math.max(1, rect.height);
    const mvp = this.computeActiveMvp(aspect);
    const planes = extractFrustumPlanes(mvp);
    const camBasis = computeCameraBasis(this.yaw, this.pitch, this.roll, this.distance);
    const camX = this.observerEyeMode ? this.observerEyePos[0] : camBasis.ex + this.targetX;
    const camY = this.observerEyeMode ? this.observerEyePos[1] : camBasis.ey + this.targetY;
    const camZ = this.observerEyeMode ? this.observerEyePos[2] : camBasis.ez + this.targetZ;

    let totalTilePoints = 0;
    for (const t of tileMap.values()) totalTilePoints += t.pointCount;

    let bestHit: HoverHit | null = null;
    let bestDistSq = 12 * 12;
    for (const tile of tileMap.values()) {
      const count = Math.min(tile.pointCount, Math.floor(tile.positions.length / POSITION_STRIDE));
      if (count <= 0) continue;
      const [cx, cy, cz, rad] = tile.boundingSphere;
      if (!sphereIntersectsFrustum(planes, cx, cy, cz, rad)) continue;
      const distCam = Math.hypot(cx - camX, cy - camY, cz - camZ);
      const stride = computeTileLodStride(count, distCam, this.distance, totalTilePoints);
      const pos = tile.positions;
      for (let i = 0; i < count; i += stride) {
        const base = i * POSITION_STRIDE;
        const x = pos[base];
        const y = pos[base + 1];
        const z = pos[base + 2];
        const w = mvp[3] * x + mvp[7] * y + mvp[11] * z + mvp[15];
        if (w <= 0) continue;
        const ndcX = (mvp[0] * x + mvp[4] * y + mvp[8] * z + mvp[12]) / w;
        const ndcY = (mvp[1] * x + mvp[5] * y + mvp[9] * z + mvp[13]) / w;
        const ndcZ = (mvp[2] * x + mvp[6] * y + mvp[10] * z + mvp[14]) / w;
        if (ndcZ < -1 || ndcZ > 1 || ndcX < -1 || ndcX > 1 || ndcY < -1 || ndcY > 1) continue;
        const sx = vpOriginX + ((ndcX + 1) * 0.5) * vpWidth;
        const sy = ((1 - ndcY) * 0.5) * rect.height;
        const d2 = (sx - localX) ** 2 + (sy - localY) ** 2;
        if (d2 <= bestDistSq) {
          bestDistSq = d2;
          bestHit = { kind: "tile", tileId: tile.tileId, index: i };
        }
      }
    }
    return bestHit;
  }

  setEarthMarkerVisible(visible: boolean): void {
    if (this.earthVisible === visible) {
      return;
    }
    this.earthVisible = visible;
    this.render();
  }

  setEarthPositions(
    a: readonly [number, number, number],
    b: readonly [number, number, number],
  ): void {
    this.earthPosA = [a[0], a[1], a[2]];
    this.earthPosB = [b[0], b[1], b[2]];
    if (this.earthVisible) {
      this.render();
    }
  }

  setConstellationOverlay(vertices: Float32Array | null, visible: boolean): void {
    if (vertices !== null) {
      this.constellationVerts = vertices;
      this.uploadBuffer(this.bufConstellations, vertices);
    }
    this.constellationsVisible = visible;
    this.render();
  }

  setGalacticCenterOverlay(
    lines: Float32Array | null,
    marker: Float32Array | null,
    visible: boolean,
  ): void {
    if (lines !== null) {
      this.galCenterLines = lines;
      this.uploadBuffer(this.bufGalCenterLines, lines);
    }
    if (marker !== null) {
      this.galCenterMarker = marker;
      this.uploadBuffer(this.bufGalCenterMarker, marker);
    }
    this.galCenterVisible = visible;
    this.render();
  }

  private pickObjectAtClientPos(clientX: number, clientY: number): number | null {
    const canvas = this.canvas;
    if (!canvas) {
      return null;
    }
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) {
      return null;
    }
    const localX = clientX - rect.left;
    const localY = clientY - rect.top;
    const isSplit = this.viewMode === "split";
    const rightHalf = isSplit && localX >= rect.width / 2;
    const vpWidth = isSplit ? rect.width / 2 : rect.width;
    const vpOriginX = rightHalf ? rect.width / 2 : 0;
    const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
    const useB = isSplit ? rightHalf : alphaB > alphaA;
    const buf = useB ? this.posB : this.posA;
    const oobMask = useB ? this.oobMaskB : this.oobMaskA;
    const count = Math.floor(buf.length / POSITION_STRIDE);
    if (count <= 0) {
      return null;
    }

    const useGlMvp = this.gl !== null && this.program !== null;
    const aspect = vpWidth / Math.max(1, rect.height);
    const mvp = useGlMvp ? this.computeActiveMvp(aspect) : null;
    const basis = mvp
      ? null
      : computeCameraBasis(this.yaw, this.pitch, this.roll, this.distance);
    const scale2d = Math.min(vpWidth, rect.height) / (2 * this.distance);
    const isolated = this.isolateSelection && this.selectionMask !== null;

    let bestIdx: number | null = null;
    let bestDistSq = RULER_PICK_RADIUS_PX * RULER_PICK_RADIUS_PX;
    for (let i = 0; i < count; i += 1) {
      if (
        !isPickableObjectIndex(
          i,
          isolated,
          this.selectionMask,
          this.isolateEpoch,
          this.epochMask,
          oobMask,
        )
      ) {
        continue;
      }
      const base = i * POSITION_STRIDE;
      const x = buf[base];
      const y = buf[base + 1];
      const z = buf[base + 2];
      let sx: number;
      let sy: number;
      if (mvp) {
        const w = mvp[3] * x + mvp[7] * y + mvp[11] * z + mvp[15];
        if (w <= 0) continue;
        const ndcX = (mvp[0] * x + mvp[4] * y + mvp[8] * z + mvp[12]) / w;
        const ndcY = (mvp[1] * x + mvp[5] * y + mvp[9] * z + mvp[13]) / w;
        const ndcZ = (mvp[2] * x + mvp[6] * y + mvp[10] * z + mvp[14]) / w;
        if (ndcZ < -1 || ndcZ > 1) continue;
        sx = vpOriginX + ((ndcX + 1) * 0.5) * vpWidth;
        sy = ((1 - ndcY) * 0.5) * rect.height;
      } else if (basis) {
        const dx = x - this.targetX;
        const dy = y - this.targetY;
        const dz = z - this.targetZ;
        const px = dx * basis.rx + dy * basis.ry + dz * basis.rz;
        const py = dx * basis.ux + dy * basis.uy + dz * basis.uz;
        sx = vpOriginX + vpWidth / 2 + px * scale2d;
        sy = rect.height / 2 - py * scale2d;
      } else {
        continue;
      }
      const d2 = (sx - localX) ** 2 + (sy - localY) ** 2;
      if (d2 <= bestDistSq) {
        bestDistSq = d2;
        bestIdx = i;
      }
    }
    return bestIdx;
  }

  setObserverFrame(raRad: number, decRad: number, betaRad: number): void {
    this.yaw = raRad;
    this.pitch = Math.max(-MAX_PITCH_RAD, Math.min(MAX_PITCH_RAD, decRad));
    this.roll = betaRad;
    this.render();
  }

  setOnFrameDrag(cb: FrameDragCallback | null): void {
    this.onFrameDrag = cb;
  }

  setOnFrameSync(cb: ((raDeg: number, decDeg: number, betaDeg: number) => void) | null): void {
    this.onFrameSync = cb;
  }

  setIsotropicVisible(visible: boolean): void {
    this.isoVisible = visible;
    this.render();
  }

  setViewMode(mode: ViewMode): void {
    this.viewMode = mode;
    this.render();
  }

  setMorphFactor(alpha: number): void {
    this.morph = Math.max(0, Math.min(1, alpha));
    this.render();
  }

  setPalette(palette: DisplayPalette): void {
    this.colorA = hexToRgb01(palette.modelA);
    this.colorB = hexToRgb01(palette.modelB);
    this.colorHypercube = hexToRgb01(palette.hypercube);
    const bg = hexToRgb01(palette.background);
    this.clearColor = [bg[0], bg[1], bg[2], 1.0];
    this.bgHex = palette.background;
    this.render();
  }

  private drawGlPass(
    gl: WebGL2RenderingContext,
    x: number,
    y: number,
    width: number,
    height: number,
    alphaA: number,
    alphaB: number,
    clearRgba: readonly [number, number, number, number],
  ): void {
    gl.viewport(x, y, width, height);
    gl.scissor(x, y, width, height);
    gl.clearColor(clearRgba[0], clearRgba[1], clearRgba[2], clearRgba[3]);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const aspect = width / Math.max(1, height);
    const mvp = this.computeActiveMvp(aspect);
    const pointPx = Math.max(0.5, this.appearance.pointSizePx) * this.currentDpr;
    const baseAlpha = Math.max(0.02, Math.min(1, this.appearance.opacity));
    const useScalar = this.appearance.colorBy !== "solid";

    gl.useProgram(this.program);
    gl.uniformMatrix4fv(this.uMvp, false, mvp);
    gl.uniform1f(this.uPointSize, pointPx);
    gl.uniform1i(this.uSizeByMag, 0);
    gl.uniform1i(this.uIsLine, 0);
    gl.uniform1i(this.uLut, 0);
    gl.uniform3f(
      this.uMissingColor,
      MISSING_SCALAR_RGB[0] / 255,
      MISSING_SCALAR_RGB[1] / 255,
      MISSING_SCALAR_RGB[2] / 255,
    );
    if (this.lutTexture) {
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.lutTexture);
    }

    if (this.isoVisible && this.posIso.length >= POSITION_STRIDE && this.vaoIso) {
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(true);
      gl.uniform1i(this.uUseScalarMap, 0);
      gl.uniform1f(this.uPointSize, pointPx + ISOTROPIC_POINT_SIZE_BONUS_PX * this.currentDpr);
      gl.uniform4f(
        this.uColor,
        COLOR_ISOTROPIC[0],
        COLOR_ISOTROPIC[1],
        COLOR_ISOTROPIC[2],
        ISOTROPIC_POINT_ALPHA,
      );
      gl.bindVertexArray(this.vaoIso);
      gl.drawArrays(gl.POINTS, 0, Math.floor(this.posIso.length / POSITION_STRIDE));
      gl.uniform1f(this.uPointSize, pointPx);
    }

    const bindCloudAttribs = (
      vao: WebGLVertexArrayObject,
      canScalar: boolean,
      bounds: ScalarBounds,
      rgb: readonly [number, number, number],
      alpha: number,
      canMag = false,
      magBounds: ScalarBounds | null = null,
    ): void => {
      gl.bindVertexArray(vao);
      if (canScalar) {
        gl.enableVertexAttribArray(1);
        gl.uniform1i(this.uUseScalarMap, 1);
        gl.uniform1f(this.uMinVal, bounds.min);
        gl.uniform1f(this.uMaxVal, bounds.max);
        gl.uniform1i(this.uUseLog, bounds.useLog ? 1 : 0);
        gl.uniform1i(this.uInvertScale, bounds.invert ? 1 : 0);
        gl.uniform1f(this.uAlpha, alpha);
      } else {
        gl.disableVertexAttribArray(1);
        gl.uniform1i(this.uUseScalarMap, 0);
        gl.uniform4f(this.uColor, rgb[0], rgb[1], rgb[2], alpha);
      }
      if (canMag && magBounds && magBounds.validCount > 0) {
        gl.enableVertexAttribArray(2);
        gl.uniform1i(this.uSizeByMag, 1);
        gl.uniform1f(this.uMagMin, magBounds.min);
        gl.uniform1f(this.uMagMax, magBounds.max);
      } else {
        gl.disableVertexAttribArray(2);
        gl.uniform1i(this.uSizeByMag, 0);
      }
    };

    const isolated = this.isolateSelection && this.selectionMask !== null;
    if (
      this.constellationsVisible &&
      this.constellationVerts.length >= POSITION_STRIDE * 2 &&
      this.vaoConstellations
    ) {
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      gl.disableVertexAttribArray(1);
      gl.disableVertexAttribArray(2);
      gl.uniform1i(this.uUseScalarMap, 0);
      gl.uniform1i(this.uSizeByMag, 0);
      gl.uniform4f(
        this.uColor,
        COLOR_CONSTELLATIONS[0],
        COLOR_CONSTELLATIONS[1],
        COLOR_CONSTELLATIONS[2],
        CONSTELLATION_LINE_ALPHA,
      );
      gl.bindVertexArray(this.vaoConstellations);
      gl.uniform1i(this.uIsLine, 1);
      gl.drawArrays(
        gl.LINES,
        0,
        Math.floor(this.constellationVerts.length / POSITION_STRIDE),
      );
      gl.uniform1i(this.uIsLine, 0);
    }
    if (this.appearance.additive) {
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
      gl.depthMask(false);
    } else {
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(true);
    }

    if (!isolated) {
      const countDimA = Math.floor(this.dimPosA.length / POSITION_STRIDE);
      if (alphaA > MIN_VISIBLE_ALPHA && countDimA > 0 && this.vaoDimA) {
        bindCloudAttribs(
          this.vaoDimA,
          false,
          this.boundsA,
          this.colorA,
          baseAlpha * alphaA * EPOCH_DIM_ALPHA_FACTOR,
        );
        gl.drawArrays(gl.POINTS, 0, countDimA);
      }
      const countDimB = Math.floor(this.dimPosB.length / POSITION_STRIDE);
      if (alphaB > MIN_VISIBLE_ALPHA && countDimB > 0 && this.vaoDimB) {
        bindCloudAttribs(
          this.vaoDimB,
          false,
          this.boundsB,
          this.colorB,
          baseAlpha * alphaB * EPOCH_DIM_ALPHA_FACTOR,
        );
        gl.drawArrays(gl.POINTS, 0, countDimB);
      }

      const countA = Math.floor(this.renderPosA.length / POSITION_STRIDE);
      if (alphaA > MIN_VISIBLE_ALPHA && countA > 0 && this.vaoA) {
        const canScalarA = useScalar && this.renderScalarsA.length >= countA;
        const canMagA =
          Boolean(this.appearance.sizeByMagnitude) &&
          this.renderMagsA.length >= countA &&
          this.renderMagBoundsA.validCount > 0;
        bindCloudAttribs(
          this.vaoA,
          canScalarA,
          this.boundsA,
          this.colorA,
          baseAlpha * alphaA,
          canMagA,
          this.renderMagBoundsA,
        );
        gl.drawArrays(gl.POINTS, 0, countA);
      }

      const countB = Math.floor(this.renderPosB.length / POSITION_STRIDE);
      if (alphaB > MIN_VISIBLE_ALPHA && countB > 0 && this.vaoB) {
        const canScalarB = useScalar && this.renderScalarsB.length >= countB;
        const canMagB =
          Boolean(this.appearance.sizeByMagnitude) &&
          this.renderMagsB.length >= countB &&
          this.renderMagBoundsB.validCount > 0;
        bindCloudAttribs(
          this.vaoB,
          canScalarB,
          this.boundsB,
          this.colorB,
          baseAlpha * alphaB,
          canMagB,
          this.renderMagBoundsB,
        );
        gl.drawArrays(gl.POINTS, 0, countB);
      }
      gl.uniform1i(this.uSizeByMag, 0);

      // GPU Multi-Tile Instanced LOD pass with Frustum Culling (no full-cloud re-upload).
      if (!isolated && (this.gpuTilesA.size > 0 || this.gpuTilesB.size > 0) && this.instProgram && this.quadBuf) {
        const planes = extractFrustumPlanes(mvp);
        const camBasis = computeCameraBasis(this.yaw, this.pitch, this.roll, this.distance);
        const camX = this.observerEyeMode ? this.observerEyePos[0] : camBasis.ex + this.targetX;
        const camY = this.observerEyeMode ? this.observerEyePos[1] : camBasis.ey + this.targetY;
        const camZ = this.observerEyeMode ? this.observerEyePos[2] : camBasis.ez + this.targetZ;

        let totalTilePoints = 0;
        for (const t of this.gpuTilesA.values()) totalTilePoints += t.pointCount;
        let drawnTiles = 0;
        let culledTiles = 0;
        let drawnPoints = 0;

        gl.useProgram(this.instProgram);
        gl.uniformMatrix4fv(this.iuMvp, false, mvp);
        gl.uniform1f(this.iuPointSize, pointPx);
        gl.uniform2f(this.iuViewportSize, width, height);
        gl.uniform1i(this.iuLut, 0);
        gl.uniform3f(
          this.iuMissingColor,
          MISSING_SCALAR_RGB[0] / 255,
          MISSING_SCALAR_RGB[1] / 255,
          MISSING_SCALAR_RGB[2] / 255,
        );

        const drawTileMap = (
          map: Map<string, GpuTileEntry>,
          bounds: ScalarBounds,
          rgb: readonly [number, number, number],
          alpha: number,
        ): void => {
          if (alpha <= MIN_VISIBLE_ALPHA || map.size === 0) return;
          for (const tile of map.values()) {
            if (tile.pointCount <= 0 || !tile.instVao || !tile.posBuf) continue;
            const [cx, cy, cz, rad] = tile.boundingSphere;
            if (!sphereIntersectsFrustum(planes, cx, cy, cz, rad)) {
              culledTiles += 1;
              continue;
            }
            const distCam = Math.hypot(cx - camX, cy - camY, cz - camZ);
            const stride = computeTileLodStride(
              tile.pointCount,
              distCam,
              this.distance,
              totalTilePoints,
            );
            const instanceCount = Math.ceil(tile.pointCount / stride);
            const canScalar = useScalar && tile.scalars.length >= tile.pointCount;

            gl.bindVertexArray(tile.instVao);
            if (tile.boundStride !== stride) {
              gl.bindBuffer(gl.ARRAY_BUFFER, this.quadBuf);
              gl.enableVertexAttribArray(0);
              gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
              gl.vertexAttribDivisor(0, 0);

              gl.bindBuffer(gl.ARRAY_BUFFER, tile.posBuf);
              gl.enableVertexAttribArray(1);
              gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 12 * stride, 0);
              gl.vertexAttribDivisor(1, 1);

              if (tile.scalarBuf) {
                gl.bindBuffer(gl.ARRAY_BUFFER, tile.scalarBuf);
                gl.vertexAttribPointer(2, 1, gl.FLOAT, false, 4 * stride, 0);
                gl.vertexAttribDivisor(2, 1);
              }
              tile.boundStride = stride;
            }
            if (canScalar && tile.scalarBuf) {
              gl.enableVertexAttribArray(2);
              gl.uniform1i(this.iuUseScalarMap, 1);
              gl.uniform1f(this.iuMinVal, bounds.min);
              gl.uniform1f(this.iuMaxVal, bounds.max);
              gl.uniform1i(this.iuUseLog, bounds.useLog ? 1 : 0);
              gl.uniform1i(this.iuInvertScale, bounds.invert ? 1 : 0);
              gl.uniform1f(this.iuAlpha, alpha);
            } else {
              gl.disableVertexAttribArray(2);
              gl.uniform1i(this.iuUseScalarMap, 0);
              gl.uniform4f(this.iuColor, rgb[0], rgb[1], rgb[2], alpha);
            }
            gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, instanceCount);
            drawnTiles += 1;
            drawnPoints += instanceCount;
          }
        };

        drawTileMap(this.gpuTilesA, this.boundsA, this.colorA, baseAlpha * alphaA);
        drawTileMap(this.gpuTilesB, this.boundsB, this.colorB, baseAlpha * alphaB);

        this.lastGpuStats = {
          residentTiles: this.gpuTilesA.size,
          drawnTiles,
          culledTiles,
          drawnPoints,
          totalTilePoints,
          instancedLodActive: true,
        };
        gl.useProgram(this.program);
      } else {
        this.lastGpuStats = {
          residentTiles: 0,
          drawnTiles: 0,
          culledTiles: 0,
          drawnPoints: 0,
          totalTilePoints: 0,
          instancedLodActive: false,
        };
      }
    }

    if (!isolated) {
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(true);
    }

    const drawOutOfDomain = (
      horVao: WebGLVertexArrayObject | null,
      horVerts: Float32Array,
      ptsVao: WebGLVertexArrayObject | null,
      pts: Float32Array,
      slotAlpha: number,
    ): void => {
      if (slotAlpha <= MIN_VISIBLE_ALPHA) return;
      const ptsCount = Math.floor(pts.length / POSITION_STRIDE);
      if (ptsCount <= 0 || !ptsVao) return;
      const horCount = Math.floor(horVerts.length / POSITION_STRIDE);
      gl.uniform1i(this.uUseScalarMap, 0);
      if (horCount >= 2 && horVao) {
        gl.uniform4f(
          this.uColor,
          COLOR_OOB_WARNING[0],
          COLOR_OOB_WARNING[1],
          COLOR_OOB_WARNING[2],
          OOB_HORIZON_ALPHA * slotAlpha,
        );
        gl.bindVertexArray(horVao);
        gl.uniform1i(this.uIsLine, 1);
        gl.drawArrays(gl.LINES, 0, horCount);
        gl.uniform1i(this.uIsLine, 0);
      }
      gl.uniform1f(this.uPointSize, pointPx + OOB_POINT_SIZE_BONUS_PX * this.currentDpr);
      gl.uniform4f(
        this.uColor,
        COLOR_OOB_WARNING[0],
        COLOR_OOB_WARNING[1],
        COLOR_OOB_WARNING[2],
        OOB_POINT_ALPHA * slotAlpha,
      );
      gl.bindVertexArray(ptsVao);
      gl.drawArrays(gl.POINTS, 0, ptsCount);
      gl.uniform1f(this.uPointSize, pointPx);
    };
    if (!isolated) {
      drawOutOfDomain(this.vaoHorizonA, this.horizonA, this.vaoOobA, this.posOobA, alphaA);
      drawOutOfDomain(this.vaoHorizonB, this.horizonB, this.vaoOobB, this.posOobB, alphaB);

      const drawTopologyLayer = (
        repVao: WebGLVertexArrayObject | null,
        repPts: Float32Array,
        frameVao: WebGLVertexArrayObject | null,
        frameVerts: Float32Array,
        rgb: readonly [number, number, number],
        slotAlpha: number,
      ): void => {
        if (slotAlpha <= MIN_VISIBLE_ALPHA) return;
        const repCount = Math.floor(repPts.length / POSITION_STRIDE);
        if (repCount > 0 && repVao) {
          gl.uniform1f(this.uPointSize, Math.max(1.2, pointPx * 0.85));
          bindCloudAttribs(
            repVao,
            false,
            this.boundsA,
            rgb,
            baseAlpha * slotAlpha * TOPOLOGY_REPLICA_ALPHA_FACTOR,
          );
          gl.drawArrays(gl.POINTS, 0, repCount);
          gl.uniform1f(this.uPointSize, pointPx);
        }
        const fCount = Math.floor(frameVerts.length / POSITION_STRIDE);
        if (fCount >= 2 && frameVao) {
          gl.uniform1i(this.uUseScalarMap, 0);
          gl.uniform4f(
            this.uColor,
            COLOR_TOPOLOGY_FRAME[0],
            COLOR_TOPOLOGY_FRAME[1],
            COLOR_TOPOLOGY_FRAME[2],
            TOPOLOGY_FRAME_ALPHA * slotAlpha,
          );
          gl.bindVertexArray(frameVao);
          gl.uniform1i(this.uIsLine, 1);
          gl.drawArrays(gl.LINES, 0, fCount);
          gl.uniform1i(this.uIsLine, 0);
        }
      };
      drawTopologyLayer(this.vaoTopoRepA, this.posTopoRepA, this.vaoTopoFrameA, this.topoFrameA, this.colorA, alphaA);
      drawTopologyLayer(this.vaoTopoRepB, this.posTopoRepB, this.vaoTopoFrameB, this.topoFrameB, this.colorB, alphaB);
    }

    const drawSelected = (
      vao: WebGLVertexArrayObject | null,
      pos: Float32Array,
      scalars: Float32Array,
      bounds: ScalarBounds,
      rgb: readonly [number, number, number],
      alpha: number,
    ): void => {
      const selCount = Math.floor(pos.length / POSITION_STRIDE);
      if (selCount > 0 && vao) {
        gl.uniform1f(
          this.uPointSize,
          pointPx + (isolated ? 0 : SELECTED_POINT_SIZE_BONUS_PX * this.currentDpr),
        );
        const canScalarSel = isolated && useScalar && scalars.length >= selCount;
        bindCloudAttribs(vao, canScalarSel, bounds, rgb, alpha);
        gl.drawArrays(gl.POINTS, 0, selCount);
      }
    };
    if (alphaA > MIN_VISIBLE_ALPHA) {
      drawSelected(
        this.vaoSelA,
        this.posSelA,
        this.scalarSelA,
        this.boundsA,
        isolated ? this.colorA : this.colorHypercube,
        isolated ? baseAlpha * alphaA : SELECTION_POINT_ALPHA,
      );
    }
    if (alphaB > MIN_VISIBLE_ALPHA) {
      drawSelected(
        this.vaoSelB,
        this.posSelB,
        this.scalarSelB,
        this.boundsB,
        isolated ? this.colorB : this.colorHypercube,
        isolated ? baseAlpha * alphaB : SELECTION_POINT_ALPHA,
      );
    }

    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.depthMask(true);
    gl.uniform1i(this.uUseScalarMap, 0);

    const drawRuler = (vao: WebGLVertexArrayObject | null, pos: Float32Array): void => {
      const rulerCount = Math.floor(pos.length / POSITION_STRIDE);
      if (rulerCount <= 0 || !vao) return;
      gl.depthFunc(gl.ALWAYS);
      gl.uniform4f(this.uColor, COLOR_RULER[0], COLOR_RULER[1], COLOR_RULER[2], 1.0);
      gl.bindVertexArray(vao);
      if (rulerCount === 2) {
        gl.uniform1i(this.uIsLine, 1);
        gl.drawArrays(gl.LINES, 0, 2);
        gl.uniform1i(this.uIsLine, 0);
      }
      gl.uniform1f(this.uPointSize, RULER_POINT_SIZE_PX * this.currentDpr);
      gl.drawArrays(gl.POINTS, 0, rulerCount);
      gl.depthFunc(gl.LEQUAL);
    };
    if (alphaA > MIN_VISIBLE_ALPHA && (this.viewMode === "split" || alphaA >= alphaB)) {
      drawRuler(this.vaoRulerA, this.posRulerA);
    }
    if (alphaB > MIN_VISIBLE_ALPHA && (this.viewMode === "split" || alphaB > alphaA)) {
      drawRuler(this.vaoRulerB, this.posRulerB);
    }
    if (this.earthVisible && this.vaoEarth && this.bufEarth) {
      const useB = this.viewMode === "split" ? alphaB > 0.5 && alphaA <= 0.5 : alphaB > alphaA;
      const [ex, ey, ez] = useB ? this.earthPosB : this.earthPosA;
      const arm = Math.max(40, this.distance * 0.018);
      const verts = new Float32Array([
        ex - arm, ey, ez, ex + arm, ey, ez,
        ex, ey - arm, ez, ex, ey + arm, ez,
        ex, ey, ez - arm, ex, ey, ez + arm,
        ex, ey, ez,
      ]);
      this.uploadBuffer(this.bufEarth, verts);
      gl.depthFunc(gl.ALWAYS);
      gl.uniform4f(
        this.uColor,
        COLOR_EARTH_MARKER[0],
        COLOR_EARTH_MARKER[1],
        COLOR_EARTH_MARKER[2],
        1.0,
      );
      gl.bindVertexArray(this.vaoEarth);
      gl.uniform1i(this.uIsLine, 1);
      gl.drawArrays(gl.LINES, 0, 6);
      gl.uniform1i(this.uIsLine, 0);
      gl.uniform1f(this.uPointSize, EARTH_POINT_SIZE_PX * this.currentDpr);
      gl.drawArrays(gl.POINTS, 6, 1);
      gl.depthFunc(gl.LEQUAL);
    }
    if (this.galCenterVisible) {
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      gl.disableVertexAttribArray(1);
      gl.disableVertexAttribArray(2);
      gl.uniform1i(this.uUseScalarMap, 0);
      gl.uniform1i(this.uSizeByMag, 0);
      gl.depthFunc(gl.ALWAYS);
      if (this.galCenterLines.length >= POSITION_STRIDE * 2 && this.vaoGalCenterLines) {
        gl.uniform4f(this.uColor, COLOR_SGR_A[0], COLOR_SGR_A[1], COLOR_SGR_A[2], SGR_A_LINE_ALPHA);
        gl.bindVertexArray(this.vaoGalCenterLines);
        gl.uniform1i(this.uIsLine, 1);
        gl.drawArrays(gl.LINES, 0, Math.floor(this.galCenterLines.length / POSITION_STRIDE));
        gl.uniform1i(this.uIsLine, 0);
      }
      if (this.galCenterMarker.length >= POSITION_STRIDE && this.vaoGalCenterMarker) {
        gl.uniform4f(this.uColor, COLOR_SGR_A[0], COLOR_SGR_A[1], COLOR_SGR_A[2], 1.0);
        gl.uniform1f(this.uPointSize, SGR_A_POINT_SIZE_PX * this.currentDpr);
        gl.bindVertexArray(this.vaoGalCenterMarker);
        gl.drawArrays(gl.POINTS, 0, 1);
      }
      gl.depthFunc(gl.LEQUAL);
    }
    gl.bindVertexArray(null);
  }

  private drawCanvas2dPass(
    ctx: CanvasRenderingContext2D,
    ox: number,
    width: number,
    height: number,
    alphaA: number,
    alphaB: number,
    bg: string,
  ): void {
    ctx.fillStyle = bg;
    ctx.fillRect(ox, 0, width, height);
    const scale = Math.min(width, height) / (2 * this.distance);
    const cx = ox + width / 2;
    const cy = height / 2;
    const { rx, ry, rz, ux, uy, uz } = computeCameraBasis(
      this.yaw,
      this.pitch,
      this.roll,
      this.distance,
    );

    const pointPx = Math.max(1, Math.round(this.appearance.pointSizePx));
    const baseAlpha = Math.max(0.02, Math.min(1, this.appearance.opacity));
    const useScalar = this.appearance.colorBy !== "solid";

    const plot = (
      buf: Float32Array,
      rgb: readonly [number, number, number],
      alpha: number,
      sizePx = pointPx,
      scalars: Float32Array | null = null,
      bounds: ScalarBounds | null = null,
      mags: Float32Array | null = null,
      magBounds: ScalarBounds | null = null,
    ): void => {
      if (alpha <= MIN_VISIBLE_ALPHA || buf.length < POSITION_STRIDE) {
        return;
      }
      const count = Math.floor(buf.length / POSITION_STRIDE);
      const scalarReady = useScalar && scalars !== null && bounds !== null && scalars.length >= count;
      const magReady =
        Boolean(this.appearance.sizeByMagnitude) &&
        mags !== null &&
        magBounds !== null &&
        magBounds.validCount > 0 &&
        mags.length >= count;
      if (!scalarReady) {
        ctx.fillStyle = `rgba(${Math.round(rgb[0] * 255)}, ${Math.round(rgb[1] * 255)}, ${Math.round(rgb[2] * 255)}, ${alpha})`;
      }
      for (let i = 0; i < count; i += 1) {
        if (scalarReady && scalars && bounds) {
          const t = normalizeScalarToT(scalars[i], bounds);
          const [sr, sg, sb] = sampleLutRgbBytes(this.lutRgba, t);
          const ptAlpha = t === null ? alpha * 0.45 : alpha;
          ctx.fillStyle = `rgba(${sr}, ${sg}, ${sb}, ${ptAlpha})`;
        }
        const sz =
          magReady && mags && magBounds
            ? Math.max(1, Math.round(sizePx * computeMagnitudeSizeMultiplier(mags[i], magBounds)))
            : sizePx;
        const idx = i * POSITION_STRIDE;
        const dx = buf[idx] - this.targetX;
        const dy = buf[idx + 1] - this.targetY;
        const dz = buf[idx + 2] - this.targetZ;
        const px = dx * rx + dy * ry + dz * rz;
        const py = dx * ux + dy * uy + dz * uz;
        ctx.fillRect(cx + px * scale, cy - py * scale, sz, sz);
      }
    };

    const isolated = this.isolateSelection && this.selectionMask !== null;
    if (this.constellationsVisible && this.constellationVerts.length >= POSITION_STRIDE * 2) {
      const nC = Math.floor(this.constellationVerts.length / POSITION_STRIDE);
      ctx.save();
      ctx.strokeStyle = CONSTELLATION_LINE_HEX;
      ctx.globalAlpha = CONSTELLATION_LINE_ALPHA;
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let i = 0; i + 1 < nC; i += 2) {
        const b0 = i * POSITION_STRIDE;
        const b1 = (i + 1) * POSITION_STRIDE;
        const x0 = cx + ((this.constellationVerts[b0] - this.targetX) * rx + (this.constellationVerts[b0 + 1] - this.targetY) * ry + (this.constellationVerts[b0 + 2] - this.targetZ) * rz) * scale;
        const y0 = cy - ((this.constellationVerts[b0] - this.targetX) * ux + (this.constellationVerts[b0 + 1] - this.targetY) * uy + (this.constellationVerts[b0 + 2] - this.targetZ) * uz) * scale;
        const x1 = cx + ((this.constellationVerts[b1] - this.targetX) * rx + (this.constellationVerts[b1 + 1] - this.targetY) * ry + (this.constellationVerts[b1 + 2] - this.targetZ) * rz) * scale;
        const y1 = cy - ((this.constellationVerts[b1] - this.targetX) * ux + (this.constellationVerts[b1 + 1] - this.targetY) * uy + (this.constellationVerts[b1 + 2] - this.targetZ) * uz) * scale;
        ctx.moveTo(x0, y0);
        ctx.lineTo(x1, y1);
      }
      ctx.stroke();
      ctx.restore();
    }
    if (this.galCenterVisible && this.galCenterLines.length >= POSITION_STRIDE * 2) {
      const nG = Math.floor(this.galCenterLines.length / POSITION_STRIDE);
      ctx.save();
      ctx.strokeStyle = SGR_A_HEX;
      ctx.globalAlpha = SGR_A_LINE_ALPHA;
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      for (let i = 0; i + 1 < nG; i += 2) {
        const b0 = i * POSITION_STRIDE;
        const b1 = (i + 1) * POSITION_STRIDE;
        const x0 = cx + ((this.galCenterLines[b0] - this.targetX) * rx + (this.galCenterLines[b0 + 1] - this.targetY) * ry + (this.galCenterLines[b0 + 2] - this.targetZ) * rz) * scale;
        const y0 = cy - ((this.galCenterLines[b0] - this.targetX) * ux + (this.galCenterLines[b0 + 1] - this.targetY) * uy + (this.galCenterLines[b0 + 2] - this.targetZ) * uz) * scale;
        const x1 = cx + ((this.galCenterLines[b1] - this.targetX) * rx + (this.galCenterLines[b1 + 1] - this.targetY) * ry + (this.galCenterLines[b1 + 2] - this.targetZ) * rz) * scale;
        const y1 = cy - ((this.galCenterLines[b1] - this.targetX) * ux + (this.galCenterLines[b1 + 1] - this.targetY) * uy + (this.galCenterLines[b1 + 2] - this.targetZ) * uz) * scale;
        ctx.moveTo(x0, y0);
        ctx.lineTo(x1, y1);
      }
      ctx.stroke();
      if (this.galCenterMarker.length >= POSITION_STRIDE) {
        const mx = cx + ((this.galCenterMarker[0] - this.targetX) * rx + (this.galCenterMarker[1] - this.targetY) * ry + (this.galCenterMarker[2] - this.targetZ) * rz) * scale;
        const my = cy - ((this.galCenterMarker[0] - this.targetX) * ux + (this.galCenterMarker[1] - this.targetY) * uy + (this.galCenterMarker[2] - this.targetZ) * uz) * scale;
        ctx.globalAlpha = 1;
        ctx.fillStyle = SGR_A_HEX;
        ctx.beginPath();
        ctx.arc(mx, my, 4.5, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.restore();
    }
    if (this.isoVisible) {
      plot(this.posIso, COLOR_ISOTROPIC, ISOTROPIC_POINT_ALPHA, Math.max(2, pointPx));
    }
    if (this.appearance.additive) {
      ctx.globalCompositeOperation = "lighter";
    }
    if (!isolated) {
      plot(this.dimPosA, this.colorA, baseAlpha * alphaA * EPOCH_DIM_ALPHA_FACTOR, pointPx);
      plot(this.dimPosB, this.colorB, baseAlpha * alphaB * EPOCH_DIM_ALPHA_FACTOR, pointPx);
      plot(
        this.renderPosA,
        this.colorA,
        baseAlpha * alphaA,
        pointPx,
        this.renderScalarsA,
        this.boundsA,
        this.renderMagsA,
        this.renderMagBoundsA,
      );
      plot(
        this.renderPosB,
        this.colorB,
        baseAlpha * alphaB,
        pointPx,
        this.renderScalarsB,
        this.boundsB,
        this.renderMagsB,
        this.renderMagBoundsB,
      );
      if (alphaA > MIN_VISIBLE_ALPHA) {
        for (const tile of this.gpuTilesA.values()) {
          plot(tile.positions, this.colorA, baseAlpha * alphaA, pointPx, tile.scalars, this.boundsA);
        }
      }
      if (alphaB > MIN_VISIBLE_ALPHA) {
        for (const tile of this.gpuTilesB.values()) {
          plot(tile.positions, this.colorB, baseAlpha * alphaB, pointPx, tile.scalars, this.boundsB);
        }
      }
    } else {
      if (alphaA > MIN_VISIBLE_ALPHA) {
        plot(
          this.posSelA,
          this.colorA,
          baseAlpha * alphaA,
          pointPx,
          this.scalarSelA,
          this.boundsA,
        );
      }
      if (alphaB > MIN_VISIBLE_ALPHA) {
        plot(
          this.posSelB,
          this.colorB,
          baseAlpha * alphaB,
          pointPx,
          this.scalarSelB,
          this.boundsB,
        );
      }
    }
    ctx.globalCompositeOperation = "source-over";
    if (!isolated) {
      const draw2dOob = (hor: Float32Array, pts: Float32Array, slotAlpha: number): void => {
        if (slotAlpha <= MIN_VISIBLE_ALPHA || pts.length < POSITION_STRIDE) return;
        const nHor = Math.floor(hor.length / POSITION_STRIDE);
        if (nHor >= 2) {
          ctx.save();
          ctx.strokeStyle = OOB_WARNING_HEX;
          ctx.globalAlpha = OOB_HORIZON_ALPHA * slotAlpha;
          ctx.lineWidth = 1;
          ctx.beginPath();
          for (let i = 0; i + 1 < nHor; i += 2) {
            const b0 = i * POSITION_STRIDE;
            const b1 = (i + 1) * POSITION_STRIDE;
            const x0 = cx + ((hor[b0] - this.targetX) * rx + (hor[b0 + 1] - this.targetY) * ry + (hor[b0 + 2] - this.targetZ) * rz) * scale;
            const y0 = cy - ((hor[b0] - this.targetX) * ux + (hor[b0 + 1] - this.targetY) * uy + (hor[b0 + 2] - this.targetZ) * uz) * scale;
            const x1 = cx + ((hor[b1] - this.targetX) * rx + (hor[b1 + 1] - this.targetY) * ry + (hor[b1 + 2] - this.targetZ) * rz) * scale;
            const y1 = cy - ((hor[b1] - this.targetX) * ux + (hor[b1 + 1] - this.targetY) * uy + (hor[b1 + 2] - this.targetZ) * uz) * scale;
            ctx.moveTo(x0, y0);
            ctx.lineTo(x1, y1);
          }
          ctx.stroke();
          ctx.restore();
        }
        plot(pts, COLOR_OOB_WARNING, OOB_POINT_ALPHA * slotAlpha, pointPx + 1);
      };
      draw2dOob(this.horizonA, this.posOobA, alphaA);
      draw2dOob(this.horizonB, this.posOobB, alphaB);
      const draw2dTopology = (
        repPts: Float32Array,
        frameVerts: Float32Array,
        rgb: readonly [number, number, number],
        slotAlpha: number,
      ): void => {
        if (slotAlpha <= MIN_VISIBLE_ALPHA) return;
        plot(repPts, rgb, baseAlpha * slotAlpha * TOPOLOGY_REPLICA_ALPHA_FACTOR, Math.max(1, pointPx - 1));
        const nF = Math.floor(frameVerts.length / POSITION_STRIDE);
        if (nF >= 2) {
          ctx.save();
          ctx.strokeStyle = TOPOLOGY_FRAME_HEX;
          ctx.globalAlpha = TOPOLOGY_FRAME_ALPHA * slotAlpha;
          ctx.lineWidth = 1;
          ctx.beginPath();
          for (let i = 0; i + 1 < nF; i += 2) {
            const b0 = i * POSITION_STRIDE;
            const b1 = (i + 1) * POSITION_STRIDE;
            const x0 = cx + ((frameVerts[b0] - this.targetX) * rx + (frameVerts[b0 + 1] - this.targetY) * ry + (frameVerts[b0 + 2] - this.targetZ) * rz) * scale;
            const y0 = cy - ((frameVerts[b0] - this.targetX) * ux + (frameVerts[b0 + 1] - this.targetY) * uy + (frameVerts[b0 + 2] - this.targetZ) * uz) * scale;
            const x1 = cx + ((frameVerts[b1] - this.targetX) * rx + (frameVerts[b1 + 1] - this.targetY) * ry + (frameVerts[b1 + 2] - this.targetZ) * rz) * scale;
            const y1 = cy - ((frameVerts[b1] - this.targetX) * ux + (frameVerts[b1 + 1] - this.targetY) * uy + (frameVerts[b1 + 2] - this.targetZ) * uz) * scale;
            ctx.moveTo(x0, y0);
            ctx.lineTo(x1, y1);
          }
          ctx.stroke();
          ctx.restore();
        }
      };
      draw2dTopology(this.posTopoRepA, this.topoFrameA, this.colorA, alphaA);
      draw2dTopology(this.posTopoRepB, this.topoFrameB, this.colorB, alphaB);
      if (alphaA > MIN_VISIBLE_ALPHA) {
        plot(this.posSelA, this.colorHypercube, SELECTION_POINT_ALPHA, pointPx + 1);
      }
      if (alphaB > MIN_VISIBLE_ALPHA) {
        plot(this.posSelB, this.colorHypercube, SELECTION_POINT_ALPHA, pointPx + 1);
      }
    }
    const draw2dRuler = (buf: Float32Array): void => {
      const n = Math.floor(buf.length / POSITION_STRIDE);
      if (n <= 0) return;
      const toScreen = (idx: number): [number, number] => {
        const b = idx * POSITION_STRIDE;
        const dx = buf[b] - this.targetX;
        const dy = buf[b + 1] - this.targetY;
        const dz = buf[b + 2] - this.targetZ;
        const px = dx * rx + dy * ry + dz * rz;
        const py = dx * ux + dy * uy + dz * uz;
        return [cx + px * scale, cy - py * scale];
      };
      ctx.save();
      ctx.strokeStyle = "#ffd166";
      ctx.fillStyle = "#ffd166";
      ctx.lineWidth = 1.5;
      const p0 = toScreen(0);
      if (n >= 2) {
        const p1 = toScreen(1);
        ctx.beginPath();
        ctx.moveTo(p0[0], p0[1]);
        ctx.lineTo(p1[0], p1[1]);
        ctx.stroke();
        ctx.fillRect(p1[0] - 3, p1[1] - 3, 6, 6);
      }
      ctx.fillRect(p0[0] - 3, p0[1] - 3, 6, 6);
      ctx.restore();
    };
    if (alphaA > MIN_VISIBLE_ALPHA && (this.viewMode === "split" || alphaA >= alphaB)) {
      draw2dRuler(this.posRulerA);
    }
    if (alphaB > MIN_VISIBLE_ALPHA && (this.viewMode === "split" || alphaB > alphaA)) {
      draw2dRuler(this.posRulerB);
    }
    if (this.earthVisible) {
      const useB = this.viewMode === "split" ? alphaB > 0.5 && alphaA <= 0.5 : alphaB > alphaA;
      const [ex, ey, ez] = useB ? this.earthPosB : this.earthPosA;
      const dx = ex - this.targetX;
      const dy = ey - this.targetY;
      const dz = ez - this.targetZ;
      const px = dx * rx + dy * ry + dz * rz;
      const py = dx * ux + dy * uy + dz * uz;
      const sx = cx + px * scale;
      const sy = cy - py * scale;
      ctx.save();
      ctx.strokeStyle = EARTH_MARKER_HEX;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(sx, sy, 5, 0, Math.PI * 2);
      ctx.moveTo(sx - 9, sy);
      ctx.lineTo(sx + 9, sy);
      ctx.moveTo(sx, sy - 9);
      ctx.lineTo(sx, sy + 9);
      ctx.stroke();
      ctx.restore();
    }
  }

  render(): void {
    const canvas = this.canvas;
    if (!canvas) {
      return;
    }

    const { width, height, dpr } = syncCanvasBackingSize(canvas);
    this.currentDpr = dpr;
    if (width <= 1 && height <= 1) {
      return;
    }

    const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
    const splitClear: readonly [number, number, number, number] = [
      Math.min(1, this.clearColor[0] + 0.025),
      Math.min(1, this.clearColor[1] + 0.025),
      Math.min(1, this.clearColor[2] + 0.03),
      1.0,
    ];

    if (this.gl && this.program) {
      const gl = this.gl;
      gl.enable(gl.SCISSOR_TEST);
      if (this.viewMode === "split") {
        const half = Math.floor(canvas.width / 2);
        this.drawGlPass(gl, 0, 0, half, canvas.height, 1, 0, this.clearColor);
        this.drawGlPass(gl, half, 0, canvas.width - half, canvas.height, 0, 1, splitClear);
      } else {
        this.drawGlPass(gl, 0, 0, canvas.width, canvas.height, alphaA, alphaB, this.clearColor);
      }
      gl.disable(gl.SCISSOR_TEST);
      return;
    }

    if (this.ctx2d) {
      if (this.viewMode === "split") {
        const half = Math.floor(canvas.width / 2);
        this.drawCanvas2dPass(this.ctx2d, 0, half, canvas.height, 1, 0, this.bgHex);
        this.drawCanvas2dPass(
          this.ctx2d,
          half,
          canvas.width - half,
          canvas.height,
          0,
          1,
          this.bgHex,
        );
      } else {
        this.drawCanvas2dPass(
          this.ctx2d,
          0,
          canvas.width,
          canvas.height,
          alphaA,
          alphaB,
          this.bgHex,
        );
      }
    }
  }

  capturePngDataUrl(
    legend?: { title: string; minLabel: string; maxLabel: string } | null,
  ): string | null {
    const src = this.canvas;
    if (!src || src.width <= 0 || src.height <= 0) {
      return null;
    }
    // Render synchronously right before copying because WebGL2 clears non-preserved backbuffers.
    this.render();
    const out = document.createElement("canvas");
    out.width = src.width;
    out.height = src.height;
    const ctx = out.getContext("2d");
    if (!ctx) {
      return src.toDataURL("image/png");
    }
    ctx.drawImage(src, 0, 0);
    if (legend && this.appearance.colorBy !== "solid") {
      const pad = Math.round(14 * this.currentDpr);
      const barW = Math.min(Math.round(220 * this.currentDpr), Math.floor(out.width * 0.4));
      const boxH = Math.round(52 * this.currentDpr);
      const boxW = barW + pad * 2;
      const bx = out.width - boxW - pad;
      const by = out.height - boxH - pad;
      if (bx > 0 && by > 0) {
        ctx.fillStyle = "rgba(8, 10, 18, 0.82)";
        ctx.fillRect(bx, by, boxW, boxH);
        ctx.strokeStyle = "rgba(147, 161, 190, 0.45)";
        ctx.strokeRect(bx, by, boxW, boxH);
        const fontPx = Math.max(10, Math.round(11 * this.currentDpr));
        ctx.font = `${fontPx}px sans-serif`;
        ctx.fillStyle = "#e2e8f0";
        ctx.textAlign = "center";
        ctx.fillText(legend.title, bx + boxW / 2, by + Math.round(15 * this.currentDpr));
        const barX = bx + pad;
        const barY = by + Math.round(21 * this.currentDpr);
        const barH = Math.max(6, Math.round(10 * this.currentDpr));
        const grad = ctx.createLinearGradient(barX, 0, barX + barW, 0);
        for (let k = 0; k <= 8; k += 1) {
          const t = k / 8;
          const [r, g, b] = sampleLutRgbBytes(this.lutRgba, t);
          grad.addColorStop(t, `rgb(${r},${g},${b})`);
        }
        ctx.fillStyle = grad;
        ctx.fillRect(barX, barY, barW, barH);
        ctx.fillStyle = "#cbd5e1";
        ctx.textAlign = "left";
        ctx.fillText(legend.minLabel, barX, barY + barH + Math.round(13 * this.currentDpr));
        ctx.textAlign = "right";
        ctx.fillText(legend.maxLabel, barX + barW, barY + barH + Math.round(13 * this.currentDpr));
      }
    }
    return out.toDataURL("image/png");
  }

  captureSvgDocument(
    meta: ExportMetadataHeader,
    legend?: { title: string; minLabel: string; maxLabel: string } | null,
    theme: SvgTheme = "dark",
    omitHeader = false,
  ): string | null {
    const pal = resolveSvgTheme(theme);
    const vpW = Math.max(480, Math.round(this.canvas?.clientWidth || 720));
    const vpH = Math.max(320, Math.round(this.canvas?.clientHeight || 480));
    const pad = omitHeader ? 0 : 16;
    const headerOff = omitHeader ? 0 : SVG_HEADER_HEIGHT_PX + pad;
    const totalW = vpW + pad * 2;
    const totalH = headerOff + vpH + pad;
    const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
    const isolated = this.isolateSelection && this.selectionMask !== null;
    const radius = Math.max(0.8, this.appearance.pointSizePx * 0.45).toFixed(2);
    const baseAlpha = Math.max(0.05, Math.min(1, this.appearance.opacity));
    const useScalar = this.appearance.colorBy !== "solid";
    const bgHex = theme === "light" ? pal.plotBg : this.bgHex;

    const out: string[] = [
      `<?xml version="1.0" encoding="UTF-8"?>`,
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${totalW} ${totalH}" width="${totalW}" height="${totalH}">`,
      `<rect x="0" y="0" width="${totalW}" height="${totalH}" fill="${pal.outerBg}"/>`,
    ];
    if (!omitHeader) {
      out.push(renderMetadataCartoucheSvg(meta, totalW, pad, theme));
    }

    const renderPanel = (
      px: number,
      py: number,
      pw: number,
      ph: number,
      pAlphaA: number,
      pAlphaB: number,
      panelBg: string,
    ): void => {
      const mvp = this.computeActiveMvp(pw / Math.max(1, ph));
      const projectPt = (x: number, y: number, z: number): [number, number, number] | null => {
        const w = mvp[3] * x + mvp[7] * y + mvp[11] * z + mvp[15];
        if (w <= 0) return null;
        const ndcX = (mvp[0] * x + mvp[4] * y + mvp[8] * z + mvp[12]) / w;
        const ndcY = (mvp[1] * x + mvp[5] * y + mvp[9] * z + mvp[13]) / w;
        const ndcZ = (mvp[2] * x + mvp[6] * y + mvp[10] * z + mvp[14]) / w;
        if (ndcZ < -1 || ndcZ > 1 || ndcX < -1.05 || ndcX > 1.05 || ndcY < -1.05 || ndcY > 1.05) {
          return null;
        }
        return [((ndcX + 1) * 0.5) * pw, ((1 - ndcY) * 0.5) * ph, ndcZ];
      };

      out.push(
        `<svg x="${px}" y="${py}" width="${pw}" height="${ph}" viewBox="0 0 ${pw} ${ph}">`,
        `<rect x="0" y="0" width="${pw}" height="${ph}" fill="${panelBg}" stroke="${pal.border}" stroke-width="1"/>`,
      );

      const plotCloud = (
        buf: Float32Array,
        rgb: readonly [number, number, number],
        alpha: number,
        scalars: Float32Array | null,
        bounds: ScalarBounds,
        rStr: string,
        mags: Float32Array | null = null,
        magBounds: ScalarBounds | null = null,
      ): void => {
        const count = Math.floor(buf.length / POSITION_STRIDE);
        if (alpha <= MIN_VISIBLE_ALPHA || count === 0) return;
        const step = Math.max(1, Math.ceil(count / MAX_VECTOR_POINTS_PER_VIEW));
        const scalarReady = useScalar && scalars !== null && scalars.length >= count;
        const magReady =
          Boolean(this.appearance.sizeByMagnitude) &&
          mags !== null &&
          magBounds !== null &&
          magBounds.validCount > 0 &&
          mags.length >= count;
        const baseR = Number(rStr);
        const defaultHex = rgbBytesToHex(rgb[0] * 255, rgb[1] * 255, rgb[2] * 255);
        const missingHex = rgbBytesToHex(
          MISSING_SCALAR_RGB[0],
          MISSING_SCALAR_RGB[1],
          MISSING_SCALAR_RGB[2],
        );
        out.push(`<g fill-opacity="${alpha.toFixed(2)}">`);
        for (let i = 0; i < count; i += step) {
          const base = i * POSITION_STRIDE;
          const pt = projectPt(buf[base], buf[base + 1], buf[base + 2]);
          if (!pt) continue;
          let fill = defaultHex;
          if (scalarReady && scalars) {
            const tVal = normalizeScalarToT(scalars[i], bounds);
            if (tVal === null) {
              fill = missingHex;
            } else {
              const [sr, sg, sb] = sampleLutRgbBytes(this.lutRgba, tVal);
              fill = rgbBytesToHex(sr, sg, sb);
            }
          }
          const rOut =
            magReady && mags && magBounds
              ? Math.max(0.5, baseR * computeMagnitudeSizeMultiplier(mags[i], magBounds)).toFixed(2)
              : rStr;
          out.push(
            `<circle cx="${pt[0].toFixed(1)}" cy="${pt[1].toFixed(1)}" r="${rOut}" fill="${fill}"/>`,
          );
        }
        out.push(`</g>`);
      };

      if (this.isoVisible && this.posIso.length >= POSITION_STRIDE) {
        plotCloud(this.posIso, COLOR_ISOTROPIC, ISOTROPIC_POINT_ALPHA, null, this.boundsA, radius);
      }
      if (!isolated) {
        plotCloud(
          this.dimPosA,
          this.colorA,
          baseAlpha * pAlphaA * EPOCH_DIM_ALPHA_FACTOR,
          null,
          this.boundsA,
          radius,
        );
        plotCloud(
          this.dimPosB,
          this.colorB,
          baseAlpha * pAlphaB * EPOCH_DIM_ALPHA_FACTOR,
          null,
          this.boundsB,
          radius,
        );
        plotCloud(
          this.renderPosA,
          this.colorA,
          baseAlpha * pAlphaA,
          this.renderScalarsA,
          this.boundsA,
          radius,
          this.renderMagsA,
          this.renderMagBoundsA,
        );
        plotCloud(
          this.renderPosB,
          this.colorB,
          baseAlpha * pAlphaB,
          this.renderScalarsB,
          this.boundsB,
          radius,
          this.renderMagsB,
          this.renderMagBoundsB,
        );
        if (pAlphaA > MIN_VISIBLE_ALPHA) {
          for (const tile of this.gpuTilesA.values()) {
            plotCloud(tile.positions, this.colorA, baseAlpha * pAlphaA, tile.scalars, this.boundsA, radius);
          }
        }
        if (pAlphaB > MIN_VISIBLE_ALPHA) {
          for (const tile of this.gpuTilesB.values()) {
            plotCloud(tile.positions, this.colorB, baseAlpha * pAlphaB, tile.scalars, this.boundsB, radius);
          }
        }
        const oobR = (Number(radius) + 0.5).toFixed(2);
        const drawSvgOob = (hor: Float32Array, pts: Float32Array, slotAlpha: number): void => {
          if (slotAlpha <= MIN_VISIBLE_ALPHA || pts.length < POSITION_STRIDE) return;
          const nHor = Math.floor(hor.length / POSITION_STRIDE);
          if (nHor >= 2) {
            const segs: string[] = [];
            for (let i = 0; i + 1 < nHor; i += 2) {
              const b0 = i * POSITION_STRIDE;
              const b1 = (i + 1) * POSITION_STRIDE;
              const p0 = projectPt(hor[b0], hor[b0 + 1], hor[b0 + 2]);
              const p1 = projectPt(hor[b1], hor[b1 + 1], hor[b1 + 2]);
              if (p0 && p1) {
                segs.push(`M${p0[0].toFixed(1)},${p0[1].toFixed(1)}L${p1[0].toFixed(1)},${p1[1].toFixed(1)}`);
              }
            }
            if (segs.length > 0) {
              out.push(
                `<path d="${segs.join("")}" fill="none" stroke="${OOB_WARNING_HEX}" stroke-opacity="${(OOB_HORIZON_ALPHA * slotAlpha).toFixed(2)}" stroke-width="1"/>`,
              );
            }
          }
          plotCloud(pts, COLOR_OOB_WARNING, OOB_POINT_ALPHA * slotAlpha, null, this.boundsA, oobR);
        };
        drawSvgOob(this.horizonA, this.posOobA, pAlphaA);
        drawSvgOob(this.horizonB, this.posOobB, pAlphaB);
        const drawSvgTopology = (
          repPts: Float32Array,
          frameVerts: Float32Array,
          rgb: readonly [number, number, number],
          slotAlpha: number,
        ): void => {
          if (slotAlpha <= MIN_VISIBLE_ALPHA) return;
          plotCloud(
            repPts,
            rgb,
            baseAlpha * slotAlpha * TOPOLOGY_REPLICA_ALPHA_FACTOR,
            null,
            this.boundsA,
            (Math.max(0.8, Number(radius) * 0.85)).toFixed(2),
          );
          const nF = Math.floor(frameVerts.length / POSITION_STRIDE);
          if (nF >= 2) {
            const segs: string[] = [];
            for (let i = 0; i + 1 < nF; i += 2) {
              const b0 = i * POSITION_STRIDE;
              const b1 = (i + 1) * POSITION_STRIDE;
              const p0 = projectPt(frameVerts[b0], frameVerts[b0 + 1], frameVerts[b0 + 2]);
              const p1 = projectPt(frameVerts[b1], frameVerts[b1 + 1], frameVerts[b1 + 2]);
              if (p0 && p1) {
                segs.push(`M${p0[0].toFixed(1)},${p0[1].toFixed(1)}L${p1[0].toFixed(1)},${p1[1].toFixed(1)}`);
              }
            }
            if (segs.length > 0) {
              out.push(
                `<path d="${segs.join("")}" fill="none" stroke="${TOPOLOGY_FRAME_HEX}" stroke-opacity="${(TOPOLOGY_FRAME_ALPHA * slotAlpha).toFixed(2)}" stroke-width="1"/>`,
              );
            }
          }
        };
        drawSvgTopology(this.posTopoRepA, this.topoFrameA, this.colorA, pAlphaA);
        drawSvgTopology(this.posTopoRepB, this.topoFrameB, this.colorB, pAlphaB);
      }
      const hiR = (Number(radius) + 0.6).toFixed(2);
      plotCloud(
        this.posSelA,
        isolated ? this.colorA : this.colorHypercube,
        isolated ? baseAlpha * pAlphaA : SELECTION_POINT_ALPHA,
        isolated ? this.scalarSelA : null,
        this.boundsA,
        hiR,
      );
      if (pAlphaB > MIN_VISIBLE_ALPHA) {
        plotCloud(
          this.posSelB,
          isolated ? this.colorB : this.colorHypercube,
          isolated ? baseAlpha * pAlphaB : SELECTION_POINT_ALPHA,
          isolated ? this.scalarSelB : null,
          this.boundsB,
          hiR,
        );
      }

      if (this.earthVisible) {
        const useB = pAlphaB > pAlphaA;
        const [ex, ey, ez] = useB ? this.earthPosB : this.earthPosA;
        const ePt = projectPt(ex, ey, ez);
        if (ePt) {
          const sx = ePt[0].toFixed(1);
          const sy = ePt[1].toFixed(1);
          out.push(
            `<g stroke="${pal.earth}" stroke-width="1.4" fill="none">`,
            `<circle cx="${sx}" cy="${sy}" r="5"/>`,
            `<line x1="${(ePt[0] - 8).toFixed(1)}" y1="${sy}" x2="${(ePt[0] + 8).toFixed(1)}" y2="${sy}"/>`,
            `<line x1="${sx}" y1="${(ePt[1] - 8).toFixed(1)}" x2="${sx}" y2="${(ePt[1] + 8).toFixed(1)}"/>`,
            `</g>`,
          );
        }
      }

      const rBuf = pAlphaB > pAlphaA ? this.posRulerB : this.posRulerA;
      const rCount = Math.floor(rBuf.length / POSITION_STRIDE);
      if (rCount > 0) {
        const rp0 = projectPt(rBuf[0], rBuf[1], rBuf[2]);
        const rp1 = rCount >= 2 ? projectPt(rBuf[3], rBuf[4], rBuf[5]) : null;
        if (rp0 && rp1) {
          out.push(
            `<line x1="${rp0[0].toFixed(1)}" y1="${rp0[1].toFixed(1)}" x2="${rp1[0].toFixed(1)}" y2="${rp1[1].toFixed(1)}" stroke="${pal.ruler}" stroke-width="1.5" stroke-dasharray="4 3"/>`,
          );
        }
        for (const rp of [rp0, rp1]) {
          if (rp) {
            out.push(
              `<circle cx="${rp[0].toFixed(1)}" cy="${rp[1].toFixed(1)}" r="4.5" fill="none" stroke="${pal.ruler}" stroke-width="1.5"/>`,
            );
          }
        }
      }
      out.push(`</svg>`);
    };

    const yBody = headerOff;
    if (this.viewMode === "split") {
      const halfW = Math.floor((vpW - 8) / 2);
      renderPanel(pad, yBody, halfW, vpH, 1, 0, bgHex);
      renderPanel(pad + halfW + 8, yBody, vpW - halfW - 8, vpH, 0, 1, bgHex);
    } else {
      renderPanel(pad, yBody, vpW, vpH, alphaA, alphaB, bgHex);
    }

    if (legend && useScalar) {
      const barW = 160;
      const boxW = barW + 24;
      const boxH = 48;
      const bx = totalW - pad - boxW - 10;
      const by = yBody + vpH - boxH - 10;
      const gradStops: string[] = [];
      for (let k = 0; k <= 8; k += 1) {
        const tVal = k / 8;
        const [sr, sg, sb] = sampleLutRgbBytes(this.lutRgba, tVal);
        gradStops.push(`<stop offset="${(tVal * 100).toFixed(0)}%" stop-color="${rgbBytesToHex(sr, sg, sb)}"/>`);
      }
      out.push(
        `<defs><linearGradient id="uv-svg-lut" x1="0%" y1="0%" x2="100%" y2="0%">${gradStops.join("")}</linearGradient></defs>`,
        `<rect x="${bx}" y="${by}" width="${boxW}" height="${boxH}" rx="4" fill="${pal.plotBg}" fill-opacity="0.9" stroke="${pal.border}"/>`,
        `<text x="${bx + boxW / 2}" y="${by + 15}" text-anchor="middle" font-family="system-ui,sans-serif" font-size="10.5" fill="${pal.titleText}">${escapeSvgText(legend.title)}</text>`,
        `<rect x="${bx + 12}" y="${by + 20}" width="${barW}" height="9" fill="url(#uv-svg-lut)"/>`,
        `<text x="${bx + 12}" y="${by + 41}" font-family="system-ui,sans-serif" font-size="9.5" fill="${pal.subText}">${escapeSvgText(legend.minLabel)}</text>`,
        `<text x="${bx + boxW - 12}" y="${by + 41}" text-anchor="end" font-family="system-ui,sans-serif" font-size="9.5" fill="${pal.subText}">${escapeSvgText(legend.maxLabel)}</text>`,
      );
    }

    out.push(`</svg>`);
    return out.join("\n");
  }

  dispose(): void {
    if (this.canvas) {
      this.canvas.removeEventListener("pointerdown", this.onPointerDown);
      this.canvas.removeEventListener("pointermove", this.onPointerMove);
      this.canvas.removeEventListener("pointerleave", this.onPointerLeave);
      this.canvas.removeEventListener("pointerup", this.onPointerUp);
      this.canvas.removeEventListener("pointercancel", this.onPointerUp);
      this.canvas.removeEventListener("wheel", this.onWheel);
      this.canvas.removeEventListener("contextmenu", this.onContextMenu);
      this.canvas.removeEventListener("dblclick", this.onDoubleClick);
    }
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
    if (this.gl) {
      this.gl.deleteBuffer(this.bufA);
      this.gl.deleteBuffer(this.bufB);
      this.gl.deleteBuffer(this.bufIso);
      this.gl.deleteBuffer(this.bufSelA);
      this.gl.deleteBuffer(this.bufSelB);
      this.gl.deleteBuffer(this.bufOobA);
      this.gl.deleteBuffer(this.bufOobB);
      this.gl.deleteBuffer(this.bufDimA);
      this.gl.deleteBuffer(this.bufDimB);
      this.gl.deleteBuffer(this.bufTopoRepA);
      this.gl.deleteBuffer(this.bufTopoRepB);
      this.gl.deleteBuffer(this.bufTopoFrameA);
      this.gl.deleteBuffer(this.bufTopoFrameB);
      this.gl.deleteBuffer(this.bufHorizonA);
      this.gl.deleteBuffer(this.bufHorizonB);
      this.gl.deleteBuffer(this.bufScalarA);
      this.gl.deleteBuffer(this.bufScalarB);
      this.gl.deleteBuffer(this.bufScalarSelA);
      this.gl.deleteBuffer(this.bufScalarSelB);
      this.gl.deleteBuffer(this.bufMagA);
      this.gl.deleteBuffer(this.bufMagB);
      this.gl.deleteTexture(this.lutTexture);
      this.gl.deleteBuffer(this.bufRulerA);
      this.gl.deleteBuffer(this.bufRulerB);
      this.gl.deleteBuffer(this.bufEarth);
      this.gl.deleteBuffer(this.bufConstellations);
      this.gl.deleteBuffer(this.bufGalCenterLines);
      this.gl.deleteBuffer(this.bufGalCenterMarker);
      this.gl.deleteVertexArray(this.vaoA);
      this.gl.deleteVertexArray(this.vaoB);
      this.gl.deleteVertexArray(this.vaoIso);
      this.gl.deleteVertexArray(this.vaoSelA);
      this.gl.deleteVertexArray(this.vaoSelB);
      this.gl.deleteVertexArray(this.vaoOobA);
      this.gl.deleteVertexArray(this.vaoOobB);
      this.gl.deleteVertexArray(this.vaoDimA);
      this.gl.deleteVertexArray(this.vaoDimB);
      this.gl.deleteVertexArray(this.vaoTopoRepA);
      this.gl.deleteVertexArray(this.vaoTopoRepB);
      this.gl.deleteVertexArray(this.vaoTopoFrameA);
      this.gl.deleteVertexArray(this.vaoTopoFrameB);
      this.gl.deleteVertexArray(this.vaoHorizonA);
      this.gl.deleteVertexArray(this.vaoHorizonB);
      this.gl.deleteVertexArray(this.vaoRulerA);
      this.gl.deleteVertexArray(this.vaoRulerB);
      this.gl.deleteVertexArray(this.vaoEarth);
      this.gl.deleteVertexArray(this.vaoConstellations);
      this.gl.deleteVertexArray(this.vaoGalCenterLines);
      this.gl.deleteVertexArray(this.vaoGalCenterMarker);
      this.gl.deleteProgram(this.program);
      if (this.quadBuf) this.gl.deleteBuffer(this.quadBuf);
      if (this.instProgram) this.gl.deleteProgram(this.instProgram);
      for (const tileMap of [this.gpuTilesA, this.gpuTilesB]) {
        for (const entry of tileMap.values()) {
          this.disposeGpuTileEntry(this.gl, entry);
        }
        tileMap.clear();
      }
    }
    this.canvas = null;
    this.gl = null;
    this.ctx2d = null;
  }
}
