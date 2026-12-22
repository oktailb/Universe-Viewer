/**
 * Interactive $(\Omega_m, \Omega_\Lambda)$ parameter-plane diagram widget.
 *
 * Renders exact boundary curves computed by `uv_core::diagnostics::compute_omega_plane_curves`
 * (flatness, coasting $q_0 = 0$, bounce/no-Big-Bang, and recollapse) and lets the user click
 * or drag directly to configure Model A's $(\Omega_m, \Omega_\Lambda)$ pair.
 */

import { t } from "../i18n.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";
import { resolveSvgTheme, type SvgTheme } from "../svgExport.js";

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

const CANVAS_WIDTH_PX = 340;
const CANVAS_HEIGHT_PX = 240;
const PAD_LEFT_PX = 38;
const PAD_RIGHT_PX = 10;
const PAD_TOP_PX = 10;
const PAD_BOTTOM_PX = 22;
const MARKER_RADIUS_PX = 5;
const OMEGA_ZOOM_STEP = 1.15;
const MIN_PLANE_SPAN = 0.02;
const MAX_PLANE_SPAN = 10.0;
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
  private viewOmMin = OMEGA_PLANE_OM_MIN;
  private viewOmMax = OMEGA_PLANE_OM_MAX;
  private viewOlMin = OMEGA_PLANE_OL_MIN;
  private viewOlMax = OMEGA_PLANE_OL_MAX;
  private dragging = false;
  private panning = false;
  private lastPanX = 0;
  private lastPanY = 0;
  private preClickOm: number | null = null;
  private preClickOl: number | null = null;
  private preClickTimeMs = 0;
  private resizeObserver: ResizeObserver | null = null;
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

    const canvasWrap = document.createElement("div");
    canvasWrap.className = "omega-canvas-wrap";
    const canvas = document.createElement("canvas");
    canvas.width = CANVAS_WIDTH_PX;
    canvas.height = CANVAS_HEIGHT_PX;
    canvas.className = "omega-plane-canvas";
    canvas.dataset.testid = "omega-plane-canvas";
    canvasWrap.append(canvas);

    const toPlane = (e: { clientX: number; clientY: number }): { om: number; ol: number; u: number; v: number } => {
      const rect = canvas.getBoundingClientRect();
      const px = ((e.clientX - rect.left) / Math.max(1, rect.width)) * canvas.width;
      const py = ((e.clientY - rect.top) / Math.max(1, rect.height)) * canvas.height;
      const plotW = Math.max(1, canvas.width - PAD_LEFT_PX - PAD_RIGHT_PX);
      const plotH = Math.max(1, canvas.height - PAD_TOP_PX - PAD_BOTTOM_PX);
      const u = (px - PAD_LEFT_PX) / plotW;
      const v = 1 - (py - PAD_TOP_PX) / plotH;
      return {
        om: this.viewOmMin + u * (this.viewOmMax - this.viewOmMin),
        ol: this.viewOlMin + v * (this.viewOlMax - this.viewOlMin),
        u,
        v,
      };
    };

    const pickFromEvent = (e: PointerEvent): void => {
      if (!this.onPick) {
        return;
      }
      const { om, ol } = toPlane(e);
      const clampedOm = Math.max(0, Math.min(OMEGA_PLANE_OM_MAX, om));
      const clampedOl = Math.max(OMEGA_PLANE_OL_MIN, Math.min(OMEGA_PLANE_OL_MAX, ol));
      this.currentOm = clampedOm;
      this.currentOl = clampedOl;
      this.render();
      this.onPick(clampedOm, clampedOl);
    };

    canvas.addEventListener("pointerdown", (e) => {
      if (e.button === 2 || e.button === 1 || e.ctrlKey || e.metaKey) {
        this.panning = true;
        this.lastPanX = e.clientX;
        this.lastPanY = e.clientY;
        canvas.style.cursor = "move";
        canvas.setPointerCapture(e.pointerId);
        return;
      }
      const now = performance.now();
      if (now - this.preClickTimeMs > 450 || this.preClickOm === null) {
        this.preClickOm = this.currentOm;
        this.preClickOl = this.currentOl;
      }
      this.preClickTimeMs = now;
      this.dragging = true;
      canvas.setPointerCapture(e.pointerId);
      pickFromEvent(e);
    });
    canvas.addEventListener("pointermove", (e) => {
      if (this.panning) {
        const dx = e.clientX - this.lastPanX;
        const dy = e.clientY - this.lastPanY;
        this.lastPanX = e.clientX;
        this.lastPanY = e.clientY;
        const rect = canvas.getBoundingClientRect();
        const plotCssW = Math.max(1, (rect.width * (canvas.width - PAD_LEFT_PX - PAD_RIGHT_PX)) / Math.max(1, canvas.width));
        const plotCssH = Math.max(1, (rect.height * (canvas.height - PAD_TOP_PX - PAD_BOTTOM_PX)) / Math.max(1, canvas.height));
        const dOm = -(dx / plotCssW) * (this.viewOmMax - this.viewOmMin);
        const dOl = (dy / plotCssH) * (this.viewOlMax - this.viewOlMin);
        this.viewOmMin += dOm;
        this.viewOmMax += dOm;
        this.viewOlMin += dOl;
        this.viewOlMax += dOl;
        this.render();
        return;
      }
      if (this.dragging) {
        pickFromEvent(e);
      }
    });
    const endPointer = (): void => {
      this.dragging = false;
      this.panning = false;
      canvas.style.cursor = "crosshair";
    };
    canvas.addEventListener("pointerup", endPointer);
    canvas.addEventListener("pointercancel", endPointer);
    canvas.addEventListener("contextmenu", (e) => e.preventDefault());
    canvas.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        const { om, ol, u, v } = toPlane(e);
        const factor = e.deltaY < 0 ? 1 / OMEGA_ZOOM_STEP : OMEGA_ZOOM_STEP;
        const nextSpanOm = Math.max(
          MIN_PLANE_SPAN,
          Math.min(MAX_PLANE_SPAN, (this.viewOmMax - this.viewOmMin) * factor),
        );
        const nextSpanOl = Math.max(
          MIN_PLANE_SPAN,
          Math.min(MAX_PLANE_SPAN, (this.viewOlMax - this.viewOlMin) * factor),
        );
        const uc = Math.max(0, Math.min(1, u));
        const vc = Math.max(0, Math.min(1, v));
        this.viewOmMin = om - uc * nextSpanOm;
        this.viewOmMax = this.viewOmMin + nextSpanOm;
        this.viewOlMin = ol - vc * nextSpanOl;
        this.viewOlMax = this.viewOlMin + nextSpanOl;
        this.render();
      },
      { passive: false },
    );
    canvas.addEventListener("dblclick", () => {
      if (
        performance.now() - this.preClickTimeMs < 550 &&
        this.preClickOm !== null &&
        this.preClickOl !== null
      ) {
        this.currentOm = this.preClickOm;
        this.currentOl = this.preClickOl;
        this.preClickOm = null;
        this.preClickOl = null;
        this.onPick?.(this.currentOm, this.currentOl);
      }
      this.resetZoom();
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

    body.append(canvasWrap, legend, paramsGrid, readout, hint);
    root.append(titleBar, body);
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.resizeObserver?.disconnect();
    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => {
        this.syncCanvasSize(canvasWrap);
      });
      this.resizeObserver.observe(canvasWrap);
    }
    this.syncCanvasSize(canvasWrap);
  }

  resetZoom(): void {
    this.viewOmMin = OMEGA_PLANE_OM_MIN;
    this.viewOmMax = OMEGA_PLANE_OM_MAX;
    this.viewOlMin = OMEGA_PLANE_OL_MIN;
    this.viewOlMax = OMEGA_PLANE_OL_MAX;
    this.render();
  }

  private syncCanvasSize(host: HTMLElement): void {
    const canvas = this.canvas;
    if (!canvas) {
      return;
    }
    const nextW = host.clientWidth > 40 ? host.clientWidth : CANVAS_WIDTH_PX;
    const nextH = host.clientHeight > 40 ? host.clientHeight : CANVAS_HEIGHT_PX;
    if (canvas.width !== nextW || canvas.height !== nextH) {
      canvas.width = nextW;
      canvas.height = nextH;
    }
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
    const plotW = Math.max(1, w - PAD_LEFT_PX - PAD_RIGHT_PX);
    const plotH = Math.max(1, h - PAD_TOP_PX - PAD_BOTTOM_PX);
    const x =
      PAD_LEFT_PX + ((om - this.viewOmMin) / Math.max(1e-9, this.viewOmMax - this.viewOmMin)) * plotW;
    const y =
      PAD_TOP_PX +
      (1 - (ol - this.viewOlMin) / Math.max(1e-9, this.viewOlMax - this.viewOlMin)) * plotH;
    return [x, y];
  }

  private computeNiceTicks(minVal: number, maxVal: number, targetCount: number): {
    step: number;
    ticks: number[];
    decimals: number;
  } {
    const span = Math.max(1e-6, maxVal - minVal);
    const rawStep = span / Math.max(2, targetCount);
    const mag = 10 ** Math.floor(Math.log10(rawStep));
    const norm = rawStep / mag;
    const mult = norm <= 1.2 ? 1 : norm <= 2.5 ? 2 : norm <= 5 ? 5 : 10;
    const step = mult * mag;
    const decimals = step < 0.05 ? 2 : step < 0.5 ? 1 : step < 1 ? 1 : 0;
    const first = Math.ceil(minVal / step - 1e-9) * step;
    const ticks: number[] = [];
    for (let v = first; v <= maxVal + step * 1e-6; v += step) {
      ticks.push(Math.abs(v) < step * 1e-6 ? 0 : v);
    }
    return { step, ticks, decimals };
  }

  render(): void {
    const ctx = this.ctx;
    const canvas = this.canvas;
    if (!ctx || !canvas) {
      return;
    }

    const w = canvas.width;
    const h = canvas.height;
    const plotW = Math.max(1, w - PAD_LEFT_PX - PAD_RIGHT_PX);
    const plotH = Math.max(1, h - PAD_TOP_PX - PAD_BOTTOM_PX);

    ctx.fillStyle = BG_COLOR;
    ctx.fillRect(0, 0, w, h);

    const omTicks = this.computeNiceTicks(this.viewOmMin, this.viewOmMax, 5);
    const olTicks = this.computeNiceTicks(this.viewOlMin, this.viewOlMax, 5);

    // Grid lines (clipped horizontally/vertically to plot rect).
    ctx.strokeStyle = GRID_COLOR;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (const om of omTicks.ticks) {
      const [x] = this.toCanvas(om, this.viewOlMin);
      ctx.moveTo(x, PAD_TOP_PX);
      ctx.lineTo(x, PAD_TOP_PX + plotH);
    }
    for (const ol of olTicks.ticks) {
      const [, y] = this.toCanvas(this.viewOmMin, ol);
      ctx.moveTo(PAD_LEFT_PX, y);
      ctx.lineTo(PAD_LEFT_PX + plotW, y);
    }
    ctx.stroke();

    // Axis labels.
    ctx.fillStyle = AXIS_COLOR;
    ctx.font = "10px system-ui, sans-serif";
    ctx.textAlign = "center";
    for (const om of omTicks.ticks) {
      const [x] = this.toCanvas(om, this.viewOlMin);
      if (x >= PAD_LEFT_PX - 2 && x <= PAD_LEFT_PX + plotW + 2) {
        ctx.fillText(om.toFixed(omTicks.decimals), x, h - 6);
      }
    }
    ctx.textAlign = "right";
    for (const ol of olTicks.ticks) {
      const [, y] = this.toCanvas(this.viewOmMin, ol);
      if (y >= PAD_TOP_PX + 4 && y <= PAD_TOP_PX + plotH + 4) {
        ctx.fillText(ol.toFixed(olTicks.decimals), PAD_LEFT_PX - 5, y + 3);
      }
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

  /** Renders a publication-ready vector SVG of the $(\Omega_m, \Omega_\Lambda)$ diagram. */
  exportSvg(theme: SvgTheme = "light"): string {
    const pal = resolveSvgTheme(theme);
    const w = 440;
    const h = 300;
    const padL = 42;
    const padR = 14;
    const padT = 14;
    const padB = 26;
    const plotW = w - padL - padR;
    const plotH = h - padT - padB;
    const omMin = this.viewOmMin;
    const omMax = this.viewOmMax;
    const olMin = this.viewOlMin;
    const olMax = this.viewOlMax;

    const toPt = (om: number, ol: number): [number, number] => [
      padL + ((om - omMin) / Math.max(1e-9, omMax - omMin)) * plotW,
      padT + (1 - (ol - olMin) / Math.max(1e-9, olMax - olMin)) * plotH,
    ];

    const omTicks = this.computeNiceTicks(omMin, omMax, 5);
    const olTicks = this.computeNiceTicks(olMin, olMax, 5);
    const flatCol = theme === "light" ? "#0284c7" : FLAT_COLOR;
    const coastCol = theme === "light" ? "#64748b" : "#93a1be";
    const bounceCol = theme === "light" ? "#be123c" : BOUNCE_COLOR;
    const recolCol = theme === "light" ? "#d97706" : RECOLLAPSE_COLOR;
    const ageCol = theme === "light" ? "#059669" : ISO_AGE_BAND_COLOR;
    const causalCol = theme === "light" ? "#7c3aed" : ISO_CAUSAL_COLOR;
    const markerCol = theme === "light" ? "#059669" : MARKER_COLOR;

    const out: string[] = [
      `<?xml version="1.0" encoding="UTF-8"?>`,
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}">`,
      `<defs><clipPath id="omega-clip"><rect x="${padL}" y="${padT}" width="${plotW}" height="${plotH}"/></clipPath></defs>`,
      `<rect x="0" y="0" width="${w}" height="${h}" fill="${pal.outerBg}"/>`,
      `<rect x="${padL}" y="${padT}" width="${plotW}" height="${plotH}" fill="${pal.plotBg}" stroke="${pal.border}" stroke-width="1"/>`,
    ];

    for (const om of omTicks.ticks) {
      const [x] = toPt(om, olMin);
      if (x >= padL && x <= padL + plotW) {
        out.push(
          `<line x1="${x.toFixed(1)}" y1="${padT}" x2="${x.toFixed(1)}" y2="${padT + plotH}" stroke="${pal.grid}" stroke-opacity="0.25"/>`,
          `<text x="${x.toFixed(1)}" y="${h - 8}" text-anchor="middle" font-family="system-ui,sans-serif" font-size="10" fill="${pal.axisText}">${om.toFixed(omTicks.decimals)}</text>`,
        );
      }
    }
    for (const ol of olTicks.ticks) {
      const [, y] = toPt(omMin, ol);
      if (y >= padT && y <= padT + plotH) {
        out.push(
          `<line x1="${padL}" y1="${y.toFixed(1)}" x2="${padL + plotW}" y2="${y.toFixed(1)}" stroke="${pal.grid}" stroke-opacity="0.25"/>`,
          `<text x="${padL - 5}" y="${(y + 3).toFixed(1)}" text-anchor="end" font-family="system-ui,sans-serif" font-size="10" fill="${pal.axisText}">${ol.toFixed(olTicks.decimals)}</text>`,
        );
      }
    }

    const addPoly = (curve: Curve2DDto | null, color: string, dash: string): void => {
      if (!curve || curve.points.length < 2) return;
      const pts = curve.points
        .map((pt) => {
          const [cx, cy] = toPt(pt.x, pt.y);
          return `${cx.toFixed(1)},${cy.toFixed(1)}`;
        })
        .join(" ");
      const dashAttr = dash ? ` stroke-dasharray="${dash}"` : "";
      out.push(`<polyline fill="none" stroke="${color}" stroke-width="1.6"${dashAttr} points="${pts}"/>`);
    };

    out.push(`<g clip-path="url(#omega-clip)">`);
    if (this.curves) {
      addPoly(this.curves.flatness, flatCol, "4 3");
      addPoly(this.curves.coasting, coastCol, "2 3");
      addPoly(this.curves.bounce, bounceCol, "");
      addPoly(this.curves.recollapse, recolCol, "6 3");
    }
    if (
      this.isoAgeLow &&
      this.isoAgeHigh &&
      this.isoAgeLow.points.length >= 2 &&
      this.isoAgeHigh.points.length >= 2
    ) {
      const polyPts = [
        ...this.isoAgeHigh.points.map((pt) => toPt(pt.x, pt.y)),
        ...[...this.isoAgeLow.points].reverse().map((pt) => toPt(pt.x, pt.y)),
      ]
        .map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`)
        .join(" ");
      out.push(`<polygon fill="${ageCol}" fill-opacity="0.16" points="${polyPts}"/>`);
      addPoly(this.isoAgeLow, ageCol, "2 3");
      addPoly(this.isoAgeHigh, ageCol, "2 3");
    }
    addPoly(this.isoAgeCenter, ageCol, "");
    addPoly(this.isoCausalCurve, causalCol, "4 2");

    const [mx, my] = toPt(this.currentOm, this.currentOl);
    out.push(
      `<circle cx="${mx.toFixed(1)}" cy="${my.toFixed(1)}" r="5" fill="${markerCol}" stroke="${pal.titleText}" stroke-width="1.5"/>`,
      `</g>`,
      `<text x="${padL + plotW / 2}" y="${h - 2}" text-anchor="middle" font-family="system-ui,sans-serif" font-size="9" fill="${pal.subText}">Ω_m</text>`,
      `</svg>`,
    );
    return out.join("\n");
  }
}
