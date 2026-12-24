/**
 * Floating cosmological diagnostic curve viewer ($d_C(z)$, $t_L(z)$, $a(t)$, $1/\sqrt{P(a)}$, $N(z)$, $\xi(r)$),
 * supporting single-plot inspection as well as simultaneous multi-curve grid comparison.
 */

import { t } from "../i18n.js";
import { triggerBlobDownload, triggerDataUrlDownload } from "../catalogStorage.js";
import {
  SVG_HEADER_HEIGHT_PX,
  escapeSvgText,
  renderMetadataCartoucheSvg,
  resolveSvgTheme,
  type ExportMetadataHeader,
  type SvgTheme,
  type SvgThemePalette,
} from "../svgExport.js";
import type { Curve2DDto } from "./omegaPlane.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";

export type DiagnosticCurveKind =
  | "distance"
  | "lookback"
  | "spacetime"
  | "scale_factor"
  | "integrand"
  | "volume_distortion"
  | "redshift_hist"
  | "radial_homogeneity"
  | "correlation_xi"
  | "correlation_xi_2d";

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
  jackknife_sigma_a?: number | null;
}

export interface CorrelationReportDto {
  total_count: number;
  sampled_count: number;
  random_count: number;
  r_max_mpc: number;
  bins: CorrelationBinDto[];
  mean_xi_a: number | null;
  peak_significance: number | null;
  radial_selection?: "isotropic_volume" | "empirical_smoothed_nz" | "external_catalog";
}

export interface Correlation2DCellDto {
  rp_bin: number;
  pi_bin: number;
  dd_count: number;
  dr_count: number;
  rr_count: number;
  xi_a: number | null;
  xi_b: number | null;
}

export interface Correlation2DReportDto {
  total_count: number;
  sampled_count: number;
  random_count: number;
  r_perp_max_mpc: number;
  r_para_max_mpc: number;
  bins_perp: number;
  bins_para: number;
  cells: Correlation2DCellDto[];
  max_abs_xi_a: number | null;
  radial_selection?: "isotropic_volume" | "empirical_smoothed_nz" | "external_catalog";
}

export interface RadialHomogeneityBinDto {
  u_low: number;
  u_high: number;
  observed_fraction_a: number | null;
  observed_fraction_b: number | null;
  expected_fraction: number;
}

export interface RadialHomogeneityReportDto {
  total_count: number;
  flux_limited?: boolean;
  valid_count_a: number;
  v_vmax_mean_a: number | null;
  v_vmax_sigma_a: number | null;
  ks_stat_a: number | null;
  chi2_reduced_a: number | null;
  valid_count_b: number;
  v_vmax_mean_b: number | null;
  ks_stat_b: number | null;
  chi2_reduced_b: number | null;
  bins: RadialHomogeneityBinDto[];
}

export interface DiagnosticsCallbacks {
  fetchCurve(
    slot: "A" | "B",
    kind: Exclude<
      DiagnosticCurveKind,
      | "redshift_hist"
      | "radial_homogeneity"
      | "volume_distortion"
      | "correlation_xi"
      | "correlation_xi_2d"
    >,
    zMax: number,
  ): Curve2DDto | null | Promise<Curve2DDto | null>;
  fetchVolumeDistortion(zMax: number): Curve2DDto | null | Promise<Curve2DDto | null>;
  fetchRedshiftHistogram(
    bins: number,
    selectionOnly: boolean,
  ): RedshiftHistogramDto | null | Promise<RedshiftHistogramDto | null>;
  fetchRadialHomogeneity(
    bins: number,
    selectionOnly: boolean,
    flux?: { useFluxLimit: boolean; magLimit: number; kAlpha: number },
  ): RadialHomogeneityReportDto | null | Promise<RadialHomogeneityReportDto | null>;
  fetchCorrelationXi(
    bins: number,
    rMaxMpc: number,
    selectionOnly: boolean,
    opts?: { empiricalNz?: boolean; useExternalRandoms?: boolean },
  ): CorrelationReportDto | null | Promise<CorrelationReportDto | null>;
  fetchCorrelationXi2d(
    bins: number,
    rMaxMpc: number,
    selectionOnly: boolean,
    opts?: { empiricalNz?: boolean; useExternalRandoms?: boolean },
  ): Correlation2DReportDto | null | Promise<Correlation2DReportDto | null>;
  loadRandomCatalogFile?(file: File): Promise<number>;
  clearRandomCatalog?(): Promise<void>;
  isTiledPartialSample?(): boolean;
  hasStratifiedSample?(): boolean;
  requestStratifiedSample?(): Promise<number>;
  getStratifiedSampleCount?(): number;
  getExportMetadata?: () => ExportMetadataHeader;
}

interface DiagnosticPanelSnapshot {
  kind: DiagnosticCurveKind;
  labelKey: string;
  curveA?: Curve2DDto | null;
  curveB?: Curve2DDto | null;
  histogram?: RedshiftHistogramDto | null;
  radial?: RadialHomogeneityReportDto | null;
  correlation?: CorrelationReportDto | null;
  correlation2d?: Correlation2DReportDto | null;
}

const CURVE_DEFS: readonly { kind: DiagnosticCurveKind; labelKey: string; shortLabel: string }[] = [
  { kind: "distance", labelKey: "ui.diagnostics.kind.distance", shortLabel: "d(z)" },
  { kind: "lookback", labelKey: "ui.diagnostics.kind.lookback", shortLabel: "t_L(z)" },
  { kind: "spacetime", labelKey: "ui.diagnostics.kind.spacetime", shortLabel: "t_L(d_C)" },
  { kind: "scale_factor", labelKey: "ui.diagnostics.kind.scale_factor", shortLabel: "a(t)" },
  { kind: "integrand", labelKey: "ui.diagnostics.kind.integrand", shortLabel: "1/√P(a)" },
  { kind: "volume_distortion", labelKey: "ui.diagnostics.kind.volume_distortion", shortLabel: "dV_B/dV_A" },
  { kind: "redshift_hist", labelKey: "ui.diagnostics.kind.redshift_hist", shortLabel: "N(z)" },
  { kind: "radial_homogeneity", labelKey: "ui.diagnostics.kind.radial_homogeneity", shortLabel: "V/Vmax" },
  { kind: "correlation_xi", labelKey: "ui.diagnostics.kind.correlation_xi", shortLabel: "ξ(r)" },
  { kind: "correlation_xi_2d", labelKey: "ui.diagnostics.kind.correlation_xi_2d", shortLabel: "ξ(r⊥,r∥)" },
];

const CURVE_LABEL_KEY_BY_KIND = new Map<DiagnosticCurveKind, string>(
  CURVE_DEFS.map((d) => [d.kind, d.labelKey]),
);

const CANVAS_WIDTH_PX = 420;
const CANVAS_HEIGHT_PX = 260;
const MULTI_SVG_CELL_W = 340;
const MULTI_SVG_CELL_H = 210;
const MULTI_GAP_PX = 10;
const PAD_LEFT_PX = 46;
const PAD_RIGHT_PX = 12;
const PAD_TOP_SINGLE_PX = 12;
const PAD_TOP_TITLE_PX = 26;
const PAD_BOTTOM_PX = 24;
const DEFAULT_Z_MAX = 4.0;
const DEFAULT_CORR_RMAX_MPC = 0;
const DEFAULT_HIST_BINS = 24;
const MIN_HIST_BINS = 4;
const MAX_HIST_BINS = 80;
const BG_COLOR = "#080a12";
const PANEL_BORDER_COLOR = "#1e293b";
const GRID_COLOR = "rgba(147, 161, 190, 0.18)";
const ZERO_LINE_COLOR = "rgba(147, 161, 190, 0.55)";
const AXIS_COLOR = "rgba(147, 161, 190, 0.65)";
const HIST_BAR_COLOR = "rgba(147, 197, 253, 0.48)";
const HIST_BAR_STROKE = "rgba(147, 197, 253, 0.85)";
const DEFAULT_CORR2D_GRID_BINS = 12;
const MIN_CORR2D_GRID_BINS = 4;
const MAX_CORR2D_GRID_BINS = 20;

function corrBinError(bin: CorrelationBinDto): number | null {
  const jk = bin.jackknife_sigma_a ?? null;
  if (jk !== null && bin.sigma_a !== null) return Math.max(jk, bin.sigma_a);
  return jk ?? bin.sigma_a;
}

function divergingHeatmapColor(val: number, maxAbs: number, lightBg: boolean): string {
  const t = Math.max(-1, Math.min(1, val / Math.max(1e-6, maxAbs)));
  const neu: readonly [number, number, number] = lightBg ? [241, 245, 249] : [30, 41, 59];
  const neg: readonly [number, number, number] = [37, 99, 235];
  const midPos: readonly [number, number, number] = [245, 158, 11];
  const hiPos: readonly [number, number, number] = [239, 68, 68];
  const mix = (
    a: readonly [number, number, number],
    b: readonly [number, number, number],
    u: number,
  ): string => {
    const r = Math.round(a[0] + (b[0] - a[0]) * u);
    const g = Math.round(a[1] + (b[1] - a[1]) * u);
    const bl = Math.round(a[2] + (b[2] - a[2]) * u);
    return `rgb(${r},${g},${bl})`;
  };
  if (t < 0) return mix(neu, neg, -t);
  if (t <= 0.5) return mix(neu, midPos, t * 2);
  return mix(midPos, hiPos, (t - 0.5) * 2);
}

export class DiagnosticsWindow {
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private kindSelect: HTMLSelectElement | null = null;
  private multiToggleBox: HTMLInputElement | null = null;
  private multiChipsEl: HTMLElement | null = null;
  private multiMode = false;
  private readonly selectedKinds = new Set<DiagnosticCurveKind>([
    "distance",
    "lookback",
    "scale_factor",
    "integrand",
  ]);
  private zMaxWrap: HTMLElement | null = null;
  private zMaxInput: HTMLInputElement | null = null;
  private rMaxWrap: HTMLElement | null = null;
  private rMaxInput: HTMLInputElement | null = null;
  private binsWrap: HTMLElement | null = null;
  private binsInput: HTMLInputElement | null = null;
  private selectionOnlyRow: HTMLElement | null = null;
  private selectionOnlyBox: HTMLInputElement | null = null;
  private schmidtRow: HTMLElement | null = null;
  private schmidtToggleBox: HTMLInputElement | null = null;
  private magLimitInput: HTMLInputElement | null = null;
  private kAlphaInput: HTMLInputElement | null = null;
  private corrOptionsRow: HTMLElement | null = null;
  private empiricalNzBox: HTMLInputElement | null = null;
  private externalRandomCount = 0;
  private externalRandomBadge: HTMLElement | null = null;
  private externalRandomClearBtn: HTMLButtonElement | null = null;
  private tiledGuardBannerEl: HTMLElement | null = null;
  private tiledGuardMsgEl: HTMLElement | null = null;
  private stratifiedBtn: HTMLButtonElement | null = null;
  private statusEl: HTMLElement | null = null;
  private rootEl: HTMLElement | null = null;
  private readonly i18nUpdaters: (() => void)[] = [];
  private callbacks: DiagnosticsCallbacks | null = null;
  private abEnabled = false;
  private hasSelection = false;
  private resizeObserver: ResizeObserver | null = null;
  private colorA = "#59c7ff";
  private colorB = "#ffa640";
  private swatchA: HTMLElement | null = null;
  private swatchB: HTMLElement | null = null;
  private legendObsItem: HTMLElement | null = null;
  private legendBItem: HTMLElement | null = null;
  private lastSnapshots: DiagnosticPanelSnapshot[] = [];
  private refreshSeq = 0;
  private pendingRefresh: Promise<void> | null = null;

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
    for (const def of CURVE_DEFS) {
      const opt = document.createElement("option");
      opt.value = def.kind;
      bindText(opt, def.labelKey);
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

    const multiRow = document.createElement("label");
    multiRow.className = "checkbox-row";
    const multiBox = document.createElement("input");
    multiBox.type = "checkbox";
    multiBox.checked = this.multiMode;
    multiBox.dataset.testid = "diagnostics-multi-toggle";
    const multiText = document.createElement("span");
    bindText(multiText, "ui.diagnostics.multi_mode");
    multiRow.append(multiBox, multiText);
    this.multiToggleBox = multiBox;

    const multiChips = document.createElement("div");
    multiChips.className = "diagnostics-multi-chips";
    multiChips.dataset.testid = "diagnostics-multi-chips";
    multiChips.hidden = !this.multiMode;
    const chipInputs = new Map<DiagnosticCurveKind, HTMLInputElement>();
    for (const def of CURVE_DEFS) {
      const chip = document.createElement("label");
      chip.className = "diagnostics-chip";
      chip.title = t(def.labelKey);
      this.i18nUpdaters.push(() => {
        chip.title = t(def.labelKey);
      });
      const box = document.createElement("input");
      box.type = "checkbox";
      box.checked = this.selectedKinds.has(def.kind);
      box.dataset.testid = `diagnostics-chip-${def.kind}`;
      box.addEventListener("change", () => {
        if (box.checked) {
          this.selectedKinds.add(def.kind);
        } else if (this.selectedKinds.size > 1) {
          this.selectedKinds.delete(def.kind);
        } else {
          // Always keep at least one active curve plotted.
          box.checked = true;
          return;
        }
        this.refresh();
      });
      const span = document.createElement("span");
      span.textContent = def.shortLabel;
      chip.append(box, span);
      multiChips.append(chip);
      chipInputs.set(def.kind, box);
    }
    this.multiChipsEl = multiChips;

    multiBox.addEventListener("change", () => {
      this.multiMode = multiBox.checked;
      kindSelect.hidden = this.multiMode;
      multiChips.hidden = !this.multiMode;
      root.classList.toggle("multi-active", this.multiMode);
      this.refresh();
    });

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

    const schmidtRow = document.createElement("div");
    schmidtRow.className = "diagnostics-controls";
    schmidtRow.hidden = true;
    const schmidtToggleLabel = document.createElement("label");
    schmidtToggleLabel.className = "checkbox-row";
    const schmidtBox = document.createElement("input");
    schmidtBox.type = "checkbox";
    schmidtBox.checked = false;
    schmidtBox.dataset.testid = "diagnostics-schmidt-toggle";
    const schmidtSpan = document.createElement("span");
    bindText(schmidtSpan, "ui.diagnostics.schmidt_flux_mode");
    schmidtToggleLabel.append(schmidtBox, schmidtSpan);

    const magWrap = document.createElement("label");
    magWrap.className = "diagnostics-zmax";
    const magSpan = document.createElement("span");
    bindText(magSpan, "ui.diagnostics.mag_limit");
    const magInput = document.createElement("input");
    magInput.type = "number";
    magInput.className = "param-number";
    magInput.step = "0.25";
    magInput.value = "19.5";
    magInput.disabled = true;
    magInput.dataset.testid = "diagnostics-mag-limit";
    magWrap.append(magSpan, magInput);

    const kWrap = document.createElement("label");
    kWrap.className = "diagnostics-zmax";
    const kSpan = document.createElement("span");
    bindText(kSpan, "ui.diagnostics.k_alpha");
    const kInput = document.createElement("input");
    kInput.type = "number";
    kInput.className = "param-number";
    kInput.step = "0.1";
    kInput.value = "-0.5";
    kInput.disabled = true;
    kInput.dataset.testid = "diagnostics-k-alpha";
    kWrap.append(kSpan, kInput);

    schmidtBox.addEventListener("change", () => {
      magInput.disabled = !schmidtBox.checked;
      kInput.disabled = !schmidtBox.checked;
      this.refresh();
    });
    magInput.addEventListener("change", () => this.refresh());
    kInput.addEventListener("change", () => this.refresh());
    schmidtRow.append(schmidtToggleLabel, magWrap, kWrap);
    this.schmidtRow = schmidtRow;
    this.schmidtToggleBox = schmidtBox;
    this.magLimitInput = magInput;
    this.kAlphaInput = kInput;

    const corrOptionsRow = document.createElement("div");
    corrOptionsRow.className = "diagnostics-controls";
    corrOptionsRow.hidden = true;
    const empNzLabel = document.createElement("label");
    empNzLabel.className = "checkbox-row";
    const empNzBox = document.createElement("input");
    empNzBox.type = "checkbox";
    empNzBox.checked = false;
    empNzBox.dataset.testid = "diagnostics-empirical-nz";
    empNzBox.addEventListener("change", () => this.refresh());
    const empNzSpan = document.createElement("span");
    bindText(empNzSpan, "ui.diagnostics.empirical_nz");
    empNzLabel.append(empNzBox, empNzSpan);

    const randomFileInput = document.createElement("input");
    randomFileInput.type = "file";
    randomFileInput.hidden = true;
    randomFileInput.accept =
      ".csv,.tsv,.txt,.ascii,.dat,.xml,.vot,.json,.fits,.fit,.gz";
    randomFileInput.dataset.testid = "diagnostics-random-file";

    const loadRandomBtn = document.createElement("button");
    loadRandomBtn.type = "button";
    loadRandomBtn.className = "header-btn";
    loadRandomBtn.dataset.testid = "diagnostics-load-random-btn";
    bindText(loadRandomBtn, "ui.diagnostics.load_random_r");
    loadRandomBtn.addEventListener("click", () => randomFileInput.click());

    const randomBadge = document.createElement("span");
    randomBadge.className = "diagnostics-zmax";
    randomBadge.hidden = true;
    randomBadge.dataset.testid = "diagnostics-random-badge";

    const clearRandomBtn = document.createElement("button");
    clearRandomBtn.type = "button";
    clearRandomBtn.className = "header-btn";
    clearRandomBtn.hidden = true;
    clearRandomBtn.dataset.testid = "diagnostics-clear-random-btn";
    bindText(clearRandomBtn, "ui.diagnostics.clear_random_r");

    const syncRandomUi = (count: number): void => {
      this.externalRandomCount = count;
      const hasExt = count > 0;
      empNzBox.disabled = hasExt;
      randomBadge.hidden = !hasExt;
      clearRandomBtn.hidden = !hasExt;
      randomBadge.textContent = hasExt
        ? t("ui.diagnostics.random_r_loaded", { count })
        : "";
    };
    this.i18nUpdaters.push(() => syncRandomUi(this.externalRandomCount));

    randomFileInput.addEventListener("change", () => {
      const file = randomFileInput.files?.[0];
      randomFileInput.value = "";
      if (!file || !this.callbacks?.loadRandomCatalogFile) return;
      void this.callbacks
        .loadRandomCatalogFile(file)
        .then((count) => {
          syncRandomUi(count);
          this.refresh();
        })
        .catch(() => {
          syncRandomUi(0);
        });
    });

    clearRandomBtn.addEventListener("click", () => {
      const clearPromise = this.callbacks?.clearRandomCatalog
        ? this.callbacks.clearRandomCatalog()
        : Promise.resolve();
      void clearPromise.then(() => {
        syncRandomUi(0);
        this.refresh();
      });
    });

    corrOptionsRow.append(
      empNzLabel,
      randomFileInput,
      loadRandomBtn,
      randomBadge,
      clearRandomBtn,
    );
    this.corrOptionsRow = corrOptionsRow;
    this.empiricalNzBox = empNzBox;
    this.externalRandomBadge = randomBadge;
    this.externalRandomClearBtn = clearRandomBtn;

    const canvasWrap = document.createElement("div");
    canvasWrap.className = "diagnostics-canvas-wrap";
    const canvas = document.createElement("canvas");
    canvas.width = CANVAS_WIDTH_PX;
    canvas.height = CANVAS_HEIGHT_PX;
    canvas.className = "diagnostics-canvas";
    canvas.dataset.testid = "diagnostics-canvas";
    canvasWrap.append(canvas);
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

    const tiledGuardBanner = document.createElement("div");
    tiledGuardBanner.className = "domain-banner";
    tiledGuardBanner.dataset.testid = "diagnostics-tiled-guard";
    tiledGuardBanner.hidden = true;
    const tiledGuardMsg = document.createElement("span");
    const stratifiedBtn = document.createElement("button");
    stratifiedBtn.type = "button";
    stratifiedBtn.className = "header-btn";
    stratifiedBtn.dataset.testid = "diagnostics-stratified-btn";
    bindText(stratifiedBtn, "ui.diagnostics.fetch_stratified");
    stratifiedBtn.addEventListener("click", () => {
      const req = this.callbacks?.requestStratifiedSample;
      if (!req) return;
      stratifiedBtn.disabled = true;
      tiledGuardMsg.textContent = t("ui.diagnostics.stratified_loading");
      void req()
        .finally(() => {
          stratifiedBtn.disabled = false;
          this.refresh();
        });
    });
    tiledGuardBanner.append(tiledGuardMsg, stratifiedBtn);
    this.tiledGuardBannerEl = tiledGuardBanner;
    this.tiledGuardMsgEl = tiledGuardMsg;
    this.stratifiedBtn = stratifiedBtn;

    const exportRow = document.createElement("div");
    exportRow.className = "selection-actions";

    const exportPngBtn = document.createElement("button");
    exportPngBtn.type = "button";
    exportPngBtn.className = "header-btn";
    exportPngBtn.dataset.testid = "diagnostics-export-png-btn";
    bindText(exportPngBtn, "ui.export_png");
    exportPngBtn.addEventListener("click", () => {
      void (this.pendingRefresh ?? Promise.resolve()).then(() => {
        const url = this.capturePngDataUrl();
        if (url) {
          triggerDataUrlDownload(url, `universe_diagnostic_${this.exportSlug()}.png`);
        }
      });
    });

    const exportSvgBtn = document.createElement("button");
    exportSvgBtn.type = "button";
    exportSvgBtn.className = "header-btn";
    exportSvgBtn.dataset.testid = "diagnostics-export-svg-btn";
    bindText(exportSvgBtn, "ui.export_svg");
    exportSvgBtn.addEventListener("click", () => {
      void (this.pendingRefresh ?? Promise.resolve()).then(() => {
        const svg = this.exportSvg();
        if (svg) {
          triggerBlobDownload(
            new TextEncoder().encode(svg),
            `universe_diagnostic_${this.exportSlug()}.svg`,
            "image/svg+xml;charset=utf-8",
          );
        }
      });
    });

    exportRow.append(exportPngBtn, exportSvgBtn);
    body.append(
      controls,
      multiRow,
      multiChips,
      selRow,
      schmidtRow,
      corrOptionsRow,
      tiledGuardBanner,
      canvasWrap,
      legend,
      statusEl,
      exportRow,
    );
    root.append(titleBar, body);

    this.resizeObserver?.disconnect();
    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => {
        this.syncCanvasSize(canvasWrap);
      });
      this.resizeObserver.observe(canvasWrap);
    }
    this.syncCanvasSize(canvasWrap);
  }

  private exportSlug(): string {
    if (this.multiMode && this.lastSnapshots.length > 1) {
      return "multi";
    }
    return this.lastSnapshots[0]?.kind ?? this.kindSelect?.value ?? "distance";
  }

  private syncCanvasSize(host: HTMLElement): void {
    const canvas = this.canvas;
    if (!canvas) {
      return;
    }
    if (host.clientWidth <= 40 || host.clientHeight <= 40) {
      return;
    }
    const nextW = host.clientWidth;
    const nextH = host.clientHeight;
    if (canvas.width !== nextW || canvas.height !== nextH) {
      canvas.width = nextW;
      canvas.height = nextH;
      if (this.lastSnapshots.length > 0) {
        // Synchronously redraw cached curve snapshots so interactive window resizing never blanks the canvas.
        this.renderSnapshots(this.lastSnapshots);
      } else {
        this.refresh();
      }
    }
  }

  exportSvg(options?: { theme?: SvgTheme; omitHeader?: boolean }): string | null {
    const theme = options?.theme ?? "dark";
    const omitHeader = options?.omitHeader ?? false;
    if (this.lastSnapshots.length === 0) {
      return null;
    }
    return this.buildSvgFromSnapshots(this.lastSnapshots, this.multiMode, theme, omitHeader);
  }

  /** Computes and serializes a multi-panel diagnostic SVG grid (used by the complete PDF thesis report). */
  async exportSuiteSvg(
    kinds: DiagnosticCurveKind[],
    zMax = DEFAULT_Z_MAX,
    bins = DEFAULT_HIST_BINS,
    rMax = DEFAULT_CORR_RMAX_MPC,
    selOnly = false,
    theme: SvgTheme = "light",
  ): Promise<string | null> {
    if (!this.callbacks || kinds.length === 0) {
      return null;
    }
    const snaps = await Promise.all(
      kinds.map((kind) => this.fetchSnapshot(kind, zMax, bins, rMax, selOnly)),
    );
    return this.buildSvgFromSnapshots(snaps, snaps.length > 1, theme, true);
  }

  private buildSvgFromSnapshots(
    snapshots: DiagnosticPanelSnapshot[],
    forceMulti: boolean,
    theme: SvgTheme,
    omitHeader: boolean,
  ): string {
    const pal = resolveSvgTheme(theme);
    const isMulti = forceMulti && snapshots.length > 1;
    const title = isMulti
      ? `${t("ui.diagnostics.title")} — ${t("ui.diagnostics.multi_mode")}`
      : (this.kindSelect?.selectedOptions[0]?.textContent ?? t("ui.diagnostics.title"));
    const baseMeta: ExportMetadataHeader = this.callbacks?.getExportMetadata?.() ?? {
      title,
      modelSummary: title,
      paramsSummary: "",
      frameSummary: "",
      objectCountSummary: this.statusEl?.textContent ?? "",
    };
    const meta: ExportMetadataHeader = { ...baseMeta, title };
    const pad = omitHeader ? 4 : 16;
    const headerOff = omitHeader ? 0 : SVG_HEADER_HEIGHT_PX + pad;

    const cols = isMulti ? 2 : 1;
    const rows = Math.ceil(snapshots.length / cols);
    const cellW = isMulti ? MULTI_SVG_CELL_W : Math.max(CANVAS_WIDTH_PX, this.canvas?.width ?? CANVAS_WIDTH_PX);
    const cellH = isMulti ? MULTI_SVG_CELL_H : Math.max(CANVAS_HEIGHT_PX, this.canvas?.height ?? CANVAS_HEIGHT_PX);
    const bodyW = cols * cellW + (cols - 1) * MULTI_GAP_PX;
    const bodyH = rows * cellH + (rows - 1) * MULTI_GAP_PX;
    const totalW = bodyW + pad * 2;
    const totalH = headerOff + bodyH + (omitHeader ? pad : 32);

    const out: string[] = [
      `<?xml version="1.0" encoding="UTF-8"?>`,
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${totalW} ${totalH}" width="${totalW}" height="${totalH}">`,
      `<rect x="0" y="0" width="${totalW}" height="${totalH}" fill="${pal.outerBg}"/>`,
    ];
    if (!omitHeader) {
      out.push(renderMetadataCartoucheSvg(meta, totalW, pad, theme));
    }

    snapshots.forEach((snap, idx) => {
      const col = idx % cols;
      const row = Math.floor(idx / cols);
      const x = pad + col * (cellW + MULTI_GAP_PX);
      const y = headerOff + row * (cellH + MULTI_GAP_PX);
      this.appendPanelSvgOnRect(out, x, y, cellW, cellH, snap, isMulti, pal, theme);
    });

    const summary = this.statusEl?.textContent ?? "";
    if (summary && !omitHeader) {
      out.push(
        `<text x="${pad}" y="${headerOff + bodyH + 20}" font-family="system-ui,sans-serif" font-size="11" fill="${pal.axisText}">${escapeSvgText(summary)}</text>`,
      );
    }
    out.push(`</svg>`);
    return out.join("\n");
  }

  private async fetchSnapshot(
    kind: DiagnosticCurveKind,
    zMax: number,
    bins: number,
    rMax: number,
    selOnly: boolean,
  ): Promise<DiagnosticPanelSnapshot> {
    const labelKey = CURVE_LABEL_KEY_BY_KIND.get(kind) ?? "ui.diagnostics.title";
    const isGlobalCatalogStat =
      kind === "redshift_hist" ||
      kind === "radial_homogeneity" ||
      kind === "correlation_xi" ||
      kind === "correlation_xi_2d";
    if (isGlobalCatalogStat && this.callbacks?.isTiledPartialSample?.()) {
      return { kind, labelKey };
    }
    if (kind === "redshift_hist") {
      return {
        kind,
        labelKey,
        histogram: (await this.callbacks?.fetchRedshiftHistogram(bins, selOnly)) ?? null,
      };
    }
    if (kind === "radial_homogeneity") {
      const useFluxLimit = Boolean(this.schmidtToggleBox?.checked);
      const magLimit = Number(this.magLimitInput?.value ?? "19.5");
      const kAlpha = Number(this.kAlphaInput?.value ?? "-0.5");
      return {
        kind,
        labelKey,
        radial:
          (await this.callbacks?.fetchRadialHomogeneity(bins, selOnly, {
            useFluxLimit,
            magLimit: Number.isFinite(magLimit) ? magLimit : 19.5,
            kAlpha: Number.isFinite(kAlpha) ? kAlpha : -0.5,
          })) ?? null,
      };
    }
    if (kind === "volume_distortion") {
      return {
        kind,
        labelKey,
        curveA: (await this.callbacks?.fetchVolumeDistortion(zMax)) ?? null,
        curveB: null,
      };
    }
    if (kind === "correlation_xi") {
      const useExternalRandoms = this.externalRandomCount > 0;
      const empiricalNz = !useExternalRandoms && Boolean(this.empiricalNzBox?.checked);
      return {
        kind,
        labelKey,
        correlation:
          (await this.callbacks?.fetchCorrelationXi(bins, rMax, selOnly, {
            empiricalNz,
            useExternalRandoms,
          })) ?? null,
      };
    }
    if (kind === "correlation_xi_2d") {
      const useExternalRandoms = this.externalRandomCount > 0;
      const empiricalNz = !useExternalRandoms && Boolean(this.empiricalNzBox?.checked);
      const gridBins = Math.max(
        MIN_CORR2D_GRID_BINS,
        Math.min(
          MAX_CORR2D_GRID_BINS,
          bins === DEFAULT_HIST_BINS ? DEFAULT_CORR2D_GRID_BINS : bins,
        ),
      );
      return {
        kind,
        labelKey,
        correlation2d:
          (await this.callbacks?.fetchCorrelationXi2d(gridBins, rMax, selOnly, {
            empiricalNz,
            useExternalRandoms,
          })) ?? null,
      };
    }
    const [curveA, curveB] = await Promise.all([
      Promise.resolve(this.callbacks?.fetchCurve("A", kind, zMax) ?? null),
      this.abEnabled
        ? Promise.resolve(this.callbacks?.fetchCurve("B", kind, zMax) ?? null)
        : Promise.resolve(null),
    ]);
    return { kind, labelKey, curveA, curveB };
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
    const title =
      this.multiMode && this.lastSnapshots.length > 1
        ? `${t("ui.diagnostics.title")} — ${t("ui.diagnostics.multi_mode")}`
        : (this.kindSelect?.selectedOptions[0]?.textContent ?? t("ui.diagnostics.title"));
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
    const activeKinds = this.activeKinds();
    if (
      activeKinds.includes("redshift_hist") ||
      activeKinds.includes("radial_homogeneity") ||
      activeKinds.includes("correlation_xi") ||
      activeKinds.includes("correlation_xi_2d")
    ) {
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

  private activeKinds(): DiagnosticCurveKind[] {
    if (!this.multiMode) {
      return [(this.kindSelect?.value ?? "distance") as DiagnosticCurveKind];
    }
    return CURVE_DEFS.map((d) => d.kind).filter((k) => this.selectedKinds.has(k));
  }

  refresh(): void {
    if (!this.callbacks || !this.canvas || !this.ctx || !this.kindSelect || !this.zMaxInput) {
      return;
    }
    const seq = ++this.refreshSeq;
    const kinds = this.activeKinds();
    const hasHist = kinds.includes("redshift_hist") || kinds.includes("radial_homogeneity");
    const hasCorr = kinds.includes("correlation_xi") || kinds.includes("correlation_xi_2d");
    const hasCosmo = kinds.some(
      (k) =>
        k !== "redshift_hist" &&
        k !== "radial_homogeneity" &&
        k !== "correlation_xi" &&
        k !== "correlation_xi_2d",
    );
    const hasCatalogStat = hasHist || hasCorr;

    const hasRadial = kinds.includes("radial_homogeneity");
    if (this.zMaxWrap) this.zMaxWrap.hidden = !hasCosmo;
    if (this.rMaxWrap) this.rMaxWrap.hidden = !hasCorr;
    if (this.binsWrap) this.binsWrap.hidden = !hasCatalogStat;
    if (this.selectionOnlyRow) this.selectionOnlyRow.hidden = !hasCatalogStat;
    if (this.schmidtRow) this.schmidtRow.hidden = !hasRadial;
    if (this.corrOptionsRow) this.corrOptionsRow.hidden = !hasCorr;
    if (this.legendObsItem) this.legendObsItem.hidden = !hasHist;

    const isTiledPartial = Boolean(this.callbacks?.isTiledPartialSample?.());
    const hasStratified = Boolean(this.callbacks?.hasStratifiedSample?.());
    if (this.tiledGuardBannerEl && this.tiledGuardMsgEl && this.stratifiedBtn) {
      if (hasCatalogStat && isTiledPartial) {
        this.tiledGuardBannerEl.hidden = false;
        this.tiledGuardMsgEl.textContent = t("ui.diagnostics.tiled_warning");
        this.stratifiedBtn.hidden = false;
      } else if (hasCatalogStat && hasStratified) {
        this.tiledGuardBannerEl.hidden = false;
        this.tiledGuardMsgEl.textContent = t("ui.diagnostics.stratified_active", {
          count: this.callbacks?.getStratifiedSampleCount?.() ?? 0,
        });
        this.stratifiedBtn.hidden = false;
      } else {
        this.tiledGuardBannerEl.hidden = true;
      }
    }

    const zMax = Math.max(0.2, Number(this.zMaxInput.value) || DEFAULT_Z_MAX);
    const bins = Math.max(
      MIN_HIST_BINS,
      Math.min(MAX_HIST_BINS, Math.round(Number(this.binsInput?.value) || DEFAULT_HIST_BINS)),
    );
    if (this.binsInput) this.binsInput.value = String(bins);
    const rMax = Math.max(0, Number(this.rMaxInput?.value) || DEFAULT_CORR_RMAX_MPC);
    const selOnly = Boolean(this.hasSelection && this.selectionOnlyBox?.checked);

    const run = Promise.all(
      kinds.map((kind) => this.fetchSnapshot(kind, zMax, bins, rMax, selOnly)),
    ).then((snapshots) => {
      if (seq !== this.refreshSeq || !this.canvas || !this.ctx) {
        return;
      }
      this.lastSnapshots = snapshots;
      this.renderSnapshots(snapshots);
    });
    this.pendingRefresh = run;
  }

  private renderSnapshots(snapshots: DiagnosticPanelSnapshot[]): void {
    const canvas = this.canvas;
    const ctx = this.ctx;
    if (!canvas || !ctx || snapshots.length === 0) {
      return;
    }
    const w = canvas.width;
    const h = canvas.height;
    if (w <= 0 || h <= 0) {
      return;
    }
    ctx.fillStyle = BG_COLOR;
    ctx.fillRect(0, 0, w, h);

    const isMulti = this.multiMode && snapshots.length > 1;
    const cols = isMulti ? 2 : 1;
    const rows = Math.ceil(snapshots.length / cols);
    const gap = isMulti ? MULTI_GAP_PX : 0;
    const cellW = Math.floor((w - gap * (cols - 1)) / cols);
    const cellH = Math.floor((h - gap * (rows - 1)) / rows);

    const notes: string[] = [];
    snapshots.forEach((snap, idx) => {
      const col = idx % cols;
      const row = Math.floor(idx / cols);
      const rx = col * (cellW + gap);
      const ry = row * (cellH + gap);
      const note = this.drawPanelOnCanvasRect(ctx, rx, ry, cellW, cellH, snap, isMulti);
      if (note) {
        notes.push(note);
      }
    });

    if (this.statusEl) {
      this.statusEl.textContent = isMulti ? notes.join(" · ") : (notes[0] ?? "");
    }
  }

  private drawPlotFrame(
    ctx: CanvasRenderingContext2D,
    rx: number,
    ry: number,
    w: number,
    h: number,
    padTop: number,
    xMin: number,
    xMax: number,
    yMin: number,
    yMax: number,
  ): { toCanvas: (x: number, y: number) => [number, number] } {
    const plotW = Math.max(10, w - PAD_LEFT_PX - PAD_RIGHT_PX);
    const plotH = Math.max(10, h - padTop - PAD_BOTTOM_PX);
    const xSpan = Math.max(1e-9, xMax - xMin);
    const ySpan = Math.max(1e-9, yMax - yMin);

    const toCanvas = (x: number, y: number): [number, number] => [
      rx + PAD_LEFT_PX + ((x - xMin) / xSpan) * plotW,
      ry + padTop + (1 - (y - yMin) / ySpan) * plotH,
    ];

    ctx.strokeStyle = GRID_COLOR;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let i = 0; i <= 4; i += 1) {
      const gx = rx + PAD_LEFT_PX + (i / 4) * plotW;
      const gy = ry + padTop + (i / 4) * plotH;
      ctx.moveTo(gx, ry + padTop);
      ctx.lineTo(gx, ry + padTop + plotH);
      ctx.moveTo(rx + PAD_LEFT_PX, gy);
      ctx.lineTo(rx + PAD_LEFT_PX + plotW, gy);
    }
    ctx.stroke();

    ctx.fillStyle = AXIS_COLOR;
    ctx.font = "10px system-ui, sans-serif";
    ctx.textAlign = "right";
    ctx.fillText(yMax.toPrecision(3), rx + PAD_LEFT_PX - 4, ry + padTop + 8);
    ctx.fillText(yMin.toPrecision(3), rx + PAD_LEFT_PX - 4, ry + padTop + plotH);
    ctx.textAlign = "center";
    ctx.fillText(xMin.toPrecision(3), rx + PAD_LEFT_PX + 8, ry + h - 6);
    ctx.fillText(xMax.toPrecision(3), rx + PAD_LEFT_PX + plotW - 10, ry + h - 6);

    return { toCanvas };
  }

  private drawPanelOnCanvasRect(
    ctx: CanvasRenderingContext2D,
    rx: number,
    ry: number,
    w: number,
    h: number,
    snap: DiagnosticPanelSnapshot,
    showTitle: boolean,
  ): string {
    const padTop = showTitle ? PAD_TOP_TITLE_PX : PAD_TOP_SINGLE_PX;
    if (showTitle) {
      ctx.strokeStyle = PANEL_BORDER_COLOR;
      ctx.lineWidth = 1;
      ctx.strokeRect(rx + 0.5, ry + 0.5, Math.max(1, w - 1), Math.max(1, h - 1));
      ctx.fillStyle = "#cbd5e1";
      ctx.font = "600 11px system-ui, sans-serif";
      ctx.textAlign = "left";
      ctx.fillText(t(snap.labelKey), rx + 8, ry + 16, Math.max(40, w - 16));
    }

    const drawEmpty = (msg: string): string => {
      if (showTitle) {
        ctx.fillStyle = AXIS_COLOR;
        ctx.font = "10.5px system-ui, sans-serif";
        ctx.textAlign = "center";
        ctx.fillText(msg, rx + w / 2, ry + h / 2, Math.max(40, w - 20));
        return "";
      }
      return msg;
    };

    if (snap.kind === "redshift_hist") {
      const hist = snap.histogram ?? null;
      if (!hist || hist.total_count === 0 || hist.bins.length === 0) {
        return drawEmpty(t("ui.diagnostics.no_catalog"));
      }
      let yMax = 1;
      for (const bin of hist.bins) {
        if (bin.observed_count > yMax) yMax = bin.observed_count;
        if (bin.expected_a !== null && bin.expected_a > yMax) yMax = bin.expected_a;
        if (bin.expected_b !== null && bin.expected_b > yMax) yMax = bin.expected_b;
      }
      const { toCanvas } = this.drawPlotFrame(ctx, rx, ry, w, h, padTop, hist.z_min, hist.z_max, 0, yMax);
      const [, yZero] = toCanvas(hist.z_min, 0);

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
      const summary = t("ui.diagnostics.hist_summary", {
        count: hist.total_count,
        zMin: hist.z_min.toFixed(2),
        zMax: hist.z_max.toFixed(2),
      });
      if (!okA) {
        return `${summary} · ${t("ui.slot.a.label")} : ${t("ui.diagnostics.unavailable")}`;
      }
      if (this.abEnabled && !okB) {
        return `${summary} · ${t("ui.slot.b.label")} : ${t("ui.diagnostics.unavailable")}`;
      }
      return summary;
    }

    if (snap.kind === "radial_homogeneity") {
      const rep = snap.radial ?? null;
      if (!rep || rep.total_count < 2 || rep.bins.length === 0 || rep.v_vmax_mean_a === null) {
        return drawEmpty(t("ui.diagnostics.no_pairs"));
      }
      let yMax = Math.max(0.05, rep.bins[0].expected_fraction * 1.5);
      for (const bin of rep.bins) {
        if (bin.observed_fraction_a !== null) yMax = Math.max(yMax, bin.observed_fraction_a);
        if (bin.observed_fraction_b !== null) yMax = Math.max(yMax, bin.observed_fraction_b);
      }
      yMax *= 1.08;
      const { toCanvas } = this.drawPlotFrame(ctx, rx, ry, w, h, padTop, 0, 1, 0, yMax);
      const [, yZero] = toCanvas(0, 0);

      ctx.fillStyle = HIST_BAR_COLOR;
      ctx.strokeStyle = HIST_BAR_STROKE;
      ctx.lineWidth = 1;
      for (const bin of rep.bins) {
        const fracA = bin.observed_fraction_a ?? 0;
        const [x0, yTop] = toCanvas(bin.u_low, fracA);
        const [x1] = toCanvas(bin.u_high, 0);
        const bw = Math.max(1, x1 - x0 - 1);
        ctx.fillRect(x0, yTop, bw, Math.max(0, yZero - yTop));
        if (fracA > 0) {
          ctx.strokeRect(x0, yTop, bw, Math.max(0, yZero - yTop));
        }
      }

      const [ux0, uyExp] = toCanvas(0, rep.bins[0].expected_fraction);
      const [ux1] = toCanvas(1, rep.bins[0].expected_fraction);
      ctx.save();
      ctx.strokeStyle = ZERO_LINE_COLOR;
      ctx.lineWidth = 1.5;
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(ux0, uyExp);
      ctx.lineTo(ux1, uyExp);
      ctx.stroke();
      ctx.restore();

      if (this.abEnabled && rep.v_vmax_mean_b !== null) {
        ctx.strokeStyle = this.colorB;
        ctx.lineWidth = 2;
        ctx.setLineDash([5, 3]);
        ctx.beginPath();
        let started = false;
        for (const bin of rep.bins) {
          if (bin.observed_fraction_b === null) continue;
          const [bx, by] = toCanvas(0.5 * (bin.u_low + bin.u_high), bin.observed_fraction_b);
          if (!started) {
            ctx.moveTo(bx, by);
            started = true;
          } else {
            ctx.lineTo(bx, by);
          }
        }
        ctx.stroke();
        ctx.setLineDash([]);
      }

      const summary = t("ui.diagnostics.radial_summary", {
        valid: rep.valid_count_a,
        total: rep.total_count,
        mean: rep.v_vmax_mean_a.toFixed(3),
        sigma: (rep.v_vmax_sigma_a ?? 0).toFixed(3),
        ks: (rep.ks_stat_a ?? 0).toFixed(3),
        chi2: (rep.chi2_reduced_a ?? 0).toFixed(2),
      });
      const bPart =
        this.abEnabled && rep.v_vmax_mean_b !== null ? ` · B=${rep.v_vmax_mean_b.toFixed(3)}` : "";
      const modeNote = rep.flux_limited
        ? t("ui.diagnostics.radial_flux_tag", {
            magLim: (Number(this.magLimitInput?.value ?? "19.5") || 19.5).toFixed(2),
            alpha: (Number(this.kAlphaInput?.value ?? "-0.5") || -0.5).toFixed(2),
          })
        : t("ui.diagnostics.radial_volume_warning");
      return `${summary}${bPart} · ${modeNote}`;
    }

    if (snap.kind === "correlation_xi") {
      const report = snap.correlation ?? null;
      if (!report || report.bins.length === 0 || report.total_count < 2) {
        return drawEmpty(t("ui.diagnostics.no_pairs"));
      }
      let yMin = -0.25;
      let yMax = 0.25;
      for (const bin of report.bins) {
        if (bin.xi_a !== null) {
          const sig = corrBinError(bin) ?? 0;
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
        rx,
        ry,
        w,
        h,
        padTop,
        0,
        report.r_max_mpc,
        yMin - yPad,
        yMax + yPad,
      );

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

      ctx.save();
      ctx.strokeStyle = this.colorA;
      ctx.globalAlpha = 0.45;
      ctx.lineWidth = 1.25;
      ctx.beginPath();
      for (const bin of report.bins) {
        const sig = corrBinError(bin);
        if (bin.xi_a === null || sig === null) continue;
        const [px, yLo] = toCanvas(bin.r_mid_mpc, bin.xi_a - sig);
        const [, yHi] = toCanvas(bin.r_mid_mpc, bin.xi_a + sig);
        ctx.moveTo(px, yLo);
        ctx.lineTo(px, yHi);
      }
      ctx.stroke();
      ctx.restore();

      const drawXi = (pick: (b: CorrelationBinDto) => number | null, color: string, dash: number[]): void => {
        const pts: [number, number][] = [];
        for (const bin of report.bins) {
          const val = pick(bin);
          if (val !== null) pts.push(toCanvas(bin.r_mid_mpc, val));
        }
        if (pts.length === 0) return;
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
      };

      drawXi((b) => b.xi_a, this.colorA, []);
      if (this.abEnabled) drawXi((b) => b.xi_b, this.colorB, [5, 3]);

      const base = t("ui.diagnostics.corr_summary", {
        sampled: report.sampled_count,
        total: report.total_count,
        random: report.random_count,
        rMax: Math.round(report.r_max_mpc),
        meanXi: report.mean_xi_a !== null ? report.mean_xi_a.toFixed(2) : t("ui.ab.na"),
        peakSig:
          report.peak_significance !== null ? report.peak_significance.toFixed(1) : t("ui.ab.na"),
      });
      if (report.radial_selection === "external_catalog") {
        return `${base} · ${t("ui.diagnostics.corr_external_tag")}`;
      }
      return report.radial_selection === "empirical_smoothed_nz"
        ? `${base} · ${t("ui.diagnostics.corr_nz_tag")}`
        : base;
    }

    if (snap.kind === "correlation_xi_2d") {
      const rep2d = snap.correlation2d ?? null;
      if (!rep2d || rep2d.cells.length === 0 || rep2d.total_count < 2) {
        return drawEmpty(t("ui.diagnostics.no_pairs"));
      }
      const vMax = Math.max(0.25, rep2d.max_abs_xi_a ?? 0.25);
      const cbMargin = 38;
      const plotW = Math.max(10, w - PAD_LEFT_PX - PAD_RIGHT_PX - cbMargin);
      const plotH = Math.max(10, h - padTop - PAD_BOTTOM_PX);
      const cellW = plotW / Math.max(1, rep2d.bins_perp);
      const cellH = plotH / Math.max(1, rep2d.bins_para);

      for (const cell of rep2d.cells) {
        const x0 = rx + PAD_LEFT_PX + cell.rp_bin * cellW;
        const y0 = ry + padTop + (rep2d.bins_para - 1 - cell.pi_bin) * cellH;
        ctx.fillStyle =
          cell.xi_a === null ? "#111827" : divergingHeatmapColor(cell.xi_a, vMax, false);
        ctx.fillRect(x0, y0, cellW + 0.5, cellH + 0.5);
      }

      // Frame + isotropy diagonal (r_perp == r_para)
      ctx.strokeStyle = GRID_COLOR;
      ctx.lineWidth = 1;
      ctx.strokeRect(rx + PAD_LEFT_PX, ry + padTop, plotW, plotH);
      ctx.save();
      ctx.strokeStyle = "rgba(226, 232, 240, 0.5)";
      ctx.setLineDash([4, 3]);
      ctx.beginPath();
      ctx.moveTo(rx + PAD_LEFT_PX, ry + padTop + plotH);
      ctx.lineTo(rx + PAD_LEFT_PX + plotW, ry + padTop);
      ctx.stroke();
      ctx.restore();

      // Vertical diverging colorbar on the right edge
      const cbX = rx + PAD_LEFT_PX + plotW + 8;
      const cbW = 8;
      const cbSteps = 16;
      const stepH = plotH / cbSteps;
      for (let s = 0; s < cbSteps; s += 1) {
        const val = vMax * (1 - (2 * (s + 0.5)) / cbSteps);
        ctx.fillStyle = divergingHeatmapColor(val, vMax, false);
        ctx.fillRect(cbX, ry + padTop + s * stepH, cbW, stepH + 0.5);
      }
      ctx.fillStyle = AXIS_COLOR;
      ctx.font = "9.5px system-ui, sans-serif";
      ctx.textAlign = "left";
      ctx.fillText(`+${vMax.toFixed(1)}`, cbX + cbW + 3, ry + padTop + 8);
      ctx.fillText("0", cbX + cbW + 3, ry + padTop + plotH / 2 + 3);
      ctx.fillText(`-${vMax.toFixed(1)}`, cbX + cbW + 3, ry + padTop + plotH);

      ctx.textAlign = "right";
      ctx.fillText(rep2d.r_para_max_mpc.toPrecision(3), rx + PAD_LEFT_PX - 4, ry + padTop + 8);
      ctx.fillText("0", rx + PAD_LEFT_PX - 4, ry + padTop + plotH);
      ctx.textAlign = "center";
      ctx.fillText("0", rx + PAD_LEFT_PX + 8, ry + h - 6);
      ctx.fillText("r⊥ [Mpc]", rx + PAD_LEFT_PX + plotW / 2, ry + h - 6);
      ctx.fillText(
        rep2d.r_perp_max_mpc.toPrecision(3),
        rx + PAD_LEFT_PX + plotW - 10,
        ry + h - 6,
      );

      const base2d = t("ui.diagnostics.corr2d_summary", {
        sampled: rep2d.sampled_count,
        total: rep2d.total_count,
        grid: rep2d.bins_perp,
        rMax: Math.round(rep2d.r_perp_max_mpc),
        maxXi: vMax.toFixed(2),
      });
      if (rep2d.radial_selection === "external_catalog") {
        return `${base2d} · ${t("ui.diagnostics.corr_external_tag")}`;
      }
      return rep2d.radial_selection === "empirical_smoothed_nz"
        ? `${base2d} · ${t("ui.diagnostics.corr_nz_tag")}`
        : base2d;
    }

    const curveA = snap.curveA ?? null;
    const curveB = snap.curveB ?? null;
    const allPts = [...(curveA?.points ?? []), ...(curveB?.points ?? [])];
    if (allPts.length < 2) {
      return drawEmpty(t("ui.diagnostics.unavailable"));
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
    if (snap.kind === "volume_distortion") {
      yMin = Math.min(yMin, 1.0);
      yMax = Math.max(yMax, 1.0);
    } else if (yMin > 0 && yMin < 0.25 * yMax) {
      yMin = 0;
    }

    const { toCanvas } = this.drawPlotFrame(ctx, rx, ry, w, h, padTop, xMin, xMax, yMin, yMax);
    if (snap.kind === "volume_distortion") {
      const [x0, yOne] = toCanvas(xMin, 1);
      const [x1] = toCanvas(xMax, 1);
      ctx.save();
      ctx.strokeStyle = ZERO_LINE_COLOR;
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(x0, yOne);
      ctx.lineTo(x1, yOne);
      ctx.stroke();
      ctx.restore();
    }
    const drawCurve = (curve: Curve2DDto | null, color: string, dash: number[]): void => {
      if (!curve || curve.points.length < 2) return;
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
    drawCurve(curveA, this.colorA, []);
    drawCurve(curveB, this.colorB, [5, 3]);

    return this.abEnabled && !curveB && !showTitle
      ? `${t("ui.slot.b.label")} : ${t("ui.diagnostics.unavailable")}`
      : "";
  }

  private appendPanelSvgOnRect(
    out: string[],
    rx: number,
    ry: number,
    w: number,
    h: number,
    snap: DiagnosticPanelSnapshot,
    showTitle: boolean,
    pal: SvgThemePalette,
    theme: SvgTheme,
  ): void {
    const padTop = showTitle ? PAD_TOP_TITLE_PX : PAD_TOP_SINGLE_PX;
    const plotW = Math.max(10, w - PAD_LEFT_PX - PAD_RIGHT_PX);
    const plotH = Math.max(10, h - padTop - PAD_BOTTOM_PX);
    const colA = theme === "light" ? pal.modelA : this.colorA;
    const colB = theme === "light" ? pal.modelB : this.colorB;
    out.push(
      `<svg x="${rx}" y="${ry}" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">`,
      `<rect x="0" y="0" width="${w}" height="${h}" fill="${pal.plotBg}" stroke="${pal.border}" stroke-width="1"/>`,
    );
    if (showTitle) {
      out.push(
        `<text x="8" y="16" font-family="system-ui,sans-serif" font-size="11" font-weight="600" fill="${pal.subText}">${escapeSvgText(t(snap.labelKey))}</text>`,
      );
    }

    const addFrame = (
      xMin: number,
      xMax: number,
      yMin: number,
      yMax: number,
    ): ((x: number, y: number) => [number, number]) => {
      const xSpan = Math.max(1e-9, xMax - xMin);
      const ySpan = Math.max(1e-9, yMax - yMin);
      for (let i = 0; i <= 4; i += 1) {
        const gx = PAD_LEFT_PX + (i / 4) * plotW;
        const gy = padTop + (i / 4) * plotH;
        out.push(
          `<line x1="${gx.toFixed(1)}" y1="${padTop}" x2="${gx.toFixed(1)}" y2="${padTop + plotH}" stroke="${pal.grid}" stroke-opacity="0.25"/>`,
          `<line x1="${PAD_LEFT_PX}" y1="${gy.toFixed(1)}" x2="${PAD_LEFT_PX + plotW}" y2="${gy.toFixed(1)}" stroke="${pal.grid}" stroke-opacity="0.25"/>`,
        );
      }
      out.push(
        `<text x="${PAD_LEFT_PX - 4}" y="${padTop + 8}" text-anchor="end" font-family="system-ui,sans-serif" font-size="10" fill="${pal.axisText}">${escapeSvgText(yMax.toPrecision(3))}</text>`,
        `<text x="${PAD_LEFT_PX - 4}" y="${padTop + plotH}" text-anchor="end" font-family="system-ui,sans-serif" font-size="10" fill="${pal.axisText}">${escapeSvgText(yMin.toPrecision(3))}</text>`,
        `<text x="${PAD_LEFT_PX + 8}" y="${h - 6}" text-anchor="middle" font-family="system-ui,sans-serif" font-size="10" fill="${pal.axisText}">${escapeSvgText(xMin.toPrecision(3))}</text>`,
        `<text x="${PAD_LEFT_PX + plotW - 10}" y="${h - 6}" text-anchor="middle" font-family="system-ui,sans-serif" font-size="10" fill="${pal.axisText}">${escapeSvgText(xMax.toPrecision(3))}</text>`,
      );
      return (x: number, y: number): [number, number] => [
        PAD_LEFT_PX + ((x - xMin) / xSpan) * plotW,
        padTop + (1 - (y - yMin) / ySpan) * plotH,
      ];
    };

    if (snap.kind === "redshift_hist" && snap.histogram && snap.histogram.bins.length > 0) {
      const hist = snap.histogram;
      let yMax = 1;
      for (const bin of hist.bins) {
        if (bin.observed_count > yMax) yMax = bin.observed_count;
        if (bin.expected_a !== null && bin.expected_a > yMax) yMax = bin.expected_a;
        if (bin.expected_b !== null && bin.expected_b > yMax) yMax = bin.expected_b;
      }
      const toPt = addFrame(hist.z_min, hist.z_max, 0, yMax);
      const [, yZero] = toPt(hist.z_min, 0);
      for (const bin of hist.bins) {
        const [x0, yTop] = toPt(bin.z_low, bin.observed_count);
        const [x1] = toPt(bin.z_high, 0);
        const bw = Math.max(1, x1 - x0 - 1);
        const bh = Math.max(0, yZero - yTop);
        out.push(
          `<rect x="${x0.toFixed(1)}" y="${yTop.toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" fill="${pal.histFill}" fill-opacity="0.48" stroke="${pal.histStroke}" stroke-opacity="0.85"/>`,
        );
      }
      const addExpected = (pick: (b: RedshiftHistogramBinDto) => number | null, color: string, dash: string): void => {
        const pts: string[] = [];
        for (const bin of hist.bins) {
          const val = pick(bin);
          if (val === null) return;
          const [px, py] = toPt(0.5 * (bin.z_low + bin.z_high), val);
          pts.push(`${px.toFixed(1)},${py.toFixed(1)}`);
        }
        if (pts.length >= 2) {
          const dashAttr = dash ? ` stroke-dasharray="${dash}"` : "";
          out.push(`<polyline fill="none" stroke="${color}" stroke-width="2"${dashAttr} points="${pts.join(" ")}"/>`);
        }
      };
      addExpected((b) => b.expected_a, colA, "");
      if (this.abEnabled) addExpected((b) => b.expected_b, colB, "5 3");
    } else if (
      snap.kind === "radial_homogeneity" &&
      snap.radial &&
      snap.radial.bins.length > 0 &&
      snap.radial.v_vmax_mean_a !== null
    ) {
      const rep = snap.radial;
      let yMax = Math.max(0.05, rep.bins[0].expected_fraction * 1.5);
      for (const bin of rep.bins) {
        if (bin.observed_fraction_a !== null) yMax = Math.max(yMax, bin.observed_fraction_a);
        if (bin.observed_fraction_b !== null) yMax = Math.max(yMax, bin.observed_fraction_b);
      }
      const toPt = addFrame(0, 1, 0, yMax * 1.08);
      const [, yZero] = toPt(0, 0);
      for (const bin of rep.bins) {
        const fracA = bin.observed_fraction_a ?? 0;
        const [x0, yTop] = toPt(bin.u_low, fracA);
        const [x1] = toPt(bin.u_high, 0);
        const bw = Math.max(1, x1 - x0 - 1);
        const bh = Math.max(0, yZero - yTop);
        out.push(
          `<rect x="${x0.toFixed(1)}" y="${yTop.toFixed(1)}" width="${bw.toFixed(1)}" height="${bh.toFixed(1)}" fill="${pal.histFill}" fill-opacity="0.48" stroke="${pal.histStroke}" stroke-opacity="0.85"/>`,
        );
      }
      const [ux0, uyExp] = toPt(0, rep.bins[0].expected_fraction);
      const [ux1] = toPt(1, rep.bins[0].expected_fraction);
      out.push(
        `<line x1="${ux0.toFixed(1)}" y1="${uyExp.toFixed(1)}" x2="${ux1.toFixed(1)}" y2="${uyExp.toFixed(1)}" stroke="${pal.grid}" stroke-opacity="0.65" stroke-dasharray="4 4"/>`,
      );
      if (this.abEnabled && rep.v_vmax_mean_b !== null) {
        const pts: string[] = [];
        for (const bin of rep.bins) {
          if (bin.observed_fraction_b === null) continue;
          const [px, py] = toPt(0.5 * (bin.u_low + bin.u_high), bin.observed_fraction_b);
          pts.push(`${px.toFixed(1)},${py.toFixed(1)}`);
        }
        if (pts.length >= 2) {
          out.push(
            `<polyline fill="none" stroke="${colB}" stroke-width="2" stroke-dasharray="5 3" points="${pts.join(" ")}"/>`,
          );
        }
      }
    } else if (snap.kind === "correlation_xi" && snap.correlation && snap.correlation.bins.length > 0) {
      const report = snap.correlation;
      let yMin = -0.25;
      let yMax = 0.25;
      for (const bin of report.bins) {
        if (bin.xi_a !== null) {
          const sig = corrBinError(bin) ?? 0;
          yMin = Math.min(yMin, bin.xi_a - sig);
          yMax = Math.max(yMax, bin.xi_a + sig);
        }
        if (bin.xi_b !== null) {
          yMin = Math.min(yMin, bin.xi_b);
          yMax = Math.max(yMax, bin.xi_b);
        }
      }
      const yPad = (yMax - yMin) * 0.08;
      const toPt = addFrame(0, report.r_max_mpc, yMin - yPad, yMax + yPad);
      const [xz0, yz] = toPt(0, 0);
      const [xz1] = toPt(report.r_max_mpc, 0);
      out.push(
        `<line x1="${xz0.toFixed(1)}" y1="${yz.toFixed(1)}" x2="${xz1.toFixed(1)}" y2="${yz.toFixed(1)}" stroke="${pal.grid}" stroke-opacity="0.55" stroke-dasharray="4 4"/>`,
      );
      for (const bin of report.bins) {
        const sig = corrBinError(bin);
        if (bin.xi_a !== null && sig !== null) {
          const [px, yLo] = toPt(bin.r_mid_mpc, bin.xi_a - sig);
          const [, yHi] = toPt(bin.r_mid_mpc, bin.xi_a + sig);
          out.push(
            `<line x1="${px.toFixed(1)}" y1="${yLo.toFixed(1)}" x2="${px.toFixed(1)}" y2="${yHi.toFixed(1)}" stroke="${colA}" stroke-opacity="0.45" stroke-width="1.25"/>`,
          );
        }
      }
      const addXi = (pick: (b: CorrelationBinDto) => number | null, color: string, dash: string): void => {
        const coords: [number, number][] = [];
        for (const bin of report.bins) {
          const val = pick(bin);
          if (val !== null) coords.push(toPt(bin.r_mid_mpc, val));
        }
        if (coords.length >= 2) {
          const dashAttr = dash ? ` stroke-dasharray="${dash}"` : "";
          out.push(
            `<polyline fill="none" stroke="${color}" stroke-width="2"${dashAttr} points="${coords.map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ")}"/>`,
          );
        }
        for (const [px, py] of coords) {
          out.push(`<circle cx="${px.toFixed(1)}" cy="${py.toFixed(1)}" r="2.5" fill="${color}"/>`);
        }
      };
      addXi((b) => b.xi_a, colA, "");
      if (this.abEnabled) addXi((b) => b.xi_b, colB, "5 3");
    } else if (
      snap.kind === "correlation_xi_2d" &&
      snap.correlation2d &&
      snap.correlation2d.cells.length > 0
    ) {
      const rep2d = snap.correlation2d;
      const vMax = Math.max(0.25, rep2d.max_abs_xi_a ?? 0.25);
      const lightBg = theme === "light";
      const cbMargin = 38;
      const hmW = Math.max(10, plotW - cbMargin);
      const cellW = hmW / Math.max(1, rep2d.bins_perp);
      const cellH = plotH / Math.max(1, rep2d.bins_para);
      for (const cell of rep2d.cells) {
        const x0 = PAD_LEFT_PX + cell.rp_bin * cellW;
        const y0 = padTop + (rep2d.bins_para - 1 - cell.pi_bin) * cellH;
        const fill =
          cell.xi_a === null
            ? lightBg
              ? "#e2e8f0"
              : "#111827"
            : divergingHeatmapColor(cell.xi_a, vMax, lightBg);
        out.push(
          `<rect x="${x0.toFixed(1)}" y="${y0.toFixed(1)}" width="${(cellW + 0.3).toFixed(1)}" height="${(cellH + 0.3).toFixed(1)}" fill="${fill}"/>`,
        );
      }
      out.push(
        `<rect x="${PAD_LEFT_PX}" y="${padTop}" width="${hmW.toFixed(1)}" height="${plotH.toFixed(1)}" fill="none" stroke="${pal.border}"/>`,
        `<line x1="${PAD_LEFT_PX}" y1="${(padTop + plotH).toFixed(1)}" x2="${(PAD_LEFT_PX + hmW).toFixed(1)}" y2="${padTop}" stroke="${pal.axisText}" stroke-opacity="0.55" stroke-dasharray="4 3"/>`,
      );
      const cbX = PAD_LEFT_PX + hmW + 8;
      const cbW = 8;
      const cbSteps = 12;
      const stepH = plotH / cbSteps;
      for (let s = 0; s < cbSteps; s += 1) {
        const val = vMax * (1 - (2 * (s + 0.5)) / cbSteps);
        out.push(
          `<rect x="${cbX.toFixed(1)}" y="${(padTop + s * stepH).toFixed(1)}" width="${cbW}" height="${(stepH + 0.4).toFixed(1)}" fill="${divergingHeatmapColor(val, vMax, lightBg)}"/>`,
        );
      }
      out.push(
        `<text x="${(cbX + cbW + 3).toFixed(1)}" y="${padTop + 8}" font-family="system-ui,sans-serif" font-size="9" fill="${pal.axisText}">+${vMax.toFixed(1)}</text>`,
        `<text x="${(cbX + cbW + 3).toFixed(1)}" y="${(padTop + plotH / 2 + 3).toFixed(1)}" font-family="system-ui,sans-serif" font-size="9" fill="${pal.axisText}">0</text>`,
        `<text x="${(cbX + cbW + 3).toFixed(1)}" y="${padTop + plotH}" font-family="system-ui,sans-serif" font-size="9" fill="${pal.axisText}">-${vMax.toFixed(1)}</text>`,
        `<text x="${PAD_LEFT_PX - 4}" y="${padTop + 8}" text-anchor="end" font-family="system-ui,sans-serif" font-size="10" fill="${pal.axisText}">${escapeSvgText(rep2d.r_para_max_mpc.toPrecision(3))}</text>`,
        `<text x="${PAD_LEFT_PX - 4}" y="${padTop + plotH}" text-anchor="end" font-family="system-ui,sans-serif" font-size="10" fill="${pal.axisText}">0</text>`,
        `<text x="${(PAD_LEFT_PX + hmW / 2).toFixed(1)}" y="${h - 6}" text-anchor="middle" font-family="system-ui,sans-serif" font-size="10" fill="${pal.axisText}">r⊥ [Mpc]</text>`,
      );
    } else {
      const allPts = [...(snap.curveA?.points ?? []), ...(snap.curveB?.points ?? [])];
      if (allPts.length >= 2) {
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
        if (snap.kind === "volume_distortion") {
          yMin = Math.min(yMin, 1.0);
          yMax = Math.max(yMax, 1.0);
        } else if (yMin > 0 && yMin < 0.25 * yMax) {
          yMin = 0;
        }
        const toPt = addFrame(xMin, xMax, yMin, yMax);
        if (snap.kind === "volume_distortion") {
          const [x0, yOne] = toPt(xMin, 1);
          const [x1] = toPt(xMax, 1);
          out.push(
            `<line x1="${x0.toFixed(1)}" y1="${yOne.toFixed(1)}" x2="${x1.toFixed(1)}" y2="${yOne.toFixed(1)}" stroke="${pal.grid}" stroke-opacity="0.55" stroke-dasharray="4 4"/>`,
          );
        }
        const addCurve = (curve: Curve2DDto | null | undefined, color: string, dash: string): void => {
          if (!curve || curve.points.length < 2) return;
          const pts = curve.points
            .map((pt) => {
              const [cx, cy] = toPt(pt.x, pt.y);
              return `${cx.toFixed(1)},${cy.toFixed(1)}`;
            })
            .join(" ");
          const dashAttr = dash ? ` stroke-dasharray="${dash}"` : "";
          out.push(`<polyline fill="none" stroke="${color}" stroke-width="2"${dashAttr} points="${pts}"/>`);
        };
        addCurve(snap.curveA, colA, "");
        if (this.abEnabled) addCurve(snap.curveB, colB, "5 3");
      }
    }
    out.push(`</svg>`);
  }
}
