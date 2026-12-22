/**
 * Interactive $(\Omega_m, \Omega_\Lambda)$ parameter-plane diagram widget.
 *
 * Renders exact boundary curves computed by `uv_core::diagnostics::compute_omega_plane_curves`
 * (flatness, coasting $q_0 = 0$, bounce/no-Big-Bang, and recollapse) and lets the user click
 * or drag directly to configure Model A's $(\Omega_m, \Omega_\Lambda)$ pair.
 */

import { t } from "../i18n.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";

export interface Point2DDto {
  x: number;
  y: number;
}

export interface Curve2DDto {
  label: string;
  points: Point2DDto[];
}

export interface OmegaPlaneCurvesDto {
  flatness: Curve2DDto;
  coasting: Curve2DDto;
  bounce: Curve2DDto;
  recollapse: Curve2DDto;
}

export interface OmegaPlaneParams {
  targetAgeGyr: number;
  deltaAgeGyr: number;
  zDecoupling: number;
  targetCausalCells: number;
}

export const DEFAULT_OMEGA_PLANE_PARAMS: OmegaPlaneParams = {
  targetAgeGyr: 13.8,
  deltaAgeGyr: 1.0,
  zDecoupling: 1100,
  targetCausalCells: 4000,
};

export const OMEGA_PLANE_OM_MIN = 0.0;
export const OMEGA_PLANE_OM_MAX = 2.5;
export const OMEGA_PLANE_OL_MIN = -1.0;
export const OMEGA_PLANE_OL_MAX = 2.5;
export const OMEGA_PLANE_SAMPLES = 128;
export const OMEGA_PLANE_CAUSAL_SAMPLES = 48;

const CANVAS_WIDTH_PX = 280;
const CANVAS_HEIGHT_PX = 210;
const PAD_LEFT_PX = 30;
const PAD_RIGHT_PX = 10;
const PAD_TOP_PX = 10;
const PAD_BOTTOM_PX = 22;
const MARKER_RADIUS_PX = 5;
const BG_COLOR = "#080a12";
const GRID_COLOR = "rgba(147, 161, 190, 0.2)";
const AXIS_COLOR = "rgba(147, 161, 190, 0.55)";
const FLAT_COLOR = "#59c7ff";
const COAST_COLOR = "rgba(147, 161, 190, 0.65)";
const BOUNCE_COLOR = "#ff6b81";
const RECOLLAPSE_COLOR = "#ffa640";
const ISO_CAUSAL_COLOR = "#c88cff";
const ISO_AGE_BAND_COLOR = "#4de6a8";
const ISO_AGE_BAND_FILL = "rgba(77, 230, 168, 0.14)";
const MARKER_COLOR = "#6ef2a8";

export class OmegaPlaneWidget {
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private rootEl: HTMLElement | null = null;
  private legendSpans: { span: HTMLElement; key: string }[] = [];
  private hintEl: HTMLElement | null = null;
  private readoutEl: HTMLElement | null = null;
  private paramLabels: { span: HTMLElement; key: string }[] = [];
  private curves: OmegaPlaneCurvesDto | null = null;
  private isoAgeCenter: Curve2DDto | null = null;
  private isoAgeLow: Curve2DDto | null = null;
  private isoAgeHigh: Curve2DDto | null = null;
  private isoCausalCurve: Curve2DDto | null = null;
  private params: OmegaPlaneParams = { ...DEFAULT_OMEGA_PLANE_PARAMS };
  private causalCellsCount: number | null = null;
  private currentOm = 0.30966;
  private currentOl = 0.6902479;
  private dragging = false;
  private onPick: ((om0: number, ode0: number) => void) | null = null;
  private onParamsChange: ((params: OmegaPlaneParams) => void) | null = null;

  mount(
    root: HTMLElement,
    onPick: (om0: number, ode0: number) => void,
    onClose?: () => void,
    onParamsChange?: (params: OmegaPlaneParams) => void,
  ): void {
    this.onPick = onPick;
    this.onParamsChange = onParamsChange ?? null;
    this.rootEl = root;
    this.legendSpans = [];
    this.paramLabels = [];
    root.innerHTML = "";

    const titleBar = createFloatingTitleBar(root, t("ui.omega_plane.title"), () => {
      if (onClose) {
        onClose();
      } else {
        root.hidden = true;
      }
    });

    const body = document.createElement("div");
    body.className = "floating-body";

    const canvas = document.createElement("canvas");
    canvas.width = CANVAS_WIDTH_PX;
    canvas.height = CANVAS_HEIGHT_PX;
    canvas.className = "omega-plane-canvas";
    canvas.dataset.testid = "omega-plane-canvas";

    const pickFromEvent = (e: PointerEvent): void => {
      if (!this.onPick) {
        return;
      }
      const rect = canvas.getBoundingClientRect();
      const px = ((e.clientX - rect.left) / Math.max(1, rect.width)) * canvas.width;
      const py = ((e.clientY - rect.top) / Math.max(1, rect.height)) * canvas.height;
      const plotW = canvas.width - PAD_LEFT_PX - PAD_RIGHT_PX;
      const plotH = canvas.height - PAD_TOP_PX - PAD_BOTTOM_PX;
      const u = Math.max(0, Math.min(1, (px - PAD_LEFT_PX) / plotW));
      const v = Math.max(0, Math.min(1, 1 - (py - PAD_TOP_PX) / plotH));
      const om = OMEGA_PLANE_OM_MIN + u * (OMEGA_PLANE_OM_MAX - OMEGA_PLANE_OM_MIN);
      const ol = OMEGA_PLANE_OL_MIN + v * (OMEGA_PLANE_OL_MAX - OMEGA_PLANE_OL_MIN);
      this.currentOm = om;
      this.currentOl = ol;
      this.render();
      this.onPick(om, ol);
    };

    canvas.addEventListener("pointerdown", (e) => {
      this.dragging = true;
      canvas.setPointerCapture(e.pointerId);
      pickFromEvent(e);
    });
    canvas.addEventListener("pointermove", (e) => {
      if (this.dragging) {
        pickFromEvent(e);
      }
    });
    canvas.addEventListener("pointerup", () => {
      this.dragging = false;
    });
    canvas.addEventListener("pointercancel", () => {
      this.dragging = false;
    });

    const legend = document.createElement("ul");
    legend.className = "omega-legend";
    for (const [color, key] of [
      [FLAT_COLOR, "diagnostic.plane.flatness"],
      [COAST_COLOR, "diagnostic.plane.coasting"],
      [BOUNCE_COLOR, "diagnostic.plane.bounce"],
      [RECOLLAPSE_COLOR, "diagnostic.plane.recollapse"],
      [ISO_AGE_BAND_COLOR, "ui.omega_plane.iso_age_band"],
      [ISO_CAUSAL_COLOR, "ui.omega_plane.iso_causal"],
    ] as const) {
      const li = document.createElement("li");
      const swatch = document.createElement("span");
      swatch.className = "omega-swatch";
      swatch.style.background = color;
      const text = document.createElement("span");
      text.textContent = t(key);
      this.legendSpans.push({ span: text, key });
      li.append(swatch, text);
      legend.append(li);
    }

    const paramsGrid = document.createElement("div");
    paramsGrid.className = "omega-params-grid";
    const addParamInput = (
      labelKey: string,
      testId: string,
      initial: number,
      min: number,
      max: number,
      step: number,
      assign: (v: number) => void,
    ): void => {
      const wrap = document.createElement("label");
      wrap.className = "omega-field";
      const lbl = document.createElement("span");
      lbl.textContent = t(labelKey);
      this.paramLabels.push({ span: lbl, key: labelKey });
      const input = document.createElement("input");
      input.type = "number";
      input.min = String(min);
      input.max = String(max);
      input.step = String(step);
      input.value = String(initial);
      input.dataset.testid = testId;
      input.addEventListener("change", () => {
        const parsed = Number(input.value);
        if (!Number.isFinite(parsed) || parsed < min || parsed > max) {
          return;
        }
        assign(parsed);
        this.updateReadoutText();
        this.onParamsChange?.({ ...this.params });
      });
      wrap.append(lbl, input);
      paramsGrid.append(wrap);
    };

    addParamInput(
      "ui.omega_plane.age_target",
      "omega-age-target",
      this.params.targetAgeGyr,
      1,
      40,
      0.2,
      (v) => {
        this.params.targetAgeGyr = v;
      },
    );
    addParamInput(
      "ui.omega_plane.age_delta",
      "omega-age-delta",
      this.params.deltaAgeGyr,
      0,
      15,
      0.1,
      (v) => {
        this.params.deltaAgeGyr = v;
      },
    );
    addParamInput(
      "ui.omega_plane.z_dec",
      "omega-z-dec",
      this.params.zDecoupling,
      10,
      5000,
      50,
      (v) => {
        this.params.zDecoupling = v;
      },
    );
    addParamInput(
      "ui.omega_plane.causal_target",
      "omega-causal-target",
      this.params.targetCausalCells,
      2,
      100000,
      100,
      (v) => {
        this.params.targetCausalCells = v;
      },
    );

    const readout = document.createElement("p");
    readout.className = "omega-readout";
    readout.dataset.testid = "omega-causal-readout";
    this.readoutEl = readout;
    this.updateReadoutText();

    const hint = document.createElement("p");
    hint.textContent = t("ui.omega_plane.hint");
    this.hintEl = hint;

    body.append(canvas, legend, paramsGrid, readout, hint);
    root.append(titleBar, body);
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.render();
  }

  private updateReadoutText(): void {
    if (!this.readoutEl) {
      return;
    }
    if (this.causalCellsCount === null || !Number.isFinite(this.causalCellsCount)) {
      this.readoutEl.textContent = t("ui.omega_plane.causal_unavailable");
      return;
    }
    const formatted =
      this.causalCellsCount >= 100
        ? Math.round(this.causalCellsCount).toString()
        : this.causalCellsCount.toFixed(1);
    this.readoutEl.textContent = t("ui.omega_plane.causal_readout", {
      z: Math.round(this.params.zDecoupling),
      count: formatted,
    });
  }

  setCurves(curves: OmegaPlaneCurvesDto): void {
    this.curves = curves;
    this.render();
  }

  setIsoAgeBand(
    center: Curve2DDto | null,
    low: Curve2DDto | null,
    high: Curve2DDto | null,
  ): void {
    this.isoAgeCenter = center;
    this.isoAgeLow = low;
    this.isoAgeHigh = high;
    this.render();
  }

  setIsoCausalCurve(curve: Curve2DDto | null): void {
    this.isoCausalCurve = curve;
    this.render();
  }

  setCausalCellsCount(count: number | null): void {
    this.causalCellsCount = count;
    this.updateReadoutText();
  }

  setPoint(om0: number, ode0: number): void {
    this.currentOm = om0;
    this.currentOl = ode0;
    this.render();
  }

  refreshLocale(): void {
    if (this.rootEl) {
      updateFloatingTitleBar(this.rootEl, t("ui.omega_plane.title"));
    }
    for (const item of this.legendSpans) {
      item.span.textContent = t(item.key);
    }
    for (const item of this.paramLabels) {
      item.span.textContent = t(item.key);
    }
    this.updateReadoutText();
    if (this.hintEl) {
      this.hintEl.textContent = t("ui.omega_plane.hint");
    }
  }

  private toCanvas(om: number, ol: number): [number, number] {
    const w = this.canvas?.width ?? CANVAS_WIDTH_PX;
    const h = this.canvas?.height ?? CANVAS_HEIGHT_PX;
    const plotW = w - PAD_LEFT_PX - PAD_RIGHT_PX;
    const plotH = h - PAD_TOP_PX - PAD_BOTTOM_PX;
    const x =
      PAD_LEFT_PX + ((om - OMEGA_PLANE_OM_MIN) / (OMEGA_PLANE_OM_MAX - OMEGA_PLANE_OM_MIN)) * plotW;
    const y =
      PAD_TOP_PX +
      (1 - (ol - OMEGA_PLANE_OL_MIN) / (OMEGA_PLANE_OL_MAX - OMEGA_PLANE_OL_MIN)) * plotH;
    return [x, y];
  }

  render(): void {
    const ctx = this.ctx;
    const canvas = this.canvas;
    if (!ctx || !canvas) {
      return;
    }

    const w = canvas.width;
    const h = canvas.height;
    const plotW = w - PAD_LEFT_PX - PAD_RIGHT_PX;
    const plotH = h - PAD_TOP_PX - PAD_BOTTOM_PX;

    ctx.fillStyle = BG_COLOR;
    ctx.fillRect(0, 0, w, h);

    // Grid and zero lines.
    ctx.strokeStyle = GRID_COLOR;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (const om of [0, 0.5, 1.0, 1.5, 2.0, 2.5]) {
      const [x] = this.toCanvas(om, 0);
      ctx.moveTo(x, PAD_TOP_PX);
      ctx.lineTo(x, PAD_TOP_PX + plotH);
    }
    for (const ol of [-1, 0, 1, 2]) {
      const [, y] = this.toCanvas(0, ol);
      ctx.moveTo(PAD_LEFT_PX, y);
      ctx.lineTo(PAD_LEFT_PX + plotW, y);
    }
    ctx.stroke();

    // Axis labels.
    ctx.fillStyle = AXIS_COLOR;
    ctx.font = "10px system-ui, sans-serif";
    ctx.textAlign = "center";
    for (const om of [0, 1, 2]) {
      const [x] = this.toCanvas(om, 0);
      ctx.fillText(String(om), x, h - 6);
    }
    ctx.textAlign = "right";
    for (const ol of [-1, 0, 1, 2]) {
      const [, y] = this.toCanvas(0, ol);
      ctx.fillText(String(ol), PAD_LEFT_PX - 5, y + 3);
    }

    // Clip curves to plot box.
    ctx.save();
    ctx.beginPath();
    ctx.rect(PAD_LEFT_PX, PAD_TOP_PX, plotW, plotH);
    ctx.clip();

    if (this.curves) {
      this.drawCurve(ctx, this.curves.flatness, FLAT_COLOR, [4, 3]);
      this.drawCurve(ctx, this.curves.coasting, COAST_COLOR, [2, 3]);
      this.drawCurve(ctx, this.curves.bounce, BOUNCE_COLOR, []);
      this.drawCurve(ctx, this.curves.recollapse, RECOLLAPSE_COLOR, [6, 3]);
    }
    if (this.isoAgeLow && this.isoAgeHigh && this.isoAgeLow.points.length >= 2 && this.isoAgeHigh.points.length >= 2) {
      ctx.save();
      ctx.fillStyle = ISO_AGE_BAND_FILL;
      ctx.beginPath();
      this.isoAgeHigh.points.forEach((pt, idx) => {
        const [x, y] = this.toCanvas(pt.x, pt.y);
        if (idx === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      for (let i = this.isoAgeLow.points.length - 1; i >= 0; i -= 1) {
        const pt = this.isoAgeLow.points[i];
        const [x, y] = this.toCanvas(pt.x, pt.y);
        ctx.lineTo(x, y);
      }
      ctx.closePath();
      ctx.fill();
      ctx.globalAlpha = 0.65;
      this.drawCurve(ctx, this.isoAgeLow, ISO_AGE_BAND_COLOR, [2, 3]);
      this.drawCurve(ctx, this.isoAgeHigh, ISO_AGE_BAND_COLOR, [2, 3]);
      ctx.restore();
    }
    if (this.isoAgeCenter) {
      this.drawCurve(ctx, this.isoAgeCenter, ISO_AGE_BAND_COLOR, []);
    }
    if (this.isoCausalCurve) {
      this.drawCurve(ctx, this.isoCausalCurve, ISO_CAUSAL_COLOR, [4, 2]);
    }

    // Current Model A marker.
    const [mx, my] = this.toCanvas(this.currentOm, this.currentOl);
    ctx.fillStyle = MARKER_COLOR;
    ctx.beginPath();
    ctx.arc(mx, my, MARKER_RADIUS_PX, 0, Math.PI * 2);
    ctx.fill();
    ctx.strokeStyle = "#080a12";
    ctx.lineWidth = 1.5;
    ctx.stroke();

    ctx.restore();
  }

  private drawCurve(
    ctx: CanvasRenderingContext2D,
    curve: Curve2DDto,
    color: string,
    dash: number[],
  ): void {
    if (curve.points.length < 2) {
      return;
    }
    ctx.strokeStyle = color;
    ctx.lineWidth = 1.5;
    ctx.setLineDash(dash);
    ctx.beginPath();
    curve.points.forEach((pt, idx) => {
      const [x, y] = this.toCanvas(pt.x, pt.y);
      if (idx === 0) {
        ctx.moveTo(x, y);
      } else {
        ctx.lineTo(x, y);
      }
    });
    ctx.stroke();
    ctx.setLineDash([]);
  }
}
