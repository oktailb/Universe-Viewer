/**
 * Floating cosmological diagnostic curve viewer ($d_C(z)$, $t_L(z)$, $a(t)$, $1/\sqrt{P(a)}$, $N(z)$, $\xi(r)$).
 */

import { t } from "../i18n.js";
import { triggerDataUrlDownload } from "../catalogStorage.js";
import type { Curve2DDto } from "./omegaPlane.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";

export type DiagnosticCurveKind =
  | "distance"
  | "lookback"
  | "scale_factor"
  | "integrand"
  | "redshift_hist"
  | "correlation_xi";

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

export interface CorrelationBinDto {
  r_low_mpc: number;
  r_high_mpc: number;
  r_mid_mpc: number;
  dd_count: number;
  dr_count: number;
  rr_count: number;
  xi_a: number | null;
  xi_b: number | null;
  sigma_a: number | null;
}

export interface CorrelationReportDto {
  total_count: number;
  sampled_count: number;
  random_count: number;
  r_max_mpc: number;
  bins: CorrelationBinDto[];
  mean_xi_a: number | null;
  peak_significance: number | null;
}

export interface DiagnosticsCallbacks {
  fetchCurve(
    slot: "A" | "B",
    kind: Exclude<DiagnosticCurveKind, "redshift_hist" | "correlation_xi">,
    zMax: number,
  ): Curve2DDto | null;
  fetchRedshiftHistogram(bins: number, selectionOnly: boolean): RedshiftHistogramDto | null;
  fetchCorrelationXi(
    bins: number,
    rMaxMpc: number,
    selectionOnly: boolean,
  ): CorrelationReportDto | null;
}

const CANVAS_WIDTH_PX = 350;
const CANVAS_HEIGHT_PX = 220;
const PAD_LEFT_PX = 46;
const PAD_RIGHT_PX = 12;
const PAD_TOP_PX = 12;
const PAD_BOTTOM_PX = 24;
const DEFAULT_Z_MAX = 4.0;
const DEFAULT_CORR_RMAX_MPC = 0;
const DEFAULT_HIST_BINS = 24;
const MIN_HIST_BINS = 4;
const MAX_HIST_BINS = 80;
const BG_COLOR = "#080a12";
const GRID_COLOR = "rgba(147, 161, 190, 0.18)";
const ZERO_LINE_COLOR = "rgba(147, 161, 190, 0.55)";
const AXIS_COLOR = "rgba(147, 161, 190, 0.65)";
const HIST_BAR_COLOR = "rgba(147, 197, 253, 0.48)";
const HIST_BAR_STROKE = "rgba(147, 197, 253, 0.85)";

export class DiagnosticsWindow {
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private kindSelect: HTMLSelectElement | null = null;
  private zMaxWrap: HTMLElement | null = null;
  private zMaxInput: HTMLInputElement | null = null;
  private rMaxWrap: HTMLElement | null = null;
  private rMaxInput: HTMLInputElement | null = null;
  private binsWrap: HTMLElement | null = null;
  private binsInput: HTMLInputElement | null = null;
  private selectionOnlyRow: HTMLElement | null = null;
  private selectionOnlyBox: HTMLInputElement | null = null;
  private statusEl: HTMLElement | null = null;
  private rootEl: HTMLElement | null = null;
  private readonly i18nUpdaters: (() => void)[] = [];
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
    this.rootEl = root;
    this.i18nUpdaters.length = 0;
    root.replaceChildren();

    const bindText = (el: HTMLElement, key: string): void => {
      el.textContent = t(key);
      this.i18nUpdaters.push(() => {
        el.textContent = t(key);
      });
    };

    const titleBar = createFloatingTitleBar(root, t("ui.diagnostics.title"), onClose);
    this.i18nUpdaters.push(() => updateFloatingTitleBar(root, t("ui.diagnostics.title")));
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
      ["correlation_xi", "ui.diagnostics.kind.correlation_xi"],
    ] as const) {
      const opt = document.createElement("option");
      opt.value = val;
      bindText(opt, key);
      kindSelect.append(opt);
    }
    kindSelect.addEventListener("change", () => this.refresh());

    const zMaxWrap = document.createElement("label");
    zMaxWrap.className = "diagnostics-zmax";
    const zMaxSpan = document.createElement("span");
    bindText(zMaxSpan, "ui.diagnostics.z_max");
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

    const rMaxWrap = document.createElement("label");
    rMaxWrap.className = "diagnostics-zmax";
    rMaxWrap.hidden = true;
    const rMaxSpan = document.createElement("span");
    bindText(rMaxSpan, "ui.diagnostics.r_max");
    const rMaxInput = document.createElement("input");
    rMaxInput.type = "number";
    rMaxInput.className = "param-number";
    rMaxInput.min = "0";
    rMaxInput.max = "50000";
    rMaxInput.step = "100";
    rMaxInput.value = String(DEFAULT_CORR_RMAX_MPC);
    rMaxInput.dataset.testid = "diagnostics-rmax";
    rMaxInput.addEventListener("change", () => this.refresh());
    rMaxWrap.append(rMaxSpan, rMaxInput);

    const binsWrap = document.createElement("label");
    binsWrap.className = "diagnostics-zmax";
    binsWrap.hidden = true;
    const binsSpan = document.createElement("span");
    bindText(binsSpan, "ui.diagnostics.bins");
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

    controls.append(kindSelect, zMaxWrap, rMaxWrap, binsWrap);
    this.kindSelect = kindSelect;
    this.zMaxWrap = zMaxWrap;
    this.zMaxInput = zMaxInput;
    this.rMaxWrap = rMaxWrap;
    this.rMaxInput = rMaxInput;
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
    bindText(selText, "ui.diagnostics.selection_only");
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
    bindText(textObs, "ui.diagnostics.observed");
    itemObs.append(swatchObs, textObs);

    const itemA = document.createElement("span");
    itemA.className = "diagnostics-legend-item";
    const swatchA = document.createElement("span");
    swatchA.className = "omega-swatch";
    swatchA.style.background = this.colorA;
    const textA = document.createElement("span");
    bindText(textA, "ui.slot.a.label");
    itemA.append(swatchA, textA);

    const itemB = document.createElement("span");
    itemB.className = "diagnostics-legend-item";
    itemB.hidden = !this.abEnabled;
    const swatchB = document.createElement("span");
    swatchB.className = "omega-swatch";
    swatchB.style.background = this.colorB;
    const textB = document.createElement("span");
    bindText(textB, "ui.slot.b.label");
    itemB.append(swatchB, textB);
    legend.append(itemObs, itemA, itemB);
    this.swatchA = swatchA;
    this.swatchB = swatchB;
    this.legendObsItem = itemObs;
    this.legendBItem = itemB;

    const statusEl = document.createElement("p");
    statusEl.dataset.testid = "diagnostics-status";
    this.statusEl = statusEl;

    const exportPngBtn = document.createElement("button");
    exportPngBtn.type = "button";
    exportPngBtn.className = "header-btn";
    exportPngBtn.dataset.testid = "diagnostics-export-png-btn";
    bindText(exportPngBtn, "ui.export_png");
    exportPngBtn.addEventListener("click", () => {
      const url = this.capturePngDataUrl();
      if (url) {
        const kind = (this.kindSelect?.value ?? "distance") as DiagnosticCurveKind;
        triggerDataUrlDownload(url, `universe_diagnostic_${kind}.png`);
      }
    });

    body.append(controls, selRow, canvas, legend, statusEl, exportPngBtn);
    root.append(titleBar, body);
  }

  capturePngDataUrl(): string | null {
    const src = this.canvas;
    if (!src || src.width <= 0 || src.height <= 0) {
      return null;
    }
    const pad = 16;
    const headerH = 26;
    const footerH = 24;
    const out = document.createElement("canvas");
    out.width = src.width + pad * 2;
    out.height = src.height + headerH + footerH + pad;
    const ctx = out.getContext("2d");
    if (!ctx) {
      return src.toDataURL("image/png");
    }
    ctx.fillStyle = BG_COLOR;
    ctx.fillRect(0, 0, out.width, out.height);
    ctx.font = "bold 13px sans-serif";
    ctx.fillStyle = "#e2e8f0";
    const title = this.kindSelect?.selectedOptions[0]?.textContent ?? t("ui.diagnostics.title");
    ctx.fillText(title, pad, 18);
    ctx.drawImage(src, pad, headerH);
    const summary = this.statusEl?.textContent ?? "";
    if (summary) {
      ctx.font = "11px sans-serif";
      ctx.fillStyle = "#94a3b8";
      ctx.fillText(summary, pad, headerH + src.height + 16);
    }
    return out.toDataURL("image/png");
  }

  setAbEnabled(enabled: boolean): void {
    this.abEnabled = enabled;
    if (this.legendBItem) {
      this.legendBItem.hidden = !enabled;
    }
    this.refresh();
  }

  refreshLocale(): void {
    for (const fn of this.i18nUpdaters) {
      fn();
    }
    if (this.rootEl) {
      this.refresh();
    }
  }

  setHasSelection(hasSelection: boolean): void {
    this.hasSelection = hasSelection;
    if (this.selectionOnlyBox) {
      this.selectionOnlyBox.disabled = !hasSelection;
      if (!hasSelection) {
        this.selectionOnlyBox.checked = false;
      }
    }
    if (this.kindSelect?.value === "redshift_hist" || this.kindSelect?.value === "correlation_xi") {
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
    const isCorr = kind === "correlation_xi";
    const isCatalogStat = isHist || isCorr;
    if (this.zMaxWrap) this.zMaxWrap.hidden = isCatalogStat;
    if (this.rMaxWrap) this.rMaxWrap.hidden = !isCorr;
    if (this.binsWrap) this.binsWrap.hidden = !isCatalogStat;
    if (this.selectionOnlyRow) this.selectionOnlyRow.hidden = !isCatalogStat;
    if (this.legendObsItem) this.legendObsItem.hidden = !isHist;

    if (isCatalogStat) {
      const bins = Math.max(
        MIN_HIST_BINS,
        Math.min(MAX_HIST_BINS, Math.round(Number(this.binsInput?.value) || DEFAULT_HIST_BINS)),
      );
      if (this.binsInput) this.binsInput.value = String(bins);
      const selOnly = Boolean(this.hasSelection && this.selectionOnlyBox?.checked);
      if (isHist) {
        this.renderHistogram(this.callbacks.fetchRedshiftHistogram(bins, selOnly));
      } else {
        const rMax = Math.max(0, Number(this.rMaxInput?.value) || DEFAULT_CORR_RMAX_MPC);
        this.renderCorrelationXi(this.callbacks.fetchCorrelationXi(bins, rMax, selOnly));
      }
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

  private renderCorrelationXi(report: CorrelationReportDto | null): void {
    const ctx = this.ctx;
    const canvas = this.canvas;
    if (!ctx || !canvas) {
      return;
    }
    const w = canvas.width;
    const h = canvas.height;
    ctx.fillStyle = BG_COLOR;
    ctx.fillRect(0, 0, w, h);

    if (!report || report.bins.length === 0 || report.total_count < 2) {
      if (this.statusEl) {
        this.statusEl.textContent = t("ui.diagnostics.no_pairs");
      }
      return;
    }

    let yMin = -0.25;
    let yMax = 0.25;
    for (const bin of report.bins) {
      if (bin.xi_a !== null) {
        const sig = bin.sigma_a ?? 0;
        yMin = Math.min(yMin, bin.xi_a - sig);
        yMax = Math.max(yMax, bin.xi_a + sig);
      }
      if (bin.xi_b !== null) {
        yMin = Math.min(yMin, bin.xi_b);
        yMax = Math.max(yMax, bin.xi_b);
      }
    }
    const yPad = (yMax - yMin) * 0.08;
    const { toCanvas } = this.drawPlotFrame(
      ctx,
      w,
      h,
      0,
      report.r_max_mpc,
      yMin - yPad,
      yMax + yPad,
    );

    // Draw isotropic Poisson baseline reference line at xi = 0.
    const [xStart, yZero] = toCanvas(0, 0);
    const [xEnd] = toCanvas(report.r_max_mpc, 0);
    ctx.save();
    ctx.strokeStyle = ZERO_LINE_COLOR;
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    ctx.moveTo(xStart, yZero);
    ctx.lineTo(xEnd, yZero);
    ctx.stroke();
    ctx.restore();

    // Draw +-1 sigma Poisson uncertainty bars for slot A.
    ctx.save();
    ctx.strokeStyle = this.colorA;
    ctx.globalAlpha = 0.45;
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    for (const bin of report.bins) {
      if (bin.xi_a === null || bin.sigma_a === null) continue;
      const [px, yLo] = toCanvas(bin.r_mid_mpc, bin.xi_a - bin.sigma_a);
      const [, yHi] = toCanvas(bin.r_mid_mpc, bin.xi_a + bin.sigma_a);
      ctx.moveTo(px, yLo);
      ctx.lineTo(px, yHi);
    }
    ctx.stroke();
    ctx.restore();

    const drawXi = (pick: (b: CorrelationBinDto) => number | null, color: string, dash: number[]): boolean => {
      const pts: [number, number][] = [];
      for (const bin of report.bins) {
        const val = pick(bin);
        if (val !== null) {
          pts.push(toCanvas(bin.r_mid_mpc, val));
        }
      }
      if (pts.length === 0) return false;
      ctx.strokeStyle = color;
      ctx.lineWidth = 2;
      ctx.setLineDash(dash);
      if (pts.length >= 2) {
        ctx.beginPath();
        pts.forEach(([px, py], idx) => {
          if (idx === 0) ctx.moveTo(px, py);
          else ctx.lineTo(px, py);
        });
        ctx.stroke();
      }
      ctx.setLineDash([]);
      ctx.fillStyle = color;
      for (const [px, py] of pts) {
        ctx.beginPath();
        ctx.arc(px, py, 2.5, 0, Math.PI * 2);
        ctx.fill();
      }
      return true;
    };

    drawXi((b) => b.xi_a, this.colorA, []);
    if (this.abEnabled) {
      drawXi((b) => b.xi_b, this.colorB, [5, 3]);
    }

    if (this.statusEl) {
      this.statusEl.textContent = t("ui.diagnostics.corr_summary", {
        sampled: report.sampled_count,
        total: report.total_count,
        random: report.random_count,
        rMax: Math.round(report.r_max_mpc),
        meanXi: report.mean_xi_a !== null ? report.mean_xi_a.toFixed(2) : t("ui.ab.na"),
        peakSig:
          report.peak_significance !== null ? report.peak_significance.toFixed(1) : t("ui.ab.na"),
      });
    }
  }
}
