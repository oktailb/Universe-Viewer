/**
 * Floating cosmological diagnostic curve viewer ($d_C(z)$, $t_L(z)$, $a(t)$, $1/\sqrt{P(a)}$).
 */

import { t } from "../i18n.js";
import type { Curve2DDto } from "./omegaPlane.js";
import { createFloatingTitleBar } from "./floatingWindow.js";

export type DiagnosticCurveKind = "distance" | "lookback" | "scale_factor" | "integrand";

export interface DiagnosticsCallbacks {
  fetchCurve(slot: "A" | "B", kind: DiagnosticCurveKind, zMax: number): Curve2DDto | null;
}

const CANVAS_WIDTH_PX = 350;
const CANVAS_HEIGHT_PX = 220;
const PAD_LEFT_PX = 46;
const PAD_RIGHT_PX = 12;
const PAD_TOP_PX = 12;
const PAD_BOTTOM_PX = 24;
const DEFAULT_Z_MAX = 4.0;
const BG_COLOR = "#080a12";
const GRID_COLOR = "rgba(147, 161, 190, 0.18)";
const AXIS_COLOR = "rgba(147, 161, 190, 0.65)";

export class DiagnosticsWindow {
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private kindSelect: HTMLSelectElement | null = null;
  private zMaxInput: HTMLInputElement | null = null;
  private statusEl: HTMLElement | null = null;
  private callbacks: DiagnosticsCallbacks | null = null;
  private abEnabled = false;
  private colorA = "#59c7ff";
  private colorB = "#ffa640";
  private swatchA: HTMLElement | null = null;
  private swatchB: HTMLElement | null = null;
  private legendBItem: HTMLElement | null = null;

  mount(root: HTMLElement, onClose: () => void, callbacks: DiagnosticsCallbacks): void {
    this.callbacks = callbacks;
    root.replaceChildren();

    const titleBar = createFloatingTitleBar(root, t("ui.diagnostics.title"), onClose);
    const body = document.createElement("div");
    body.className = "floating-body";

    const controls = document.createElement("div");
    controls.className = "diagnostics-controls";

    const kindSelect = document.createElement("select");
    kindSelect.dataset.testid = "diagnostics-kind-select";
    for (const [val, key] of [
      ["distance", "ui.diagnostics.kind.distance"],
      ["lookback", "ui.diagnostics.kind.lookback"],
      ["scale_factor", "ui.diagnostics.kind.scale_factor"],
      ["integrand", "ui.diagnostics.kind.integrand"],
    ] as const) {
      const opt = document.createElement("option");
      opt.value = val;
      opt.textContent = t(key);
      kindSelect.append(opt);
    }
    kindSelect.addEventListener("change", () => this.refresh());

    const zMaxWrap = document.createElement("label");
    zMaxWrap.className = "diagnostics-zmax";
    const zMaxSpan = document.createElement("span");
    zMaxSpan.textContent = t("ui.diagnostics.z_max");
    const zMaxInput = document.createElement("input");
    zMaxInput.type = "number";
    zMaxInput.className = "param-number";
    zMaxInput.min = "0.2";
    zMaxInput.max = "20";
    zMaxInput.step = "0.5";
    zMaxInput.value = String(DEFAULT_Z_MAX);
    zMaxInput.dataset.testid = "diagnostics-zmax";
    zMaxInput.addEventListener("change", () => this.refresh());
    zMaxWrap.append(zMaxSpan, zMaxInput);

    controls.append(kindSelect, zMaxWrap);
    this.kindSelect = kindSelect;
    this.zMaxInput = zMaxInput;

    const canvas = document.createElement("canvas");
    canvas.width = CANVAS_WIDTH_PX;
    canvas.height = CANVAS_HEIGHT_PX;
    canvas.className = "diagnostics-canvas";
    canvas.dataset.testid = "diagnostics-canvas";
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");

    const legend = document.createElement("div");
    legend.className = "diagnostics-legend";
    const itemA = document.createElement("span");
    itemA.className = "diagnostics-legend-item";
    const swatchA = document.createElement("span");
    swatchA.className = "omega-swatch";
    swatchA.style.background = this.colorA;
    const textA = document.createElement("span");
    textA.textContent = t("ui.slot.a.label");
    itemA.append(swatchA, textA);

    const itemB = document.createElement("span");
    itemB.className = "diagnostics-legend-item";
    itemB.hidden = !this.abEnabled;
    const swatchB = document.createElement("span");
    swatchB.className = "omega-swatch";
    swatchB.style.background = this.colorB;
    const textB = document.createElement("span");
    textB.textContent = t("ui.slot.b.label");
    itemB.append(swatchB, textB);
    legend.append(itemA, itemB);
    this.swatchA = swatchA;
    this.swatchB = swatchB;
    this.legendBItem = itemB;

    const statusEl = document.createElement("p");
    statusEl.dataset.testid = "diagnostics-status";
    this.statusEl = statusEl;

    body.append(controls, canvas, legend, statusEl);
    root.append(titleBar, body);
  }

  setAbEnabled(enabled: boolean): void {
    this.abEnabled = enabled;
    if (this.legendBItem) {
      this.legendBItem.hidden = !enabled;
    }
    this.refresh();
  }

  setColors(colorA: string, colorB: string): void {
    this.colorA = colorA;
    this.colorB = colorB;
    if (this.swatchA) this.swatchA.style.background = colorA;
    if (this.swatchB) this.swatchB.style.background = colorB;
    this.refresh();
  }

  refresh(): void {
    if (!this.callbacks || !this.canvas || !this.ctx || !this.kindSelect || !this.zMaxInput) {
      return;
    }
    const kind = this.kindSelect.value as DiagnosticCurveKind;
    const zMax = Math.max(0.2, Number(this.zMaxInput.value) || DEFAULT_Z_MAX);
    const curveA = this.callbacks.fetchCurve("A", kind, zMax);
    const curveB = this.abEnabled ? this.callbacks.fetchCurve("B", kind, zMax) : null;
    this.renderCurves(curveA, curveB);
  }

  private renderCurves(curveA: Curve2DDto | null, curveB: Curve2DDto | null): void {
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

    const allPts = [...(curveA?.points ?? []), ...(curveB?.points ?? [])];
    if (allPts.length < 2) {
      if (this.statusEl) {
        this.statusEl.textContent = t("ui.diagnostics.unavailable");
      }
      return;
    }

    let xMin = Infinity;
    let xMax = -Infinity;
    let yMin = Infinity;
    let yMax = -Infinity;
    for (const pt of allPts) {
      if (pt.x < xMin) xMin = pt.x;
      if (pt.x > xMax) xMax = pt.x;
      if (pt.y < yMin) yMin = pt.y;
      if (pt.y > yMax) yMax = pt.y;
    }
    if (yMin > 0 && yMin < 0.25 * yMax) {
      yMin = 0;
    }
    const xSpan = Math.max(1e-9, xMax - xMin);
    const ySpan = Math.max(1e-9, yMax - yMin);

    const toCanvas = (x: number, y: number): [number, number] => [
      PAD_LEFT_PX + ((x - xMin) / xSpan) * plotW,
      PAD_TOP_PX + (1 - (y - yMin) / ySpan) * plotH,
    ];

    // Grid lines.
    ctx.strokeStyle = GRID_COLOR;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let i = 0; i <= 4; i += 1) {
      const gx = PAD_LEFT_PX + (i / 4) * plotW;
      const gy = PAD_TOP_PX + (i / 4) * plotH;
      ctx.moveTo(gx, PAD_TOP_PX);
      ctx.lineTo(gx, PAD_TOP_PX + plotH);
      ctx.moveTo(PAD_LEFT_PX, gy);
      ctx.lineTo(PAD_LEFT_PX + plotW, gy);
    }
    ctx.stroke();

    // Axis ticks.
    ctx.fillStyle = AXIS_COLOR;
    ctx.font = "10px system-ui, sans-serif";
    ctx.textAlign = "right";
    ctx.fillText(yMax.toPrecision(3), PAD_LEFT_PX - 4, PAD_TOP_PX + 8);
    ctx.fillText(yMin.toPrecision(3), PAD_LEFT_PX - 4, PAD_TOP_PX + plotH);
    ctx.textAlign = "center";
    ctx.fillText(xMin.toPrecision(3), PAD_LEFT_PX, h - 6);
    ctx.fillText(xMax.toPrecision(3), PAD_LEFT_PX + plotW - 10, h - 6);

    const draw = (curve: Curve2DDto | null, color: string, dash: number[]): void => {
      if (!curve || curve.points.length < 2) {
        return;
      }
      ctx.strokeStyle = color;
      ctx.lineWidth = 2;
      ctx.setLineDash(dash);
      ctx.beginPath();
      curve.points.forEach((pt, idx) => {
        const [cx, cy] = toCanvas(pt.x, pt.y);
        if (idx === 0) ctx.moveTo(cx, cy);
        else ctx.lineTo(cx, cy);
      });
      ctx.stroke();
      ctx.setLineDash([]);
    };

    draw(curveA, this.colorA, []);
    draw(curveB, this.colorB, [5, 3]);

    if (this.statusEl) {
      const note =
        this.abEnabled && !curveB
          ? `${t("ui.slot.b.label")} : ${t("ui.diagnostics.unavailable")}`
          : "";
      this.statusEl.textContent = note;
    }
  }
}
