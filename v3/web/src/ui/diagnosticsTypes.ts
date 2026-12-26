/**
 * Shared DTOs, plot constants, and color/error helpers for `DiagnosticsWindow`.
 */

import type { ExportMetadataHeader } from "../svgExport.js";
import type { Curve2DDto } from "./omegaPlane.js";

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
  | "correlation_xi_2d"
  | "hr_diagram";

export interface HrPointDto {
  color_index: number;
  abs_mag: number;
}

export interface HrDiagramReportDto {
  total_count: number;
  valid_count: number;
  color_min: number;
  color_max: number;
  abs_mag_min: number;
  abs_mag_max: number;
  points: HrPointDto[];
}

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
      | "hr_diagram"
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
  fetchHrDiagram?(
    selectionOnly: boolean,
  ): HrDiagramReportDto | null | Promise<HrDiagramReportDto | null>;
  loadRandomCatalogFile?(file: File): Promise<number>;
  clearRandomCatalog?(): Promise<void>;
  isTiledPartialSample?(): boolean;
  hasStratifiedSample?(): boolean;
  requestStratifiedSample?(): Promise<number>;
  getStratifiedSampleCount?(): number;
  getExportMetadata?: () => ExportMetadataHeader;
}

export interface DiagnosticPanelSnapshot {
  kind: DiagnosticCurveKind;
  labelKey: string;
  curveA?: Curve2DDto | null;
  curveB?: Curve2DDto | null;
  histogram?: RedshiftHistogramDto | null;
  radial?: RadialHomogeneityReportDto | null;
  correlation?: CorrelationReportDto | null;
  correlation2d?: Correlation2DReportDto | null;
  hrDiagram?: HrDiagramReportDto | null;
}

export const CURVE_DEFS: readonly { kind: DiagnosticCurveKind; labelKey: string; shortLabel: string }[] = [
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
  { kind: "hr_diagram", labelKey: "ui.diagnostics.kind.hr_diagram", shortLabel: "HR (M/C)" },
];

export const CURVE_LABEL_KEY_BY_KIND = new Map<DiagnosticCurveKind, string>(
  CURVE_DEFS.map((d) => [d.kind, d.labelKey]),
);

export const CANVAS_WIDTH_PX = 420;
export const CANVAS_HEIGHT_PX = 260;
export const MULTI_SVG_CELL_W = 340;
export const MULTI_SVG_CELL_H = 210;
export const MULTI_GAP_PX = 10;
export const PAD_LEFT_PX = 46;
export const PAD_RIGHT_PX = 12;
export const PAD_TOP_SINGLE_PX = 12;
export const PAD_TOP_TITLE_PX = 26;
export const PAD_BOTTOM_PX = 24;
export const DEFAULT_Z_MAX = 4.0;
export const DEFAULT_CORR_RMAX_MPC = 0;
export const DEFAULT_HIST_BINS = 24;
export const MIN_HIST_BINS = 4;
export const MAX_HIST_BINS = 80;
export const BG_COLOR = "#080a12";
export const PANEL_BORDER_COLOR = "#1e293b";
export const GRID_COLOR = "rgba(147, 161, 190, 0.18)";
export const ZERO_LINE_COLOR = "rgba(147, 161, 190, 0.55)";
export const AXIS_COLOR = "rgba(147, 161, 190, 0.65)";
export const HIST_BAR_COLOR = "rgba(147, 197, 253, 0.48)";
export const HIST_BAR_STROKE = "rgba(147, 197, 253, 0.85)";
export const DEFAULT_CORR2D_GRID_BINS = 12;
export const MIN_CORR2D_GRID_BINS = 4;
export const MAX_CORR2D_GRID_BINS = 20;

export function corrBinError(bin: CorrelationBinDto): number | null {
  const jk = bin.jackknife_sigma_a ?? null;
  if (jk !== null && bin.sigma_a !== null) return Math.max(jk, bin.sigma_a);
  return jk ?? bin.sigma_a;
}

export function divergingHeatmapColor(val: number, maxAbs: number, lightBg: boolean): string {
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

