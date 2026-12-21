/**
 * Floating cosmological diagnostic curve viewer ($d_C(z)$, $t_L(z)$, $a(t)$, $1/\sqrt{P(a)}$, $N(z)$).
 */

import { t } from "../i18n.js";
import type { Curve2DDto } from "./omegaPlane.js";
import { createFloatingTitleBar } from "./floatingWindow.js";

export type DiagnosticCurveKind =
  | "distance"
  | "lookback"
  | "scale_factor"
  | "integrand"
  | "redshift_hist";

export interface RedshiftHistogramBinDto {
  z_low: number;
  z_high: number;
  observed_count: number;
  expected_a: number | null;
  expected_b: number | null;
}

export interface RedshiftHistogramDto {
  z_min: number;
  z_max: number;
  total_count: number;
  bins: RedshiftHistogramBinDto[];
}

export interface DiagnosticsCallbacks {
  fetchCurve(
    slot: "A" | "B",
    kind: Exclude<DiagnosticCurveKind, "redshift_hist">,
    zMax: number,
  ): Curve2DDto | null;
  fetchRedshiftHistogram(bins: number, selectionOnly: boolean): RedshiftHistogramDto | null;
}

const CANVAS_WIDTH_PX = 350;
const CANVAS_HEIGHT_PX = 220;
const PAD_LEFT_PX = 46;
const PAD_RIGHT_PX = 12;
const PAD_TOP_PX = 12;
const PAD_BOTTOM_PX = 24;
const DEFAULT_Z_MAX = 4.0;
const DEFAULT_HIST_BINS = 24;
const MIN_HIST_BINS = 4;
const MAX_HIST_BINS = 80;
const BG_COLOR = "#080a12";
const GRID_COLOR = "rgba(147, 161, 190, 0.18)";
const AXIS_COLOR = "rgba(147, 161, 190, 0.65)";
const HIST_BAR_COLOR = "rgba(147, 197, 253, 0.48)";
const HIST_BAR_STROKE = "rgba(147, 197, 253, 0.85)";

export class DiagnosticsWindow {
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private kindSelect: HTMLSelectElement | null = null;
  private zMaxWrap: HTMLElement | null = null;
  private zMaxInput: HTMLInputElement | null = null;
  private binsWrap: HTMLElement | null = null;
  private binsInput: HTMLInputElement | null = null;
  private selectionOnlyRow: HTMLElement | null = null;
  private selectionOnlyBox: HTMLInputElement | null = null;
  private statusEl: HTMLElement | null = null;
  private callbacks: DiagnosticsCallbacks | null = null;
  private abEnabled = false;
  private hasSelection = false;
  private colorA = "#59c7ff";
  private colorB = "#ffa640";
  private swatchA: HTMLElement | null = null;
  private swatchB: HTMLElement | null = null;
  private legendObsItem: HTMLElement | null = null;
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
      ["redshift_hist", "ui.diagnostics.kind.redshift_hist"],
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

    const binsWrap = document.createElement("label");
    binsWrap.className = "diagnostics-zmax";
    binsWrap.hidden = true;
    const binsSpan = document.createElement("span");
    binsSpan.textContent = t("ui.diagnostics.bins");
    const binsInput = document.createElement("input");
    binsInput.type = "number";
    binsInput.className = "param-number";
    binsInput.min = String(MIN_HIST_BINS);
    binsInput.max = String(MAX_HIST_BINS);
    binsInput.step = "2";
    binsInput.value = String(DEFAULT_HIST_BINS);
    binsInput.dataset.testid = "diagnostics-bins";
    binsInput.addEventListener("change", () => this.refresh());
    binsWrap.append(binsSpan, binsInput);

    controls.append(kindSelect, zMaxWrap, binsWrap);
    this.kindSelect = kindSelect;
    this.zMaxWrap = zMaxWrap;
    this.zMaxInput = zMaxInput;
    this.binsWrap = binsWrap;
    this.binsInput = binsInput;

    const selRow = document.createElement("label");
    selRow.className = "checkbox-row";
    selRow.hidden = true;
    const selBox = document.createElement("input");
    selBox.type = "checkbox";
    selBox.disabled = !this.hasSelection;
    selBox.dataset.testid = "diagnostics-selection-only";
    selBox.addEventListener("change", () => this.refresh());
    const selText = document.createElement("span");
    selText.textContent = t("ui.diagnostics.selection_only");
    selRow.append(selBox, selText);
    this.selectionOnlyRow = selRow;
    this.selectionOnlyBox = selBox;

    const canvas = document.createElement("canvas");
    canvas.width = CANVAS_WIDTH_PX;
    canvas.height = CANVAS_HEIGHT_PX;
    canvas.className = "diagnostics-canvas";
    canvas.dataset.testid = "diagnostics-canvas";
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");

    const legend = document.createElement("div");
    legend.className = "diagnostics-legend";
    const itemObs = document.createElement("span");
    itemObs.className = "diagnostics-legend-item";
    itemObs.hidden = true;
    const swatchObs = document.createElement("span");
    swatchObs.className = "omega-swatch";
    swatchObs.style.background = HIST_BAR_STROKE;
    const textObs = document.createElement("span");
    textObs.textContent = t("ui.diagnostics.observed");
    itemObs.append(swatchObs, textObs);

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
    legend.append(itemObs, itemA, itemB);
    this.swatchA = swatchA;
    this.swatchB = swatchB;
    this.legendObsItem = itemObs;
    this.legendBItem = itemB;

    const statusEl = document.createElement("p");
    statusEl.dataset.testid = "diagnostics-status";
    this.statusEl = statusEl;

    body.append(controls, selRow, canvas, legend, statusEl);
    root.append(titleBar, body);
  }

  setAbEnabled(enabled: boolean): void {
    this.abEnabled = enabled;
    if (this.legendBItem) {
      this.legendBItem.hidden = !enabled;
    }
    this.refresh();
  }

  setHasSelection(hasSelection: boolean): void {
    this.hasSelection = hasSelection;
    if (this.selectionOnlyBox) {
      this.selectionOnlyBox.disabled = !hasSelection;
      if (!hasSelection) {
        this.selectionOnlyBox.checked = false;
      }
    }
    if (this.kindSelect?.value === "redshift_hist") {
      this.refresh();
    }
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
    const isHist = kind === "redshift_hist";
    if (this.zMaxWrap) this.zMaxWrap.hidden = isHist;
    if (this.binsWrap) this.binsWrap.hidden = !isHist;
    if (this.selectionOnlyRow) this.selectionOnlyRow.hidden = !isHist;
    if (this.legendObsItem) this.legendObsItem.hidden = !isHist;

    if (isHist) {
      const bins = Math.max(
        MIN_HIST_BINS,
        Math.min(MAX_HIST_BINS, Math.round(Number(this.binsInput?.value) || DEFAULT_HIST_BINS)),
      );
      if (this.binsInput) this.binsInput.value = String(bins);
      const selOnly = Boolean(this.hasSelection && this.selectionOnlyBox?.checked);
      this.renderHistogram(this.callbacks.fetchRedshiftHistogram(bins, selOnly));
      return;
    }

    const zMax = Math.max(0.2, Number(this.zMaxInput.value) || DEFAULT_Z_MAX);
    const curveA = this.callbacks.fetchCurve("A", kind, zMax);
    const curveB = this.abEnabled ? this.callbacks.fetchCurve("B", kind, zMax) : null;
    this.renderCurves(curveA, curveB);
  }

  private drawPlotFrame(
    ctx: CanvasRenderingContext2D,
    w: number,
    h: number,
    xMin: number,
    xMax: number,
    yMin: number,
    yMax: number,
  ): { toCanvas: (x: number, y: number) => [number, number] } {
    const plotW = w - PAD_LEFT_PX - PAD_RIGHT_PX;
    const plotH = h - PAD_TOP_PX - PAD_BOTTOM_PX;
    const xSpan = Math.max(1e-9, xMax - xMin);
    const ySpan = Math.max(1e-9, yMax - yMin);

    const toCanvas = (x: number, y: number): [number, number] => [
      PAD_LEFT_PX + ((x - xMin) / xSpan) * plotW,
      PAD_TOP_PX + (1 - (y - yMin) / ySpan) * plotH,
    ];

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

    ctx.fillStyle = AXIS_COLOR;
    ctx.font = "10px system-ui, sans-serif";
    ctx.textAlign = "right";
    ctx.fillText(yMax.toPrecision(3), PAD_LEFT_PX - 4, PAD_TOP_PX + 8);
    ctx.fillText(yMin.toPrecision(3), PAD_LEFT_PX - 4, PAD_TOP_PX + plotH);
    ctx.textAlign = "center";
    ctx.fillText(xMin.toPrecision(3), PAD_LEFT_PX, h - 6);
    ctx.fillText(xMax.toPrecision(3), PAD_LEFT_PX + plotW - 10, h - 6);

    return { toCanvas };
  }

  private renderCurves(curveA: Curve2DDto | null, curveB: Curve2DDto | null): void {
    const ctx = this.ctx;
    const canvas = this.canvas;
    if (!ctx || !canvas) {
      return;
    }
    const w = canvas.width;
    const h = canvas.height;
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

    const { toCanvas } = this.drawPlotFrame(ctx, w, h, xMin, xMax, yMin, yMax);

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

  private renderHistogram(hist: RedshiftHistogramDto | null): void {
    const ctx = this.ctx;
    const canvas = this.canvas;
    if (!ctx || !canvas) {
      return;
    }
    const w = canvas.width;
    const h = canvas.height;
    ctx.fillStyle = BG_COLOR;
    ctx.fillRect(0, 0, w, h);

    if (!hist || hist.total_count === 0 || hist.bins.length === 0) {
      if (this.statusEl) {
        this.statusEl.textContent = t("ui.diagnostics.no_catalog");
      }
      return;
    }

    let yMax = 1;
    for (const bin of hist.bins) {
      if (bin.observed_count > yMax) yMax = bin.observed_count;
      if (bin.expected_a !== null && bin.expected_a > yMax) yMax = bin.expected_a;
      if (bin.expected_b !== null && bin.expected_b > yMax) yMax = bin.expected_b;
    }
    const { toCanvas } = this.drawPlotFrame(ctx, w, h, hist.z_min, hist.z_max, 0, yMax);
    const [, yZero] = toCanvas(hist.z_min, 0);

    // Draw observed N(z) bars.
    ctx.fillStyle = HIST_BAR_COLOR;
    ctx.strokeStyle = HIST_BAR_STROKE;
    ctx.lineWidth = 1;
    for (const bin of hist.bins) {
      const [x0, yTop] = toCanvas(bin.z_low, bin.observed_count);
      const [x1] = toCanvas(bin.z_high, 0);
      const barW = Math.max(1, x1 - x0 - 1);
      ctx.fillRect(x0, yTop, barW, Math.max(0, yZero - yTop));
      if (bin.observed_count > 0) {
        ctx.strokeRect(x0, yTop, barW, Math.max(0, yZero - yTop));
      }
    }

    // Draw expected isotropic distributions (bin-center polyline).
    const drawExpected = (
      pick: (b: RedshiftHistogramBinDto) => number | null,
      color: string,
      dash: number[],
    ): boolean => {
      const pts: [number, number][] = [];
      for (const bin of hist.bins) {
        const val = pick(bin);
        if (val === null) return false;
        pts.push(toCanvas(0.5 * (bin.z_low + bin.z_high), val));
      }
      if (pts.length < 2) return false;
      ctx.strokeStyle = color;
      ctx.lineWidth = 2;
      ctx.setLineDash(dash);
      ctx.beginPath();
      pts.forEach(([px, py], idx) => {
        if (idx === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      });
      ctx.stroke();
      ctx.setLineDash([]);
      return true;
    };

    const okA = drawExpected((b) => b.expected_a, this.colorA, []);
    const okB = this.abEnabled ? drawExpected((b) => b.expected_b, this.colorB, [5, 3]) : true;

    if (this.statusEl) {
      const summary = t("ui.diagnostics.hist_summary", {
        count: hist.total_count,
        zMin: hist.z_min.toFixed(2),
        zMax: hist.z_max.toFixed(2),
      });
      if (!okA) {
        this.statusEl.textContent = `${summary} · ${t("ui.slot.a.label")} : ${t("ui.diagnostics.unavailable")}`;
      } else if (this.abEnabled && !okB) {
        this.statusEl.textContent = `${summary} · ${t("ui.slot.b.label")} : ${t("ui.diagnostics.unavailable")}`;
      } else {
        this.statusEl.textContent = summary;
      }
    }
  }
}
