/**
 * Renderer for the six historical orthogonal 2D projections (`Edge 1–3`, `Front 1–3`)
 * arranged in a synchronized 3×2 grid.
 *
 * Supports both direct 4D `[x, y, z, t]` + 10-float observer basis rotation (eliminating
 * large WASM buffer copies on `(α, δ, β)` drag) and fast `ImageData`/`Uint32Array`
 * rasterization for smooth interactive rendering up to 500k+ objects.
 */

import { t } from "../i18n.js";
import {
  DEFAULT_RENDER_APPEARANCE,
  MISSING_SCALAR_RGB,
  buildColormapLutRgba,
  computeScalarBounds,
  normalizeScalarToT,
  type RenderAppearance,
  type ScalarBounds,
} from "./colormap.js";
import {
  DEFAULT_DISPLAY_PALETTE,
  OOB_WARNING_HEX,
  computeCrossfadeAlphas,
  hexToRgb01,
  type DisplayPalette,
} from "./index.js";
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

const SIX_VIEW_KEYS = [
  "ui.view.edge1",
  "ui.view.edge2",
  "ui.view.edge3",
  "ui.view.front1",
  "ui.view.front2",
  "ui.view.front3",
] as const;

const VIEW_COUNT = SIX_VIEW_KEYS.length;
const STRIDE_XY = 2;
const STRIDE_XYZT = 4;
const CANVAS_WIDTH_PX = 360;
const CANVAS_HEIGHT_PX = 280;
const PLOT_PADDING_RATIO = 0.88;
const POINT_SIZE_PX = 2;
const HIGH_DENSITY_THRESHOLD = 40_000;
const MAX_NORMAL_DPR = 2;
const HIGH_DENSITY_DPR = 1;
const DRAG_SENSITIVITY_DEG_PER_PX = 0.45;
const AXIS_RGB: readonly [number, number, number] = [147, 161, 190];
const AXIS_ALPHA = 0.25;
const SELECTED_POINT_SIZE_BONUS_PX = 1;
const BASE_POINT_ALPHA = 0.85;
const SELECTION_POINT_ALPHA = 0.96;
const SELECTION_FILL_ALPHA = 0.16;
const SELECTION_STROKE_ALPHA = 0.9;
const MIN_VISIBLE_ALPHA = 0.005;
const ISOTROPIC_COLOR_HEX = "#4af59b";
const ISOTROPIC_POINT_ALPHA = 0.72;
const RULER_COLOR = "#ffd166";
const RULER_PICK_RADIUS_PX = 14;
const RULER_CLICK_DRAG_TOLERANCE_PX = 5;
const RULER_RING_RADIUS_PX = 5;
const EARTH_MARKER_COLOR = "#4de6a8";
const LOCALIZE_ZOOM_COLOR = "#38bdf8";
const OOB_POINT_ALPHA = 0.94;
const OOB_HORIZON_ALPHA = 0.42;
const EPOCH_DIM_ALPHA_FACTOR = 0.08;
const TOPOLOGY_REPLICA_ALPHA_FACTOR = 0.22;
const TOPOLOGY_FRAME_HEX = "#38bdf8";
const TOPOLOGY_FRAME_ALPHA = 0.52;

const IS_LITTLE_ENDIAN = new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;

const AXIS_COUNT = 4;
const MIN_AXIS_ZOOM = 0.25;
const MAX_AXIS_ZOOM = 25;
const AXIS_ZOOM_STEP = 1.15;

export type HypercubeAxis = "x" | "y" | "z" | "t";

/** Observer-basis axis pair `(axisX, axisY)` for each of the 6 historical projections. */
const VIEW_AXES: readonly (readonly [HypercubeAxis, HypercubeAxis])[] = [
  ["x", "t"], // Edge 1 (P, T)
  ["y", "t"], // Edge 2 (Q, T)
  ["z", "t"], // Edge 3 (R, T)
  ["x", "z"], // Front 1 (P, R)
  ["x", "y"], // Front 2 (P, Q)
  ["y", "z"], // Front 3 (Q, R)
];

/** Component offset pair `[ax, ay]` in `[px, py, pz, pt]` for each of the 6 views. */
const VIEW_AXIS_INDICES: readonly (readonly [number, number])[] = [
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

interface ViewTransform {
  cx: number;
  cy: number;
  yCenter: number;
  scaleX: number;
  scaleY: number;
}

interface GlobalBounds4D {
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

function packRgbaU32(r: number, g: number, b: number, a: number): number {
  if (IS_LITTLE_ENDIAN) {
    return ((a & 0xff) << 24) | ((b & 0xff) << 16) | ((g & 0xff) << 8) | (r & 0xff);
  }
  return ((r & 0xff) << 24) | ((g & 0xff) << 16) | ((b & 0xff) << 8) | (a & 0xff);
}

function hexToRgbBytes(hex: string): [number, number, number] {
  const [rf, gf, bf] = hexToRgb01(hex);
  return [Math.round(rf * 255), Math.round(gf * 255), Math.round(bf * 255)];
}

function compositeOverOpaqueU32(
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

function blendOverExistingU32(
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

function blendColorParts(hex: string, alpha: number): [number, number, number, number] {
  const [r, g, b] = hexToRgbBytes(hex);
  return [r, g, b, Math.round(Math.max(0, Math.min(1, alpha)) * 255)];
}

function addOverExistingU32(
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

interface ScalarRasterContext {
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

function createEmptyBounds4D(): GlobalBounds4D {
  return {
    maxAbs: [1e-6, 1e-6, 1e-6, 1e-6],
    minY: [Infinity, Infinity, Infinity, Infinity],
    maxY: [-Infinity, -Infinity, -Infinity, -Infinity],
  };
}

/**
 * Renders 6 orthogonal 2D projection canvases (`Edge 1–3`, `Front 1–3`) via direct pixel buffers.
 */
export class SixViewsGridRenderer {
  private readonly canvases: HTMLCanvasElement[] = [];
  private readonly captions: HTMLElement[] = [];
  private readonly contexts: (CanvasRenderingContext2D | null)[] = [];
  private readonly viewTransforms: (ViewTransform | null)[] = [];
  private readonly cachedImages: (ImageData | null)[] = [];
  private readonly cachedPix32: (Uint32Array | null)[] = [];

  // Mode 1: Fast cached 4D coordinates + 10-float observer basis (zero WASM buffer copy on rotation).
  private useEmbedded4d = false;
  private xyztA: Float32Array = new Float32Array(0);
  private xyztB: Float32Array = new Float32Array(0);
  private basisA: Float32Array = new Float32Array(10);
  private basisB: Float32Array = new Float32Array(10);
  private rotA: Float32Array = new Float32Array(0);
  private rotB: Float32Array = new Float32Array(0);
  private topoRep4dA: Float32Array = new Float32Array(0);
  private topoRep4dB: Float32Array = new Float32Array(0);
  private topoWire4dA: Float32Array = new Float32Array(0);
  private topoWire4dB: Float32Array = new Float32Array(0);
  private rotTopoRepA: Float32Array = new Float32Array(0);
  private rotTopoRepB: Float32Array = new Float32Array(0);
  private rotTopoWireA: Float32Array = new Float32Array(0);
  private rotTopoWireB: Float32Array = new Float32Array(0);
  private basisDirtyA = true;
  private basisDirtyB = true;
  private bounds4d: GlobalBounds4D = createEmptyBounds4D();

  // Mode 2: Precomputed 6-block projection buffers (fallback / tests).
  private projA: Float32Array = new Float32Array(0);
  private projB: Float32Array = new Float32Array(0);
  private projIso: Float32Array = new Float32Array(0);
  private scalarsA: Float32Array = new Float32Array(0);
  private scalarsB: Float32Array = new Float32Array(0);
  private appearance: RenderAppearance = { ...DEFAULT_RENDER_APPEARANCE };
  private lutRgba: Uint8Array = buildColormapLutRgba(DEFAULT_RENDER_APPEARANCE.colormap);
  private boundsA: ScalarBounds = computeScalarBounds(new Float32Array(0), "linear", "solid");
  private boundsB: ScalarBounds = computeScalarBounds(new Float32Array(0), "linear", "solid");

  private isoVisible = false;
  private selectionMask: Uint8Array | null = null;
  private epochMask: Uint8Array | null = null;
  private isolateEpoch = false;
  private oobMaskA: Uint8Array | null = null;
  private oobMaskB: Uint8Array | null = null;
  private oobRadiusA = 0;
  private oobRadiusB = 0;
  private isolateSelection = false;
  private selectMode = false;
  private rulerMode = false;
  private rulerIndices: [number | null, number | null] = [null, null];
  private earthVisible = false;
  private earthProjA: [number, number, number, number] = [0, 0, 0, 0];
  private earthProjB: [number, number, number, number] = [0, 0, 0, 0];
  private localizeZoom = false;
  private activeViewIdx: number | null = null;
  private zoomStep = AXIS_ZOOM_STEP;
  private displayCap = 0;
  private morph = 0;
  private palette: DisplayPalette = { ...DEFAULT_DISPLAY_PALETTE };
  private sceneDirty = true;
  private readonly dirtyViews: boolean[] = Array.from({ length: VIEW_COUNT }, () => true);
  private readonly viewZoom: number[] = Array.from({ length: VIEW_COUNT }, () => 1);
  private readonly axisPanMpc: number[] = Array.from({ length: AXIS_COUNT }, () => 0);
  private panViewIdx: number | null = null;
  private dragging = false;
  private movedSinceDown = false;
  private downClientX = 0;
  private downClientY = 0;
  private selectingViewIdx: number | null = null;
  private selStartX = 0;
  private selStartY = 0;
  private selCurrX = 0;
  private selCurrY = 0;
  private lastX = 0;
  private lastY = 0;
  private onDragDelta: ((delta: FrameDeltaDeg) => void) | null = null;
  private onBoxSelected: ((box: AxisBoxSelection) => void) | null = null;
  private onObjectPicked: ((index: number) => void) | null = null;
  private resizeObserver: ResizeObserver | null = null;

  mount(
    root: HTMLElement,
    onDragDelta: (delta: FrameDeltaDeg) => void,
    onBoxSelected?: (box: AxisBoxSelection) => void,
    onObjectPicked?: (index: number) => void,
  ): void {
    this.onDragDelta = onDragDelta;
    this.onBoxSelected = onBoxSelected ?? null;
    this.onObjectPicked = onObjectPicked ?? null;
    root.innerHTML = "";
    this.canvases.length = 0;
    this.captions.length = 0;
    this.contexts.length = 0;
    this.viewTransforms.length = 0;
    this.cachedImages.length = 0;
    this.cachedPix32.length = 0;
    this.viewZoom.fill(1);
    this.axisPanMpc.fill(0);
    this.dirtyViews.fill(true);

    for (let i = 0; i < VIEW_COUNT; i += 1) {
      const card = document.createElement("figure");
      card.className = "six-view-card";

      const caption = document.createElement("figcaption");
      caption.textContent = t(SIX_VIEW_KEYS[i]);
      this.captions.push(caption);

      const canvas = document.createElement("canvas");
      canvas.width = CANVAS_WIDTH_PX;
      canvas.height = CANVAS_HEIGHT_PX;
      canvas.dataset.testid = `six-view-${i}`;

      canvas.addEventListener("pointerdown", (e) => {
        if (this.selectMode || e.altKey) {
          const rect = canvas.getBoundingClientRect();
          const sx = ((e.clientX - rect.left) / Math.max(1, rect.width)) * canvas.width;
          const sy = ((e.clientY - rect.top) / Math.max(1, rect.height)) * canvas.height;
          this.selectingViewIdx = i;
          this.selStartX = sx;
          this.selStartY = sy;
          this.selCurrX = sx;
          this.selCurrY = sy;
          canvas.setPointerCapture(e.pointerId);
          this.render(i);
          return;
        }
        if (e.button === 2 || e.button === 1 || e.ctrlKey || e.metaKey) {
          this.activeViewIdx = i;
          this.panViewIdx = i;
          this.dragging = true;
          this.movedSinceDown = false;
          this.downClientX = e.clientX;
          this.downClientY = e.clientY;
          this.lastX = e.clientX;
          this.lastY = e.clientY;
          canvas.style.cursor = "move";
          canvas.setPointerCapture(e.pointerId);
          return;
        }
        this.dragging = true;
        this.movedSinceDown = false;
        this.downClientX = e.clientX;
        this.downClientY = e.clientY;
        this.lastX = e.clientX;
        this.lastY = e.clientY;
        canvas.setPointerCapture(e.pointerId);
      });
      canvas.addEventListener("pointermove", (e) => {
        if (this.selectingViewIdx === i) {
          const rect = canvas.getBoundingClientRect();
          this.selCurrX = ((e.clientX - rect.left) / Math.max(1, rect.width)) * canvas.width;
          this.selCurrY = ((e.clientY - rect.top) / Math.max(1, rect.height)) * canvas.height;
          this.render(i);
          return;
        }
        if (this.panViewIdx === i) {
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
          const tf = this.viewTransforms[i];
          if (!tf) {
            return;
          }
          const rect = canvas.getBoundingClientRect();
          const scaleToBufX = canvas.width / Math.max(1, rect.width);
          const scaleToBufY = canvas.height / Math.max(1, rect.height);
          const [ax, ay] = VIEW_AXIS_INDICES[i];
          this.axisPanMpc[ax] -= (dx * scaleToBufX) / tf.scaleX;
          this.axisPanMpc[ay] += (dy * scaleToBufY) / tf.scaleY;
          this.markAxisViewsDirty(ax, ay);
          this.render();
          return;
        }
        if (!this.dragging || !this.onDragDelta) {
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
        if (e.shiftKey) {
          this.onDragDelta({
            dRaDeg: 0,
            dDecDeg: 0,
            dBetaDeg: dx * DRAG_SENSITIVITY_DEG_PER_PX,
          });
        } else {
          this.onDragDelta({
            dRaDeg: -dx * DRAG_SENSITIVITY_DEG_PER_PX,
            dDecDeg: dy * DRAG_SENSITIVITY_DEG_PER_PX,
            dBetaDeg: 0,
            rawDxDeg: dx * DRAG_SENSITIVITY_DEG_PER_PX,
            rawDyDeg: dy * DRAG_SENSITIVITY_DEG_PER_PX,
          });
        }
      });
      const finishPointer = (e: PointerEvent, allowPick: boolean): void => {
        if (this.panViewIdx === i) {
          this.panViewIdx = null;
          this.dragging = false;
          this.syncCursor();
          return;
        }
        if (this.selectingViewIdx === i) {
          const tf = this.viewTransforms[i];
          this.selectingViewIdx = null;
          if (tf && this.onBoxSelected) {
            const x0 = Math.min(this.selStartX, this.selCurrX);
            const x1 = Math.max(this.selStartX, this.selCurrX);
            const y0 = Math.min(this.selStartY, this.selCurrY);
            const y1 = Math.max(this.selStartY, this.selCurrY);
            if (x1 - x0 >= 4 && y1 - y0 >= 4) {
              const [axisX, axisY] = VIEW_AXES[i];
              this.onBoxSelected({
                axisX,
                axisY,
                minX: (x0 - tf.cx) / tf.scaleX,
                maxX: (x1 - tf.cx) / tf.scaleX,
                minY: tf.yCenter + (tf.cy - y1) / tf.scaleY,
                maxY: tf.yCenter + (tf.cy - y0) / tf.scaleY,
              });
            }
          }
          this.render(i);
        } else if (
          allowPick &&
          this.dragging &&
          !this.movedSinceDown &&
          this.rulerMode &&
          this.onObjectPicked
        ) {
          const rect = canvas.getBoundingClientRect();
          const sx = ((e.clientX - rect.left) / Math.max(1, rect.width)) * canvas.width;
          const sy = ((e.clientY - rect.top) / Math.max(1, rect.height)) * canvas.height;
          const picked = this.pickObjectInView(i, sx, sy);
          if (picked !== null) {
            this.onObjectPicked(picked);
          }
        }
        this.dragging = false;
      };
      canvas.addEventListener("pointerup", (e) => finishPointer(e, true));
      canvas.addEventListener("pointercancel", (e) => finishPointer(e, false));
      canvas.addEventListener(
        "wheel",
        (e) => {
          e.preventDefault();
          this.activeViewIdx = i;
          const tf = this.viewTransforms[i];
          if (!tf) {
            return;
          }
          const rect = canvas.getBoundingClientRect();
          const mx =
            rect.width > 0 ? ((e.clientX - rect.left) / rect.width) * canvas.width : canvas.width / 2;
          const my =
            rect.height > 0 ? ((e.clientY - rect.top) / rect.height) * canvas.height : canvas.height / 2;
          const [ax, ay] = VIEW_AXIS_INDICES[i];
          const oldZoom = this.viewZoom[i];
          const factor = e.deltaY < 0 ? this.zoomStep : 1 / this.zoomStep;
          const newZoom = Math.max(MIN_AXIS_ZOOM, Math.min(MAX_AXIS_ZOOM, oldZoom * factor));
          if (newZoom !== oldZoom) {
            const wx = (mx - tf.cx) / tf.scaleX;
            const wyRel = (tf.cy - my) / tf.scaleY;
            const ratio = newZoom / oldZoom;
            const newScaleX = tf.scaleX * ratio;
            const newScaleY = tf.scaleY * ratio;
            const centerScreenX = canvas.width / 2 + 0.5;
            const centerScreenY = canvas.height / 2 + 0.5;
            this.axisPanMpc[ax] = wx - (mx - centerScreenX) / newScaleX;
            this.axisPanMpc[ay] = wyRel - (centerScreenY - my) / newScaleY;
            this.applyZoomToSharedViews(ax, ay, newZoom);
            this.render();
          }
        },
        { passive: false },
      );
      canvas.addEventListener("contextmenu", (e) => e.preventDefault());
      canvas.addEventListener("dblclick", () => {
        if (this.rulerMode || this.selectMode) {
          return;
        }
        this.activeViewIdx = i;
        const [ax, ay] = VIEW_AXIS_INDICES[i];
        this.axisPanMpc[ax] = 0;
        this.axisPanMpc[ay] = 0;
        this.applyZoomToSharedViews(ax, ay, 1);
        this.render();
      });

      card.append(caption, canvas);
      root.append(card);
      this.canvases.push(canvas);
      this.contexts.push(canvas.getContext("2d"));
      this.viewTransforms.push(null);
      this.cachedImages.push(null);
      this.cachedPix32.push(null);
    }

    this.resizeObserver?.disconnect();
    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => {
        this.sceneDirty = true;
        this.render();
      });
      this.resizeObserver.observe(root);
    }

    this.sceneDirty = true;
    this.render();
  }

  refreshLocale(): void {
    for (let i = 0; i < this.captions.length; i += 1) {
      const cap = this.captions[i];
      if (cap && SIX_VIEW_KEYS[i]) {
        cap.textContent = t(SIX_VIEW_KEYS[i]);
      }
    }
  }

  capturePngDataUrl(): string | null {
    if (this.canvases.length < VIEW_COUNT) {
      return null;
    }
    this.render();
    const cellW = Math.max(...this.canvases.map((c) => c.width), CANVAS_WIDTH_PX);
    const cellH = Math.max(...this.canvases.map((c) => c.height), CANVAS_HEIGHT_PX);
    const pad = 16;
    const capH = 22;
    const out = document.createElement("canvas");
    out.width = pad * 4 + cellW * 3;
    out.height = pad * 3 + (cellH + capH) * 2;
    const ctx = out.getContext("2d");
    if (!ctx) {
      return null;
    }
    ctx.fillStyle = this.palette.background;
    ctx.fillRect(0, 0, out.width, out.height);
    ctx.font = "13px sans-serif";
    ctx.fillStyle = "#cbd5e1";
    ctx.textBaseline = "middle";
    for (let i = 0; i < VIEW_COUNT; i += 1) {
      const col = i % 3;
      const row = Math.floor(i / 3);
      const x = pad + col * (cellW + pad);
      const y = pad + row * (cellH + capH + pad);
      ctx.fillText(t(SIX_VIEW_KEYS[i]), x + 4, y + capH / 2);
      const tile = this.canvases[i];
      if (tile && tile.width > 0 && tile.height > 0) {
        ctx.drawImage(tile, x, y + capH, cellW, cellH);
      }
    }
    return out.toDataURL("image/png");
  }

  exportSvg(
    meta: ExportMetadataHeader,
    theme: SvgTheme = "dark",
    omitHeader = false,
  ): string | null {
    if (this.canvases.length < VIEW_COUNT) {
      return null;
    }
    this.render();
    const pal = resolveSvgTheme(theme);
    const cellW = CANVAS_WIDTH_PX;
    const cellH = CANVAS_HEIGHT_PX;
    const pad = omitHeader ? 8 : 16;
    const headerOff = omitHeader ? 0 : SVG_HEADER_HEIGHT_PX;
    const capH = 22;
    const totalW = pad * 4 + cellW * 3;
    const totalH = headerOff + pad * 3 + (cellH + capH) * 2;
    const pointsPerView = this.activePointCount();
    const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
    const useScalar = this.appearance.colorBy !== "solid";
    const isolated =
      this.isolateSelection && this.selectionMask !== null && this.selectionMask.length >= pointsPerView;
    const mask = this.selectionMask;
    const baseAlpha = Math.max(0.05, Math.min(1, this.appearance.opacity));
    const rPt = Math.max(0.7, this.appearance.pointSizePx * 0.45).toFixed(2);
    const isoFloatsPerView = this.isoVisible ? Math.floor(this.projIso.length / VIEW_COUNT) : 0;
    const isoPointsPerView = Math.floor(isoFloatsPerView / STRIDE_XY);
    const plotBg = theme === "light" ? pal.plotBg : this.palette.background;
    const modelACol = theme === "light" ? pal.modelA : this.palette.modelA;
    const modelBCol = theme === "light" ? pal.modelB : this.palette.modelB;
    const isoCol = theme === "light" ? pal.iso : ISOTROPIC_COLOR_HEX;
    const earthCol = theme === "light" ? pal.earth : EARTH_MARKER_COLOR;
    const rulerCol = theme === "light" ? pal.ruler : RULER_COLOR;
    const hiCol = theme === "light" ? pal.hypercube : this.palette.hypercube;

    const out: string[] = [
      `<?xml version="1.0" encoding="UTF-8"?>`,
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${totalW} ${totalH}" width="${totalW}" height="${totalH}">`,
      `<rect x="0" y="0" width="${totalW}" height="${totalH}" fill="${pal.outerBg}"/>`,
    ];
    if (!omitHeader) {
      out.push(renderMetadataCartoucheSvg(meta, totalW, pad, theme));
    }

    const missingHex = rgbBytesToHex(
      MISSING_SCALAR_RGB[0],
      MISSING_SCALAR_RGB[1],
      MISSING_SCALAR_RGB[2],
    );

    for (let v = 0; v < VIEW_COUNT; v += 1) {
      const col = v % 3;
      const row = Math.floor(v / 3);
      const tx = pad + col * (cellW + pad);
      const ty = headerOff + pad + row * (cellH + capH + pad);
      const c = this.canvases[v];
      const tfRaw = this.viewTransforms[v];
      const sxRatio = c && c.width > 0 ? cellW / c.width : 1;
      const syRatio = c && c.height > 0 ? cellH / c.height : 1;

      out.push(
        `<text x="${tx + 4}" y="${ty + 15}" font-family="system-ui,sans-serif" font-size="12" font-weight="600" fill="${pal.titleText}">${escapeSvgText(t(SIX_VIEW_KEYS[v]))}</text>`,
        `<svg x="${tx}" y="${ty + capH}" width="${cellW}" height="${cellH}" viewBox="0 0 ${cellW} ${cellH}">`,
        `<rect x="0" y="0" width="${cellW}" height="${cellH}" fill="${plotBg}" stroke="${pal.border}" stroke-width="1"/>`,
      );

      if (tfRaw) {
        const cx = tfRaw.cx * sxRatio;
        const cy = tfRaw.cy * syRatio;
        const scX = tfRaw.scaleX * sxRatio;
        const scY = tfRaw.scaleY * syRatio;
        const yCenter = tfRaw.yCenter;
        out.push(
          `<line x1="0" y1="${cy.toFixed(1)}" x2="${cellW}" y2="${cy.toFixed(1)}" stroke="${pal.grid}" stroke-opacity="0.35" stroke-width="1"/>`,
          `<line x1="${cx.toFixed(1)}" y1="0" x2="${cx.toFixed(1)}" y2="${cellH}" stroke="${pal.grid}" stroke-opacity="0.35" stroke-width="1"/>`,
        );

        if (this.isoVisible && isoPointsPerView > 0) {
          const stepIso = Math.max(1, Math.ceil(isoPointsPerView / MAX_VECTOR_POINTS_PER_VIEW));
          out.push(`<g fill="${isoCol}" fill-opacity="${ISOTROPIC_POINT_ALPHA}">`);
          for (let i = 0; i < isoPointsPerView; i += stepIso) {
            const pIdx = v * isoFloatsPerView + i * STRIDE_XY;
            const px = cx + this.projIso[pIdx] * scX;
            const py = cy - (this.projIso[pIdx + 1] - yCenter) * scY;
            if (px < -2 || px > cellW + 2 || py < -2 || py > cellH + 2) continue;
            out.push(`<circle cx="${px.toFixed(1)}" cy="${py.toFixed(1)}" r="${rPt}"/>`);
          }
          out.push(`</g>`);
        }

        const step = Math.max(1, Math.ceil(pointsPerView / MAX_VECTOR_POINTS_PER_VIEW));
        const plotSlot = (
          useB: boolean,
          solidColor: string,
          alpha: number,
          scalars: Float32Array,
          bounds: ScalarBounds,
          filterSel: boolean,
          rStr: string,
          maskOverride: Uint8Array | null = null,
        ): void => {
          if (alpha <= MIN_VISIBLE_ALPHA || pointsPerView <= 0) return;
          const activeSelMask = maskOverride ?? mask;
          const isHighlight = filterSel && maskOverride === null;
          const scalarReady = !isHighlight && useScalar && scalars.length >= pointsPerView;
          out.push(`<g fill-opacity="${alpha.toFixed(2)}">`);
          for (let i = 0; i < pointsPerView; i += step) {
            if (filterSel && (!activeSelMask || activeSelMask[i] !== 1)) continue;
            const [vx, vy] = this.readViewPoint(useB, v, i);
            const px = cx + vx * scX;
            const py = cy - (vy - yCenter) * scY;
            if (px < -2 || px > cellW + 2 || py < -2 || py > cellH + 2) continue;
            let fill = solidColor;
            if (scalarReady) {
              const oob = (!useB ? this.oobMaskA : this.oobMaskB);
              if (oob && oob[i] === 1) {
                fill = OOB_WARNING_HEX;
              } else {
                const tVal = normalizeScalarToT(scalars[i], bounds);
                if (tVal === null) {
                  fill = missingHex;
                } else {
                  const bin = Math.max(0, Math.min(255, Math.round(tVal * 255))) * 4;
                  fill = rgbBytesToHex(this.lutRgba[bin], this.lutRgba[bin + 1], this.lutRgba[bin + 2]);
                }
              }
            } else {
              const oob = !useB ? this.oobMaskA : this.oobMaskB;
              if (oob && oob[i] === 1) {
                fill = OOB_WARNING_HEX;
              }
            }
            out.push(`<circle cx="${px.toFixed(1)}" cy="${py.toFixed(1)}" r="${rStr}" fill="${fill}"/>`);
          }
          out.push(`</g>`);
        };

        const appendHorizonSvg = (radius: number, hasOob: boolean, slotAlpha: number): void => {
          if (!hasOob || radius <= 0 || slotAlpha <= MIN_VISIBLE_ALPHA) return;
          const op = (OOB_HORIZON_ALPHA * slotAlpha).toFixed(2);
          if (v >= 3) {
            const rx = radius * scX;
            const ry = radius * scY;
            out.push(
              `<ellipse cx="${cx.toFixed(1)}" cy="${cy.toFixed(1)}" rx="${rx.toFixed(1)}" ry="${ry.toFixed(1)}" fill="none" stroke="${OOB_WARNING_HEX}" stroke-opacity="${op}" stroke-width="1" stroke-dasharray="4 3"/>`,
            );
          } else {
            const xL = cx - radius * scX;
            const xR = cx + radius * scX;
            out.push(
              `<line x1="${xL.toFixed(1)}" y1="0" x2="${xL.toFixed(1)}" y2="${cellH}" stroke="${OOB_WARNING_HEX}" stroke-opacity="${op}" stroke-width="1" stroke-dasharray="4 3"/>`,
              `<line x1="${xR.toFixed(1)}" y1="0" x2="${xR.toFixed(1)}" y2="${cellH}" stroke="${OOB_WARNING_HEX}" stroke-opacity="${op}" stroke-width="1" stroke-dasharray="4 3"/>`,
            );
          }
        };
        appendHorizonSvg(this.oobRadiusA, this.oobMaskA !== null && this.oobMaskA.length >= pointsPerView, alphaA);
        appendHorizonSvg(this.oobRadiusB, this.oobMaskB !== null && this.oobMaskB.length >= pointsPerView, alphaB);

        if (!isolated) {
          if (this.epochMask && this.epochMask.length >= pointsPerView && !this.isolateEpoch) {
            const dimMaskA = this.epochMask.map((v, idx) =>
              v === 1 || (this.oobMaskA && this.oobMaskA[idx] === 1) ? 0 : 1,
            );
            plotSlot(false, modelACol, baseAlpha * alphaA * EPOCH_DIM_ALPHA_FACTOR, this.scalarsA, this.boundsA, true, rPt, dimMaskA);
            plotSlot(true, modelBCol, baseAlpha * alphaB * EPOCH_DIM_ALPHA_FACTOR, this.scalarsB, this.boundsB, true, rPt, dimMaskA);
          }
          const incEpoch = this.epochMask && this.epochMask.length >= pointsPerView ? this.epochMask : null;
          plotSlot(false, modelACol, baseAlpha * alphaA, this.scalarsA, this.boundsA, incEpoch !== null, rPt, incEpoch);
          plotSlot(true, modelBCol, baseAlpha * alphaB, this.scalarsB, this.boundsB, incEpoch !== null, rPt, incEpoch);
        } else {
          plotSlot(false, modelACol, baseAlpha * alphaA, this.scalarsA, this.boundsA, true, rPt);
          plotSlot(true, modelBCol, baseAlpha * alphaB, this.scalarsB, this.boundsB, true, rPt);
        }
        if (!isolated && mask) {
          const hiR = (Number(rPt) + 0.5).toFixed(2);
          if (alphaA > MIN_VISIBLE_ALPHA) {
            plotSlot(false, hiCol, SELECTION_POINT_ALPHA, this.scalarsA, this.boundsA, true, hiR);
          }
          if (alphaB > MIN_VISIBLE_ALPHA) {
            plotSlot(true, hiCol, SELECTION_POINT_ALPHA, this.scalarsB, this.boundsB, true, hiR);
          }
        }

        if (this.earthVisible) {
          const [ax, ay] = VIEW_AXIS_INDICES[v];
          const earth = alphaB > alphaA ? this.earthProjB : this.earthProjA;
          const ex = cx + earth[ax] * scX;
          const ey = cy - (earth[ay] - yCenter) * scY;
          out.push(
            `<g stroke="${earthCol}" stroke-width="1.3" fill="none">`,
            `<circle cx="${ex.toFixed(1)}" cy="${ey.toFixed(1)}" r="4"/>`,
            `<line x1="${(ex - 7).toFixed(1)}" y1="${ey.toFixed(1)}" x2="${(ex + 7).toFixed(1)}" y2="${ey.toFixed(1)}"/>`,
            `<line x1="${ex.toFixed(1)}" y1="${(ey - 7).toFixed(1)}" x2="${ex.toFixed(1)}" y2="${(ey + 7).toFixed(1)}"/>`,
            `</g>`,
          );
        }

        const [idxA, idxB] = this.rulerIndices;
        if ((idxA !== null || idxB !== null) && pointsPerView > 0) {
          const projRuler = (idx: number | null): [number, number] | null => {
            if (idx === null || idx < 0 || idx >= pointsPerView) return null;
            const [vx, vy] = this.readViewPoint(alphaB > alphaA, v, idx);
            return [cx + vx * scX, cy - (vy - yCenter) * scY];
          };
          const rp1 = projRuler(idxA);
          const rp2 = projRuler(idxB);
          if (rp1 && rp2) {
            out.push(
              `<line x1="${rp1[0].toFixed(1)}" y1="${rp1[1].toFixed(1)}" x2="${rp2[0].toFixed(1)}" y2="${rp2[1].toFixed(1)}" stroke="${rulerCol}" stroke-width="1.5" stroke-dasharray="4 3"/>`,
            );
          }
          for (const rp of [rp1, rp2]) {
            if (rp) {
              out.push(
                `<circle cx="${rp[0].toFixed(1)}" cy="${rp[1].toFixed(1)}" r="5" fill="none" stroke="${rulerCol}" stroke-width="1.5"/>`,
              );
            }
          }
        }
      }
      out.push(`</svg>`);
    }

    out.push(`</svg>`);
    return out.join("\n");
  }

  private syncCursor(): void {
    const cursor = this.selectMode || this.rulerMode ? "crosshair" : "grab";
    for (const c of this.canvases) {
      c.style.cursor = cursor;
    }
  }

  setSelectMode(enabled: boolean): void {
    this.selectMode = enabled;
    this.syncCursor();
  }

  setRulerMode(enabled: boolean): void {
    this.rulerMode = enabled;
    this.syncCursor();
  }

  setRulerIndices(indexA: number | null, indexB: number | null): void {
    if (this.rulerIndices[0] === indexA && this.rulerIndices[1] === indexB) {
      return;
    }
    this.rulerIndices = [indexA, indexB];
    // Reuses cached base ImageData without re-rasterizing 600k points.
    this.render();
  }

  setEarthMarkerVisible(visible: boolean): void {
    if (this.earthVisible === visible) {
      return;
    }
    this.earthVisible = visible;
    this.render();
  }

  setEarthProjected(
    a: readonly [number, number, number, number],
    b: readonly [number, number, number, number],
  ): void {
    this.earthProjA = [a[0], a[1], a[2], a[3]];
    this.earthProjB = [b[0], b[1], b[2], b[3]];
    if (this.earthVisible) {
      this.render();
    }
  }

  setLocalizeZoom(enabled: boolean): void {
    if (this.localizeZoom === enabled) {
      return;
    }
    this.localizeZoom = enabled;
    this.render();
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
    this.sceneDirty = true;
    this.render();
  }

  focusTarget(xyzt: readonly [number, number, number, number] | null): void {
    if (!xyzt) {
      this.resetViews();
      return;
    }
    if (!this.viewTransforms[0] && this.canvases.length >= VIEW_COUNT) {
      this.render();
    }
    const yCenterEdge = this.viewTransforms[0]?.yCenter ?? 0;
    this.axisPanMpc[0] = xyzt[0];
    this.axisPanMpc[1] = xyzt[1];
    this.axisPanMpc[2] = xyzt[2];
    this.axisPanMpc[3] = xyzt[3] - yCenterEdge;
    this.dirtyViews.fill(true);
    this.render();
  }

  private forEachSharedView(axA: number, axB: number, fn: (viewIdx: number) => void): void {
    for (let v = 0; v < VIEW_COUNT; v += 1) {
      const [vx, vy] = VIEW_AXIS_INDICES[v];
      if (vx === axA || vy === axA || vx === axB || vy === axB) {
        fn(v);
      }
    }
  }

  private markAxisViewsDirty(axA: number, axB: number): void {
    this.forEachSharedView(axA, axB, (v) => {
      this.dirtyViews[v] = true;
    });
  }

  private applyZoomToSharedViews(axA: number, axB: number, zoom: number): void {
    this.forEachSharedView(axA, axB, (v) => {
      this.viewZoom[v] = zoom;
      this.dirtyViews[v] = true;
    });
  }

  getViewNavigationState(viewIdx: number): {
    zoom: number;
    panXMpc: number;
    panYMpc: number;
  } {
    const [ax, ay] = VIEW_AXIS_INDICES[viewIdx] ?? [0, 1];
    return {
      zoom: this.viewZoom[viewIdx] ?? 1,
      panXMpc: this.axisPanMpc[ax] ?? 0,
      panYMpc: this.axisPanMpc[ay] ?? 0,
    };
  }

  resetViews(): void {
    this.viewZoom.fill(1);
    this.axisPanMpc.fill(0);
    this.dirtyViews.fill(true);
    this.render();
  }

  private activePointCount(): number {
    if (this.useEmbedded4d) {
      return Math.floor(Math.min(this.xyztA.length, this.xyztB.length) / STRIDE_XYZT);
    }
    const floatsPerView = Math.floor(Math.min(this.projA.length, this.projB.length) / VIEW_COUNT);
    return Math.floor(floatsPerView / STRIDE_XY);
  }

  private readViewPoint(
    useB: boolean,
    viewIdx: number,
    objIdx: number,
  ): [number, number] {
    if (this.useEmbedded4d) {
      const [ax, ay] = VIEW_AXIS_INDICES[viewIdx];
      const buf = useB ? this.rotB : this.rotA;
      const off = objIdx * STRIDE_XYZT;
      return [buf[off + ax], buf[off + ay]];
    }
    const totalFloats = Math.min(this.projA.length, this.projB.length);
    const floatsPerView = Math.floor(totalFloats / VIEW_COUNT);
    const buf = useB ? this.projB : this.projA;
    const pIdx = viewIdx * floatsPerView + objIdx * STRIDE_XY;
    return [buf[pIdx], buf[pIdx + 1]];
  }

  private pickObjectInView(viewIdx: number, sx: number, sy: number): number | null {
    const tf = this.viewTransforms[viewIdx];
    const pointsPerView = this.activePointCount();
    if (!tf || pointsPerView <= 0) {
      return null;
    }
    if (this.useEmbedded4d) {
      this.ensureRotated4d();
    }
    const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
    const useB = alphaB > alphaA;
    const dpr = this.effectiveDpr(pointsPerView);
    const maxDistSq = (RULER_PICK_RADIUS_PX * dpr) ** 2;
    const isolated =
      this.isolateSelection && this.selectionMask !== null && this.selectionMask.length >= pointsPerView;
    let bestIdx: number | null = null;
    let bestDistSq = maxDistSq;
    for (let i = 0; i < pointsPerView; i += 1) {
      if (isolated && this.selectionMask?.[i] !== 1) {
        continue;
      }
      const [vx, vy] = this.readViewPoint(useB, viewIdx, i);
      const px = tf.cx + vx * tf.scaleX;
      const py = tf.cy - (vy - tf.yCenter) * tf.scaleY;
      const d2 = (px - sx) ** 2 + (py - sy) ** 2;
      if (d2 <= bestDistSq) {
        bestDistSq = d2;
        bestIdx = i;
      }
    }
    return bestIdx;
  }

  setSelectionMask(mask: Uint8Array | null): void {
    if (mask === this.selectionMask) {
      return;
    }
    this.selectionMask = mask;
    this.sceneDirty = true;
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
    this.sceneDirty = true;
    this.render();
  }

  setIsolateSelection(isolated: boolean): void {
    if (this.isolateSelection === isolated) {
      return;
    }
    this.isolateSelection = isolated;
    this.sceneDirty = true;
    this.render();
  }

  setEpochMask(mask: Uint8Array | null, isolate: boolean): void {
    this.epochMask = mask;
    this.isolateEpoch = isolate;
    this.sceneDirty = true;
    this.render();
  }

  setTopology4d(
    repA: Float32Array,
    repB: Float32Array,
    wireA: Float32Array,
    wireB: Float32Array,
  ): void {
    this.topoRep4dA = repA;
    this.topoRep4dB = repB;
    this.topoWire4dA = wireA;
    this.topoWire4dB = wireB;
    this.basisDirtyA = true;
    this.basisDirtyB = true;
    this.sceneDirty = true;
    this.render();
  }

  setEmbedded4d(
    xyztA: Float32Array,
    xyztB: Float32Array,
    basisA: Float32Array,
    basisB: Float32Array,
  ): void {
    this.useEmbedded4d = true;
    this.xyztA = xyztA;
    this.xyztB = xyztB;
    this.basisA.set(basisA.subarray(0, 10));
    this.basisB.set(basisB.subarray(0, 10));
    this.basisDirtyA = true;
    this.basisDirtyB = true;
    this.sceneDirty = true;
    this.render();
  }

  setObserverBasis(basisA: Float32Array, basisB: Float32Array): void {
    this.basisA.set(basisA.subarray(0, 10));
    this.basisB.set(basisB.subarray(0, 10));
    this.basisDirtyA = true;
    this.basisDirtyB = true;
    this.sceneDirty = true;
    this.render();
  }

  setProjections(projA: Float32Array, projB: Float32Array): void {
    this.useEmbedded4d = false;
    this.projA = projA;
    this.projB = projB;
    this.sceneDirty = true;
    this.render();
  }

  setIsotropicProjections(projIso: Float32Array): void {
    this.projIso = projIso;
    this.sceneDirty = true;
    this.render();
  }

  setIsotropicVisible(visible: boolean): void {
    if (this.isoVisible === visible) {
      return;
    }
    this.isoVisible = visible;
    this.sceneDirty = true;
    this.render();
  }

  setMorphFactor(alpha: number): void {
    const clamped = Math.max(0, Math.min(1, alpha));
    if (this.morph === clamped) {
      return;
    }
    this.morph = clamped;
    this.sceneDirty = true;
    this.render();
  }

  setPalette(palette: DisplayPalette): void {
    this.palette = { ...palette };
    this.sceneDirty = true;
    this.render();
  }

  setScalars(scalarsA: Float32Array, scalarsB: Float32Array): void {
    this.scalarsA = scalarsA;
    this.scalarsB = scalarsB;
    this.boundsA = computeScalarBounds(scalarsA, this.appearance.scale, this.appearance.colorBy);
    this.boundsB = computeScalarBounds(scalarsB, this.appearance.scale, this.appearance.colorBy);
    this.sceneDirty = true;
    this.render();
  }

  setAppearance(appearance: RenderAppearance): void {
    if (this.appearance.colormap !== appearance.colormap) {
      this.lutRgba = buildColormapLutRgba(appearance.colormap);
    }
    this.appearance = { ...appearance };
    this.boundsA = computeScalarBounds(this.scalarsA, appearance.scale, appearance.colorBy);
    this.boundsB = computeScalarBounds(this.scalarsB, appearance.scale, appearance.colorBy);
    this.sceneDirty = true;
    this.render();
  }

  private effectiveDpr(pointCount: number): number {
    if (pointCount > HIGH_DENSITY_THRESHOLD) {
      return HIGH_DENSITY_DPR;
    }
    return Math.max(1, Math.min(MAX_NORMAL_DPR, window.devicePixelRatio || 1));
  }

  private ensureRotated4d(): void {
    if (!this.useEmbedded4d) {
      return;
    }
    const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
    const needB = alphaB > MIN_VISIBLE_ALPHA && this.xyztB !== this.xyztA;
    if (this.basisDirtyA) {
      if (this.rotA.length !== this.xyztA.length) {
        this.rotA = new Float32Array(this.xyztA.length);
      }
      this.bounds4d = createEmptyBounds4D();
      projectXyztToBasis(this.xyztA, this.basisA, this.rotA, this.bounds4d);
      if (this.topoRep4dA.length >= STRIDE_XYZT) {
        if (this.rotTopoRepA.length !== this.topoRep4dA.length) {
          this.rotTopoRepA = new Float32Array(this.topoRep4dA.length);
        }
        projectXyztToBasis(this.topoRep4dA, this.basisA, this.rotTopoRepA, this.bounds4d);
      } else {
        this.rotTopoRepA = new Float32Array(0);
      }
      if (this.topoWire4dA.length >= STRIDE_XYZT) {
        if (this.rotTopoWireA.length !== this.topoWire4dA.length) {
          this.rotTopoWireA = new Float32Array(this.topoWire4dA.length);
        }
        projectXyztToBasis(this.topoWire4dA, this.basisA, this.rotTopoWireA, this.bounds4d);
      } else {
        this.rotTopoWireA = new Float32Array(0);
      }
      this.basisDirtyA = false;
      if (!needB && this.xyztB === this.xyztA && this.topoRep4dB === this.topoRep4dA && this.topoWire4dB === this.topoWire4dA) {
        this.rotB = this.rotA;
        this.rotTopoRepB = this.rotTopoRepA;
        this.rotTopoWireB = this.rotTopoWireA;
        this.basisDirtyB = false;
      }
    }
    if (needB && this.basisDirtyB) {
      if (this.rotB === this.rotA || this.rotB.length !== this.xyztB.length) {
        this.rotB = new Float32Array(this.xyztB.length);
      }
      projectXyztToBasis(this.xyztB, this.basisB, this.rotB, this.bounds4d);
      if (this.topoRep4dB.length >= STRIDE_XYZT) {
        if (this.rotTopoRepB === this.rotTopoRepA || this.rotTopoRepB.length !== this.topoRep4dB.length) {
          this.rotTopoRepB = new Float32Array(this.topoRep4dB.length);
        }
        projectXyztToBasis(this.topoRep4dB, this.basisB, this.rotTopoRepB, this.bounds4d);
      } else {
        this.rotTopoRepB = new Float32Array(0);
      }
      if (this.topoWire4dB.length >= STRIDE_XYZT) {
        if (this.rotTopoWireB === this.rotTopoWireA || this.rotTopoWireB.length !== this.topoWire4dB.length) {
          this.rotTopoWireB = new Float32Array(this.topoWire4dB.length);
        }
        projectXyztToBasis(this.topoWire4dB, this.basisB, this.rotTopoWireB, this.bounds4d);
      } else {
        this.rotTopoWireB = new Float32Array(0);
      }
      this.basisDirtyB = false;
    }
  }

  render(onlyViewIdx?: number): void {
    const pointsPerView = this.activePointCount();
    const dpr = this.effectiveDpr(pointsPerView);
    const isoFloatsPerView = this.isoVisible ? Math.floor(this.projIso.length / VIEW_COUNT) : 0;
    const isoPointsPerView = Math.floor(isoFloatsPerView / STRIDE_XY);

    if (this.sceneDirty && this.useEmbedded4d) {
      this.ensureRotated4d();
    }

    const [bgR, bgG, bgB] = hexToRgbBytes(this.palette.background);
    const bgU32 = packRgbaU32(bgR, bgG, bgB, 255);
    const axisU32 = compositeOverOpaqueU32(
      AXIS_RGB[0],
      AXIS_RGB[1],
      AXIS_RGB[2],
      AXIS_ALPHA,
      bgR,
      bgG,
      bgB,
    );
    const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
    const defaultSize = pointsPerView > HIGH_DENSITY_THRESHOLD ? 1 : POINT_SIZE_PX * dpr;
    const pointPx = Math.max(1, Math.round((this.appearance.pointSizePx / 2.6) * defaultSize));
    const baseAlpha = Math.max(0.02, Math.min(1, this.appearance.opacity));
    const useScalar = this.appearance.colorBy !== "solid";

    const vStart = onlyViewIdx ?? 0;
    const vEnd = onlyViewIdx !== undefined ? onlyViewIdx + 1 : VIEW_COUNT;

    for (let v = vStart; v < vEnd; v += 1) {
      const ctx = this.contexts[v];
      const canvas = this.canvases[v];
      if (!ctx || !canvas) {
        continue;
      }

      const rect = canvas.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        const targetW = Math.max(1, Math.round(rect.width * dpr));
        const targetH = Math.max(1, Math.round(rect.height * dpr));
        if (canvas.width !== targetW || canvas.height !== targetH) {
          canvas.width = targetW;
          canvas.height = targetH;
          this.sceneDirty = true;
        }
      }

      const w = canvas.width;
      const h = canvas.height;
      let img = this.cachedImages[v];
      let pix = this.cachedPix32[v];
      if (!img || !pix || img.width !== w || img.height !== h) {
        img = ctx.createImageData(w, h);
        pix = new Uint32Array(img.data.buffer);
        this.cachedImages[v] = img;
        this.cachedPix32[v] = pix;
        this.sceneDirty = true;
      }

      if (this.sceneDirty || this.dirtyViews[v]) {
        pix.fill(bgU32);
        const bakeAxes = (axX: number, axY: number): void => {
          // Bake 1px reference axes (clamped when panned) into pixel buffer before plotting points.
          if (axY >= 0 && axY < h) {
            const rowOff = axY * w;
            for (let px = 0; px < w; px += 1) {
              pix[rowOff + px] = axisU32;
            }
          }
          if (axX >= 0 && axX < w) {
            for (let py = 0; py < h; py += 1) {
              pix[py * w + axX] = axisU32;
            }
          }
        };

        if (pointsPerView === 0 && isoPointsPerView === 0) {
          bakeAxes(Math.floor(w / 2), Math.floor(h / 2));
        }

        if (pointsPerView > 0 || isoPointsPerView > 0) {
          const isEdgeView = v < 3;
          const mask = this.selectionMask;
          const hasMask = mask !== null && mask.length >= pointsPerView && pointsPerView > 0;
          const isolated = this.isolateSelection && hasMask;
          const [ax, ay] = VIEW_AXIS_INDICES[v];

          let maxExtent = 1e-6;
          let minY = Infinity;
          let maxY = -Infinity;
          let maxAbsX = 1e-6;

          if (this.useEmbedded4d && !isolated) {
            maxAbsX = this.bounds4d.maxAbs[ax];
            minY = this.bounds4d.minY[ay];
            maxY = this.bounds4d.maxY[ay];
            maxExtent = Math.max(maxAbsX, this.bounds4d.maxAbs[ay]);
          } else {
            const totalFloats = Math.min(this.projA.length, this.projB.length);
            const floatsPerView = Math.floor(totalFloats / VIEW_COUNT);
            const projOffset = v * floatsPerView;
            const accBounds = (buf: Float32Array, stride: number, base: number, count: number, fMask: Uint8Array | null): number => {
              let used = 0;
              for (let i = 0; i < count; i += 1) {
                if (fMask && fMask[i] !== 1) continue;
                const x = stride === STRIDE_XYZT ? buf[i * STRIDE_XYZT + ax] : buf[base + i * STRIDE_XY];
                const y = stride === STRIDE_XYZT ? buf[i * STRIDE_XYZT + ay] : buf[base + i * STRIDE_XY + 1];
                const axv = x < 0 ? -x : x;
                const ayv = y < 0 ? -y : y;
                if (axv > maxAbsX) maxAbsX = axv;
                if (y < minY) minY = y;
                if (y > maxY) maxY = y;
                if (axv > maxExtent) maxExtent = axv;
                if (ayv > maxExtent) maxExtent = ayv;
                used += 1;
              }
              return used;
            };
            if (this.useEmbedded4d) {
              const usedA = accBounds(this.rotA, STRIDE_XYZT, 0, pointsPerView, mask);
              if (alphaB > MIN_VISIBLE_ALPHA && this.rotB !== this.rotA) {
                accBounds(this.rotB, STRIDE_XYZT, 0, pointsPerView, mask);
              }
              if (usedA === 0) {
                maxAbsX = this.bounds4d.maxAbs[ax];
                minY = this.bounds4d.minY[ay];
                maxY = this.bounds4d.maxY[ay];
                maxExtent = Math.max(maxAbsX, this.bounds4d.maxAbs[ay]);
              }
            } else {
              const usedA = accBounds(this.projA, STRIDE_XY, projOffset, pointsPerView, isolated ? mask : null);
              accBounds(this.projB, STRIDE_XY, projOffset, pointsPerView, isolated ? mask : null);
              if (isolated && usedA === 0) {
                accBounds(this.projA, STRIDE_XY, projOffset, pointsPerView, null);
                accBounds(this.projB, STRIDE_XY, projOffset, pointsPerView, null);
              }
            }
          }

          if (this.isoVisible && isoPointsPerView > 0) {
            const isoBase = v * isoFloatsPerView;
            for (let i = 0; i < isoPointsPerView; i += 1) {
              const x = this.projIso[isoBase + i * STRIDE_XY];
              const y = this.projIso[isoBase + i * STRIDE_XY + 1];
              const axv = x < 0 ? -x : x;
              const ayv = y < 0 ? -y : y;
              if (axv > maxAbsX) maxAbsX = axv;
              if (y < minY) minY = y;
              if (y > maxY) maxY = y;
              if (axv > maxExtent) maxExtent = axv;
              if (ayv > maxExtent) maxExtent = ayv;
            }
          }

          const spanY = maxY - minY;
          const useEdgeAutoFrame = isEdgeView && Number.isFinite(spanY) && spanY > 1e-3;
          const baseScaleX = useEdgeAutoFrame
            ? ((w / 2) * PLOT_PADDING_RATIO) / maxAbsX
            : ((Math.min(w, h) / 2) * PLOT_PADDING_RATIO) / maxExtent;
          const baseScaleY = useEdgeAutoFrame
            ? ((h / 2) * PLOT_PADDING_RATIO) / (0.5 * spanY)
            : baseScaleX;
          const zoom = this.viewZoom[v];
          const scaleX = baseScaleX * zoom;
          const scaleY = baseScaleY * zoom;
          const cx = Math.round(w / 2 - this.axisPanMpc[ax] * scaleX);
          const cy = Math.round(h / 2 + this.axisPanMpc[ay] * scaleY);
          const yCenter = useEdgeAutoFrame ? 0.5 * (minY + maxY) : 0;
          this.viewTransforms[v] = { cx: cx + 0.5, cy: cy + 0.5, yCenter, scaleX, scaleY };
          bakeAxes(cx, cy);

          const stride = this.useEmbedded4d ? STRIDE_XYZT : STRIDE_XY;
          const dataOffsetX = this.useEmbedded4d ? ax : 0;
          const dataOffsetY = this.useEmbedded4d ? ay : 1;
          const projBase = this.useEmbedded4d
            ? 0
            : v * Math.floor(Math.min(this.projA.length, this.projB.length) / VIEW_COUNT);
          const bufA = this.useEmbedded4d ? this.rotA : this.projA;
          const bufB = this.useEmbedded4d ? this.rotB : this.projB;

          if (this.isoVisible && isoPointsPerView > 0) {
            const isoColorU32 = compositeOverOpaqueU32(
              ...hexToRgbBytes(ISOTROPIC_COLOR_HEX),
              ISOTROPIC_POINT_ALPHA,
              bgR,
              bgG,
              bgB,
            );
            this.rasterizePoints(
              pix,
              w,
              h,
              this.projIso,
              STRIDE_XY,
              v * isoFloatsPerView,
              0,
              1,
              isoPointsPerView,
              null,
              cx,
              cy,
              yCenter,
              scaleX,
              scaleY,
              pointPx,
              isoColorU32,
              null,
            );
          }

          const blendA = alphaA > MIN_VISIBLE_ALPHA && alphaB > MIN_VISIBLE_ALPHA;
          const additive = this.appearance.additive;
          const effAlphaA = baseAlpha * alphaA;
          const effAlphaB = baseAlpha * alphaB;
          const rgbaA =
            blendA || additive ? blendColorParts(this.palette.modelA, effAlphaA) : null;
          const solidA = compositeOverOpaqueU32(
            ...hexToRgbBytes(this.palette.modelA),
            effAlphaA,
            bgR,
            bgG,
            bgB,
          );
          const rgbaB =
            blendA || additive ? blendColorParts(this.palette.modelB, effAlphaB) : null;
          const solidB = compositeOverOpaqueU32(
            ...hexToRgbBytes(this.palette.modelB),
            effAlphaB,
            bgR,
            bgG,
            bgB,
          );
          const buildScalarCtx = (
            scalars: Float32Array,
            bounds: ScalarBounds,
            alpha: number,
          ): ScalarRasterContext | undefined => {
            if (!useScalar || scalars.length < pointsPerView) {
              return undefined;
            }
            const lutU32 = new Uint32Array(256);
            for (let k = 0; k < 256; k += 1) {
              const off = k * 4;
              lutU32[k] = compositeOverOpaqueU32(
                this.lutRgba[off],
                this.lutRgba[off + 1],
                this.lutRgba[off + 2],
                alpha,
                bgR,
                bgG,
                bgB,
              );
            }
            return {
              scalars,
              bounds,
              lutU32,
              lutRgba: this.lutRgba,
              missingU32: compositeOverOpaqueU32(
                MISSING_SCALAR_RGB[0],
                MISSING_SCALAR_RGB[1],
                MISSING_SCALAR_RGB[2],
                alpha * 0.45,
                bgR,
                bgG,
                bgB,
              ),
              alpha255: Math.round(Math.max(0, Math.min(1, alpha)) * 255),
              missingAlpha255: Math.round(Math.max(0, Math.min(1, alpha * 0.45)) * 255),
              directBlend: blendA && !additive,
              additive,
            };
          };
          const scalarCtxA = buildScalarCtx(this.scalarsA, this.boundsA, effAlphaA);
          const scalarCtxB = buildScalarCtx(this.scalarsB, this.boundsB, effAlphaB);
          const hasEpoch = this.epochMask !== null && this.epochMask.length >= pointsPerView;
          const epochMask = hasEpoch ? this.epochMask : null;
          let activeMask = isolated ? mask : epochMask;
          if (isolated && epochMask && mask) {
            const combined = new Uint8Array(pointsPerView);
            for (let i = 0; i < pointsPerView; i += 1) {
              if (mask[i] === 1 && epochMask[i] === 1) combined[i] = 1;
            }
            activeMask = combined;
          }
          const oobA = this.oobMaskA && this.oobMaskA.length >= pointsPerView ? this.oobMaskA : null;
          const oobB = this.oobMaskB && this.oobMaskB.length >= pointsPerView ? this.oobMaskB : null;
          const sampleStride =
            !isolated && this.displayCap > 0 && pointsPerView > this.displayCap
              ? Math.ceil(pointsPerView / this.displayCap)
              : 1;

          if (!isolated && epochMask && !this.isolateEpoch && pointsPerView > 0) {
            const dimA = effAlphaA * EPOCH_DIM_ALPHA_FACTOR;
            const dimB = effAlphaB * EPOCH_DIM_ALPHA_FACTOR;
            const drawDimSlot = (buf: Float32Array, dimAlpha: number, hexCol: string, oob: Uint8Array | null): void => {
              if (dimAlpha <= MIN_VISIBLE_ALPHA) return;
              const dimSolid = compositeOverOpaqueU32(...hexToRgbBytes(hexCol), dimAlpha, bgR, bgG, bgB);
              const dimRgba = blendA || additive ? blendColorParts(hexCol, dimAlpha) : null;
              const dimExclude = new Uint8Array(pointsPerView);
              for (let i = 0; i < pointsPerView; i += 1) {
                if (epochMask[i] === 1 || (oob && oob[i] === 1)) dimExclude[i] = 1;
              }
              this.rasterizePoints(
                pix,
                w,
                h,
                buf,
                stride,
                projBase,
                dataOffsetX,
                dataOffsetY,
                pointsPerView,
                null,
                cx,
                cy,
                yCenter,
                scaleX,
                scaleY,
                pointPx,
                dimSolid,
                dimRgba,
                additive,
                undefined,
                sampleStride,
                dimExclude,
              );
            };
            if (alphaA > MIN_VISIBLE_ALPHA) drawDimSlot(bufA, dimA, this.palette.modelA, oobA);
            if (alphaB > MIN_VISIBLE_ALPHA) drawDimSlot(bufB, dimB, this.palette.modelB, oobB);
          }

          if (alphaA > MIN_VISIBLE_ALPHA && pointsPerView > 0) {
            this.rasterizePoints(
              pix,
              w,
              h,
              bufA,
              stride,
              projBase,
              dataOffsetX,
              dataOffsetY,
              pointsPerView,
              activeMask,
              cx,
              cy,
              yCenter,
              scaleX,
              scaleY,
              pointPx,
              solidA,
              rgbaA,
              additive,
              scalarCtxA,
              sampleStride,
              oobA,
            );
          }
          if (alphaB > MIN_VISIBLE_ALPHA && pointsPerView > 0) {
            this.rasterizePoints(
              pix,
              w,
              h,
              bufB,
              stride,
              projBase,
              dataOffsetX,
              dataOffsetY,
              pointsPerView,
              activeMask,
              cx,
              cy,
              yCenter,
              scaleX,
              scaleY,
              pointPx,
              solidB,
              rgbaB,
              additive,
              scalarCtxB,
              sampleStride,
              oobB,
            );
          }

          if (!isolated && this.useEmbedded4d) {
            const rasterizeTopoReplicas = (
              repBuf: Float32Array,
              slotAlpha: number,
              hexCol: string,
            ): void => {
              const repCount = Math.floor(repBuf.length / STRIDE_XYZT);
              if (repCount <= 0 || slotAlpha <= MIN_VISIBLE_ALPHA) return;
              const eff = slotAlpha * TOPOLOGY_REPLICA_ALPHA_FACTOR;
              const repSolid = compositeOverOpaqueU32(...hexToRgbBytes(hexCol), eff, bgR, bgG, bgB);
              const repRgba = blendA || additive ? blendColorParts(hexCol, eff) : null;
              this.rasterizePoints(
                pix,
                w,
                h,
                repBuf,
                STRIDE_XYZT,
                0,
                dataOffsetX,
                dataOffsetY,
                repCount,
                null,
                cx,
                cy,
                yCenter,
                scaleX,
                scaleY,
                Math.max(1, pointPx - 1),
                repSolid,
                repRgba,
                additive,
              );
            };
            if (alphaA > MIN_VISIBLE_ALPHA) rasterizeTopoReplicas(this.rotTopoRepA, baseAlpha * alphaA, this.palette.modelA);
            if (alphaB > MIN_VISIBLE_ALPHA) rasterizeTopoReplicas(this.rotTopoRepB, baseAlpha * alphaB, this.palette.modelB);
          }

          if (!isolated) {
            const drawOobPoints = (
              buf: Float32Array,
              oob: Uint8Array | null,
              slotAlpha: number,
            ): void => {
              if (!oob || slotAlpha <= MIN_VISIBLE_ALPHA || pointsPerView <= 0) return;
              const effAlpha = OOB_POINT_ALPHA * slotAlpha;
              const oobColor = compositeOverOpaqueU32(
                ...hexToRgbBytes(OOB_WARNING_HEX),
                effAlpha,
                bgR,
                bgG,
                bgB,
              );
              const oobRgba = blendA ? blendColorParts(OOB_WARNING_HEX, effAlpha) : null;
              this.rasterizePoints(
                pix,
                w,
                h,
                buf,
                stride,
                projBase,
                dataOffsetX,
                dataOffsetY,
                pointsPerView,
                oob,
                cx,
                cy,
                yCenter,
                scaleX,
                scaleY,
                pointPx + 1,
                oobColor,
                oobRgba,
              );
            };
            drawOobPoints(bufA, oobA, alphaA);
            drawOobPoints(bufB, oobB, alphaB);
          }

          if (!isolated && hasMask && mask) {
            const hiPx = pointPx + SELECTED_POINT_SIZE_BONUS_PX;
            const hiColor = compositeOverOpaqueU32(
              ...hexToRgbBytes(this.palette.hypercube),
              SELECTION_POINT_ALPHA,
              bgR,
              bgG,
              bgB,
            );
            if (alphaA > MIN_VISIBLE_ALPHA) {
              this.rasterizePoints(
                pix,
                w,
                h,
                bufA,
                stride,
                projBase,
                dataOffsetX,
                dataOffsetY,
                pointsPerView,
                mask,
                cx,
                cy,
                yCenter,
                scaleX,
                scaleY,
                hiPx,
                hiColor,
                null,
              );
            }
            if (alphaB > MIN_VISIBLE_ALPHA) {
              this.rasterizePoints(
                pix,
                w,
                h,
                bufB,
                stride,
                projBase,
                dataOffsetX,
                dataOffsetY,
                pointsPerView,
                mask,
                cx,
                cy,
                yCenter,
                scaleX,
                scaleY,
                hiPx,
                hiColor,
                null,
              );
            }
          }
        }
      }

      ctx.putImageData(img, 0, 0);

      // Draw lightweight vector overlays (geodesic ruler, Earth marker, zoom localizer, rubber-band).
      const tf = this.viewTransforms[v];
      if (tf && !this.isolateSelection) {
        this.drawHorizonOverlay(ctx, v, w, h, tf, alphaA, alphaB, dpr);
        this.drawTopologyWireframeOverlay(ctx, v, tf, alphaA, alphaB, dpr);
      }
      if (tf && this.earthVisible) {
        this.drawEarthOverlay(ctx, v, alphaB > alphaA, tf, dpr);
      }
      if (tf && this.localizeZoom) {
        this.drawLocalizeZoomOverlay(ctx, v, w, h, tf, dpr);
      }
      const [idxA, idxB] = this.rulerIndices;
      if (tf && (idxA !== null || idxB !== null) && pointsPerView > 0) {
        this.drawRulerOverlay(ctx, v, pointsPerView, idxA, idxB, alphaB > alphaA, tf, dpr);
      }

      if (this.selectingViewIdx === v) {
        const x0 = Math.min(this.selStartX, this.selCurrX);
        const y0 = Math.min(this.selStartY, this.selCurrY);
        const rw = Math.abs(this.selCurrX - this.selStartX);
        const rh = Math.abs(this.selCurrY - this.selStartY);
        const [hr, hg, hb] = hexToRgbBytes(this.palette.hypercube);
        ctx.fillStyle = `rgba(${hr}, ${hg}, ${hb}, ${SELECTION_FILL_ALPHA})`;
        ctx.strokeStyle = `rgba(${hr}, ${hg}, ${hb}, ${SELECTION_STROKE_ALPHA})`;
        ctx.lineWidth = Math.max(1, dpr);
        ctx.fillRect(x0, y0, rw, rh);
        ctx.strokeRect(x0, y0, rw, rh);
      }
      this.dirtyViews[v] = false;
    }

    if (onlyViewIdx === undefined) {
      this.sceneDirty = false;
    }
  }

  private rasterizePoints(
    pix: Uint32Array,
    w: number,
    h: number,
    buf: Float32Array,
    stride: number,
    base: number,
    ax: number,
    ay: number,
    count: number,
    mask: Uint8Array | null,
    cx: number,
    cy: number,
    yCenter: number,
    scaleX: number,
    scaleY: number,
    pointPx: number,
    solidU32: number,
    blendRgba: [number, number, number, number] | null,
    additive = false,
    scalarCtx?: ScalarRasterContext,
    sampleStride = 1,
    excludeMask: Uint8Array | null = null,
  ): void {
    const blendMode = blendRgba !== null;
    const br = blendRgba ? blendRgba[0] : 0;
    const bg = blendRgba ? blendRgba[1] : 0;
    const bb = blendRgba ? blendRgba[2] : 0;
    const ba = blendRgba ? blendRgba[3] : 255;

    const resolvePixelColor = (dst: number, objIdx: number): number => {
      if (scalarCtx) {
        const t = normalizeScalarToT(scalarCtx.scalars[objIdx], scalarCtx.bounds);
        if (t === null) {
          if (scalarCtx.additive) {
            return addOverExistingU32(
              dst,
              MISSING_SCALAR_RGB[0],
              MISSING_SCALAR_RGB[1],
              MISSING_SCALAR_RGB[2],
              scalarCtx.missingAlpha255,
            );
          }
          if (scalarCtx.directBlend) {
            return blendOverExistingU32(
              dst,
              MISSING_SCALAR_RGB[0],
              MISSING_SCALAR_RGB[1],
              MISSING_SCALAR_RGB[2],
              scalarCtx.missingAlpha255,
            );
          }
          return scalarCtx.missingU32;
        }
        const bin = Math.max(0, Math.min(255, Math.round(t * 255)));
        if (scalarCtx.additive || scalarCtx.directBlend) {
          const off = bin * 4;
          const r = scalarCtx.lutRgba[off];
          const g = scalarCtx.lutRgba[off + 1];
          const b = scalarCtx.lutRgba[off + 2];
          return scalarCtx.additive
            ? addOverExistingU32(dst, r, g, b, scalarCtx.alpha255)
            : blendOverExistingU32(dst, r, g, b, scalarCtx.alpha255);
        }
        return scalarCtx.lutU32[bin];
      }
      if (additive && blendMode) {
        return addOverExistingU32(dst, br, bg, bb, ba);
      }
      return blendMode ? blendOverExistingU32(dst, br, bg, bb, ba) : solidU32;
    };

    const step = Math.max(1, sampleStride);
    if (pointPx <= 1) {
      for (let i = 0; i < count; i += step) {
        if (mask && mask[i] !== 1) continue;
        if (excludeMask && excludeMask[i] === 1) continue;
        const off = base + i * stride;
        const sx = (cx + buf[off + ax] * scaleX) | 0;
        const sy = (cy - (buf[off + ay] - yCenter) * scaleY) | 0;
        if (sx < 0 || sx >= w || sy < 0 || sy >= h) continue;
        const pIdx = sy * w + sx;
        pix[pIdx] = resolvePixelColor(pix[pIdx], i);
      }
      return;
    }

    const half = pointPx >> 1;
    for (let i = 0; i < count; i += step) {
      if (mask && mask[i] !== 1) continue;
      if (excludeMask && excludeMask[i] === 1) continue;
      const off = base + i * stride;
      const sx0 = ((cx + buf[off + ax] * scaleX) | 0) - half;
      const sy0 = ((cy - (buf[off + ay] - yCenter) * scaleY) | 0) - half;
      for (let dy = 0; dy < pointPx; dy += 1) {
        const py = sy0 + dy;
        if (py < 0 || py >= h) continue;
        const row = py * w;
        for (let dx = 0; dx < pointPx; dx += 1) {
          const px = sx0 + dx;
          if (px < 0 || px >= w) continue;
          const pIdx = row + px;
          pix[pIdx] = resolvePixelColor(pix[pIdx], i);
        }
      }
    }
  }

  private drawRulerOverlay(
    ctx: CanvasRenderingContext2D,
    viewIdx: number,
    pointsPerView: number,
    idxA: number | null,
    idxB: number | null,
    useB: boolean,
    tf: ViewTransform,
    dpr: number,
  ): void {
    const projectPoint = (index: number | null): [number, number] | null => {
      if (index === null || index < 0 || index >= pointsPerView) {
        return null;
      }
      const [vx, vy] = this.readViewPoint(useB, viewIdx, index);
      return [tf.cx + vx * tf.scaleX, tf.cy - (vy - tf.yCenter) * tf.scaleY];
    };
    const p1 = projectPoint(idxA);
    const p2 = projectPoint(idxB);
    ctx.save();
    ctx.strokeStyle = RULER_COLOR;
    ctx.fillStyle = RULER_COLOR;
    ctx.lineWidth = Math.max(1.5, 1.5 * dpr);
    if (p1 && p2) {
      ctx.setLineDash([4 * dpr, 3 * dpr]);
      ctx.beginPath();
      ctx.moveTo(p1[0], p1[1]);
      ctx.lineTo(p2[0], p2[1]);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    const radius = RULER_RING_RADIUS_PX * dpr;
    for (const pt of [p1, p2]) {
      if (!pt) continue;
      ctx.beginPath();
      ctx.arc(pt[0], pt[1], radius, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.restore();
  }

  private drawHorizonOverlay(
    ctx: CanvasRenderingContext2D,
    viewIdx: number,
    _w: number,
    h: number,
    tf: ViewTransform,
    alphaA: number,
    alphaB: number,
    dpr: number,
  ): void {
    const drawForSlot = (radius: number, mask: Uint8Array | null, slotAlpha: number): void => {
      if (!mask || radius <= 0 || slotAlpha <= MIN_VISIBLE_ALPHA) return;
      ctx.save();
      ctx.strokeStyle = OOB_WARNING_HEX;
      ctx.globalAlpha = OOB_HORIZON_ALPHA * slotAlpha;
      ctx.lineWidth = Math.max(1, dpr);
      ctx.setLineDash([4 * dpr, 3 * dpr]);
      ctx.beginPath();
      if (viewIdx >= 3) {
        ctx.ellipse(
          tf.cx,
          tf.cy - (0 - tf.yCenter) * tf.scaleY,
          radius * tf.scaleX,
          radius * tf.scaleY,
          0,
          0,
          Math.PI * 2,
        );
      } else {
        const xL = tf.cx - radius * tf.scaleX;
        const xR = tf.cx + radius * tf.scaleX;
        ctx.moveTo(xL, 0);
        ctx.lineTo(xL, h);
        ctx.moveTo(xR, 0);
        ctx.lineTo(xR, h);
      }
      ctx.stroke();
      ctx.restore();
    };
    drawForSlot(this.oobRadiusA, this.oobMaskA, alphaA);
    drawForSlot(this.oobRadiusB, this.oobMaskB, alphaB);
  }

  private drawEarthOverlay(
    ctx: CanvasRenderingContext2D,
    viewIdx: number,
    useB: boolean,
    tf: ViewTransform,
    dpr: number,
  ): void {
    const [ax, ay] = VIEW_AXIS_INDICES[viewIdx];
    const earth = useB ? this.earthProjB : this.earthProjA;
    const sx = tf.cx + earth[ax] * tf.scaleX;
    const sy = tf.cy - (earth[ay] - tf.yCenter) * tf.scaleY;
    const arm = 7 * dpr;
    const r = 4 * dpr;
    ctx.save();
    ctx.strokeStyle = EARTH_MARKER_COLOR;
    ctx.lineWidth = Math.max(1.25, 1.25 * dpr);
    ctx.beginPath();
    ctx.arc(sx, sy, r, 0, Math.PI * 2);
    ctx.moveTo(sx - arm, sy);
    ctx.lineTo(sx + arm, sy);
    ctx.moveTo(sx, sy - arm);
    ctx.lineTo(sx, sy + arm);
    ctx.stroke();
    ctx.restore();
  }

  private drawTopologyWireframeOverlay(
    ctx: CanvasRenderingContext2D,
    viewIdx: number,
    tf: ViewTransform,
    alphaA: number,
    alphaB: number,
    dpr: number,
  ): void {
    if (!this.useEmbedded4d) return;
    const [ax, ay] = VIEW_AXIS_INDICES[viewIdx];
    const drawWire = (buf: Float32Array, slotAlpha: number): void => {
      const nVerts = Math.floor(buf.length / STRIDE_XYZT);
      if (nVerts < 2 || slotAlpha <= MIN_VISIBLE_ALPHA) return;
      ctx.save();
      ctx.strokeStyle = TOPOLOGY_FRAME_HEX;
      ctx.globalAlpha = TOPOLOGY_FRAME_ALPHA * slotAlpha;
      ctx.lineWidth = Math.max(1, dpr);
      ctx.beginPath();
      for (let i = 0; i + 1 < nVerts; i += 2) {
        const b0 = i * STRIDE_XYZT;
        const b1 = (i + 1) * STRIDE_XYZT;
        ctx.moveTo(tf.cx + buf[b0 + ax] * tf.scaleX, tf.cy - (buf[b0 + ay] - tf.yCenter) * tf.scaleY);
        ctx.lineTo(tf.cx + buf[b1 + ax] * tf.scaleX, tf.cy - (buf[b1 + ay] - tf.yCenter) * tf.scaleY);
      }
      ctx.stroke();
      ctx.restore();
    };
    drawWire(this.rotTopoWireA, alphaA);
    drawWire(this.rotTopoWireB, alphaB);
  }

  private drawLocalizeZoomOverlay(
    ctx: CanvasRenderingContext2D,
    viewIdx: number,
    w: number,
    h: number,
    tf: ViewTransform,
    dpr: number,
  ): void {
    const srcIdx = this.activeViewIdx;
    if (srcIdx === null) {
      return;
    }
    const zoomedOrPanned =
      this.viewZoom[srcIdx] > 1.02 ||
      Math.hypot(this.axisPanMpc[0], this.axisPanMpc[1], this.axisPanMpc[2], this.axisPanMpc[3]) >
        1e-3;
    if (!zoomedOrPanned) {
      return;
    }
    if (viewIdx === srcIdx) {
      ctx.save();
      ctx.strokeStyle = LOCALIZE_ZOOM_COLOR;
      ctx.lineWidth = Math.max(1.5, 1.5 * dpr);
      const pad = Math.ceil(ctx.lineWidth * 0.5);
      ctx.strokeRect(pad, pad, Math.max(1, w - pad * 2), Math.max(1, h - pad * 2));
      ctx.restore();
      return;
    }
    const tfU = this.viewTransforms[srcIdx];
    const canvasU = this.canvases[srcIdx];
    if (!tfU || !canvasU) {
      return;
    }
    const [uAx, uAy] = VIEW_AXIS_INDICES[srcIdx];
    const [vAx, vAy] = VIEW_AXIS_INDICES[viewIdx];
    const sharesX = vAx === uAx || vAx === uAy;
    const sharesY = vAy === uAx || vAy === uAy;
    if (!sharesX && !sharesY) {
      return;
    }

    const uMinX = (0 - tfU.cx) / tfU.scaleX;
    const uMaxX = (canvasU.width - tfU.cx) / tfU.scaleX;
    const uMinY = tfU.yCenter + (tfU.cy - canvasU.height) / tfU.scaleY;
    const uMaxY = tfU.yCenter + tfU.cy / tfU.scaleY;

    const uBoundsForAxis = (axisIdx: number): [number, number] | null => {
      if (axisIdx === uAx) return [Math.min(uMinX, uMaxX), Math.max(uMinX, uMaxX)];
      if (axisIdx === uAy) return [Math.min(uMinY, uMaxY), Math.max(uMinY, uMaxY)];
      return null;
    };

    ctx.save();
    ctx.strokeStyle = LOCALIZE_ZOOM_COLOR;
    ctx.fillStyle = "rgba(56, 189, 248, 0.08)";
    ctx.lineWidth = Math.max(1, dpr);
    ctx.setLineDash([4 * dpr, 3 * dpr]);

    const xPair = uBoundsForAxis(vAx);
    if (xPair) {
      const px0 = Math.max(2, Math.min(w - 2, tf.cx + xPair[0] * tf.scaleX));
      const px1 = Math.max(2, Math.min(w - 2, tf.cx + xPair[1] * tf.scaleX));
      const rx = Math.min(px0, px1);
      const rw = Math.max(1, Math.abs(px1 - px0));
      ctx.fillRect(rx, 0, rw, h);
      ctx.beginPath();
      ctx.moveTo(px0, 0);
      ctx.lineTo(px0, h);
      ctx.moveTo(px1, 0);
      ctx.lineTo(px1, h);
      ctx.stroke();
    }

    const yPair = uBoundsForAxis(vAy);
    if (yPair) {
      const py0 = Math.max(2, Math.min(h - 2, tf.cy - (yPair[1] - tf.yCenter) * tf.scaleY));
      const py1 = Math.max(2, Math.min(h - 2, tf.cy - (yPair[0] - tf.yCenter) * tf.scaleY));
      const ry = Math.min(py0, py1);
      const rh = Math.max(1, Math.abs(py1 - py0));
      ctx.fillRect(0, ry, w, rh);
      ctx.beginPath();
      ctx.moveTo(0, py0);
      ctx.lineTo(w, py0);
      ctx.moveTo(0, py1);
      ctx.lineTo(w, py1);
      ctx.stroke();
    }

    if (xPair && yPair) {
      const cxMid = tf.cx + 0.5 * (xPair[0] + xPair[1]) * tf.scaleX;
      const cyMid = tf.cy - (0.5 * (yPair[0] + yPair[1]) - tf.yCenter) * tf.scaleY;
      ctx.setLineDash([]);
      const arm = 5 * dpr;
      ctx.beginPath();
      ctx.moveTo(cxMid - arm, cyMid);
      ctx.lineTo(cxMid + arm, cyMid);
      ctx.moveTo(cxMid, cyMid - arm);
      ctx.lineTo(cxMid, cyMid + arm);
      ctx.stroke();
    }
    ctx.restore();
  }
}
