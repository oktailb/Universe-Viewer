/**
 * Universe Viewer V3 frontend bootstrap.
 *
 * - Dynamically loads `uv-wasm` (`./wasm/uv_wasm.js`) when compiled.
 * - Mounts the WebGL2 morphing renderer and declarative A/B UI controller.
 * - Resolves all user-facing strings through `v3/config/i18n/fr.json`.
 */

import "./style.css";
import {
  SUPPORTED_LOCALES,
  activeLocale,
  formatErrorMessage,
  isLocaleCode,
  onLocaleChange,
  setLocale,
  t,
} from "./i18n.js";
import {
  DEFAULT_DISPLAY_PALETTE,
  WebGl2CosmographyRenderer,
  type DisplayPalette,
  type Projection3DMode,
  type ViewMode,
} from "./renderer/index.js";
import {
  DEFAULT_RENDER_APPEARANCE,
  computeScalarBounds,
  type RenderAppearance,
} from "./renderer/colormap.js";
import { decodeSceneHash, encodeSceneHash, type SceneShareState } from "./sceneState.js";
import type { ExportMetadataHeader } from "./svgExport.js";
import {
  printCompleteReport,
  type ReportMetadataDto,
  type ReportModelSlotData,
  type SandboxFormulaSnapshot,
} from "./reportExport.js";
import { mountColorsWindow, type ColorsWindowController } from "./ui/colorsWindow.js";
import { SixViewsGridRenderer, type AxisBoxSelection, type HypercubeAxis } from "./renderer/sixViews.js";
import {
  DEFAULT_ISOTROPIC_PARAMS,
  DomUniverseUiController,
  type AngleUnit,
  type CatalogObjectInfoDto,
  type ComparisonReportDto,
  type EpochSliceState,
  type GeodesicMeasurementDto,
  type IsotropicConeParams,
  type ModelOptionDto,
  type ModelSlot,
  type ObserverFrameDeg,
  type ParameterSpecDto,
  type RadialMode,
  type SelectionSummaryDto,
  type SlotDomainStatusDto,
  type TopologyState,
  type TopologyStatusDto,
} from "./ui/index.js";
import {
  DEFAULT_OMEGA_PLANE_PARAMS,
  OMEGA_PLANE_CAUSAL_SAMPLES,
  OMEGA_PLANE_OM_MAX,
  OMEGA_PLANE_SAMPLES,
  type Curve2DDto,
  type OmegaPlaneCurvesDto,
  type OmegaPlaneParams,
} from "./ui/omegaPlane.js";
import {
  DiagnosticsWindow,
  type Correlation2DReportDto,
  type CorrelationReportDto,
  type DiagnosticCurveKind,
  type RadialHomogeneityReportDto,
  type RedshiftHistogramDto,
} from "./ui/diagnosticsWindow.js";
import { bringFloatingWindowToFront } from "./ui/floatingWindow.js";
import { mountAboutWindow, type AboutWindowController } from "./ui/aboutWindow.js";
import {
  extractSyncStateFromText,
  serializeSyncHeader,
  type OnlineSyncState,
} from "./onlineCatalogs.js";
import {
  mountOnlineCatalogWindow,
  type OnlineCatalogController,
} from "./ui/onlineCatalogWindow.js";
import {
  mountSandboxWindow,
  type SandboxWindowController,
} from "./ui/sandboxWindow.js";
import {
  compressCatalogCsv,
  loadCachedCatalog,
  saveCachedCatalog,
  triggerBlobDownload,
  triggerDataUrlDownload,
} from "./catalogStorage.js";

const DEG_TO_RAD = Math.PI / 180;

const FORMAT_ASCII = "ascii_legacy";
const FORMAT_CSV = "csv";
const FORMAT_TSV = "tsv";
const FORMAT_JSON = "json";
const FORMAT_VOTABLE = "votable_xml";
const FORMAT_HTML = "html";
const FORMAT_FITS = "fits";

const DEFAULT_H0_GYR = 67.66;
const DIAGNOSTIC_CURVE_SAMPLES = 96;
const DIAGNOSTIC_A_MAX = 1.0;
const DIAGNOSTIC_MIN_A_MIN = 0.01;
const DIAGNOSTIC_MAX_A_MIN = 0.95;
const INITIAL_OBSERVER_FRAME_DEG: ObserverFrameDeg = { raDeg: 35, decDeg: 20, betaDeg: 0 };

interface WasmSessionHandle {
  list_model_ids(): string[];
  list_models?(): ModelOptionDto[];
  get_slot_model_id(slot: string): string;
  get_slot_geometry(slot: string): string;
  set_slot_model(slot: string, modelId: string): void;
  get_report_metadata(): ReportMetadataDto;
  get_model_parameters(slot: string): ParameterSpecDto[];
  get_model_parameter(slot: string, paramId: string): number;
  set_model_parameter(slot: string, paramId: string, value: number): void;
  load_catalog(raw: string, format: string): number;
  append_catalog(raw: string, format: string): number;
  append_catalog_dedup(raw: string, format: string): number;
  export_catalog_csv(mask: Uint8Array): string;
  export_catalog_votable_xml(mask: Uint8Array): string;
  export_catalog_json(mask: Uint8Array): string;
  load_catalog_bytes(bytes: Uint8Array, format: string): number;
  set_sandbox_model(
    slot: string,
    hubbleExpr: string | undefined,
    distanceExpr: string | undefined,
    h0: number,
  ): void;
  set_sandbox_config_json(slot: string, configJson: string): void;
  get_sandbox_config_json(): string | null | undefined;
  get_sandbox_config_json_for(slot: string): string | undefined;
  export_model_template_json(modelId: string): string;
  get_slot_equation_config_json(slot: string): string;
  object_count(): number;
  compute_positions_f32(slot: string): Float32Array;
  compute_positions_projected_f32(slot: string, projection: string): Float32Array;
  compute_positions_4d_f32(slot: string): Float32Array;
  compute_observer_basis_f32(
    slot: string,
    raRad: number,
    decRad: number,
    betaRad: number,
  ): Float32Array;
  compute_six_projections_f32(
    slot: string,
    raRad: number,
    decRad: number,
    betaRad: number,
  ): Float32Array;
  compute_object_scalars_f32(slot: string, metric: string): Float32Array;
  generate_isotropic_cone_f32(
    slot: string,
    count: number,
    zMin: number,
    zMax: number,
    centerRaRad: number,
    centerDecRad: number,
    halfAngleRad: number,
    seed: bigint,
    sigmaVKmS?: number,
  ): Float32Array;
  generate_isotropic_cone_projected_f32(
    slot: string,
    count: number,
    zMin: number,
    zMax: number,
    centerRaRad: number,
    centerDecRad: number,
    halfAngleRad: number,
    seed: bigint,
    projection: string,
    sigmaVKmS?: number,
  ): Float32Array;
  generate_isotropic_six_projections_f32(
    slot: string,
    count: number,
    zMin: number,
    zMax: number,
    centerRaRad: number,
    centerDecRad: number,
    halfAngleRad: number,
    seed: bigint,
    obsRaRad: number,
    obsDecRad: number,
    obsBetaRad: number,
    sigmaVKmS?: number,
  ): Float32Array;
  compute_distance_curve(slot: string, zMax: number, samples: number): Curve2DDto;
  compute_volume_distortion_curve(zMax: number, samples: number): Curve2DDto;
  compute_lookback_curve(slot: string, zMax: number, samples: number): Curve2DDto;
  compute_spacetime_curve(slot: string, zMax: number, samples: number): Curve2DDto;
  compute_scale_factor_curve(slot: string, aMax: number, samples: number): Curve2DDto;
  compute_integrand_curve(slot: string, aMin: number, aMax: number, samples: number): Curve2DDto;
  set_radial_mode(mode: string): void;
  get_radial_mode(): string;
  compute_lookback_times_f32(slot: string): Float32Array;
  get_present_age_gyr(slot: string): number | undefined;
  compute_iso_age_curve(
    omMax: number,
    targetAgeGyr: number,
    h0: number,
    samples: number,
  ): Curve2DDto;
  compute_causal_cells(om0: number, ol0: number, zDec: number): number;
  compute_iso_causal_cells_curve(
    omMax: number,
    targetCells: number,
    zDec: number,
    samples: number,
  ): Curve2DDto;
  get_earth_marker(
    slot: string,
    raRad: number,
    decRad: number,
    betaRad: number,
    projection: string,
  ): { xyz: [number, number, number]; proj_xyzt: [number, number, number, number] };
  compute_omega_plane_curves(omMax: number, samples: number): OmegaPlaneCurvesDto;
  get_object_info(index: number): CatalogObjectInfoDto;
  measure_geodesic(
    indexA: number,
    indexB: number,
    includeB: boolean,
  ): GeodesicMeasurementDto;
  compute_redshift_histogram(
    mask: Uint8Array,
    bins: number,
    includeB: boolean,
  ): RedshiftHistogramDto;
  compute_radial_homogeneity(
    mask: Uint8Array,
    bins: number,
    includeB: boolean,
  ): RadialHomogeneityReportDto;
  compute_correlation_xi(
    mask: Uint8Array,
    bins: number,
    rMaxMpc: number,
    includeB: boolean,
  ): CorrelationReportDto;
  compute_correlation_xi_2d(
    mask: Uint8Array,
    binsPerp: number,
    binsPara: number,
    rMaxMpc: number,
    includeB: boolean,
  ): Correlation2DReportDto;
  select_hypercube(
    slot: string,
    raRad: number,
    decRad: number,
    betaRad: number,
    minX: number,
    minY: number,
    minZ: number,
    minT: number,
    maxX: number,
    maxY: number,
    maxZ: number,
    maxT: number,
  ): SelectionSummaryDto;
  compare_ab(): ComparisonReportDto;
  get_slot_domain_status(slot: string): SlotDomainStatusDto;
  get_slot_oob_mask_u8(slot: string): Uint8Array;
  set_topology_config(mode: string, lxMpc: number, lyMpc: number, lzMpc: number): void;
  get_topology_status(slot: string): TopologyStatusDto;
  get_topology_wireframe_3d_f32(slot: string, projection: string): Float32Array;
  get_topology_wireframe_4d_f32(slot: string): Float32Array;
  compute_topology_replicas_3d_f32(
    slot: string,
    projection: string,
    maxTotalPoints: number,
  ): Float32Array;
  compute_topology_replicas_4d_f32(slot: string, maxTotalPoints: number): Float32Array;
}

type WasmModule = {
  default: () => Promise<unknown>;
  crate_version: () => string;
  UniverseSession: new () => WasmSessionHandle;
};

/** Infers the catalog format token expected by `uv-wasm` from a filename extension. */
export function inferCatalogFormat(filename: string): string {
  const lower = filename.trim().toLowerCase();
  const uncompressed = lower.endsWith(".gz") ? lower.slice(0, -3) : lower;
  if (uncompressed.endsWith(".csv")) {
    return FORMAT_CSV;
  }
  if (uncompressed.endsWith(".tsv") || uncompressed.endsWith(".tab")) {
    return FORMAT_TSV;
  }
  if (uncompressed.endsWith(".json")) {
    return FORMAT_JSON;
  }
  if (
    uncompressed.endsWith(".xml") ||
    uncompressed.endsWith(".vot") ||
    uncompressed.endsWith(".votable")
  ) {
    return FORMAT_VOTABLE;
  }
  if (uncompressed.endsWith(".html") || uncompressed.endsWith(".htm")) {
    return FORMAT_HTML;
  }
  if (uncompressed.endsWith(".fits") || uncompressed.endsWith(".fit")) {
    return FORMAT_FITS;
  }
  return FORMAT_ASCII;
}

export { formatErrorMessage };

async function decompressGzipBytes(compressed: Uint8Array): Promise<Uint8Array> {
  if (typeof DecompressionStream !== "function") {
    throw new Error("error.catalog.gzip_unsupported");
  }
  const copy = new Uint8Array(compressed.byteLength);
  copy.set(compressed);
  const stream = new Blob([copy.buffer]).stream().pipeThrough(new DecompressionStream("gzip"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

/** Reads a catalog `File` into raw bytes, transparently decompressing `.gz` files in-browser. */
export async function readCatalogFileBytes(file: File): Promise<Uint8Array> {
  if (!file.name.trim().toLowerCase().endsWith(".gz")) {
    return new Uint8Array(await file.arrayBuffer());
  }
  if (typeof DecompressionStream !== "function") {
    throw new Error("error.catalog.gzip_unsupported");
  }
  const stream = file.stream().pipeThrough(new DecompressionStream("gzip"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

async function tryLoadWasm(): Promise<WasmModule | null> {
  const wasmModules = import.meta.glob<WasmModule>("./wasm/uv_wasm.js");
  const loader = wasmModules["./wasm/uv_wasm.js"];
  if (!loader) {
    return null;
  }
  const mod = await loader();
  await mod.default();
  return mod;
}

export async function bootstrap(): Promise<void> {
  const statusEl = document.querySelector<HTMLElement>("[data-testid='wasm-status']");
  const canvas = document.querySelector<HTMLCanvasElement>("[data-testid='uv-viewport']");
  const sixViewsRoot = document.querySelector<HTMLElement>("[data-testid='six-views']");
  const controlsRoot = document.querySelector<HTMLElement>("[data-testid='uv-controls']");
  const omegaWindow = document.querySelector<HTMLElement>("[data-testid='omega-plane-window']");
  const omegaToggle = document.querySelector<HTMLButtonElement>(
    "[data-testid='omega-plane-toggle']",
  );
  const colorsWindow = document.querySelector<HTMLElement>("[data-testid='colors-window']");
  const colorsToggle = document.querySelector<HTMLButtonElement>("[data-testid='colors-toggle']");
  const sandboxWindow = document.querySelector<HTMLElement>("[data-testid='sandbox-window']");
  const sandboxToggle = document.querySelector<HTMLButtonElement>("[data-testid='sandbox-toggle']");
  const diagnosticsWindowEl = document.querySelector<HTMLElement>(
    "[data-testid='diagnostics-window']",
  );
  const diagnosticsToggle = document.querySelector<HTMLButtonElement>(
    "[data-testid='diagnostics-toggle']",
  );
  const localeSelect = document.querySelector<HTMLSelectElement>(
    "[data-testid='locale-select']",
  );
  const exportPngBtn = document.querySelector<HTMLButtonElement>(
    "[data-testid='export-png-btn']",
  );
  const exportSvgBtn = document.querySelector<HTMLButtonElement>(
    "[data-testid='export-svg-btn']",
  );
  const exportPdfBtn = document.querySelector<HTMLButtonElement>(
    "[data-testid='export-pdf-btn']",
  );
  const shareLinkBtn = document.querySelector<HTMLButtonElement>(
    "[data-testid='share-link-btn']",
  );
  const aboutToggle = document.querySelector<HTMLButtonElement>("[data-testid='about-toggle']");
  const aboutWindowEl = document.querySelector<HTMLElement>("[data-testid='about-window']");
  const domainWarningBannerEl = document.querySelector<HTMLElement>(
    "[data-testid='domain-warning-banner']",
  );
  const appTitleEl = document.getElementById("app-title");
  const onlineWindowEl = document.querySelector<HTMLElement>(
    "[data-testid='online-catalog-window']",
  );
  if (!statusEl) {
    return;
  }

  statusEl.textContent = t("ui.wasm.status.loading");
  const renderer = new WebGl2CosmographyRenderer();
  const sixViews = new SixViewsGridRenderer();
  const diagnosticsWindow = new DiagnosticsWindow();
  if (canvas) {
    renderer.attach(canvas);
  }

  let session: WasmSessionHandle | null = null;
  let wasmVersion = "";
  let ui: DomUniverseUiController | null = null;
  let colorsController: ColorsWindowController | null = null;
  let sandboxController: SandboxWindowController | null = null;
  let onlineController: OnlineCatalogController | null = null;
  let aboutController: AboutWindowController | null = null;
  let activeSyncState: OnlineSyncState | null = null;
  const updateSyncState = (syncState: OnlineSyncState | null): void => {
    activeSyncState = syncState;
    onlineController?.setSyncState(syncState);
  };
  let palette: DisplayPalette = { ...DEFAULT_DISPLAY_PALETTE };
  let appearance: RenderAppearance = { ...DEFAULT_RENDER_APPEARANCE };
  let abEnabled = false;
  let currentMorph = 0;
  let projection3dMode: Projection3DMode = "orthogonal";
  let radialMode: RadialMode = "comoving";
  let topologyState: TopologyState = {
    mode: "none",
    lxMpc: 3000,
    lyMpc: 3000,
    lzMpc: 3000,
    showWireframe: true,
    showReplicas: true,
  };
  let dirtyTopology = true;
  const MAX_TOPOLOGY_REPLICA_POINTS = 60_000;
  let epochSlice: EpochSliceState = { enabled: false, minGyr: 0, maxGyr: 14, isolate: false };
  let isoParams: IsotropicConeParams = { ...DEFAULT_ISOTROPIC_PARAMS };
  let isoEnabled = false;
  let activeViewMode: ViewMode = "morph";
  let frameDeg: ObserverFrameDeg = { ...INITIAL_OBSERVER_FRAME_DEG };
  let activeAngleUnit: AngleUnit = "deg";
  const paramSpecs: Record<ModelSlot, ParameterSpecDto[]> = { A: [], B: [] };

  // Dirty flags prevent redundant WASM recomputation when only one slot or the view mode changes.
  let dirtyA = true;
  let dirtyB = true;
  let dirtyCompare = true;
  let dirtyIso = false;
  let dirtyIsoSix = false;
  let dirtySixA = true;
  let dirtySixB = true;
  let dirtySixBasis = true;
  let dirtyScalarsA = false;
  let dirtyScalarsB = false;
  let dirtyLookback = true;
  let lastAgeKey = "";
  let lastCausalKey = "";
  let omegaPlaneParams: OmegaPlaneParams = { ...DEFAULT_OMEGA_PLANE_PARAMS };
  let cached4dA: Float32Array = new Float32Array(0);
  let cached4dB: Float32Array = new Float32Array(0);
  let cachedScalarsA: Float32Array = new Float32Array(0);
  let cachedScalarsB: Float32Array = new Float32Array(0);
  let cachedLookbackA: Float32Array = new Float32Array(0);
  let cachedPresentAgeA: number | null = null;
  let cachedBasisA: Float32Array = new Float32Array(10);
  let cachedBasisB: Float32Array = new Float32Array(10);
  let cachedOobMaskA: Uint8Array | null = null;
  let cachedOobMaskB: Uint8Array | null = null;
  let domainStatusA: SlotDomainStatusDto | null = null;
  let domainStatusB: SlotDomainStatusDto | null = null;
  let rafHandle: number | null = null;

  const updateDomainBanner = (): void => {
    if (!domainWarningBannerEl) {
      return;
    }
    const items: HTMLElement[] = [];
    const appendSlotWarning = (slot: ModelSlot, ds: SlotDomainStatusDto | null): void => {
      if (!ds || ds.out_of_domain_count <= 0 || !session) {
        return;
      }
      const row = document.createElement("div");
      row.className = "domain-warning-item";
      const dot = document.createElement("span");
      dot.className = "domain-warning-dot";
      const text = document.createElement("span");
      const radius =
        radialMode === "angular_diameter"
          ? ds.angular_boundary_radius_mpc
          : ds.boundary_radius_mpc;
      text.textContent = t("ui.domain.warning_slot", {
        slot: t(slot === "A" ? "ui.slot.a.label" : "ui.slot.b.label"),
        model: session.get_slot_model_id(slot),
        oob: ds.out_of_domain_count,
        total: ds.total_count,
        zMin: ds.oob_min_z !== null ? ds.oob_min_z.toFixed(2) : t("ui.ab.na"),
        radius: Math.round(radius),
      });
      row.append(dot, text);
      items.push(row);
    };
    appendSlotWarning("A", domainStatusA);
    if (abEnabled) {
      appendSlotWarning("B", domainStatusB);
    }
    if (items.length === 0) {
      domainWarningBannerEl.replaceChildren();
      domainWarningBannerEl.hidden = true;
    } else {
      domainWarningBannerEl.replaceChildren(...items);
      domainWarningBannerEl.hidden = false;
    }
  };

  const UNBOUNDED_BOUND = 1e12;
  let activeCube: Record<HypercubeAxis, [number, number]> | null = null;
  let cubeFrameRad: { ra: number; dec: number; beta: number } | null = null;
  let lastSelection: SelectionSummaryDto | null = null;
  let selectionLockedMask: Uint8Array | null = null;
  let earthMarkerA: { xyz: [number, number, number]; proj_xyzt: [number, number, number, number] } = {
    xyz: [0, 0, 0],
    proj_xyzt: [0, 0, 0, 0],
  };
  let earthMarkerB: { xyz: [number, number, number]; proj_xyzt: [number, number, number, number] } = {
    xyz: [0, 0, 0],
    proj_xyzt: [0, 0, 0, 0],
  };
  let rulerIndices: [number | null, number | null] = [null, null];

  const updateEarthMarkers = (ra: number, dec: number, beta: number): void => {
    if (!session) {
      return;
    }
    try {
      earthMarkerA = session.get_earth_marker("A", ra, dec, beta, projection3dMode);
      earthMarkerB = abEnabled
        ? session.get_earth_marker("B", ra, dec, beta, projection3dMode)
        : earthMarkerA;
      renderer.setEarthPositions(earthMarkerA.xyz, earthMarkerB.xyz);
      sixViews.setEarthProjected(earthMarkerA.proj_xyzt, earthMarkerB.proj_xyzt);
    } catch {
      // Non-fatal fallback if session state is mid-transition.
    }
  };

  const clearRulerState = (): void => {
    rulerIndices = [null, null];
    renderer.setRulerIndices(null, null);
    sixViews.setRulerIndices(null, null);
    ui?.setRulerState(null, null);
  };

  const refreshRulerMeasurement = (): void => {
    const [idxA, idxB] = rulerIndices;
    if (!session || !ui || session.object_count() === 0 || idxA === null) {
      return;
    }
    try {
      if (idxB === null) {
        ui.setRulerState(session.get_object_info(idxA), null);
      } else {
        ui.setRulerState(null, session.measure_geodesic(idxA, idxB, abEnabled));
      }
    } catch {
      clearRulerState();
    }
  };

  const handleRulerPick = (index: number): void => {
    if (!session || !ui || index < 0 || index >= session.object_count()) {
      return;
    }
    const [idxA, idxB] = rulerIndices;
    if (idxA === null || idxB !== null) {
      rulerIndices = [index, null];
    } else {
      rulerIndices = [idxA, index];
    }
    renderer.setRulerIndices(rulerIndices[0], rulerIndices[1]);
    sixViews.setRulerIndices(rulerIndices[0], rulerIndices[1]);
    refreshRulerMeasurement();
  };

  const clearSelectionState = (): void => {
    activeCube = null;
    cubeFrameRad = null;
    lastSelection = null;
    selectionLockedMask = null;
    renderer.setIsolateSelection(false);
    sixViews.setIsolateSelection(false);
    renderer.setSelectionMask(null);
    sixViews.setSelectionMask(null);
    diagnosticsWindow.setHasSelection(false);
    ui?.setIsolateSelection(false);
    ui?.setSelectionSummary(null);
  };

  const evaluateSelection = (): void => {
    if (!session || !ui || !activeCube || !cubeFrameRad || session.object_count() === 0) {
      clearSelectionState();
      return;
    }
    const evalSlot: ModelSlot = abEnabled && currentMorph > 0.5 ? "B" : "A";
    const summary = session.select_hypercube(
      evalSlot,
      cubeFrameRad.ra,
      cubeFrameRad.dec,
      cubeFrameRad.beta,
      activeCube.x[0],
      activeCube.y[0],
      activeCube.z[0],
      activeCube.t[0],
      activeCube.x[1],
      activeCube.y[1],
      activeCube.z[1],
      activeCube.t[1],
    );
    lastSelection = summary;
    selectionLockedMask = new Uint8Array(summary.mask);
    if (summary.selected_count === 0) {
      renderer.setIsolateSelection(false);
      sixViews.setIsolateSelection(false);
    }
    renderer.setSelectionMask(selectionLockedMask);
    sixViews.setSelectionMask(selectionLockedMask);
    diagnosticsWindow.setHasSelection(summary.selected_count > 0);
    ui.setSelectionSummary(summary);
  };

  const applyBoxSelection = (box: AxisBoxSelection): void => {
    if (!session || session.object_count() === 0) {
      return;
    }
    const ra = frameDeg.raDeg * DEG_TO_RAD;
    const dec = frameDeg.decDeg * DEG_TO_RAD;
    const beta = frameDeg.betaDeg * DEG_TO_RAD;
    if (!activeCube || !cubeFrameRad) {
      activeCube = {
        x: [-UNBOUNDED_BOUND, UNBOUNDED_BOUND],
        y: [-UNBOUNDED_BOUND, UNBOUNDED_BOUND],
        z: [-UNBOUNDED_BOUND, UNBOUNDED_BOUND],
        t: [-UNBOUNDED_BOUND, UNBOUNDED_BOUND],
      };
      cubeFrameRad = { ra, dec, beta };
    } else if (cubeFrameRad.ra !== ra || cubeFrameRad.dec !== dec || cubeFrameRad.beta !== beta) {
      // Frame changed: start a fresh hypercube in the new observer basis.
      activeCube = {
        x: [-UNBOUNDED_BOUND, UNBOUNDED_BOUND],
        y: [-UNBOUNDED_BOUND, UNBOUNDED_BOUND],
        z: [-UNBOUNDED_BOUND, UNBOUNDED_BOUND],
        t: [-UNBOUNDED_BOUND, UNBOUNDED_BOUND],
      };
      cubeFrameRad = { ra, dec, beta };
    }
    activeCube[box.axisX] = [box.minX, box.maxX];
    activeCube[box.axisY] = [box.minY, box.maxY];
    evaluateSelection();
  };

  const syncCurvatureBadge = (): void => {
    if (!session || !ui) {
      return;
    }
    const geomA = session.get_slot_geometry("A");
    const geomB = session.get_slot_geometry("B");
    if (abEnabled) {
      ui.setCurvatureInfo(geomA, geomB);
      ui.setProjection3dCurvedActive(geomA !== "flat" || geomB !== "flat");
    } else {
      ui.setCurvatureInfo(geomA);
      ui.setProjection3dCurvedActive(geomA !== "flat");
    }
  };

  const syncSlotValues = (slot: ModelSlot): void => {
    if (!session || !ui) {
      return;
    }
    const values: Record<string, number> = {};
    for (const spec of paramSpecs[slot]) {
      values[spec.id] = session.get_model_parameter(slot, spec.id);
    }
    ui.syncParameterValues(slot, values);
    if (slot === "A" && values.Om0 !== undefined && values.Ode0 !== undefined) {
      ui.setOmegaPlanePoint(values.Om0, values.Ode0);
      updateOmegaCausalReadout(values.Om0, values.Ode0);
    } else if (slot === "A") {
      ui.setOmegaPlaneCausalCount(null);
    }
  };

  const updateOmegaCausalReadout = (om0?: number, ol0?: number): void => {
    if (!session || !ui) {
      return;
    }
    let om = om0;
    let ol = ol0;
    if (om === undefined || ol === undefined) {
      try {
        om = session.get_model_parameter("A", "Om0");
        ol = session.get_model_parameter("A", "Ode0");
      } catch {
        ui.setOmegaPlaneCausalCount(null);
        return;
      }
    }
    try {
      const cells = session.compute_causal_cells(om, ol, omegaPlaneParams.zDecoupling);
      ui.setOmegaPlaneCausalCount(cells);
    } catch {
      ui.setOmegaPlaneCausalCount(null);
    }
  };

  const readSlotH0 = (slot: ModelSlot): number => {
    if (!session) {
      return DEFAULT_H0_GYR;
    }
    try {
      return session.get_model_parameter(slot, "H0");
    } catch {
      return DEFAULT_H0_GYR;
    }
  };

  const updateIsoAgeCurves = (): void => {
    if (!session || !ui) {
      return;
    }
    const h0 = readSlotH0("A");
    const ageKey = `${h0}|${omegaPlaneParams.targetAgeGyr}|${omegaPlaneParams.deltaAgeGyr}`;
    const causalKey = `${omegaPlaneParams.zDecoupling}|${omegaPlaneParams.targetCausalCells}`;
    if (ageKey !== lastAgeKey) {
      lastAgeKey = ageKey;
      const safeIso = (targetGyr: number): Curve2DDto | null => {
        if (!session || targetGyr <= 0) return null;
        try {
          return session.compute_iso_age_curve(
            OMEGA_PLANE_OM_MAX,
            targetGyr,
            h0,
            OMEGA_PLANE_SAMPLES,
          );
        } catch {
          return null;
        }
      };
      const lowTarget = omegaPlaneParams.targetAgeGyr - omegaPlaneParams.deltaAgeGyr;
      const highTarget = omegaPlaneParams.targetAgeGyr + omegaPlaneParams.deltaAgeGyr;
      const hasBand = omegaPlaneParams.deltaAgeGyr > 0;
      ui.setOmegaPlaneIsoAgeBand(
        safeIso(omegaPlaneParams.targetAgeGyr),
        hasBand ? safeIso(lowTarget) : null,
        hasBand ? safeIso(highTarget) : null,
      );
    }
    if (causalKey !== lastCausalKey) {
      lastCausalKey = causalKey;
      let causalCurve: Curve2DDto | null = null;
      try {
        causalCurve = session.compute_iso_causal_cells_curve(
          OMEGA_PLANE_OM_MAX,
          omegaPlaneParams.targetCausalCells,
          omegaPlaneParams.zDecoupling,
          OMEGA_PLANE_CAUSAL_SAMPLES,
        );
      } catch {
        causalCurve = null;
      }
      ui.setOmegaPlaneCausalCurve(causalCurve);
      updateOmegaCausalReadout();
    }
  };

  const syncEpochSliceFilter = (): void => {
    if (!session || !ui) {
      return;
    }
    const count = session.object_count();
    if (!epochSlice.enabled || count === 0) {
      renderer.setEpochMask?.(null, false);
      sixViews.setEpochMask(null, false);
      ui.setEpochBounds?.(cachedPresentAgeA, null, count);
      return;
    }
    if (dirtyLookback || cachedLookbackA.length !== count) {
      cachedLookbackA = session.compute_lookback_times_f32("A");
      const age0 = session.get_present_age_gyr("A");
      let maxFinite = 0;
      for (let i = 0; i < cachedLookbackA.length; i += 1) {
        const v = cachedLookbackA[i];
        if (Number.isFinite(v) && v > maxFinite) maxFinite = v;
      }
      cachedPresentAgeA =
        age0 !== undefined && Number.isFinite(age0) && age0 > 0
          ? age0
          : maxFinite > 0
            ? maxFinite
            : null;
      dirtyLookback = false;
      ui.setEpochBounds?.(cachedPresentAgeA, null, count);
    }
    if (cachedPresentAgeA === null) {
      renderer.setEpochMask?.(null, false);
      sixViews.setEpochMask(null, false);
      ui.setEpochBounds?.(null, null, count);
      return;
    }
    const lo = Math.min(epochSlice.minGyr, epochSlice.maxGyr);
    const hi = Math.max(epochSlice.minGyr, epochSlice.maxGyr);
    const mask = new Uint8Array(count);
    let matched = 0;
    for (let i = 0; i < count; i += 1) {
      const tl = cachedLookbackA[i];
      if (Number.isFinite(tl) && tl >= lo && tl <= hi) {
        mask[i] = 1;
        matched += 1;
      }
    }
    renderer.setEpochMask?.(mask, epochSlice.isolate);
    sixViews.setEpochMask(mask, epochSlice.isolate);
    ui.setEpochBounds?.(cachedPresentAgeA, matched, count);
  };

  const flushScene = (): void => {
    rafHandle = null;
    if (!session || !ui) {
      return;
    }
    syncCurvatureBadge();
    updateIsoAgeCurves();
    const count = session.object_count();
    ui.setCatalogCount(count);

    try {
      const ra = frameDeg.raDeg * DEG_TO_RAD;
      const dec = frameDeg.decDeg * DEG_TO_RAD;
      const beta = frameDeg.betaDeg * DEG_TO_RAD;

      if (isoEnabled) {
        const isoRaRad = isoParams.centerRaDeg * DEG_TO_RAD;
        const isoDecRad = isoParams.centerDecDeg * DEG_TO_RAD;
        const isoHalfRad = Math.min(
          Math.PI,
          Math.max(1e-4, isoParams.halfAngleDeg * DEG_TO_RAD),
        );
        const isoSeed = BigInt(Math.max(0, Math.round(isoParams.seed)));
        if (activeViewMode === "six" && dirtyIsoSix) {
          const isoSix = session.generate_isotropic_six_projections_f32(
            "A",
            isoParams.count,
            isoParams.zMin,
            isoParams.zMax,
            isoRaRad,
            isoDecRad,
            isoHalfRad,
            isoSeed,
            ra,
            dec,
            beta,
            isoParams.sigmaVKmS,
          );
          sixViews.setIsotropicProjections(isoSix);
          dirtyIsoSix = false;
        } else if (activeViewMode !== "six" && dirtyIso) {
          const isoPositions = session.generate_isotropic_cone_projected_f32(
            "A",
            isoParams.count,
            isoParams.zMin,
            isoParams.zMax,
            isoRaRad,
            isoDecRad,
            isoHalfRad,
            isoSeed,
            projection3dMode,
            isoParams.sigmaVKmS,
          );
          renderer.setIsotropicPositions(isoPositions);
          dirtyIso = false;
        }
      }

      if (count === 0) {
        ui.setComparisonReport(null);
        sixViews.setProjections(new Float32Array(0), new Float32Array(0));
        renderer.setOutOfDomainMasks(null, null, 0, 0);
        sixViews.setOutOfDomainMasks(null, null, 0, 0);
        cachedOobMaskA = null;
        cachedOobMaskB = null;
        domainStatusA = null;
        domainStatusB = null;
        updateDomainBanner();
        colorsController?.updateLegend(null, appearance);
        dirtyA = false;
        dirtyB = false;
        dirtyCompare = false;
        dirtySixA = false;
        dirtySixB = false;
        dirtyScalarsA = false;
        dirtyScalarsB = false;
      } else {
        const refreshSlotDomain = dirtyA || dirtySixA || dirtyB || dirtySixB;
        if (refreshSlotDomain) {
          domainStatusA = session.get_slot_domain_status("A");
          cachedOobMaskA =
            domainStatusA.out_of_domain_count > 0 ? session.get_slot_oob_mask_u8("A") : null;
          if (abEnabled) {
            domainStatusB = session.get_slot_domain_status("B");
            cachedOobMaskB =
              domainStatusB.out_of_domain_count > 0 ? session.get_slot_oob_mask_u8("B") : null;
          } else {
            domainStatusB = null;
            cachedOobMaskB = null;
          }
          const useAngularR = radialMode === "angular_diameter";
          const rA =
            (useAngularR
              ? domainStatusA?.angular_boundary_radius_mpc
              : domainStatusA?.boundary_radius_mpc) ?? 0;
          const rB =
            (useAngularR
              ? domainStatusB?.angular_boundary_radius_mpc
              : domainStatusB?.boundary_radius_mpc) ?? 0;
          renderer.setOutOfDomainMasks(cachedOobMaskA, cachedOobMaskB, rA, rB);
          sixViews.setOutOfDomainMasks(cachedOobMaskA, cachedOobMaskB, rA, rB);
          updateDomainBanner();
        }
        if (epochSlice.enabled || dirtyLookback) {
          syncEpochSliceFilter();
        }
        if (appearance.colorBy !== "solid" && (dirtyScalarsA || (abEnabled && dirtyScalarsB))) {
          const metric = appearance.colorBy;
          const catalogOnlyMetric = metric === "redshift" || metric === "magnitude";
          if (dirtyScalarsA) {
            cachedScalarsA = session.compute_object_scalars_f32("A", metric);
            renderer.setScalarsA(cachedScalarsA);
            dirtyScalarsA = false;
          }
          if (abEnabled && dirtyScalarsB) {
            cachedScalarsB =
              catalogOnlyMetric || metric === "ab_diff"
                ? cachedScalarsA
                : session.compute_object_scalars_f32("B", metric);
            renderer.setScalarsB(cachedScalarsB);
            dirtyScalarsB = false;
          }
          sixViews.setScalars(cachedScalarsA, abEnabled ? cachedScalarsB : cachedScalarsA);
          colorsController?.updateLegend(
            computeScalarBounds(cachedScalarsA, appearance.scale, appearance.colorBy),
            appearance,
          );
        }

        if (activeViewMode === "six") {
          const dataChanged = dirtySixA || (abEnabled && dirtySixB);
          if (dataChanged) {
            if (dirtySixA) {
              cached4dA = session.compute_positions_4d_f32("A");
              dirtySixA = false;
            }
            if (abEnabled && dirtySixB) {
              cached4dB = session.compute_positions_4d_f32("B");
              dirtySixB = false;
            }
            dirtySixBasis = true;
            dirtyTopology = true;
          }
          if (dirtyTopology) {
            const topoStatus = session.get_topology_status("A");
            ui.setTopologyStatus?.(topoStatus);
            const active = topoStatus.mode !== "none";
            const wireA = active && topologyState.showWireframe ? session.get_topology_wireframe_4d_f32("A") : new Float32Array(0);
            const repA = active && topologyState.showReplicas ? session.compute_topology_replicas_4d_f32("A", MAX_TOPOLOGY_REPLICA_POINTS) : new Float32Array(0);
            const wireB = abEnabled && active && topologyState.showWireframe ? session.get_topology_wireframe_4d_f32("B") : wireA;
            const repB = abEnabled && active && topologyState.showReplicas ? session.compute_topology_replicas_4d_f32("B", MAX_TOPOLOGY_REPLICA_POINTS) : repA;
            sixViews.setTopology4d(repA, repB, wireA, wireB);
            dirtyTopology = false;
          }
          if (dirtySixBasis) {
            cachedBasisA = session.compute_observer_basis_f32("A", ra, dec, beta);
            cachedBasisB = abEnabled
              ? session.compute_observer_basis_f32("B", ra, dec, beta)
              : cachedBasisA;
            dirtySixBasis = false;
            if (dataChanged) {
              sixViews.setEmbedded4d(
                cached4dA,
                abEnabled ? cached4dB : cached4dA,
                cachedBasisA,
                cachedBasisB,
              );
            } else {
              sixViews.setObserverBasis(cachedBasisA, cachedBasisB);
            }
          }
        } else {
          if (dirtyA) {
            renderer.setPositionsA(
              session.compute_positions_projected_f32("A", projection3dMode),
            );
            dirtyA = false;
            dirtyTopology = true;
          }
          if (abEnabled && dirtyB) {
            renderer.setPositionsB(
              session.compute_positions_projected_f32("B", projection3dMode),
            );
            dirtyB = false;
            dirtyTopology = true;
          }
          if (dirtyTopology) {
            const topoStatus = session.get_topology_status("A");
            ui.setTopologyStatus?.(topoStatus);
            const active = topoStatus.mode !== "none";
            const wireA = active && topologyState.showWireframe ? session.get_topology_wireframe_3d_f32("A", projection3dMode) : new Float32Array(0);
            const repA = active && topologyState.showReplicas ? session.compute_topology_replicas_3d_f32("A", projection3dMode, MAX_TOPOLOGY_REPLICA_POINTS) : new Float32Array(0);
            const wireB = abEnabled && active && topologyState.showWireframe ? session.get_topology_wireframe_3d_f32("B", projection3dMode) : wireA;
            const repB = abEnabled && active && topologyState.showReplicas ? session.compute_topology_replicas_3d_f32("B", projection3dMode, MAX_TOPOLOGY_REPLICA_POINTS) : repA;
            renderer.setTopologyGeometry?.(repA, repB, wireA, wireB);
            dirtyTopology = false;
          }
        }

        if (abEnabled && dirtyCompare) {
          ui.setComparisonReport(session.compare_ab());
          dirtyCompare = false;
        }

        updateEarthMarkers(ra, dec, beta);

        // Preserve the selected object identities when cosmological parameters change
        // (their Mpc coordinates move across models, so re-applying the old box would drop them).
        if (selectionLockedMask) {
          renderer.setSelectionMask(selectionLockedMask);
          sixViews.setSelectionMask(selectionLockedMask);
        }
      }

      if (diagnosticsWindowEl && !diagnosticsWindowEl.hidden) {
        diagnosticsWindow.refresh();
      }
      refreshRulerMeasurement();
      statusEl.dataset.state = "ready";
      statusEl.textContent = t("ui.wasm.status.ready", { version: wasmVersion });
    } catch (err) {
      statusEl.dataset.state = "error";
      statusEl.textContent = formatErrorMessage(err);
    }
  };

  // Coalesce high-frequency slider/drag events to at most one WASM recomputation per animation frame.
  const scheduleRefresh = (): void => {
    if (rafHandle !== null) {
      return;
    }
    rafHandle = window.requestAnimationFrame(flushScene);
  };

  const syncSlotParameters = (slot: ModelSlot): void => {
    if (!session || !ui) {
      return;
    }
    const specs = session.get_model_parameters(slot);
    paramSpecs[slot] = specs;
    ui.setModelParameters(slot, specs);
    syncSlotValues(slot);
  };

  const isModelDependentColor = (): boolean =>
    appearance.colorBy === "distance" ||
    appearance.colorBy === "abs_magnitude" ||
    appearance.colorBy === "ab_diff";

  const markSlotModelDirty = (slot: ModelSlot): void => {
    if (slot === "A") {
      dirtyA = true;
      dirtySixA = true;
      dirtyLookback = true;
      dirtyIso = isoEnabled;
      dirtyIsoSix = isoEnabled;
    } else {
      dirtyB = true;
      dirtySixB = true;
    }
    if (isModelDependentColor()) {
      dirtyScalarsA = dirtyScalarsA || slot === "A" || appearance.colorBy === "ab_diff";
      dirtyScalarsB = dirtyScalarsB || slot === "B" || appearance.colorBy === "ab_diff";
    }
    dirtyCompare = true;
    scheduleRefresh();
  };

  const markCatalogLoaded = (): void => {
    clearSelectionState();
    clearRulerState();
    dirtyA = true;
    dirtyB = true;
    dirtyCompare = true;
    dirtyLookback = true;
    dirtySixA = true;
    dirtySixB = true;
    if (appearance.colorBy !== "solid") {
      dirtyScalarsA = true;
      dirtyScalarsB = true;
    }
    scheduleRefresh();
  };

  const loadCatalogFile = (file: File): void => {
    if (!session) {
      return;
    }
    void readCatalogFileBytes(file)
      .then((bytes) => {
        if (!session) {
          return;
        }
        const format = inferCatalogFormat(file.name);
        session.load_catalog_bytes(bytes, format);
        const headerText =
          format !== FORMAT_FITS ? new TextDecoder().decode(bytes.subarray(0, 4096)) : "";
        updateSyncState(headerText ? extractSyncStateFromText(headerText) : null);
        markCatalogLoaded();
      })
      .catch((err) => {
        statusEl.textContent = formatErrorMessage(err);
        statusEl.dataset.state = "error";
      });
  };

  const appEl = document.getElementById("app");
  if (appEl) {
    appEl.dataset.dropLabel = t("ui.catalog.dropping");
    let dragDepth = 0;
    const hasFiles = (event: DragEvent): boolean =>
      Array.from(event.dataTransfer?.types ?? []).includes("Files");

    appEl.addEventListener("dragenter", (event) => {
      if (!hasFiles(event)) {
        return;
      }
      event.preventDefault();
      dragDepth += 1;
      appEl.classList.add("drag-over");
    });
    appEl.addEventListener("dragover", (event) => {
      if (!hasFiles(event)) {
        return;
      }
      event.preventDefault();
      if (event.dataTransfer) {
        event.dataTransfer.dropEffect = "copy";
      }
    });
    appEl.addEventListener("dragleave", (event) => {
      if (!hasFiles(event)) {
        return;
      }
      dragDepth = Math.max(0, dragDepth - 1);
      if (dragDepth === 0) {
        appEl.classList.remove("drag-over");
      }
    });
    appEl.addEventListener("drop", (event) => {
      dragDepth = 0;
      appEl.classList.remove("drag-over");
      const file = event.dataTransfer?.files?.[0];
      if (!file) {
        return;
      }
      event.preventDefault();
      loadCatalogFile(file);
    });
  }

  ui = new DomUniverseUiController({
    onCatalogFileSelected: loadCatalogFile,
    onLoadSampleCatalog: () => {
      if (!session) {
        return;
      }
      const base =
        typeof import.meta !== "undefined" && import.meta.env?.BASE_URL
          ? import.meta.env.BASE_URL
          : "/";
      const sampleUrl = `${base.endsWith("/") ? base : `${base}/`}samples/Burbridge-p.txt`;
      void fetch(sampleUrl)
        .then(async (resp) => {
          if (!resp.ok) {
            throw new Error(t("ui.catalog.sample_error", { detail: `HTTP ${resp.status}` }));
          }
          return resp.text();
        })
        .then((raw) => {
          if (!session) {
            return;
          }
          session.load_catalog(raw, FORMAT_ASCII);
          updateSyncState(null);
          markCatalogLoaded();
        })
        .catch((err) => {
          statusEl.textContent = formatErrorMessage(err);
          statusEl.dataset.state = "error";
        });
    },
    onOpenOnlineCatalog: () => {
      if (!onlineWindowEl) {
        return;
      }
      onlineWindowEl.hidden = !onlineWindowEl.hidden;
      if (!onlineWindowEl.hidden) {
        bringFloatingWindowToFront(onlineWindowEl);
      }
    },
    onExportCatalog: () => {
      if (!session || session.object_count() === 0) {
        return;
      }
      const rawCsv = session.export_catalog_csv(new Uint8Array(0));
      const count = session.object_count();
      const csv = activeSyncState
        ? `${serializeSyncHeader({ ...activeSyncState, loadedObjects: count })}${rawCsv}`
        : rawCsv;
      void compressCatalogCsv(csv)
        .then(({ bytes, compressed }) => {
          const filename = compressed
            ? `universe_catalog_${count}.csv.gz`
            : `universe_catalog_${count}.csv`;
          triggerBlobDownload(
            bytes,
            filename,
            compressed ? "application/gzip" : "text/csv;charset=utf-8",
          );
        })
        .catch((err) => {
          statusEl.textContent = formatErrorMessage(err);
          statusEl.dataset.state = "error";
        });
    },
    onExportVotable: () => {
      if (!session || session.object_count() === 0) {
        return;
      }
      try {
        const hasSelection =
          Boolean(selectionLockedMask) && (lastSelection?.selected_count ?? 0) > 0;
        const mask =
          hasSelection && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
        const xml = session.export_catalog_votable_xml(mask);
        const count =
          hasSelection && lastSelection ? lastSelection.selected_count : session.object_count();
        const filename = hasSelection
          ? `universe_catalog_selection_${count}.vot`
          : `universe_catalog_${count}.vot`;
        triggerBlobDownload(
          new TextEncoder().encode(xml),
          filename,
          "application/x-votable+xml;charset=utf-8",
        );
      } catch (err) {
        statusEl.textContent = formatErrorMessage(err);
        statusEl.dataset.state = "error";
      }
    },
    onExportJson: () => {
      if (!session || session.object_count() === 0) {
        return;
      }
      try {
        const hasSelection =
          Boolean(selectionLockedMask) && (lastSelection?.selected_count ?? 0) > 0;
        const mask =
          hasSelection && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
        const json = session.export_catalog_json(mask);
        const count =
          hasSelection && lastSelection ? lastSelection.selected_count : session.object_count();
        const filename = hasSelection
          ? `universe_catalog_selection_${count}.json`
          : `universe_catalog_${count}.json`;
        triggerBlobDownload(
          new TextEncoder().encode(json),
          filename,
          "application/json;charset=utf-8",
        );
      } catch (err) {
        statusEl.textContent = formatErrorMessage(err);
        statusEl.dataset.state = "error";
      }
    },
    onRestoreCache: () => {
      if (!session || !ui) {
        return;
      }
      void loadCachedCatalog()
        .then(async (entry) => {
          if (!entry || !session) {
            return;
          }
          const bytes = entry.filename.endsWith(".gz")
            ? await decompressGzipBytes(entry.bytes)
            : entry.bytes;
          const count = session.load_catalog_bytes(bytes, entry.format);
          const headerText =
            entry.format !== FORMAT_FITS ? new TextDecoder().decode(bytes.subarray(0, 4096)) : "";
          const restoredSync =
            entry.syncState ?? (headerText ? extractSyncStateFromText(headerText) : null);
          updateSyncState(restoredSync);
          markCatalogLoaded();
          statusEl.textContent = t("ui.catalog.cache_restored", { count });
          statusEl.dataset.state = "ready";
        })
        .catch((err) => {
          statusEl.textContent = formatErrorMessage(err);
          statusEl.dataset.state = "error";
        });
    },
    onModelChange: (slot: ModelSlot, modelId: string) => {
      if (!session) {
        return;
      }
      session.set_slot_model(slot, modelId);
      syncSlotParameters(slot);
      markSlotModelDirty(slot);
    },
    onParameterChange: (slot: ModelSlot, paramId: string, value: number) => {
      if (!session) {
        return;
      }
      try {
        session.set_model_parameter(slot, paramId, value);
        // Keep linked closure parameters (e.g. Ω_k, Ω_Λ) synchronized with WASM state.
        syncSlotValues(slot);
        markSlotModelDirty(slot);
      } catch (err) {
        syncSlotValues(slot);
        statusEl.dataset.state = "error";
        statusEl.textContent = formatErrorMessage(err);
      }
    },
    onMorphChange: (alpha: number) => {
      currentMorph = alpha;
      renderer.setMorphFactor(alpha);
      sixViews.setMorphFactor(alpha);
    },
    onViewModeChange: (mode: ViewMode) => {
      activeViewMode = mode;
      const isSix = mode === "six";
      if (canvas) {
        canvas.hidden = isSix;
      }
      if (sixViewsRoot) {
        sixViewsRoot.hidden = !isSix;
      }
      ui?.setProjection3dVisible(!isSix);
      renderer.setViewMode(mode);
      dirtyTopology = true;
      scheduleRefresh();
    },
    onProjection3dChange: (mode: Projection3DMode) => {
      projection3dMode = mode;
      dirtyA = true;
      dirtyB = true;
      dirtyTopology = true;
      dirtyIso = isoEnabled;
      scheduleRefresh();
    },
    onAbToggle: (enabled: boolean) => {
      abEnabled = enabled;
      diagnosticsWindow.setAbEnabled(enabled);
      if (!enabled) {
        currentMorph = 0;
        renderer.setMorphFactor(0);
        sixViews.setMorphFactor(0);
        ui?.setComparisonReport(null);
        domainStatusB = null;
        cachedOobMaskB = null;
        renderer.setOutOfDomainMasks(
          cachedOobMaskA,
          null,
          domainStatusA?.boundary_radius_mpc ?? 0,
          0,
        );
        sixViews.setOutOfDomainMasks(
          cachedOobMaskA,
          null,
          domainStatusA?.boundary_radius_mpc ?? 0,
          0,
        );
        updateDomainBanner();
      } else {
        dirtyB = true;
        dirtySixB = true;
        if (appearance.colorBy !== "solid") {
          dirtyScalarsB = true;
          if (appearance.colorBy === "ab_diff") {
            dirtyScalarsA = true;
          }
        }
        dirtyCompare = true;
      }
      scheduleRefresh();
    },
    onIsotropicChange: (params: IsotropicConeParams) => {
      isoParams = params;
      isoEnabled = params.enabled;
      renderer.setIsotropicVisible(params.enabled);
      sixViews.setIsotropicVisible(params.enabled);
      if (params.enabled) {
        dirtyIso = true;
        dirtyIsoSix = true;
        scheduleRefresh();
      }
    },
    onFrameChange: (nextFrame: ObserverFrameDeg) => {
      frameDeg = nextFrame;
      renderer.setObserverFrame(
        nextFrame.raDeg * DEG_TO_RAD,
        nextFrame.decDeg * DEG_TO_RAD,
        nextFrame.betaDeg * DEG_TO_RAD,
      );
      dirtySixBasis = true;
      dirtyIsoSix = isoEnabled;
      scheduleRefresh();
    },
    onOmegaPlanePick: (om0: number, ode0: number) => {
      if (!session) {
        return;
      }
      try {
        session.set_model_parameter("A", "Om0", om0);
        session.set_model_parameter("A", "Ode0", ode0);
        syncSlotValues("A");
        markSlotModelDirty("A");
      } catch {
        // Ignore clicks on models that do not expose Om0 / Ode0 (e.g. tired light).
      }
    },
    onOmegaPlaneParamsChange: (nextParams: OmegaPlaneParams) => {
      omegaPlaneParams = nextParams;
      lastAgeKey = "";
      lastCausalKey = "";
      updateIsoAgeCurves();
    },
    onEarthMarkerToggle: (visible: boolean) => {
      renderer.setEarthMarkerVisible(visible);
      sixViews.setEarthMarkerVisible(visible);
    },
    onLocalizeZoomToggle: (enabled: boolean) => {
      sixViews.setLocalizeZoom(enabled);
    },
    onCenterOrigin: () => {
      if (activeViewMode === "six") {
        sixViews.focusTarget(null);
      } else {
        renderer.focusTarget(null);
      }
    },
    onCenterEarth: () => {
      updateEarthMarkers(
        frameDeg.raDeg * DEG_TO_RAD,
        frameDeg.decDeg * DEG_TO_RAD,
        frameDeg.betaDeg * DEG_TO_RAD,
      );
      const marker = abEnabled && currentMorph > 0.5 ? earthMarkerB : earthMarkerA;
      if (activeViewMode === "six") {
        sixViews.focusTarget(marker.proj_xyzt);
      } else {
        renderer.focusTarget(marker.xyz);
      }
    },
    onCenterSelectionCamera: () => {
      if (!lastSelection || lastSelection.selected_count === 0) {
        return;
      }
      if (activeViewMode === "six") {
        if (lastSelection.centroid_proj_xyzt) {
          sixViews.focusTarget(lastSelection.centroid_proj_xyzt);
        }
      } else if (lastSelection.centroid_xyz) {
        renderer.focusTarget(lastSelection.centroid_xyz);
      }
    },
    onAngleUnitChange: (unit: AngleUnit) => {
      activeAngleUnit = unit;
    },
    onZoomStepChange: (step: number) => {
      renderer.setZoomStep(step);
      sixViews.setZoomStep(step);
    },
    onDisplayCapChange: (cap: number) => {
      renderer.setDisplayCap(cap);
      sixViews.setDisplayCap(cap);
    },
    onSelectionModeToggle: (enabled: boolean) => {
      sixViews.setSelectMode(enabled);
    },
    onSelectionIsolateChange: (isolated: boolean) => {
      renderer.setIsolateSelection(isolated);
      sixViews.setIsolateSelection(isolated);
    },
    onSelectionCenter: () => {
      if (
        !lastSelection ||
        lastSelection.centroid_ra_deg === null ||
        lastSelection.centroid_dec_deg === null
      ) {
        return;
      }
      frameDeg = {
        raDeg: lastSelection.centroid_ra_deg,
        decDeg: lastSelection.centroid_dec_deg,
        betaDeg: frameDeg.betaDeg,
      };
      ui?.setFrameAngles(frameDeg);
      dirtySixBasis = true;
      dirtyIsoSix = isoEnabled;
      scheduleRefresh();
    },
    onSelectionClear: () => {
      clearSelectionState();
    },
    onRulerModeToggle: (enabled: boolean) => {
      renderer.setRulerMode(enabled);
      sixViews.setRulerMode(enabled);
    },
    onRulerClear: () => {
      clearRulerState();
    },
    onRadialModeChange: (mode: RadialMode) => {
      if (!session || radialMode === mode) return;
      radialMode = mode;
      session.set_radial_mode(mode);
      dirtyA = true;
      dirtySixA = true;
      dirtyB = abEnabled;
      dirtySixB = abEnabled;
      dirtyTopology = true;
      dirtyIso = isoEnabled;
      dirtyIsoSix = isoEnabled;
      scheduleRefresh();
    },
    onTopologyChange: (nextTopo: TopologyState) => {
      topologyState = nextTopo;
      if (!session) return;
      try {
        session.set_topology_config(nextTopo.mode, nextTopo.lxMpc, nextTopo.lyMpc, nextTopo.lzMpc);
      } catch (err) {
        statusEl.dataset.state = "error";
        statusEl.textContent = formatErrorMessage(err);
        if (nextTopo.mode === "poincare_s3") {
          topologyState = { ...nextTopo, mode: "none" };
          session.set_topology_config("none", nextTopo.lxMpc, nextTopo.lyMpc, nextTopo.lzMpc);
          ui?.setTopologyStatus?.(session.get_topology_status("A"));
        }
        return;
      }
      dirtyA = true;
      dirtySixA = true;
      dirtyB = abEnabled;
      dirtySixB = abEnabled;
      dirtyTopology = true;
      scheduleRefresh();
    },
    onEpochSliceChange: (slice: EpochSliceState) => {
      epochSlice = slice;
      syncEpochSliceFilter();
    },
  });

  renderer.setOnObjectPick((index) => handleRulerPick(index));

  if (sixViewsRoot) {
    sixViews.mount(
      sixViewsRoot,
      (delta) => {
        ui?.applyFrameDelta(
          delta.dRaDeg,
          delta.dDecDeg,
          delta.dBetaDeg,
          delta.rawDxDeg,
          delta.rawDyDeg,
        );
      },
      (box) => {
        applyBoxSelection(box);
      },
      (index) => {
        handleRulerPick(index);
      },
    );
  }

  if (controlsRoot) {
    ui.mount(controlsRoot);
    ui.setFrameAngles(frameDeg);
  }
  renderer.setObserverFrame(
    frameDeg.raDeg * DEG_TO_RAD,
    frameDeg.decDeg * DEG_TO_RAD,
    frameDeg.betaDeg * DEG_TO_RAD,
  );
  renderer.setOnFrameDrag((dRaDeg, dDecDeg, dBetaDeg, rawDxDeg, rawDyDeg) => {
    ui?.applyFrameDelta(dRaDeg, dDecDeg, dBetaDeg, rawDxDeg, rawDyDeg);
  });

  const bindFloatingToggle = (
    toggle: HTMLButtonElement,
    win: HTMLElement,
    onOpen?: () => void,
  ): void => {
    toggle.addEventListener("click", () => {
      win.hidden = !win.hidden;
      toggle.classList.toggle("active", !win.hidden);
      if (!win.hidden) {
        bringFloatingWindowToFront(win);
        onOpen?.();
      }
    });
  };

  if (omegaToggle && omegaWindow) {
    omegaToggle.textContent = t("ui.omega_plane.toggle");
    const syncToggleState = (): void => {
      omegaToggle.classList.toggle("active", !omegaWindow.hidden);
    };
    ui.mountOmegaWindow(omegaWindow, () => {
      omegaWindow.hidden = true;
      syncToggleState();
    });
    bindFloatingToggle(omegaToggle, omegaWindow);
    syncToggleState();
  }

  if (colorsToggle && colorsWindow) {
    colorsToggle.textContent = t("ui.colors.toggle");
    colorsController = mountColorsWindow(
      colorsWindow,
      () => {
        colorsWindow.hidden = true;
        colorsToggle.classList.remove("active");
      },
      {
        onPaletteChange: (nextPalette: DisplayPalette) => {
          palette = nextPalette;
          renderer.setPalette(nextPalette);
          sixViews.setPalette(nextPalette);
          diagnosticsWindow.setColors(nextPalette.modelA, nextPalette.modelB);
        },
        onAppearanceChange: (nextAppearance: RenderAppearance) => {
          const prevColorBy = appearance.colorBy;
          appearance = nextAppearance;
          renderer.setAppearance(nextAppearance);
          sixViews.setAppearance(nextAppearance);
          if (nextAppearance.colorBy === "solid") {
            colorsController?.updateLegend(null, nextAppearance);
            return;
          }
          if (nextAppearance.colorBy !== prevColorBy || cachedScalarsA.length === 0) {
            dirtyScalarsA = true;
            dirtyScalarsB = true;
            scheduleRefresh();
            return;
          }
          colorsController?.updateLegend(
            computeScalarBounds(cachedScalarsA, nextAppearance.scale, nextAppearance.colorBy),
            nextAppearance,
          );
        },
      },
    );
    bindFloatingToggle(colorsToggle, colorsWindow);
  }

  if (sandboxToggle && sandboxWindow) {
    sandboxToggle.textContent = t("ui.sandbox.toggle");
    sandboxController = mountSandboxWindow(
      sandboxWindow,
      () => {
        sandboxWindow.hidden = true;
        sandboxToggle.classList.remove("active");
      },
      {
        getCurrentH0: (slot: ModelSlot) => readSlotH0(slot),
        onApplyConfigJson: (slot: ModelSlot, json: string) => {
          if (!session || !ui) return;
          session.set_sandbox_config_json(slot, json);
          if (slot === "B" && !abEnabled) {
            abEnabled = true;
            ui.setAbEnabled(true);
            diagnosticsWindow.setAbEnabled(true);
          }
          ui.setAvailableModels(
            session.list_models?.() ?? session.list_model_ids(),
            session.get_slot_model_id("A"),
            session.get_slot_model_id("B"),
          );
          syncSlotParameters(slot);
          markSlotModelDirty(slot);
        },
        onRequestExportJson: (slot: ModelSlot) => {
          if (!session) return null;
          return session.get_sandbox_config_json_for(slot) ?? null;
        },
        onLoadTemplateModel: (modelId: string) => {
          if (!session) return null;
          return session.export_model_template_json(modelId);
        },
      },
    );

    bindFloatingToggle(sandboxToggle, sandboxWindow);
  }

  if (diagnosticsToggle && diagnosticsWindowEl) {
    diagnosticsToggle.textContent = t("ui.diagnostics.toggle");
    diagnosticsWindow.mount(
      diagnosticsWindowEl,
      () => {
        diagnosticsWindowEl.hidden = true;
        diagnosticsToggle.classList.remove("active");
      },
      {
        fetchCurve: (
          slot: ModelSlot,
          kind: Exclude<
            DiagnosticCurveKind,
            | "redshift_hist"
            | "radial_homogeneity"
            | "volume_distortion"
            | "correlation_xi"
            | "correlation_xi_2d"
          >,
          zMax: number,
        ): Curve2DDto | null => {
          if (!session) return null;
          const aMin = Math.max(
            DIAGNOSTIC_MIN_A_MIN,
            Math.min(DIAGNOSTIC_MAX_A_MIN, 1 / (1 + Math.max(0.05, zMax))),
          );
          try {
            switch (kind) {
              case "distance":
                return session.compute_distance_curve(slot, zMax, DIAGNOSTIC_CURVE_SAMPLES);
              case "lookback":
                return session.compute_lookback_curve(slot, zMax, DIAGNOSTIC_CURVE_SAMPLES);
              case "spacetime":
                return session.compute_spacetime_curve(slot, zMax, DIAGNOSTIC_CURVE_SAMPLES);
              case "scale_factor":
                return session.compute_scale_factor_curve(
                  slot,
                  DIAGNOSTIC_A_MAX,
                  DIAGNOSTIC_CURVE_SAMPLES,
                );
              case "integrand":
                return session.compute_integrand_curve(
                  slot,
                  aMin,
                  DIAGNOSTIC_A_MAX,
                  DIAGNOSTIC_CURVE_SAMPLES,
                );
            }
          } catch {
            return null;
          }
        },
        fetchVolumeDistortion: (zMax: number): Curve2DDto | null => {
          if (!session) return null;
          try {
            return session.compute_volume_distortion_curve(zMax, DIAGNOSTIC_CURVE_SAMPLES);
          } catch {
            return null;
          }
        },
        fetchRedshiftHistogram: (bins: number, selectionOnly: boolean): RedshiftHistogramDto | null => {
          if (!session || session.object_count() === 0) return null;
          const mask = selectionOnly && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
          try {
            return session.compute_redshift_histogram(mask, bins, abEnabled);
          } catch {
            return null;
          }
        },
        fetchRadialHomogeneity: (
          bins: number,
          selectionOnly: boolean,
        ): RadialHomogeneityReportDto | null => {
          if (!session || session.object_count() < 2) return null;
          const mask = selectionOnly && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
          try {
            return session.compute_radial_homogeneity(mask, bins, abEnabled);
          } catch {
            return null;
          }
        },
        fetchCorrelationXi: (
          bins: number,
          rMaxMpc: number,
          selectionOnly: boolean,
        ): CorrelationReportDto | null => {
          if (!session || session.object_count() < 2) return null;
          const mask = selectionOnly && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
          try {
            return session.compute_correlation_xi(mask, bins, rMaxMpc, abEnabled);
          } catch {
            return null;
          }
        },
        fetchCorrelationXi2d: (
          bins: number,
          rMaxMpc: number,
          selectionOnly: boolean,
        ): Correlation2DReportDto | null => {
          if (!session || session.object_count() < 2) return null;
          const mask = selectionOnly && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
          try {
            return session.compute_correlation_xi_2d(mask, bins, bins, rMaxMpc, abEnabled);
          } catch {
            return null;
          }
        },
        getExportMetadata: () => buildExportMetadataHeader(),
      },
    );

    bindFloatingToggle(diagnosticsToggle, diagnosticsWindowEl, () => {
      diagnosticsWindow.refresh();
    });
  }

  if (onlineWindowEl) {
    onlineController = mountOnlineCatalogWindow(
      onlineWindowEl,
      () => {
        onlineWindowEl.hidden = true;
      },
      {
        getLoadedCount: (): number => session?.object_count() ?? 0,
        onLoadCsvSlice: (csv: string, isFirstSlice: boolean, dedup = false): number => {
          if (!session) {
            return 0;
          }
          const count = isFirstSlice
            ? session.load_catalog(csv, FORMAT_CSV)
            : dedup
              ? session.append_catalog_dedup(csv, FORMAT_CSV)
              : session.append_catalog(csv, FORMAT_CSV);
          markCatalogLoaded();
          return count;
        },
        onPersistCache: async (syncState) => {
          updateSyncState(syncState);
          if (!session || !ui || session.object_count() === 0) {
            return;
          }
          const count = session.object_count();
          const persistedSync: OnlineSyncState = {
            ...syncState,
            loadedObjects: count,
          };
          updateSyncState(persistedSync);
          const csv = `${serializeSyncHeader(persistedSync)}${session.export_catalog_csv(new Uint8Array(0))}`;
          const { bytes, compressed } = await compressCatalogCsv(csv);
          const sourceId = syncState.params.source;
          const filename = compressed ? `${sourceId}_${count}.csv.gz` : `${sourceId}_${count}.csv`;
          const ok = await saveCachedCatalog({
            filename,
            format: FORMAT_CSV,
            bytes,
            objectCount: count,
            savedAtIso: persistedSync.savedAtIso,
            syncState: persistedSync,
          });
          if (ok) {
            ui.setCachedCatalogInfo(count);
          }
        },
      },
    );
  }

  if (aboutToggle && aboutWindowEl) {
    aboutToggle.textContent = t("ui.about.toggle");
    const closeAbout = (): void => {
      aboutWindowEl.hidden = true;
      aboutToggle.classList.remove("active");
    };
    aboutController = mountAboutWindow(aboutWindowEl, closeAbout, () => wasmVersion);
    bindFloatingToggle(aboutToggle, aboutWindowEl, () => {
      aboutController?.refresh();
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && !aboutWindowEl.hidden) {
        closeAbout();
        aboutToggle.focus();
      }
    });
  }

  if (localeSelect) {
    for (const code of SUPPORTED_LOCALES) {
      const opt = document.createElement("option");
      opt.value = code;
      opt.textContent = t(`ui.locale.${code}`);
      localeSelect.append(opt);
    }
    localeSelect.value = activeLocale();
    localeSelect.addEventListener("change", () => {
      if (isLocaleCode(localeSelect.value)) {
        setLocale(localeSelect.value);
      }
    });
  }

  const buildExportMetadataHeader = (): ExportMetadataHeader => {
    const readModelLabel = (slot: ModelSlot): string => {
      const sel = document.querySelector<HTMLSelectElement>(`[data-testid='model-select-${slot}']`);
      return sel?.selectedOptions[0]?.textContent?.trim() || sel?.value || (slot === "A" ? "flrw_lcdm" : "tired_light");
    };
    const activeSlot: ModelSlot = abEnabled && currentMorph > 0.5 ? "B" : "A";
    const modelLabel = readModelLabel(activeSlot);
    const params = paramSpecs[activeSlot]
      .slice(0, 5)
      .map((spec) => {
        try {
          const val = session?.get_model_parameter(activeSlot, spec.id);
          return val !== undefined ? `${spec.symbol}=${Number(val.toPrecision(4))}` : "";
        } catch {
          return "";
        }
      })
      .filter((s) => s.length > 0)
      .join(" · ");
    const total = session?.object_count() ?? 0;
    const selCount = lastSelection?.selected_count ?? 0;
    const frameStr =
      activeAngleUnit === "rad"
        ? `α=${(frameDeg.raDeg * DEG_TO_RAD).toFixed(3)} rad · δ=${(frameDeg.decDeg * DEG_TO_RAD).toFixed(3)} rad · β=${(frameDeg.betaDeg * DEG_TO_RAD).toFixed(3)} rad`
        : `α=${frameDeg.raDeg.toFixed(1)}° · δ=${frameDeg.decDeg.toFixed(1)}° · β=${frameDeg.betaDeg.toFixed(1)}°`;
    return {
      title: `${t("ui.app.title")} — ${activeViewMode === "six" ? t("ui.view.mode.six") : t("ui.view.mode.simple")}`,
      modelSummary: abEnabled
        ? `${t("ui.slot.a.label")}: ${readModelLabel("A")} / ${t("ui.slot.b.label")}: ${readModelLabel("B")}`
        : `${t("ui.slot.a.label")}: ${modelLabel}`,
      paramsSummary: params || t("ui.ab.na"),
      frameSummary: `${frameStr} · ${projection3dMode}`,
      objectCountSummary:
        selCount > 0
          ? t("ui.selection.count", { selected: selCount, total })
          : t("ui.catalog.loaded", { count: total }),
    };
  };

  const buildColorbarLegend = (): { title: string; minLabel: string; maxLabel: string } | null => {
    if (appearance.colorBy === "solid" || cachedScalarsA.length === 0) {
      return null;
    }
    const bounds = computeScalarBounds(cachedScalarsA, appearance.scale, appearance.colorBy);
    const minVal = bounds.invert ? bounds.max : bounds.min;
    const maxVal = bounds.invert ? bounds.min : bounds.max;
    const fmt = (v: number): string =>
      Math.abs(v) >= 100 ? Math.round(v).toString() : v.toFixed(2);
    return {
      title: t(`ui.colors.by.${appearance.colorBy}`),
      minLabel: fmt(minVal),
      maxLabel: fmt(maxVal),
    };
  };

  const renderCurrentVectorSvg = (): string | null => {
    const meta = buildExportMetadataHeader();
    if (activeViewMode === "six") {
      return sixViews.exportSvg(meta);
    }
    return renderer.captureSvgDocument(meta, buildColorbarLegend());
  };

  if (exportPngBtn) {
    exportPngBtn.addEventListener("click", () => {
      if (activeViewMode === "six") {
        const url = sixViews.capturePngDataUrl();
        if (url) {
          triggerDataUrlDownload(url, "universe_six_views.png");
        }
        return;
      }
      const url = renderer.capturePngDataUrl(buildColorbarLegend());
      if (url) {
        triggerDataUrlDownload(url, "universe_3d.png");
      }
    });
  }

  if (exportSvgBtn) {
    exportSvgBtn.addEventListener("click", () => {
      const svg = renderCurrentVectorSvg();
      if (!svg) {
        return;
      }
      const filename = activeViewMode === "six" ? "universe_six_views.svg" : "universe_3d.svg";
      triggerBlobDownload(
        new TextEncoder().encode(svg),
        filename,
        "image/svg+xml;charset=utf-8",
      );
    });
  }

  if (exportPdfBtn) {
    exportPdfBtn.addEventListener("click", () => {
      if (!session || !ui) {
        return;
      }
      const metaHeader = buildExportMetadataHeader();
      const metadata = session.get_report_metadata();

      const buildSlotData = (slot: ModelSlot): ReportModelSlotData => {
        if (!session) {
          return {
            slot,
            modelId: "flrw_lcdm",
            modelName: "FLRW",
            geometry: "flat",
            parameters: [],
            causalCells: null,
          };
        }
        const modelId = session.get_slot_model_id(slot);
        const sel = document.querySelector<HTMLSelectElement>(`[data-testid='model-select-${slot}']`);
        const modelName = sel?.selectedOptions[0]?.textContent?.trim() || modelId;
        const geometry = session.get_slot_geometry(slot);
        const parameters = paramSpecs[slot].map((spec) => {
          let value = spec.default_value;
          try {
            value = session?.get_model_parameter(slot, spec.id) ?? value;
          } catch {
            // Keep spec default if parameter cannot be read.
          }
          return {
            id: spec.id,
            symbol: spec.symbol,
            label: t(spec.label),
            value,
            unit: spec.unit ? t(spec.unit) : "",
          };
        });
        let causalCells: number | null = null;
        try {
          const om0 = session.get_model_parameter(slot, "Om0");
          const ol0 = session.get_model_parameter(slot, "Ode0");
          const rawCells = session.compute_causal_cells(om0, ol0, omegaPlaneParams.zDecoupling);
          causalCells = Number.isFinite(rawCells) ? rawCells : null;
        } catch {
          causalCells = null;
        }
        let sandboxConfig: SandboxFormulaSnapshot | null = null;
        try {
          const rawJson =
            session.get_slot_equation_config_json(slot) || session.get_sandbox_config_json_for(slot);
          if (rawJson) {
            sandboxConfig = JSON.parse(rawJson) as SandboxFormulaSnapshot;
          }
        } catch {
          sandboxConfig = null;
        }
        return {
          slot,
          modelId,
          modelName,
          geometry,
          parameters,
          causalCells,
          sandboxConfig,
          domainStatus: slot === "A" ? domainStatusA : domainStatusB,
        };
      };

      const mainSvg =
        activeViewMode === "six"
          ? sixViews.exportSvg(metaHeader, "light", true)
          : renderer.captureSvgDocument(metaHeader, buildColorbarLegend(), "light", true);

      const diagKinds: DiagnosticCurveKind[] = [
        "distance",
        "lookback",
        "scale_factor",
        "integrand",
      ];
      if (abEnabled) {
        diagKinds.push("volume_distortion");
      }
      if (session.object_count() > 0) {
        diagKinds.push("redshift_hist");
      }
      if (session.object_count() >= 2) {
        diagKinds.push("radial_homogeneity", "correlation_xi", "correlation_xi_2d");
      }
      const diagnosticsSvg = diagnosticsWindow.exportSuiteSvg(
        diagKinds,
        undefined,
        undefined,
        undefined,
        false,
        "light",
      );
      const omegaPlaneSvg = ui.exportOmegaPlaneSvg("light");

      let comparisonReport: ComparisonReportDto | null = null;
      if (abEnabled && session.object_count() > 0) {
        try {
          comparisonReport = session.compare_ab();
        } catch {
          comparisonReport = null;
        }
      }

      let rulerMeasurement: GeodesicMeasurementDto | null = null;
      if (rulerIndices[0] !== null && rulerIndices[1] !== null && session.object_count() > 0) {
        try {
          rulerMeasurement = session.measure_geodesic(
            rulerIndices[0],
            rulerIndices[1],
            abEnabled,
          );
        } catch {
          rulerMeasurement = null;
        }
      }

      let radialHomogeneity: RadialHomogeneityReportDto | null = null;
      if (session.object_count() >= 2) {
        try {
          radialHomogeneity = session.compute_radial_homogeneity(
            selectionLockedMask ?? new Uint8Array(0),
            16,
            abEnabled,
          );
        } catch {
          radialHomogeneity = null;
        }
      }

      printCompleteReport({
        metadata,
        viewMode: activeViewMode,
        projection3dMode,
        angleUnit: activeAngleUnit,
        frameDeg,
        isoParams,
        selection: lastSelection,
        rulerMeasurement,
        abEnabled,
        comparison: comparisonReport,
        radialHomogeneity,
        omegaParams: omegaPlaneParams,
        slotA: buildSlotData("A"),
        slotB: abEnabled ? buildSlotData("B") : null,
        figures: {
          mainSvg,
          diagnosticsSvg,
          omegaPlaneSvg,
        },
      });
    });
  }

  const syncHeaderLocale = (): void => {
    const loc = activeLocale();
    document.documentElement.lang = loc;
    document.title = t("ui.app.title");
    if (appTitleEl) {
      appTitleEl.textContent = t("ui.app.title");
    }
    if (appEl) {
      appEl.dataset.dropLabel = t("ui.catalog.dropping");
    }
    if (localeSelect) {
      localeSelect.value = loc;
      localeSelect.title = t("ui.locale.label");
      localeSelect.setAttribute("aria-label", t("ui.locale.label"));
      for (const opt of Array.from(localeSelect.options)) {
        opt.textContent = t(`ui.locale.${opt.value}`);
      }
    }
    if (omegaToggle) omegaToggle.textContent = t("ui.omega_plane.toggle");
    if (colorsToggle) colorsToggle.textContent = t("ui.colors.toggle");
    if (sandboxToggle) sandboxToggle.textContent = t("ui.sandbox.toggle");
    if (diagnosticsToggle) diagnosticsToggle.textContent = t("ui.diagnostics.toggle");
    if (exportPngBtn) exportPngBtn.textContent = t("ui.export_png");
    if (exportSvgBtn) exportSvgBtn.textContent = t("ui.export_svg");
    if (exportPdfBtn) exportPdfBtn.textContent = t("ui.export_pdf");
    if (shareLinkBtn) shareLinkBtn.textContent = t("ui.share.link");
    if (aboutToggle) aboutToggle.textContent = t("ui.about.toggle");
    if (statusEl.dataset.state === "ready" && wasmVersion) {
      statusEl.textContent = t("ui.wasm.status.ready", { version: wasmVersion });
    } else if (statusEl.dataset.state === "missing-wasm") {
      statusEl.textContent = t("ui.wasm.status.missing");
    } else if (!statusEl.dataset.state) {
      statusEl.textContent = t("ui.wasm.status.loading");
    }
  };
  syncHeaderLocale();

  onLocaleChange(() => {
    syncHeaderLocale();
    updateDomainBanner();
    ui?.refreshLocale();
    sixViews.refreshLocale();
    colorsController?.refreshLocale();
    diagnosticsWindow.refreshLocale();
    onlineController?.refreshLocale();
    sandboxController?.refreshLocale();
    aboutController?.refreshLocale();
  });

  try {
    const mod = await tryLoadWasm();
    if (!mod) {
      statusEl.textContent = t("ui.wasm.status.missing");
      statusEl.dataset.state = "missing-wasm";
      return;
    }

    session = new mod.UniverseSession();
    wasmVersion = mod.crate_version();
    aboutController?.refresh();
    statusEl.textContent = t("ui.wasm.status.ready", { version: wasmVersion });
    statusEl.dataset.state = "ready";

    const readSlotParamsMap = (slot: ModelSlot): Record<string, number> => {
      if (!session) return {};
      const out: Record<string, number> = {};
      for (const spec of paramSpecs[slot]) {
        try {
          out[spec.id] = session.get_model_parameter(slot, spec.id);
        } catch {
          // Ignore unreadable parameter.
        }
      }
      return out;
    };

    const sharedScene = decodeSceneHash(window.location.hash);
    if (sharedScene) {
      if (sharedScene.loc) {
        setLocale(sharedScene.loc);
      }
      const availableIds = new Set(session.list_model_ids());
      if (sharedScene.mA && availableIds.has(sharedScene.mA)) {
        session.set_slot_model("A", sharedScene.mA);
      }
      if (sharedScene.pA) {
        for (const [k, v] of Object.entries(sharedScene.pA)) {
          try {
            session.set_model_parameter("A", k, v);
          } catch {
            // Ignore stale or out-of-range shared parameters.
          }
        }
      }
      if (sharedScene.mB && availableIds.has(sharedScene.mB)) {
        session.set_slot_model("B", sharedScene.mB);
      }
      if (sharedScene.pB) {
        for (const [k, v] of Object.entries(sharedScene.pB)) {
          try {
            session.set_model_parameter("B", k, v);
          } catch {
            // Ignore stale or out-of-range shared parameters.
          }
        }
      }
      if (sharedScene.ab !== undefined) {
        abEnabled = sharedScene.ab;
        ui.setAbEnabled(abEnabled);
        diagnosticsWindow.setAbEnabled(abEnabled);
      }
      if (sharedScene.view) {
        activeViewMode = sharedScene.view;
        const isSix = activeViewMode === "six";
        if (canvas) canvas.hidden = isSix;
        if (sixViewsRoot) sixViewsRoot.hidden = !isSix;
        ui.setProjection3dVisible(!isSix);
        renderer.setViewMode(activeViewMode);
      }
      if (sharedScene.proj) {
        projection3dMode = sharedScene.proj;
      }
      if (sharedScene.morph !== undefined) {
        currentMorph = sharedScene.morph;
        renderer.setMorphFactor(currentMorph);
        sixViews.setMorphFactor(currentMorph);
      }
      if (sharedScene.frame) {
        frameDeg = { ...sharedScene.frame };
        ui.setFrameAngles(frameDeg);
        renderer.setObserverFrame(
          frameDeg.raDeg * DEG_TO_RAD,
          frameDeg.decDeg * DEG_TO_RAD,
          frameDeg.betaDeg * DEG_TO_RAD,
        );
      }
      if (sharedScene.iso) {
        isoParams = { ...sharedScene.iso };
        isoEnabled = isoParams.enabled;
        renderer.setIsotropicVisible(isoEnabled);
        sixViews.setIsotropicVisible(isoEnabled);
        if (isoEnabled) {
          dirtyIso = true;
          dirtyIsoSix = true;
        }
      }
      ui.setViewState(activeViewMode, projection3dMode, currentMorph, isoParams);
      if (sharedScene.pal) {
        colorsController?.setPalette(sharedScene.pal);
      }
      if (sharedScene.app) {
        colorsController?.setAppearance(sharedScene.app);
      }
    }

    if (shareLinkBtn) {
      shareLinkBtn.addEventListener("click", () => {
        if (!session) return;
        const state: SceneShareState = {
          v: 1,
          loc: activeLocale(),
          ab: abEnabled,
          mA: session.get_slot_model_id("A"),
          pA: readSlotParamsMap("A"),
          mB: session.get_slot_model_id("B"),
          pB: readSlotParamsMap("B"),
          view: activeViewMode,
          proj: projection3dMode,
          morph: currentMorph,
          frame: { ...frameDeg },
          iso: { ...isoParams },
          pal: { ...palette },
          app: { ...appearance },
        };
        const hash = encodeSceneHash(state);
        try {
          window.history.replaceState(null, "", hash);
        } catch {
          window.location.hash = hash;
        }
        try {
          void navigator.clipboard?.writeText(window.location.href);
        } catch {
          // Clipboard API may be unavailable in restricted contexts.
        }
        statusEl.dataset.state = "ready";
        statusEl.textContent = t("ui.share.copied");
      });
    }

    const initialModels = session.list_models?.() ?? session.list_model_ids();
    ui.setAvailableModels(
      initialModels,
      session.get_slot_model_id("A"),
      session.get_slot_model_id("B"),
    );
    sandboxController?.setTemplateModels(
      Array.isArray(initialModels) && initialModels.every((m) => typeof m !== "string")
        ? initialModels
        : [],
    );
    syncSlotParameters("A");
    syncSlotParameters("B");
    ui.setOmegaPlaneCurves(
      session.compute_omega_plane_curves(OMEGA_PLANE_OM_MAX, OMEGA_PLANE_SAMPLES),
    );
    updateIsoAgeCurves();
    syncCurvatureBadge();
    diagnosticsWindow.refresh();
    scheduleRefresh();
    void loadCachedCatalog()
      .then((cached) => {
        ui?.setCachedCatalogInfo(cached ? cached.objectCount : null);
        if (cached?.syncState) {
          updateSyncState(cached.syncState);
        }
      })
      .catch(() => {
        // Ignore IndexedDB unavailability in private/restricted browsers.
      });
  } catch (err) {
    statusEl.textContent = t("ui.wasm.status.error", { detail: String(err) });
    statusEl.dataset.state = "error";
  }
}

if (typeof document !== "undefined") {
  void bootstrap();
}
