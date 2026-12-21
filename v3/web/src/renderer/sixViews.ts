/**
 * Renderer for the six historical orthogonal 2D projections (`Edge 1–3`, `Front 1–3`)
 * arranged in a synchronized 3×2 grid.
 *
 * All projection math is computed in Rust/WASM via `uv_core::geometry::ProjectionBasis`.
 * Dragging on any panel rotates the observer frame `(α, δ)` — or roll `β` while holding Shift —
 * respecting axis locks synchronized with the UI sliders.
 */

import { t } from "../i18n.js";
import {
  DEFAULT_DISPLAY_PALETTE,
  computeCrossfadeAlphas,
  hexToRgbaCss,
  type DisplayPalette,
} from "./index.js";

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
const CANVAS_WIDTH_PX = 360;
const CANVAS_HEIGHT_PX = 280;
const PLOT_PADDING_RATIO = 0.88;
const POINT_SIZE_PX = 2;
const MAX_DEVICE_PIXEL_RATIO = 3;
const DRAG_SENSITIVITY_DEG_PER_PX = 0.45;
const AXIS_COLOR = "rgba(147, 161, 190, 0.25)";
const SELECTED_POINT_SIZE_BONUS_PX = 1;
const BASE_POINT_ALPHA = 0.85;
const SELECTION_POINT_ALPHA = 0.96;
const SELECTION_FILL_ALPHA = 0.16;
const SELECTION_STROKE_ALPHA = 0.9;
const MIN_VISIBLE_ALPHA = 0.005;
const ISOTROPIC_POINT_COLOR = "rgba(74, 245, 155, 0.72)";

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

export interface FrameDeltaDeg {
  dRaDeg: number;
  dDecDeg: number;
  dBetaDeg: number;
  rawDxDeg?: number;
  rawDyDeg?: number;
}

/**
 * Renders 6 contiguous `[x, y, ...]` projection blocks per model onto a 3×2 canvas grid.
 */
export class SixViewsGridRenderer {
  private readonly canvases: HTMLCanvasElement[] = [];
  private readonly contexts: (CanvasRenderingContext2D | null)[] = [];
  private readonly viewTransforms: (ViewTransform | null)[] = [];
  private projA: Float32Array = new Float32Array(0);
  private projB: Float32Array = new Float32Array(0);
  private projIso: Float32Array = new Float32Array(0);
  private isoVisible = false;
  private selectionMask: Uint8Array | null = null;
  private isolateSelection = false;
  private selectMode = false;
  private morph = 0;
  private palette: DisplayPalette = { ...DEFAULT_DISPLAY_PALETTE };
  private dragging = false;
  private selectingViewIdx: number | null = null;
  private selStartX = 0;
  private selStartY = 0;
  private selCurrX = 0;
  private selCurrY = 0;
  private lastX = 0;
  private lastY = 0;
  private onDragDelta: ((delta: FrameDeltaDeg) => void) | null = null;
  private onBoxSelected: ((box: AxisBoxSelection) => void) | null = null;
  private resizeObserver: ResizeObserver | null = null;

  mount(
    root: HTMLElement,
    onDragDelta: (delta: FrameDeltaDeg) => void,
    onBoxSelected?: (box: AxisBoxSelection) => void,
  ): void {
    this.onDragDelta = onDragDelta;
    this.onBoxSelected = onBoxSelected ?? null;
    root.innerHTML = "";
    this.canvases.length = 0;
    this.contexts.length = 0;
    this.viewTransforms.length = 0;

    for (let i = 0; i < VIEW_COUNT; i += 1) {
      const card = document.createElement("figure");
      card.className = "six-view-card";

      const caption = document.createElement("figcaption");
      caption.textContent = t(SIX_VIEW_KEYS[i]);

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
          this.render();
          return;
        }
        this.dragging = true;
        this.lastX = e.clientX;
        this.lastY = e.clientY;
        canvas.setPointerCapture(e.pointerId);
      });
      canvas.addEventListener("pointermove", (e) => {
        if (this.selectingViewIdx === i) {
          const rect = canvas.getBoundingClientRect();
          this.selCurrX = ((e.clientX - rect.left) / Math.max(1, rect.width)) * canvas.width;
          this.selCurrY = ((e.clientY - rect.top) / Math.max(1, rect.height)) * canvas.height;
          this.render();
          return;
        }
        if (!this.dragging || !this.onDragDelta) {
          return;
        }
        const dx = e.clientX - this.lastX;
        const dy = e.clientY - this.lastY;
        this.lastX = e.clientX;
        this.lastY = e.clientY;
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
      const finishPointer = (): void => {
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
          this.render();
        }
        this.dragging = false;
      };
      canvas.addEventListener("pointerup", finishPointer);
      canvas.addEventListener("pointercancel", finishPointer);

      card.append(caption, canvas);
      root.append(card);
      this.canvases.push(canvas);
      this.contexts.push(canvas.getContext("2d"));
      this.viewTransforms.push(null);
    }

    this.resizeObserver?.disconnect();
    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => {
        this.render();
      });
      this.resizeObserver.observe(root);
    }

    this.render();
  }

  setSelectMode(enabled: boolean): void {
    this.selectMode = enabled;
    for (const c of this.canvases) {
      c.style.cursor = enabled ? "crosshair" : "grab";
    }
  }

  setSelectionMask(mask: Uint8Array | null): void {
    this.selectionMask = mask;
    this.render();
  }

  setIsolateSelection(isolated: boolean): void {
    this.isolateSelection = isolated;
    this.render();
  }

  setProjections(projA: Float32Array, projB: Float32Array): void {
    this.projA = projA;
    this.projB = projB;
    this.render();
  }

  setIsotropicProjections(projIso: Float32Array): void {
    this.projIso = projIso;
    this.render();
  }

  setIsotropicVisible(visible: boolean): void {
    this.isoVisible = visible;
    this.render();
  }

  setMorphFactor(alpha: number): void {
    this.morph = Math.max(0, Math.min(1, alpha));
    this.render();
  }

  setPalette(palette: DisplayPalette): void {
    this.palette = { ...palette };
    this.render();
  }

  render(): void {
    const totalFloats = Math.min(this.projA.length, this.projB.length);
    const floatsPerView = Math.floor(totalFloats / VIEW_COUNT);
    const pointsPerView = Math.floor(floatsPerView / STRIDE_XY);
    const isoFloatsPerView = this.isoVisible ? Math.floor(this.projIso.length / VIEW_COUNT) : 0;
    const isoPointsPerView = Math.floor(isoFloatsPerView / STRIDE_XY);

    const dpr = Math.max(1, Math.min(MAX_DEVICE_PIXEL_RATIO, window.devicePixelRatio || 1));

    for (let v = 0; v < VIEW_COUNT; v += 1) {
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
        }
      }

      const w = canvas.width;
      const h = canvas.height;
      ctx.fillStyle = this.palette.background;
      ctx.fillRect(0, 0, w, h);

      // Draw centered axes aligned to physical pixels.
      const cx = Math.floor(w / 2) + 0.5;
      const cy = Math.floor(h / 2) + 0.5;
      ctx.strokeStyle = AXIS_COLOR;
      ctx.lineWidth = Math.max(1, dpr);
      ctx.beginPath();
      ctx.moveTo(0, cy);
      ctx.lineTo(w, cy);
      ctx.moveTo(cx, 0);
      ctx.lineTo(cx, h);
      ctx.stroke();

      if (pointsPerView <= 0 && isoPointsPerView <= 0) {
        continue;
      }

      const offset = v * floatsPerView;
      const isoOffset = v * isoFloatsPerView;
      const isEdgeView = v < 3;
      const mask = this.selectionMask;
      const hasMask = mask !== null && mask.length >= pointsPerView && pointsPerView > 0;
      const isolated = this.isolateSelection && hasMask;

      let maxExtent = 1e-6;
      let minY = Infinity;
      let maxY = -Infinity;
      let maxAbsX = 1e-6;
      const accumulateBounds = (
        buf: Float32Array,
        base: number,
        count: number,
        filterMask: Uint8Array | null,
      ): number => {
        let used = 0;
        for (let i = 0; i < count; i += 1) {
          if (filterMask && filterMask[i] !== 1) {
            continue;
          }
          const idx = base + i * STRIDE_XY;
          const x = buf[idx];
          const y = buf[idx + 1];
          if (Math.abs(x) > maxAbsX) maxAbsX = Math.abs(x);
          if (y < minY) minY = y;
          if (y > maxY) maxY = y;
          const abs = Math.max(Math.abs(x), Math.abs(y));
          if (abs > maxExtent) maxExtent = abs;
          used += 1;
        }
        return used;
      };
      const usedA = accumulateBounds(this.projA, offset, pointsPerView, isolated ? mask : null);
      accumulateBounds(this.projB, offset, pointsPerView, isolated ? mask : null);
      if (isolated && usedA === 0) {
        accumulateBounds(this.projA, offset, pointsPerView, null);
        accumulateBounds(this.projB, offset, pointsPerView, null);
      }
      if (this.isoVisible && isoPointsPerView > 0) {
        accumulateBounds(this.projIso, isoOffset, isoPointsPerView, null);
      }

      // On Edge views (P/Q/R, T), auto-frame vertically around the curved sheet midpoint
      // so realistic small curvatures (|Ω_k| ≈ 0.05) stay clearly visible instead of
      // collapsing to the top/bottom edge around t = ±R₀.
      const spanY = maxY - minY;
      const useEdgeAutoFrame = isEdgeView && Number.isFinite(spanY) && spanY > 1e-3;
      const scaleX = useEdgeAutoFrame
        ? ((w / 2) * PLOT_PADDING_RATIO) / maxAbsX
        : ((Math.min(w, h) / 2) * PLOT_PADDING_RATIO) / maxExtent;
      const scaleY = useEdgeAutoFrame
        ? ((h / 2) * PLOT_PADDING_RATIO) / (0.5 * spanY)
        : scaleX;
      const yCenter = useEdgeAutoFrame ? 0.5 * (minY + maxY) : 0;
      const pointPx = Math.max(1, Math.round(POINT_SIZE_PX * dpr));
      this.viewTransforms[v] = { cx, cy, yCenter, scaleX, scaleY };

      if (this.isoVisible && isoPointsPerView > 0) {
        this.plotBlock(
          ctx,
          this.projIso,
          isoOffset,
          isoPointsPerView,
          cx,
          cy,
          yCenter,
          scaleX,
          scaleY,
          pointPx,
          ISOTROPIC_POINT_COLOR,
        );
      }

      const { alphaA, alphaB } = computeCrossfadeAlphas(this.morph);
      if (isolated && mask) {
        if (alphaA > MIN_VISIBLE_ALPHA) {
          ctx.fillStyle = hexToRgbaCss(this.palette.modelA, BASE_POINT_ALPHA * alphaA);
          this.plotMaskedBlock(
            ctx,
            this.projA,
            offset,
            pointsPerView,
            mask,
            cx,
            cy,
            yCenter,
            scaleX,
            scaleY,
            pointPx,
          );
        }
        if (alphaB > MIN_VISIBLE_ALPHA) {
          ctx.fillStyle = hexToRgbaCss(this.palette.modelB, BASE_POINT_ALPHA * alphaB);
          this.plotMaskedBlock(
            ctx,
            this.projB,
            offset,
            pointsPerView,
            mask,
            cx,
            cy,
            yCenter,
            scaleX,
            scaleY,
            pointPx,
          );
        }
      } else {
        if (alphaA > MIN_VISIBLE_ALPHA && pointsPerView > 0) {
          this.plotBlock(
            ctx,
            this.projA,
            offset,
            pointsPerView,
            cx,
            cy,
            yCenter,
            scaleX,
            scaleY,
            pointPx,
            hexToRgbaCss(this.palette.modelA, BASE_POINT_ALPHA * alphaA),
          );
        }
        if (alphaB > MIN_VISIBLE_ALPHA && pointsPerView > 0) {
          this.plotBlock(
            ctx,
            this.projB,
            offset,
            pointsPerView,
            cx,
            cy,
            yCenter,
            scaleX,
            scaleY,
            pointPx,
            hexToRgbaCss(this.palette.modelB, BASE_POINT_ALPHA * alphaB),
          );
        }

        // Highlight objects inside the active 4D hypercube across ALL 6 views simultaneously.
        if (hasMask && mask) {
          const hiPx = pointPx + SELECTED_POINT_SIZE_BONUS_PX;
          ctx.fillStyle = hexToRgbaCss(this.palette.hypercube, SELECTION_POINT_ALPHA);
          if (alphaA > MIN_VISIBLE_ALPHA) {
            this.plotMaskedBlock(
              ctx,
              this.projA,
              offset,
              pointsPerView,
              mask,
              cx,
              cy,
              yCenter,
              scaleX,
              scaleY,
              hiPx,
            );
          }
          if (alphaB > MIN_VISIBLE_ALPHA) {
            this.plotMaskedBlock(
              ctx,
              this.projB,
              offset,
              pointsPerView,
              mask,
              cx,
              cy,
              yCenter,
              scaleX,
              scaleY,
              hiPx,
            );
          }
        }
      }

      // Draw interactive selection box preview while dragging.
      if (this.selectingViewIdx === v) {
        const x0 = Math.min(this.selStartX, this.selCurrX);
        const y0 = Math.min(this.selStartY, this.selCurrY);
        const rw = Math.abs(this.selCurrX - this.selStartX);
        const rh = Math.abs(this.selCurrY - this.selStartY);
        ctx.fillStyle = hexToRgbaCss(this.palette.hypercube, SELECTION_FILL_ALPHA);
        ctx.strokeStyle = hexToRgbaCss(this.palette.hypercube, SELECTION_STROKE_ALPHA);
        ctx.lineWidth = Math.max(1, dpr);
        ctx.fillRect(x0, y0, rw, rh);
        ctx.strokeRect(x0, y0, rw, rh);
      }
    }
  }

  private plotBlock(
    ctx: CanvasRenderingContext2D,
    buffer: Float32Array,
    offset: number,
    count: number,
    cx: number,
    cy: number,
    yCenter: number,
    scaleX: number,
    scaleY: number,
    pointPx: number,
    color: string,
  ): void {
    ctx.fillStyle = color;
    for (let i = 0; i < count; i += 1) {
      const idx = offset + i * STRIDE_XY;
      const sx = cx + buffer[idx] * scaleX;
      const sy = cy - (buffer[idx + 1] - yCenter) * scaleY;
      ctx.fillRect(sx, sy, pointPx, pointPx);
    }
  }

  private plotMaskedBlock(
    ctx: CanvasRenderingContext2D,
    buffer: Float32Array,
    offset: number,
    count: number,
    mask: Uint8Array,
    cx: number,
    cy: number,
    yCenter: number,
    scaleX: number,
    scaleY: number,
    hiPx: number,
  ): void {
    for (let i = 0; i < count; i += 1) {
      if (mask[i] !== 1) {
        continue;
      }
      const idx = offset + i * STRIDE_XY;
      const sx = cx + buffer[idx] * scaleX;
      const sy = cy - (buffer[idx + 1] - yCenter) * scaleY;
      ctx.fillRect(sx - 0.5, sy - 0.5, hiPx, hiPx);
    }
  }
}
