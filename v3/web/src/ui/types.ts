/**
 * Public UI DTOs, controller interface, defaults, and angle/slider helpers.
 */

import type { Projection3DMode, ViewMode } from "../renderer/index.js";
import type { SvgTheme } from "../svgExport.js";
import type { Curve2DDto, OmegaPlaneCurvesDto, OmegaPlaneParams } from "./omegaPlane.js";

export type ModelSlot = "A" | "B";
export type ControlsTabId = "models" | "view" | "analysis";
export type AngleUnit = "deg" | "rad";

export interface IsotropicConeParams {
  enabled: boolean;
  count: number;
  zMin: number;
  zMax: number;
  centerRaDeg: number;
  centerDecDeg: number;
  halfAngleDeg: number;
  seed: number;
  sigmaVKmS: number;
}

export const DEFAULT_ISOTROPIC_PARAMS: IsotropicConeParams = {
  enabled: false,
  count: 2500,
  zMin: 0.01,
  zMax: 4.0,
  centerRaDeg: 0,
  centerDecDeg: 0,
  halfAngleDeg: 60,
  seed: 42,
  sigmaVKmS: 0,
};

export interface ParameterSpecDto {
  id: string;
  label: string;
  symbol: string;
  unit?: string | null;
  default_value: number;
  min: number;
  max: number;
  step: number;
}

export interface ComparisonReportDto {
  model_a_id: string;
  model_b_id: string;
  object_count: number;
  mean_relative_distance_diff: number | null;
  max_relative_distance_diff: number | null;
}

export interface ObserverFrameDeg {
  raDeg: number;
  decDeg: number;
  betaDeg: number;
}

export interface ObserverLocks {
  ra: boolean;
  dec: boolean;
  beta: boolean;
}

export interface SelectionSummaryDto {
  mask?: number[];
  selected_count: number;
  total_count: number;
  z_min: number | null;
  z_max: number | null;
  z_mean: number | null;
  centroid_ra_deg: number | null;
  centroid_dec_deg: number | null;
  centroid_xyz?: [number, number, number] | null;
  centroid_proj_xyzt?: [number, number, number, number] | null;
}

export interface CatalogObjectInfoDto {
  index: number;
  id?: string | null;
  ra_deg: number;
  dec_deg: number;
  redshift: number;
  magnitude?: number | null;
  comoving_distance_mpc?: number | null;
  angular_diameter_distance_mpc?: number | null;
  lookback_time_gyr?: number | null;
  cosmic_age_gyr?: number | null;
  kpc_per_arcsec?: number | null;
  parallax_mas?: number | null;
  distance_pc?: number | null;
  color_index?: number | null;
  galactic_l_deg?: number | null;
  galactic_b_deg?: number | null;
}

export interface RadialModeOptionDto {
  mode: RadialMode;
}

export type RadialMode = "comoving" | "angular_diameter";

export type TopologyMode = "none" | "flat_torus" | "poincare_s3";

export interface TopologyState {
  mode: TopologyMode;
  lxMpc: number;
  lyMpc: number;
  lzMpc: number;
  showWireframe: boolean;
  showReplicas: boolean;
}

export interface TopologyStatusDto {
  mode: string;
  lx_mpc: number;
  ly_mpc: number;
  lz_mpc: number;
  compatible: boolean;
  replica_shells: number;
  fundamental_volume_mpc3: number | null;
}

export interface EpochSliceState {
  enabled: boolean;
  minGyr: number;
  maxGyr: number;
  isolate: boolean;
}

export interface GeodesicMeasurementDto {
  first: CatalogObjectInfoDto;
  second: CatalogObjectInfoDto;
  distance_a_mpc: number;
  distance_b_mpc?: number | null;
  angular_separation_deg: number;
}

export interface SlotDomainStatusDto {
  total_count: number;
  valid_count: number;
  out_of_domain_count: number;
  valid_z_max: number | null;
  oob_min_z: number | null;
  oob_max_z: number | null;
  boundary_radius_mpc: number;
  angular_boundary_radius_mpc: number;
}

export interface UiCallbacks {
  onCatalogFileSelected: (file: File) => void;
  onLoadSampleCatalog: () => void;
  onOpenOnlineCatalog: () => void;
  onExportCatalog: () => void;
  onExportVotable?: () => void;
  onExportJson?: () => void;
  onRestoreCache: () => void;
  onModelChange: (slot: ModelSlot, modelId: string) => void;
  onParameterChange: (slot: ModelSlot, paramId: string, value: number) => void;
  onClosureTargetChange?: (slot: ModelSlot, paramId: string) => void;
  onFlatUniverseToggle?: (slot: ModelSlot, flat: boolean) => void;
  onMorphChange: (alpha: number) => void;
  onViewModeChange: (mode: ViewMode) => void;
  onProjection3dChange: (mode: Projection3DMode) => void;
  onAbToggle: (enabled: boolean) => void;
  onIsotropicChange: (params: IsotropicConeParams) => void;
  onFrameChange: (frame: ObserverFrameDeg) => void;
  onOmegaPlanePick: (om0: number, ode0: number) => void;
  onOmegaPlaneParamsChange?: (params: OmegaPlaneParams) => void;
  onEarthMarkerToggle?: (visible: boolean) => void;
  onLocalizeZoomToggle?: (enabled: boolean) => void;
  onHoverInfoToggle?: (enabled: boolean) => void;
  onSimbadLookupToggle?: (enabled: boolean) => void;
  onConstellationsToggle?: (visible: boolean) => void;
  onGalacticCenterToggle?: (visible: boolean) => void;
  onCenterOrigin?: () => void;
  onCenterEarth?: () => void;
  onCenterGalacticCenter?: () => void;
  onPlaceCameraOrigin?: () => void;
  onPlaceCameraEarth?: () => void;
  onCenterSelectionCamera?: () => void;
  onAngleUnitChange?: (unit: AngleUnit) => void;
  onZoomStepChange?: (step: number) => void;
  onDisplayCapChange?: (cap: number) => void;
  onSelectionModeToggle: (enabled: boolean) => void;
  onSelectionIsolateChange: (isolated: boolean) => void;
  onSelectionCenter: () => void;
  onSelectionClear: () => void;
  onRulerModeToggle: (enabled: boolean) => void;
  onRulerClear: () => void;
  onRadialModeChange?: (mode: RadialMode) => void;
  onEpochSliceChange?: (slice: EpochSliceState) => void;
  onTopologyChange?: (state: TopologyState) => void;
}

export interface ModelOptionDto {
  id: string;
  name_key: string;
  description_key: string;
}

export const SANDBOX_SLOT_B_ID = "sandbox_custom_b";
export const SANDBOX_SLOT_B_SUFFIX = " (B)";

export interface ClosureUiState {
  parameters: string[];
  target: string | null;
  flat_locked: boolean;
}

export interface UniverseUiController {
  mount(root: HTMLElement): void;
  setAvailableModels(
    models: Array<string | ModelOptionDto>,
    selectedA: string,
    selectedB: string,
  ): void;
  setModelParameters(
    slot: ModelSlot,
    specs: ParameterSpecDto[],
    closure?: ClosureUiState | null,
  ): void;
  setClosureState?(slot: ModelSlot, closure: ClosureUiState | null): void;
  syncParameterValues(slot: ModelSlot, values: Record<string, number>): void;
  setAbEnabled(enabled: boolean): void;
  setActiveTab(tab: ControlsTabId): void;
  setIsolateSelection(isolated: boolean): void;
  setRadialMode?(mode: RadialMode): void;
  setEpochBounds?(
    maxGyr: number | null,
    matchedCount: number | null,
    totalCount: number,
  ): void;
  setTopologyStatus?(status: TopologyStatusDto | null): void;
  setRulerState(
    first: CatalogObjectInfoDto | null,
    measurement: GeodesicMeasurementDto | null,
  ): void;
  setProjection3dVisible(visible: boolean): void;
  setProjection3dCurvedActive(curved: boolean): void;
  setOmegaPlaneCurves(curves: OmegaPlaneCurvesDto): void;
  setOmegaPlaneIsoAgeBand(
    center: Curve2DDto | null,
    low: Curve2DDto | null,
    high: Curve2DDto | null,
  ): void;
  setOmegaPlaneCausalCurve(curve: Curve2DDto | null): void;
  setOmegaPlaneCausalCount(count: number | null): void;
  setOmegaPlanePoint(om0: number, ode0: number): void;
  setCurvatureInfo(geomA: string, geomB?: string): void;
  setSelectionSummary(summary: SelectionSummaryDto | null): void;
  setFrameAngles(frame: ObserverFrameDeg): void;
  setViewState(
    viewMode: ViewMode,
    projection3d: Projection3DMode,
    morph: number,
    isoParams: IsotropicConeParams,
  ): void;
  setCatalogCount(count: number): void;
  setCachedCatalogInfo(count: number | null): void;
  setComparisonReport(report: ComparisonReportDto | null): void;
  refreshLocale(): void;
  applyFrameDelta(
    dRaDeg: number,
    dDecDeg: number,
    dBetaDeg: number,
    rawDxDeg?: number,
    rawDyDeg?: number,
  ): void;
}

export const MORPH_SLIDER_MIN = 0;
export const MORPH_SLIDER_MAX = 1;
export const MORPH_SLIDER_STEP = 0.01;
export const PERCENT_FACTOR = 100;
export const PERCENT_DECIMALS = 2;
export const FULL_CIRCLE_DEG = 360;
export const MIN_DEC_DEG = -90;
export const MAX_DEC_DEG = 90;
export const ANGLE_STEP_DEG = 0.5;
export const ANGLE_DECIMALS = 1;
export const RAD_DECIMALS = 3;
export const DEG_TO_RAD = Math.PI / 180;
export const DEFAULT_WHEEL_ZOOM_STEP = 1.15;

export function wrapDeg360(deg: number): number {
  const w = deg % FULL_CIRCLE_DEG;
  return w < 0 ? w + FULL_CIRCLE_DEG : w;
}

export function clampDecDeg(deg: number): number {
  return Math.max(MIN_DEC_DEG, Math.min(MAX_DEC_DEG, deg));
}

