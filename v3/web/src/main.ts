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
  type HoverHit,
  type Projection3DMode,
  type ViewMode,
} from "./renderer/index.js";
import {
  DEFAULT_RENDER_APPEARANCE,
  computeScalarBounds,
  type RenderAppearance,
} from "./renderer/colormap.js";
import { decodeSceneHash, encodeSceneHash, type SceneShareState } from "./sceneState.js";
import { getSimbadStatus, lookupSimbadObject, type SimbadObjectInfo } from "./simbadLookup.js";
import {
  GALACTIC_CENTER_DISTANCE_PC,
  buildGalacticReferenceGeometry,
  loadConstellationVerticesPc,
} from "./constellations.js";
import {
  estimateSpectralInfo,
  hydrateRemoteObjectNames,
  hydrateRemoteOpenNgc,
  resolveCommonObjectName,
  resolveObjectTypeHint,
  searchNamedObjects,
} from "./starNames.js";
import type { ExportMetadataHeader } from "./svgExport.js";
import {
  printCompleteReport,
  type ReportMetadataDto,
  type ReportModelSlotData,
  type SandboxFormulaSnapshot,
} from "./reportExport.js";
import { mountColorsWindow, type ColorsWindowController } from "./ui/colorsWindow.js";
import {
  DEFAULT_FILTER_STATE,
  evaluateCatalogFilterMask,
  hasActiveCatalogFilters,
  mountFiltersWindow,
  type CatalogFilterState,
  type FilterPresetId,
  type FiltersWindowController,
} from "./ui/filtersWindow.js";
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
  type HrDiagramReportDto,
  type RadialHomogeneityReportDto,
  type RedshiftHistogramDto,
} from "./ui/diagnosticsWindow.js";
import { bringFloatingWindowToFront } from "./ui/floatingWindow.js";
import { mountAboutWindow, type AboutWindowController } from "./ui/aboutWindow.js";
import {
  DEFAULT_ONLINE_QUERY_PARAMS,
  extractSyncStateFromText,
  fetchAllSkyStratifiedSampleCsv,
  serializeSyncHeader,
  type OnlineQueryParams,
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
  clearCachedCatalog,
  compressCatalogCsvStream,
  loadCachedCatalog,
  saveCachedCatalog,
  triggerBlobDownload,
  triggerDataUrlDownload,
} from "./catalogStorage.js";
import { PersistentTileCache } from "./tileCache.js";
import { CameraTileScheduler } from "./tileScheduler.js";
import { WasmSessionClient } from "./wasmClient.js";

const DEG_TO_RAD = Math.PI / 180;
import {
  FORMAT_ASCII,
  FORMAT_CSV,
  FORMAT_FITS,
  decompressGzipBytes,
  inferCatalogFormat,
  readCatalogFileBytes,
} from "./catalogFileIo.js";
export { inferCatalogFormat, readCatalogFileBytes } from "./catalogFileIo.js";

const DEFAULT_H0_GYR = 67.66;

const DIAGNOSTIC_CURVE_SAMPLES = 96;
const DIAGNOSTIC_A_MAX = 1.0;
const DIAGNOSTIC_MIN_A_MIN = 0.01;
const DIAGNOSTIC_MAX_A_MIN = 0.95;
const INITIAL_OBSERVER_FRAME_DEG: ObserverFrameDeg = { raDeg: 35, decDeg: 20, betaDeg: 0 };



export { formatErrorMessage };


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
  const filtersWindowEl = document.querySelector<HTMLElement>("[data-testid='filters-window']");
  const filtersToggle = document.querySelector<HTMLButtonElement>("[data-testid='filters-toggle']");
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
  const exportGroupLabel = document.getElementById("export-group-label");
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
  const cameraHudEl = document.querySelector<HTMLElement>("[data-testid='camera-hud']");
  const objectSearchInput = document.querySelector<HTMLInputElement>(
    "[data-testid='object-search-input']",
  );
  const objectSearchResults = document.querySelector<HTMLUListElement>(
    "[data-testid='object-search-results']",
  );
  const objectSearchStatus = document.querySelector<HTMLElement>(
    "[data-testid='object-search-status']",
  );
  const hoverTooltipEl = document.querySelector<HTMLElement>(
    "[data-testid='object-hover-tooltip']",
  );
  let hoverInfoEnabled = false;
  let simbadLookupEnabled = true;
  let hoverSeq = 0;
  let simbadTimer: ReturnType<typeof setTimeout> | null = null;
  let simbadAbort: AbortController | null = null;
  let pinnedHover: {
    info: CatalogObjectInfoDto;
    hit: HoverHit;
    clientX: number;
    clientY: number;
    simbad: SimbadObjectInfo | null;
  } | null = null;
  const SIMBAD_DEBOUNCE_MS = 250;
  const cancelPendingSimbad = (): void => {
    if (simbadTimer !== null) {
      clearTimeout(simbadTimer);
      simbadTimer = null;
    }
    if (simbadAbort) {
      simbadAbort.abort();
      simbadAbort = null;
    }
  };
  const hideHoverTooltip = (unpin = false): void => {
    if (!unpin && pinnedHover !== null) {
      return;
    }
    pinnedHover = null;
    hoverSeq += 1;
    cancelPendingSimbad();
    if (hoverTooltipEl) {
      hoverTooltipEl.hidden = true;
      hoverTooltipEl.classList.remove("is-pinned");
    }
  };
  const showHoverTooltip = (
    info: CatalogObjectInfoDto,
    clientX: number,
    clientY: number,
    simbad: SimbadObjectInfo | null = null,
    hit: HoverHit | null = null,
    pinned = false,
  ): void => {
    if (!hoverTooltipEl || (!hoverInfoEnabled && !pinned) || activeViewMode === "six") {
      return;
    }
    if (pinned && hit) {
      pinnedHover = { info, hit, clientX, clientY, simbad };
    }
    hoverTooltipEl.classList.toggle("is-pinned", pinned);
    const title = document.createElement("div");
    title.className = "object-hover-title";
    const rawId = info.id?.trim() || "";
    const offlineName = resolveCommonObjectName(rawId);
    const displayName = simbad?.commonName ?? offlineName ?? (simbad?.mainId && simbad.mainId !== rawId ? simbad.mainId : null);
    title.textContent = displayName
      ? `${displayName} · ${rawId || t("ui.hover.object", { index: info.index })}`
      : rawId || t("ui.hover.object", { index: info.index });

    const frag = document.createDocumentFragment();
    if (pinned) {
      const header = document.createElement("div");
      header.className = "object-hover-header";
      const closeBtn = document.createElement("button");
      closeBtn.type = "button";
      closeBtn.className = "object-hover-close";
      closeBtn.dataset.testid = "object-tooltip-close";
      closeBtn.setAttribute("aria-label", t("ui.hover.close"));
      closeBtn.title = t("ui.hover.close");
      closeBtn.textContent = "×";
      closeBtn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        hideHoverTooltip(true);
      });
      header.append(title, closeBtn);
      frag.append(header);
    } else {
      frag.append(title);
    }
    const appendRow = (label: string, value: string): void => {
      const row = document.createElement("div");
      row.className = "object-hover-row";
      const k = document.createElement("span");
      k.textContent = label;
      const v = document.createElement("span");
      v.textContent = value;
      row.append(k, v);
      frag.append(row);
    };
    appendRow(
      t("ui.hover.ra_dec"),
      `${info.ra_deg.toFixed(3)}°, ${info.dec_deg.toFixed(3)}°`,
    );
    if (typeof info.galactic_l_deg === "number" && typeof info.galactic_b_deg === "number") {
      appendRow(
        t("ui.hover.galactic_lb"),
        `${info.galactic_l_deg.toFixed(2)}°, ${info.galactic_b_deg.toFixed(2)}°`,
      );
    }
    if (typeof info.parallax_mas === "number" && Number.isFinite(info.parallax_mas)) {
      appendRow(t("ui.hover.parallax"), `${info.parallax_mas.toFixed(3)} mas`);
    }
    if (typeof info.distance_pc === "number" && Number.isFinite(info.distance_pc)) {
      const distLabel =
        info.distance_pc >= 1000
          ? `${(info.distance_pc / 1000).toFixed(2)} kpc`
          : `${info.distance_pc.toFixed(1)} pc`;
      appendRow(t("ui.hover.distance_pc"), distLabel);
    } else {
      appendRow(t("ui.hover.redshift"), info.redshift.toFixed(4));
      const dist =
        radialMode === "angular_diameter"
          ? info.angular_diameter_distance_mpc
          : info.comoving_distance_mpc;
      if (typeof dist === "number" && Number.isFinite(dist)) {
        appendRow(
          t(radialMode === "angular_diameter" ? "ui.hover.distance_da" : "ui.hover.distance_dc"),
          `${dist.toFixed(1)} Mpc`,
        );
      }
      if (typeof info.lookback_time_gyr === "number" && Number.isFinite(info.lookback_time_gyr)) {
        appendRow(t("ui.hover.lookback"), `${info.lookback_time_gyr.toFixed(2)} Gyr`);
      }
    }
    if (simbad?.spectralType) {
      appendRow(t("ui.hover.simbad_sp_type"), simbad.spectralType);
    }
    if (simbad?.objectType) {
      appendRow(t("ui.hover.simbad_type"), simbad.objectType);
    } else {
      const ngcType = resolveObjectTypeHint(rawId);
      if (ngcType) {
        appendRow(t("ui.hover.simbad_type"), `${ngcType} (OpenNGC)`);
      }
    }
    if (typeof info.color_index === "number" && Number.isFinite(info.color_index)) {
      appendRow(t("ui.hover.color_index"), `${info.color_index.toFixed(2)} mag`);
      if (!simbad?.spectralType) {
        const spec = estimateSpectralInfo(info.color_index);
        if (spec) {
          appendRow(
            t("ui.hover.spectral_type"),
            `~${spec.spectralClass} (~${spec.teffK.toLocaleString(activeLocale())} K)`,
          );
        }
      }
    }
    if (typeof info.magnitude === "number" && Number.isFinite(info.magnitude)) {
      appendRow(t("ui.hover.mag"), info.magnitude.toFixed(2));
      if (typeof info.distance_pc === "number" && Number.isFinite(info.distance_pc) && info.distance_pc > 0) {
        const absMag = info.magnitude - 5 * Math.log10(info.distance_pc / 10);
        if (Number.isFinite(absMag)) {
          appendRow(t("ui.hover.abs_mag"), absMag.toFixed(2));
        }
      }
    }

    if (simbad?.commonName) {
      appendRow(t("ui.hover.name_source"), "SIMBAD");
    } else if (offlineName) {
      appendRow(t("ui.hover.name_source"), /^(?:NGC|IC)\b/i.test(rawId) ? "OpenNGC" : "IAU CSN");
    }
    if (simbadLookupEnabled && !simbad && getSimbadStatus() === "offline") {
      appendRow(t("ui.hover.simbad_status"), t("ui.hover.simbad_offline"));
    }

    if (pinned && hit) {
      const actions = document.createElement("div");
      actions.className = "object-hover-actions";
      const centerBtn = document.createElement("button");
      centerBtn.type = "button";
      centerBtn.className = "object-hover-action-btn";
      centerBtn.dataset.testid = "object-center-btn";
      centerBtn.textContent = t("ui.hover.center_on");
      centerBtn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        const worldPos = renderer.getObjectWorldPosition(hit);
        if (!worldPos) return;
        renderer.lookAtPoint(worldPos, true);
        updateCameraHud();
      });
      const viewFromBtn = document.createElement("button");
      viewFromBtn.type = "button";
      viewFromBtn.className = "object-hover-action-btn primary";
      viewFromBtn.dataset.testid = "object-view-from-btn";
      viewFromBtn.textContent = t("ui.hover.view_from");
      viewFromBtn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        const worldPos = renderer.getObjectWorldPosition(hit);
        if (!worldPos) return;
        if (activeViewMode === "six") {
          activeViewMode = "morph";
          if (canvas) canvas.hidden = false;
          if (sixViewsRoot) sixViewsRoot.hidden = true;
          ui?.setProjection3dVisible(true);
          ui?.setViewState(activeViewMode, projection3dMode, currentMorph, isoParams);
          renderer.setViewMode(activeViewMode);
        }
        renderer.setObserverEyeMode(true, worldPos);
        updateCameraHud();
        hideHoverTooltip(true);
      });
      actions.append(centerBtn, viewFromBtn);
      frag.append(actions);
    }

    hoverTooltipEl.replaceChildren(frag);
    hoverTooltipEl.hidden = false;
    const rect = hoverTooltipEl.getBoundingClientRect();
    const pad = 14;
    const left = Math.max(
      8,
      Math.min(window.innerWidth - rect.width - 8, clientX + pad),
    );
    const top = Math.max(
      8,
      Math.min(window.innerHeight - rect.height - 8, clientY + pad),
    );
    hoverTooltipEl.style.left = `${left}px`;
    hoverTooltipEl.style.top = `${top}px`;
  };
  const appTitleEl = document.getElementById("app-title");
  const onlineWindowEl = document.querySelector<HTMLElement>(
    "[data-testid='online-catalog-window']",
  );
  if (!statusEl) {
    return;
  }

  statusEl.textContent = t("ui.wasm.status.loading");
  statusEl.title = statusEl.textContent;
  const renderer = new WebGl2CosmographyRenderer();
  const sixViews = new SixViewsGridRenderer();
  const diagnosticsWindow = new DiagnosticsWindow();
  if (canvas) {
    renderer.attach(canvas);
  }

  let session: WasmSessionClient | null = null;
  let wasmVersion = "";
  const CSV_EXPORT_CHUNK_SIZE = 100_000;
  const exportSessionCsvCompressed = async (
    syncHeader = "",
  ): Promise<{ count: number; bytes: Uint8Array; compressed: boolean }> => {
    if (!session) {
      return { count: 0, bytes: new Uint8Array(0), compressed: false };
    }
    const activeSession = session;
    const count = activeSession.objectCount();
    const mask = new Uint8Array(0);
    async function* generateChunks(): AsyncGenerator<string> {
      if (syncHeader) yield syncHeader;
      for (let start = 0; start < count; start += CSV_EXPORT_CHUNK_SIZE) {
        yield await activeSession.exportCatalogCsvChunk(
          mask,
          start,
          CSV_EXPORT_CHUNK_SIZE,
          start === 0,
        );
      }
    }
    const { bytes, compressed } = await compressCatalogCsvStream(generateChunks());
    return { count, bytes, compressed };
  };

  const setStatusBusy = (): void => {
    if (!wasmVersion) return;
    statusEl.dataset.state = "busy";
    const msg = t("ui.wasm.status.busy", { version: wasmVersion });
    statusEl.textContent = msg;
    statusEl.title = msg;
  };
  const setStatusReady = (): void => {
    if (!wasmVersion) return;
    statusEl.dataset.state = "ready";
    const msg = t("ui.wasm.status.ready", { version: wasmVersion });
    statusEl.textContent = msg;
    statusEl.title = msg;
  };
  let ui: DomUniverseUiController | null = null;
  let colorsController: ColorsWindowController | null = null;
  let filtersController: FiltersWindowController | null = null;
  let sandboxController: SandboxWindowController | null = null;
  let onlineController: OnlineCatalogController | null = null;
  const tileCache = new PersistentTileCache();
  let tileScheduler: CameraTileScheduler | null = null;
  let lastOnlineQueryParams: OnlineQueryParams = { ...DEFAULT_ONLINE_QUERY_PARAMS };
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
  let spatialMode: "cosmology" | "galactic_pc" = "cosmology";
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
  const updateCameraHud = (): void => {
    if (!cameraHudEl) return;
    if (activeViewMode === "six") {
      cameraHudEl.hidden = true;
      return;
    }
    cameraHudEl.hidden = false;
    const view = renderer.getCameraViewState();
    const factorStr =
      view.zoomFactor >= 100
        ? Math.round(view.zoomFactor).toString()
        : view.zoomFactor >= 10
          ? view.zoomFactor.toFixed(1)
          : view.zoomFactor.toFixed(2);
    const distStr =
      spatialMode === "galactic_pc"
        ? view.distance >= 1000
          ? `${(view.distance / 1000).toFixed(2)} kpc`
          : `${view.distance < 100 ? view.distance.toFixed(1) : Math.round(view.distance)} pc`
        : view.distance < 100
          ? view.distance.toFixed(1)
          : Math.round(view.distance).toLocaleString(activeLocale());
    cameraHudEl.textContent = view.observerMode
      ? t("ui.camera.hud_observer", {
          zoom: factorStr,
          fov: view.fovDeg.toFixed(1),
        })
      : spatialMode === "galactic_pc"
        ? t("ui.camera.hud_galactic", { zoom: factorStr, distance: distStr })
        : t("ui.camera.hud_zoom", { zoom: factorStr, distance: distStr });
  };
  let activeViewMode: ViewMode = "morph";
  let frameDeg: ObserverFrameDeg = { ...INITIAL_OBSERVER_FRAME_DEG };
  let activeAngleUnit: AngleUnit = "deg";
  const paramSpecs: Record<ModelSlot, ParameterSpecDto[]> = { A: [], B: [] };
  const cachedParamValues: Record<ModelSlot, Record<string, number>> = { A: {}, B: {} };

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
  let dirtyMags = false;
  let dirtyLookback = true;
  let dirtyFilterBuffers = true;
  let dirtySelection = false;
  let filterState: CatalogFilterState = { ...DEFAULT_FILTER_STATE, spectralClasses: [] };
  let lastAgeKey = "";
  let lastCausalKey = "";
  let omegaPlaneParams: OmegaPlaneParams = { ...DEFAULT_OMEGA_PLANE_PARAMS };
  let cached4dA: Float32Array = new Float32Array(0);
  let cached4dB: Float32Array = new Float32Array(0);
  let cachedScalarsA: Float32Array = new Float32Array(0);
  let cachedScalarsB: Float32Array = new Float32Array(0);
  let cachedMagsA: Float32Array = new Float32Array(0);
  let cachedAbsMagsA: Float32Array = new Float32Array(0);
  let cachedDistA: Float32Array = new Float32Array(0);
  let cachedRedshiftA: Float32Array = new Float32Array(0);
  let cachedColorIdxA: Float32Array = new Float32Array(0);
  let cachedLookbackA: Float32Array = new Float32Array(0);
  let cachedPresentAgeA: number | null = null;
  let cachedBasisA: Float32Array = new Float32Array(10);
  let cachedBasisB: Float32Array = new Float32Array(10);
  let cachedOobMaskA: Uint8Array | null = null;
  let cachedOobMaskB: Uint8Array | null = null;
  let domainStatusA: SlotDomainStatusDto | null = null;
  let domainStatusB: SlotDomainStatusDto | null = null;
  let rafHandle: number | null = null;
  let flushInFlight = false;
  let flushQueued = false;
  let selectionSeq = 0;
  const uploadedGpuTileKey: Record<ModelSlot, Map<string, string>> = {
    A: new Map(),
    B: new Map(),
  };
  const modelEpoch: Record<ModelSlot, number> = { A: 0, B: 0 };

  const clearGpuTileTracking = (slot?: ModelSlot): void => {
    renderer.clearGpuTiles?.(slot);
    if (!slot || slot === "A") uploadedGpuTileKey.A.clear();
    if (!slot || slot === "B") uploadedGpuTileKey.B.clear();
  };

  const syncSlotGpuTiles = async (
    slot: ModelSlot,
    descriptors: readonly { canonical_id: string; revision: number }[],
    metric: string,
  ): Promise<void> => {
    if (!session) {
      return;
    }
    const keepIds = descriptors.map((d) => d.canonical_id);
    renderer.syncGpuTiles?.(slot, keepIds);
    const keepSet = new Set(keepIds);
    const uploadedMap = uploadedGpuTileKey[slot];
    for (const id of uploadedMap.keys()) {
      if (!keepSet.has(id)) {
        uploadedMap.delete(id);
      }
    }
    const epochTag = metric === "ab_diff" ? `${modelEpoch.A}:${modelEpoch.B}` : `${modelEpoch[slot]}`;
    const staleDescriptors = descriptors.filter((d) => {
      const nextKey = `${d.revision}|${projection3dMode}|${metric}|${epochTag}`;
      return uploadedMap.get(d.canonical_id) !== nextKey;
    });
    if (staleDescriptors.length === 0) {
      return;
    }
    const payloads = await Promise.all(
      staleDescriptors.map((d) =>
        session!.computeSingleTileGpuPayload(slot, d.canonical_id, projection3dMode, metric),
      ),
    );
    for (const payload of payloads) {
      const nextKey = `${payload.meta.revision}|${projection3dMode}|${metric}|${epochTag}`;
      renderer.upsertGpuTile?.(
        slot,
        payload.meta.canonical_id,
        payload.positions,
        payload.scalars,
        payload.meta.bounding_sphere,
        payload.meta.revision,
        payload.meta.lod_tier,
      );
      uploadedMap.set(payload.meta.canonical_id, nextKey);
    }
  };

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
        model: session.slotModelId(slot),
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

  const updateEarthMarkers = async (ra: number, dec: number, beta: number): Promise<void> => {
    if (!session) {
      return;
    }
    try {
      const [mA, mB] = await Promise.all([
        session.getEarthMarker("A", ra, dec, beta, projection3dMode),
        abEnabled
          ? session.getEarthMarker("B", ra, dec, beta, projection3dMode)
          : Promise.resolve(null),
      ]);
      earthMarkerA = mA;
      earthMarkerB = mB ?? mA;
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

  const refreshRulerMeasurement = async (): Promise<void> => {
    const [idxA, idxB] = rulerIndices;
    if (!session || !ui || session.objectCount() === 0 || idxA === null) {
      return;
    }
    try {
      if (idxB === null) {
        ui.setRulerState(await session.getObjectInfo(idxA), null);
      } else {
        ui.setRulerState(null, await session.measureGeodesic(idxA, idxB, abEnabled));
      }
    } catch {
      clearRulerState();
    }
  };

  const handleRulerPick = (index: number): void => {
    if (!session || !ui || index < 0 || index >= session.objectCount()) {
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
    void refreshRulerMeasurement();
  };

  const clearSelectionState = (): void => {
    selectionSeq += 1;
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

  const activeObjectCount = (): number => {
    if (!session) {
      return 0;
    }
    return session.isTiledMode() ? session.getCachedTileStats().resident_objects : session.objectCount();
  };

  const evaluateSelection = async (): Promise<void> => {
    if (!session || !ui || !activeCube || !cubeFrameRad || activeObjectCount() === 0) {
      clearSelectionState();
      return;
    }
    const seq = ++selectionSeq;
    const evalSlot: ModelSlot = abEnabled && currentMorph > 0.5 ? "B" : "A";
    const { summary, mask } = await session.selectHypercubeFast(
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
    if (seq !== selectionSeq) {
      return;
    }
    lastSelection = summary;
    selectionLockedMask = mask;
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
    if (!session || activeObjectCount() === 0) {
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
    void evaluateSelection();
  };

  const syncCurvatureBadge = (): void => {
    if (!session || !ui) {
      return;
    }
    const geomA = session.slotGeometry("A");
    const geomB = session.slotGeometry("B");
    if (abEnabled) {
      ui.setCurvatureInfo(geomA, geomB);
      ui.setProjection3dCurvedActive(geomA !== "flat" || geomB !== "flat");
    } else {
      ui.setCurvatureInfo(geomA);
      ui.setProjection3dCurvedActive(geomA !== "flat");
    }
  };

  const syncSlotValues = async (slot: ModelSlot): Promise<void> => {
    if (!session || !ui) {
      return;
    }
    const entries = await Promise.all(
      paramSpecs[slot].map(async (spec) => {
        const val = await session!.getModelParameter(slot, spec.id);
        return [spec.id, val] as const;
      }),
    );
    const values: Record<string, number> = {};
    for (const [k, v] of entries) {
      values[k] = v;
    }
    cachedParamValues[slot] = values;
    ui.syncParameterValues(slot, values);
    if (slot === "A" && values.Om0 !== undefined && values.Ode0 !== undefined) {
      ui.setOmegaPlanePoint(values.Om0, values.Ode0);
      void updateOmegaCausalReadout(values.Om0, values.Ode0);
    } else if (slot === "A") {
      ui.setOmegaPlaneCausalCount(null);
    }
  };

  const updateOmegaCausalReadout = async (om0?: number, ol0?: number): Promise<void> => {
    if (!session || !ui) {
      return;
    }
    let om = om0 ?? cachedParamValues.A.Om0;
    let ol = ol0 ?? cachedParamValues.A.Ode0;
    if (om === undefined || ol === undefined) {
      try {
        om = await session.getModelParameter("A", "Om0");
        ol = await session.getModelParameter("A", "Ode0");
      } catch {
        ui.setOmegaPlaneCausalCount(null);
        return;
      }
    }
    try {
      const cells = await session.computeCausalCells(om, ol, omegaPlaneParams.zDecoupling);
      ui.setOmegaPlaneCausalCount(cells);
    } catch {
      ui.setOmegaPlaneCausalCount(null);
    }
  };

  const readSlotH0 = (slot: ModelSlot): number =>
    cachedParamValues[slot]?.H0 ?? session?.slotH0(slot) ?? DEFAULT_H0_GYR;

  const updateIsoAgeCurves = async (): Promise<void> => {
    if (!session || !ui) {
      return;
    }
    const h0 = readSlotH0("A");
    const ageKey = `${h0}|${omegaPlaneParams.targetAgeGyr}|${omegaPlaneParams.deltaAgeGyr}`;
    const causalKey = `${omegaPlaneParams.zDecoupling}|${omegaPlaneParams.targetCausalCells}`;
    if (ageKey !== lastAgeKey) {
      lastAgeKey = ageKey;
      const safeIso = async (targetGyr: number): Promise<Curve2DDto | null> => {
        if (!session || targetGyr <= 0) return null;
        try {
          return await session.computeIsoAgeCurve(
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
      const [centerCurve, lowCurve, highCurve] = await Promise.all([
        safeIso(omegaPlaneParams.targetAgeGyr),
        hasBand ? safeIso(lowTarget) : Promise.resolve(null),
        hasBand ? safeIso(highTarget) : Promise.resolve(null),
      ]);
      ui.setOmegaPlaneIsoAgeBand(centerCurve, lowCurve, highCurve);
    }
    if (causalKey !== lastCausalKey) {
      lastCausalKey = causalKey;
      let causalCurve: Curve2DDto | null = null;
      try {
        causalCurve = await session.computeIsoCausalCellsCurve(
          OMEGA_PLANE_OM_MAX,
          omegaPlaneParams.targetCausalCells,
          omegaPlaneParams.zDecoupling,
          OMEGA_PLANE_CAUSAL_SAMPLES,
        );
      } catch {
        causalCurve = null;
      }
      ui.setOmegaPlaneCausalCurve(causalCurve);
      await updateOmegaCausalReadout();
    }
  };

  const syncEpochSliceFilter = async (): Promise<void> => {
    if (!session || !ui) {
      return;
    }
    const count = session.objectCount();
    const active = hasActiveCatalogFilters(filterState, epochSlice);
    if (count === 0) {
      renderer.setEpochMask?.(null, false);
      sixViews.setEpochMask(null, false);
      ui.setEpochBounds?.(cachedPresentAgeA, null, 0);
      filtersController?.setMatchSummary(null, 0);
      return;
    }
    if (epochSlice.enabled && (dirtyLookback || cachedLookbackA.length !== count)) {
      const [lb, age0] = await Promise.all([
        session.computeLookbackTimesF32("A"),
        session.getPresentAgeGyr("A"),
      ]);
      cachedLookbackA = lb;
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
    }
    if (!active) {
      renderer.setEpochMask?.(null, false);
      sixViews.setEpochMask(null, false);
      ui.setEpochBounds?.(cachedPresentAgeA, null, count);
      filtersController?.setEpochState(epochSlice, cachedPresentAgeA);
      filtersController?.setMatchSummary(count, count);
      return;
    }

    const needMag = filterState.magMin !== null || filterState.magMax !== null;
    const needAbs = filterState.absMagMin !== null || filterState.absMagMax !== null;
    const needDist = filterState.distMin !== null || filterState.distMax !== null;
    const needZ = filterState.zMin !== null || filterState.zMax !== null;
    const needColor =
      filterState.colorMin !== null ||
      filterState.colorMax !== null ||
      filterState.spectralClasses.length > 0;

    if (needMag && (dirtyFilterBuffers || cachedMagsA.length !== count)) {
      cachedMagsA = await session.computeObjectScalarsF32("A", "magnitude");
      renderer.setMagnitudesA?.(cachedMagsA);
      renderer.setMagnitudesB?.(cachedMagsA);
    }
    if (needAbs && (dirtyFilterBuffers || cachedAbsMagsA.length !== count)) {
      cachedAbsMagsA = await session.computeObjectScalarsF32("A", "abs_magnitude");
    }
    if (needDist && (dirtyFilterBuffers || cachedDistA.length !== count)) {
      cachedDistA = await session.computeObjectScalarsF32("A", "distance");
    }
    if (needZ && (dirtyFilterBuffers || cachedRedshiftA.length !== count)) {
      cachedRedshiftA = await session.computeObjectScalarsF32("A", "redshift");
    }
    if (needColor && (dirtyFilterBuffers || cachedColorIdxA.length !== count)) {
      cachedColorIdxA = await session.computeObjectScalarsF32("A", "color_index");
    }
    if (dirtyFilterBuffers && (needMag || needAbs || needDist || needZ || needColor)) {
      dirtyFilterBuffers = false;
    }

    const { mask, matched } = evaluateCatalogFilterMask(count, filterState, epochSlice, {
      magnitude: cachedMagsA,
      absMagnitude: cachedAbsMagsA,
      distance: cachedDistA,
      redshift: cachedRedshiftA,
      colorIndex: cachedColorIdxA,
      lookbackGyr: cachedLookbackA,
    });
    const isolate = epochSlice.enabled ? (epochSlice.isolate || filterState.isolate) : filterState.isolate;
    renderer.setEpochMask?.(mask, isolate);
    sixViews.setEpochMask(mask, isolate);
    ui.setEpochBounds?.(cachedPresentAgeA, epochSlice.enabled ? matched : null, count);
    filtersController?.setEpochState(epochSlice, cachedPresentAgeA);
    filtersController?.setMatchSummary(matched, count);
  };

  const flushScene = async (): Promise<void> => {
    rafHandle = null;
    if (!session || !ui) {
      return;
    }
    if (flushInFlight) {
      flushQueued = true;
      return;
    }
    flushInFlight = true;
    setStatusBusy();
    syncCurvatureBadge();
    void updateIsoAgeCurves();
    const tileStats = session.getCachedTileStats();
    const tiledMode = tileStats.tiled_mode;
    const count = tiledMode ? tileStats.resident_objects : session.objectCount();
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
          const isoSix = await session.generateIsotropicSixProjectionsF32(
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
          const isoPositions = await session.generateIsotropicConeProjectedF32(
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
        if (activeCube || lastSelection || selectionLockedMask) {
          clearSelectionState();
        }
        ui.setComparisonReport(null);
        clearGpuTileTracking();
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
        dirtyMags = false;
        cachedMagsA = new Float32Array(0);
        renderer.setMagnitudesA?.(cachedMagsA);
        renderer.setMagnitudesB?.(cachedMagsA);
      } else if (tiledMode) {
        domainStatusA = null;
        domainStatusB = null;
        cachedOobMaskA = null;
        cachedOobMaskB = null;
        renderer.setOutOfDomainMasks(null, null, 0, 0);
        sixViews.setOutOfDomainMasks(null, null, 0, 0);
        updateDomainBanner();

        if (activeViewMode === "six") {
          clearGpuTileTracking();
          const metric = appearance.colorBy;
          if (metric === "solid") {
            if (cachedScalarsA.length > 0 || cachedScalarsB.length > 0 || dirtyScalarsA || dirtyScalarsB) {
              cachedScalarsA = new Float32Array(0);
              cachedScalarsB = new Float32Array(0);
              sixViews.setScalars(cachedScalarsA, cachedScalarsB);
            }
            colorsController?.updateLegend(null, appearance);
            dirtyScalarsA = false;
            dirtyScalarsB = false;
          } else {
            const catalogOnlyMetric = metric === "redshift" || metric === "magnitude";
            if (dirtyScalarsA || cachedScalarsA.length !== count) {
              cachedScalarsA = await session.computeTiledScalars("A", metric);
              dirtyScalarsA = false;
            }
            if (abEnabled && (dirtyScalarsB || cachedScalarsB.length !== count)) {
              cachedScalarsB =
                catalogOnlyMetric || metric === "ab_diff"
                  ? cachedScalarsA
                  : await session.computeTiledScalars("B", metric);
              dirtyScalarsB = false;
            }
            sixViews.setScalars(cachedScalarsA, abEnabled ? cachedScalarsB : cachedScalarsA);
            colorsController?.updateLegend(
              computeScalarBounds(cachedScalarsA, appearance.scale, appearance.colorBy, appearance.colormap),
              appearance,
            );
          }

          const dataChanged = dirtySixA || (abEnabled && dirtySixB);
          if (dataChanged) {
            if (dirtySixA) {
              cached4dA = await session.computeTiledPositions4d("A");
              dirtySixA = false;
            }
            if (abEnabled && dirtySixB) {
              cached4dB = await session.computeTiledPositions4d("B");
              dirtySixB = false;
            }
            dirtySixBasis = true;
          }
          if (dirtySixBasis) {
            cachedBasisA = await session.computeObserverBasisF32("A", ra, dec, beta);
            cachedBasisB = abEnabled
              ? await session.computeObserverBasisF32("B", ra, dec, beta)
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
          renderer.setPositionsA(new Float32Array(0));
          renderer.setPositionsB(new Float32Array(0));
          const metric = appearance.colorBy;
          if (dirtyA || dirtyScalarsA || (abEnabled && (dirtyB || dirtyScalarsB))) {
            const descriptors = await session.getTileGpuDescriptors();
            await syncSlotGpuTiles("A", descriptors, metric);
            dirtyA = false;
            dirtyScalarsA = false;
            if (abEnabled) {
              await syncSlotGpuTiles("B", descriptors, metric);
              dirtyB = false;
              dirtyScalarsB = false;
            } else {
              clearGpuTileTracking("B");
              dirtyB = false;
              dirtyScalarsB = false;
            }
          } else if (!abEnabled && uploadedGpuTileKey.B.size > 0) {
            clearGpuTileTracking("B");
          }
          colorsController?.updateLegend(
            metric === "solid" ? null : (renderer.getGpuScalarBounds?.("A") ?? null),
            appearance,
          );
        }
        await updateEarthMarkers(ra, dec, beta);
        if (dirtySelection) {
          dirtySelection = false;
          if (activeCube && cubeFrameRad) {
            await evaluateSelection();
          }
        }
      } else {
        if (uploadedGpuTileKey.A.size > 0 || uploadedGpuTileKey.B.size > 0) {
          clearGpuTileTracking();
        }
        const refreshSlotDomain = dirtyA || dirtySixA || dirtyB || dirtySixB;
        if (refreshSlotDomain) {
          domainStatusA = await session.getSlotDomainStatus("A");
          cachedOobMaskA =
            domainStatusA.out_of_domain_count > 0 ? await session.getSlotOobMaskU8("A") : null;
          if (abEnabled) {
            domainStatusB = await session.getSlotDomainStatus("B");
            cachedOobMaskB =
              domainStatusB.out_of_domain_count > 0 ? await session.getSlotOobMaskU8("B") : null;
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
        if (epochSlice.enabled || hasActiveCatalogFilters(filterState, epochSlice) || dirtyLookback || dirtyFilterBuffers) {
          await syncEpochSliceFilter();
        }
        if (appearance.sizeByMagnitude && (dirtyMags || cachedMagsA.length !== count)) {
          cachedMagsA = await session.computeObjectScalarsF32("A", "magnitude");
          renderer.setMagnitudesA?.(cachedMagsA);
          renderer.setMagnitudesB?.(cachedMagsA);
          dirtyMags = false;
        }
        if (appearance.colorBy !== "solid" && (dirtyScalarsA || (abEnabled && dirtyScalarsB))) {
          const metric = appearance.colorBy;
          const catalogOnlyMetric = metric === "redshift" || metric === "magnitude";
          if (dirtyScalarsA) {
            cachedScalarsA = await session.computeObjectScalarsF32("A", metric);
            renderer.setScalarsA(cachedScalarsA);
            dirtyScalarsA = false;
          }
          if (abEnabled && dirtyScalarsB) {
            cachedScalarsB =
              catalogOnlyMetric || metric === "ab_diff"
                ? cachedScalarsA
                : await session.computeObjectScalarsF32("B", metric);
            renderer.setScalarsB(cachedScalarsB);
            dirtyScalarsB = false;
          }
          sixViews.setScalars(cachedScalarsA, abEnabled ? cachedScalarsB : cachedScalarsA);
          colorsController?.updateLegend(
            computeScalarBounds(cachedScalarsA, appearance.scale, appearance.colorBy, appearance.colormap),
            appearance,
          );
        }

        if (activeViewMode === "six") {
          const dataChanged = dirtySixA || (abEnabled && dirtySixB);
          if (dataChanged) {
            if (dirtySixA) {
              cached4dA = await session.computePositions4dF32("A");
              dirtySixA = false;
            }
            if (abEnabled && dirtySixB) {
              cached4dB = await session.computePositions4dF32("B");
              dirtySixB = false;
            }
            dirtySixBasis = true;
            dirtyTopology = true;
          }
          if (dirtyTopology) {
            const topoStatus = await session.getTopologyStatus("A");
            ui.setTopologyStatus?.(topoStatus);
            const active = topoStatus.mode !== "none";
            const [wireA, repA, wireB, repB] = await Promise.all([
              active && topologyState.showWireframe
                ? session.getTopologyWireframe4dF32("A")
                : Promise.resolve(new Float32Array(0)),
              active && topologyState.showReplicas
                ? session.computeTopologyReplicas4dF32("A", MAX_TOPOLOGY_REPLICA_POINTS)
                : Promise.resolve(new Float32Array(0)),
              abEnabled && active && topologyState.showWireframe
                ? session.getTopologyWireframe4dF32("B")
                : Promise.resolve(new Float32Array(0)),
              abEnabled && active && topologyState.showReplicas
                ? session.computeTopologyReplicas4dF32("B", MAX_TOPOLOGY_REPLICA_POINTS)
                : Promise.resolve(new Float32Array(0)),
            ]);
            sixViews.setTopology4d(
              repA,
              abEnabled ? repB : repA,
              wireA,
              abEnabled ? wireB : wireA,
            );
            dirtyTopology = false;
          }
          if (dirtySixBasis) {
            cachedBasisA = await session.computeObserverBasisF32("A", ra, dec, beta);
            cachedBasisB = abEnabled
              ? await session.computeObserverBasisF32("B", ra, dec, beta)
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
              await session.computePositionsProjectedF32("A", projection3dMode),
            );
            dirtyA = false;
            dirtyTopology = true;
          }
          if (abEnabled && dirtyB) {
            renderer.setPositionsB(
              await session.computePositionsProjectedF32("B", projection3dMode),
            );
            dirtyB = false;
            dirtyTopology = true;
          }
          if (dirtyTopology) {
            const topoStatus = await session.getTopologyStatus("A");
            ui.setTopologyStatus?.(topoStatus);
            const active = topoStatus.mode !== "none";
            const [wireA, repA, wireB, repB] = await Promise.all([
              active && topologyState.showWireframe
                ? session.getTopologyWireframe3dF32("A", projection3dMode)
                : Promise.resolve(new Float32Array(0)),
              active && topologyState.showReplicas
                ? session.computeTopologyReplicas3dF32(
                    "A",
                    projection3dMode,
                    MAX_TOPOLOGY_REPLICA_POINTS,
                  )
                : Promise.resolve(new Float32Array(0)),
              abEnabled && active && topologyState.showWireframe
                ? session.getTopologyWireframe3dF32("B", projection3dMode)
                : Promise.resolve(new Float32Array(0)),
              abEnabled && active && topologyState.showReplicas
                ? session.computeTopologyReplicas3dF32(
                    "B",
                    projection3dMode,
                    MAX_TOPOLOGY_REPLICA_POINTS,
                  )
                : Promise.resolve(new Float32Array(0)),
            ]);
            renderer.setTopologyGeometry?.(
              repA,
              abEnabled ? repB : repA,
              wireA,
              abEnabled ? wireB : wireA,
            );
            dirtyTopology = false;
          }
        }

        if (abEnabled && dirtyCompare) {
          ui.setComparisonReport(await session.compareAb());
          dirtyCompare = false;
        }

        await updateEarthMarkers(ra, dec, beta);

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
      await refreshRulerMeasurement();
      setStatusReady();
    } catch (err) {
      statusEl.dataset.state = "error";
      statusEl.textContent = formatErrorMessage(err);
    } finally {
      flushInFlight = false;
      if (flushQueued) {
        flushQueued = false;
        scheduleRefresh();
      }
    }
  };

  // Coalesce high-frequency slider/drag events to at most one WASM recomputation per animation frame.
  const scheduleRefresh = (): void => {
    if (flushInFlight) {
      flushQueued = true;
      return;
    }
    if (rafHandle !== null) {
      return;
    }
    rafHandle = window.requestAnimationFrame(() => {
      void flushScene();
    });
  };

  const syncSlotParameters = async (slot: ModelSlot): Promise<void> => {
    if (!session || !ui) {
      return;
    }
    const specs = await session.getModelParameters(slot);
    paramSpecs[slot] = specs;
    const closure = await session.getClosureState(slot);
    ui.setModelParameters(slot, specs, closure);
    await syncSlotValues(slot);
  };

  const isModelDependentColor = (): boolean =>
    appearance.colorBy === "distance" ||
    appearance.colorBy === "abs_magnitude" ||
    appearance.colorBy === "ab_diff";

  const markSlotModelDirty = (slot: ModelSlot): void => {
    modelEpoch[slot] += 1;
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
    clearGpuTileTracking();
    modelEpoch.A += 1;
    modelEpoch.B += 1;
    dirtyA = true;
    dirtyB = true;
    dirtyCompare = true;
    dirtyLookback = true;
    dirtyFilterBuffers = true;
    dirtySixA = true;
    dirtySixB = true;
    if (session) {
      void session.getSpatialMode().then((mode) => {
        const nextMode = mode === "galactic_pc" ? "galactic_pc" : "cosmology";
        const enteredGalactic = nextMode === "galactic_pc" && spatialMode !== "galactic_pc";
        spatialMode = nextMode;
        colorsController?.setDistanceUnit?.(nextMode === "galactic_pc" ? "pc" : "Mpc");
        filtersController?.setSpatialMode(nextMode);
        updateCameraHud();
        if (nextMode === "galactic_pc") {
          void hydrateRemoteObjectNames();
          void hydrateRemoteOpenNgc();
        }
        if (enteredGalactic && appearance.colorBy === "solid") {
          colorsController?.setAppearance({
            ...appearance,
            colorBy: "color_index",
            colormap: "stellar_bv",
            sizeByMagnitude: true,
          });
        }
      });
    }
    if (appearance.colorBy !== "solid") {
      dirtyScalarsA = true;
      dirtyScalarsB = true;
    }
    dirtyMags = true;
    scheduleRefresh();
  };

  const markTilesLoaded = (): void => {
    if (activeCube && cubeFrameRad) {
      dirtySelection = true;
    } else {
      clearSelectionState();
    }
    clearRulerState();
    dirtyA = true;
    dirtyB = true;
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
    tileScheduler?.stop();
    setStatusBusy();
    void readCatalogFileBytes(file)
      .then(async (bytes) => {
        if (!session) {
          return;
        }
        const format = inferCatalogFormat(file.name);
        const headerText =
          format !== FORMAT_FITS ? new TextDecoder().decode(bytes.subarray(0, 4096)) : "";
        await session.loadCatalogBytes(bytes, format, true);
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
        .then(async (raw) => {
          if (!session) {
            return;
          }
          setStatusBusy();
          await session.loadCatalog(raw, FORMAT_ASCII);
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
      if (!session || session.objectCount() === 0) {
        return;
      }
      setStatusBusy();
      const total = session.objectCount();
      const header = activeSyncState
        ? serializeSyncHeader({ ...activeSyncState, loadedObjects: total })
        : "";
      void exportSessionCsvCompressed(header)
        .then(({ count, bytes, compressed }) => {
          if (!session) return;
          const filename = compressed
            ? `universe_catalog_${count}.csv.gz`
            : `universe_catalog_${count}.csv`;
          triggerBlobDownload(
            bytes,
            filename,
            compressed ? "application/gzip" : "text/csv;charset=utf-8",
          );
          setStatusReady();
        })
        .catch((err) => {
          statusEl.textContent = formatErrorMessage(err);
          statusEl.dataset.state = "error";
        });
    },
    onExportVotable: () => {
      if (!session || session.objectCount() === 0) {
        return;
      }
      setStatusBusy();
      const hasSelection =
        Boolean(selectionLockedMask) && (lastSelection?.selected_count ?? 0) > 0;
      const mask =
        hasSelection && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
      const count =
        hasSelection && lastSelection ? lastSelection.selected_count : session.objectCount();
      void session
        .exportCatalogVotableXml(mask)
        .then((xml) => {
          const filename = hasSelection
            ? `universe_catalog_selection_${count}.vot`
            : `universe_catalog_${count}.vot`;
          triggerBlobDownload(
            new TextEncoder().encode(xml),
            filename,
            "application/x-votable+xml;charset=utf-8",
          );
          setStatusReady();
        })
        .catch((err) => {
          statusEl.textContent = formatErrorMessage(err);
          statusEl.dataset.state = "error";
        });
    },
    onExportJson: () => {
      if (!session || session.objectCount() === 0) {
        return;
      }
      setStatusBusy();
      const hasSelection =
        Boolean(selectionLockedMask) && (lastSelection?.selected_count ?? 0) > 0;
      const mask =
        hasSelection && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
      const count =
        hasSelection && lastSelection ? lastSelection.selected_count : session.objectCount();
      void session
        .exportCatalogJson(mask)
        .then((json) => {
          const filename = hasSelection
            ? `universe_catalog_selection_${count}.json`
            : `universe_catalog_${count}.json`;
          triggerBlobDownload(
            new TextEncoder().encode(json),
            filename,
            "application/json;charset=utf-8",
          );
          setStatusReady();
        })
        .catch((err) => {
          statusEl.textContent = formatErrorMessage(err);
          statusEl.dataset.state = "error";
        });
    },
    onRestoreCache: () => {
      if (!session || !ui) {
        return;
      }
      setStatusBusy();
      void loadCachedCatalog()
        .then(async (entry) => {
          if (!entry || !session) {
            setStatusReady();
            return;
          }
          const bytes = entry.filename.endsWith(".gz")
            ? await decompressGzipBytes(entry.bytes)
            : entry.bytes;
          const headerText =
            entry.format !== FORMAT_FITS ? new TextDecoder().decode(bytes.subarray(0, 4096)) : "";
          const count = await session.loadCatalogBytes(bytes, entry.format, true);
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
      void session
        .setSlotModel(slot, modelId)
        .then(async () => {
          await syncSlotParameters(slot);
          markSlotModelDirty(slot);
        })
        .catch((err) => {
          statusEl.dataset.state = "error";
          statusEl.textContent = formatErrorMessage(err);
        });
    },
    onParameterChange: (slot: ModelSlot, paramId: string, value: number) => {
      if (!session) {
        return;
      }
      void session
        .setModelParameter(slot, paramId, value)
        .then(async () => {
          // Keep linked closure parameters (e.g. Ω_k, Ω_Λ) synchronized with WASM state.
          await syncSlotValues(slot);
          ui?.setClosureState?.(slot, await session!.getClosureState(slot));
          markSlotModelDirty(slot);
        })
        .catch((err) => {
          void syncSlotValues(slot);
          statusEl.dataset.state = "error";
          statusEl.textContent = formatErrorMessage(err);
        });
    },
    onClosureTargetChange: (slot: ModelSlot, paramId: string) => {
      if (!session) {
        return;
      }
      void session
        .setClosureTarget(slot, paramId)
        .then(async () => {
          ui?.setClosureState?.(slot, await session!.getClosureState(slot));
        })
        .catch((err) => {
          statusEl.dataset.state = "error";
          statusEl.textContent = formatErrorMessage(err);
        });
    },
    onFlatUniverseToggle: (slot: ModelSlot, flat: boolean) => {
      if (!session) {
        return;
      }
      void session
        .setFlatUniverse(slot, flat)
        .then(async () => {
          await syncSlotValues(slot);
          ui?.setClosureState?.(slot, await session!.getClosureState(slot));
          markSlotModelDirty(slot);
        })
        .catch(async (err) => {
          ui?.setClosureState?.(slot, await session!.getClosureState(slot));
          statusEl.dataset.state = "error";
          statusEl.textContent = formatErrorMessage(err);
        });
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
      updateCameraHud();
      if (isSix) {
        hideHoverTooltip(true);
      }
      if (isSix && appearance.colorBy !== "solid" && cachedScalarsA.length !== activeObjectCount()) {
        dirtyScalarsA = true;
        dirtyScalarsB = abEnabled;
      }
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
      renderer.setAbEnabled?.(enabled);
      diagnosticsWindow.setAbEnabled(enabled);
      if (!enabled) {
        currentMorph = 0;
        renderer.setMorphFactor(0);
        sixViews.setMorphFactor(0);
        ui?.setComparisonReport(null);
        domainStatusB = null;
        cachedOobMaskB = null;
        cached4dB = new Float32Array(0);
        cachedScalarsB = new Float32Array(0);
        void session?.releaseSlotCache("B").catch(() => {});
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
      void session
        .setModelParameter("A", "Om0", om0)
        .then(() => session!.setModelParameter("A", "Ode0", ode0))
        .then(async () => {
          await syncSlotValues("A");
          markSlotModelDirty("A");
        })
        .catch(() => {
          // Ignore clicks on models that do not expose Om0 / Ode0 (e.g. tired light).
        });
    },
    onOmegaPlaneParamsChange: (nextParams: OmegaPlaneParams) => {
      omegaPlaneParams = nextParams;
      lastAgeKey = "";
      lastCausalKey = "";
      setStatusBusy();
      void updateIsoAgeCurves().finally(setStatusReady);
    },
    onEarthMarkerToggle: (visible: boolean) => {
      renderer.setEarthMarkerVisible(visible);
      sixViews.setEarthMarkerVisible(visible);
    },
    onLocalizeZoomToggle: (enabled: boolean) => {
      sixViews.setLocalizeZoom(enabled);
    },
    onHoverInfoToggle: (enabled: boolean) => {
      hoverInfoEnabled = enabled;
      renderer.setHoverPickEnabled(enabled);
      if (enabled) {
        void hydrateRemoteObjectNames();
        void hydrateRemoteOpenNgc();
      } else {
        hideHoverTooltip();
      }
    },
    onSimbadLookupToggle: (enabled: boolean) => {
      simbadLookupEnabled = enabled;
      if (!enabled) {
        cancelPendingSimbad();
      }
    },
    onConstellationsToggle: (visible: boolean) => {
      if (!visible) {
        renderer.setConstellationOverlay?.(null, false);
        return;
      }
      renderer.setConstellationOverlay?.(null, true);
      void loadConstellationVerticesPc().then((verts) => {
        if (verts) {
          renderer.setConstellationOverlay?.(verts, true);
        }
      });
    },
    onGalacticCenterToggle: (visible: boolean) => {
      if (!visible) {
        renderer.setGalacticCenterOverlay?.(null, null, false);
        return;
      }
      const geom = buildGalacticReferenceGeometry(GALACTIC_CENTER_DISTANCE_PC);
      renderer.setGalacticCenterOverlay?.(geom.lines, geom.marker, true);
    },
    onCenterGalacticCenter: () => {
      if (activeViewMode === "six") {
        activeViewMode = "morph";
        if (canvas) canvas.hidden = false;
        if (sixViewsRoot) sixViewsRoot.hidden = true;
        ui?.setProjection3dVisible(true);
        ui?.setViewState(activeViewMode, projection3dMode, currentMorph, isoParams);
        renderer.setViewMode(activeViewMode);
      }
      const geom = buildGalacticReferenceGeometry(GALACTIC_CENTER_DISTANCE_PC);
      renderer.setGalacticCenterOverlay?.(geom.lines, geom.marker, true);
      const toggle = document.querySelector<HTMLInputElement>(
        "[data-testid='galactic-center-toggle']",
      );
      if (toggle) toggle.checked = true;
      renderer.focusTarget([GALACTIC_CENTER_DISTANCE_PC, 0, 0]);
      updateCameraHud();
    },
    onCenterOrigin: () => {
      if (activeViewMode === "six") {
        sixViews.focusTarget(null);
      } else {
        renderer.focusTarget(null);
      }
    },
    onCenterEarth: () => {
      void updateEarthMarkers(
        frameDeg.raDeg * DEG_TO_RAD,
        frameDeg.decDeg * DEG_TO_RAD,
        frameDeg.betaDeg * DEG_TO_RAD,
      ).then(() => {
        const marker = abEnabled && currentMorph > 0.5 ? earthMarkerB : earthMarkerA;
        if (activeViewMode === "six") {
          sixViews.focusTarget(marker.proj_xyzt);
        } else {
          renderer.focusTarget(marker.xyz);
        }
      });
    },
    onPlaceCameraOrigin: () => {
      if (activeViewMode === "six") {
        activeViewMode = "morph";
        if (canvas) canvas.hidden = false;
        if (sixViewsRoot) sixViewsRoot.hidden = true;
        ui?.setProjection3dVisible(true);
        ui?.setViewState(activeViewMode, projection3dMode, currentMorph, isoParams);
        renderer.setViewMode(activeViewMode);
      }
      renderer.setObserverEyeMode(true, [0, 0, 0]);
      updateCameraHud();
    },
    onPlaceCameraEarth: () => {
      void updateEarthMarkers(
        frameDeg.raDeg * DEG_TO_RAD,
        frameDeg.decDeg * DEG_TO_RAD,
        frameDeg.betaDeg * DEG_TO_RAD,
      ).then(() => {
        const marker = abEnabled && currentMorph > 0.5 ? earthMarkerB : earthMarkerA;
        if (activeViewMode === "six") {
          activeViewMode = "morph";
          if (canvas) canvas.hidden = false;
          if (sixViewsRoot) sixViewsRoot.hidden = true;
          ui?.setProjection3dVisible(true);
          ui?.setViewState(activeViewMode, projection3dMode, currentMorph, isoParams);
          renderer.setViewMode(activeViewMode);
        }
        renderer.setObserverEyeMode(true, marker.xyz);
        updateCameraHud();
      });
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
      void session.setRadialMode(mode).then(() => {
        dirtyA = true;
        dirtySixA = true;
        dirtyB = abEnabled;
        dirtySixB = abEnabled;
        dirtyTopology = true;
        dirtyIso = isoEnabled;
        dirtyIsoSix = isoEnabled;
        scheduleRefresh();
      });
    },
    onTopologyChange: (nextTopo: TopologyState) => {
      topologyState = nextTopo;
      if (!session) return;
      void session
        .setTopologyConfig(nextTopo.mode, nextTopo.lxMpc, nextTopo.lyMpc, nextTopo.lzMpc)
        .then(() => {
          dirtyA = true;
          dirtySixA = true;
          dirtyB = abEnabled;
          dirtySixB = abEnabled;
          dirtyTopology = true;
          scheduleRefresh();
        })
        .catch(async (err) => {
          statusEl.dataset.state = "error";
          statusEl.textContent = formatErrorMessage(err);
          if (nextTopo.mode === "poincare_s3" && session) {
            topologyState = { ...nextTopo, mode: "none" };
            await session.setTopologyConfig("none", nextTopo.lxMpc, nextTopo.lyMpc, nextTopo.lzMpc);
            ui?.setTopologyStatus?.(await session.getTopologyStatus("A"));
          }
        });
    },
    onEpochSliceChange: (slice: EpochSliceState) => {
      epochSlice = slice;
      void syncEpochSliceFilter();
    },
  });

  const fetchAndShowTooltip = (
    hit: HoverHit,
    clientX: number,
    clientY: number,
    pinned: boolean,
  ): void => {
    if (!session || activeViewMode === "six") {
      return;
    }
    const seq = ++hoverSeq;
    cancelPendingSimbad();
    const req =
      hit.kind === "tile"
        ? session.getTileObjectInfo("A", hit.tileId, hit.index)
        : session.getObjectInfo(hit.index);
    void req
      .then((info) => {
        if (seq !== hoverSeq) return;
        showHoverTooltip(info, clientX, clientY, null, hit, pinned);
        if (!simbadLookupEnabled) return;
        simbadTimer = setTimeout(() => {
          simbadTimer = null;
          if (seq !== hoverSeq || (!hoverInfoEnabled && !pinned) || !simbadLookupEnabled) return;
          const ac = new AbortController();
          simbadAbort = ac;
          void lookupSimbadObject(
            { id: info.id, raDeg: info.ra_deg, decDeg: info.dec_deg },
            { signal: ac.signal },
          ).then((simbad) => {
            if (seq !== hoverSeq) return;
            if (!simbad && getSimbadStatus() !== "offline") return;
            showHoverTooltip(info, clientX, clientY, simbad, hit, pinned);
          });
        }, SIMBAD_DEBOUNCE_MS);
      })
      .catch(() => {
        if (seq === hoverSeq) hideHoverTooltip(pinned);
      });
  };

  renderer.setOnObjectPick((index) => handleRulerPick(index));
  renderer.setOnObjectHover((hit, clientX, clientY) => {
    if (pinnedHover !== null) {
      return;
    }
    if (!hit || !hoverInfoEnabled || !session || activeViewMode === "six") {
      hideHoverTooltip();
      return;
    }
    fetchAndShowTooltip(hit, clientX, clientY, false);
  });
  renderer.setOnObjectClick?.((hit, clientX, clientY) => {
    if (!hit || !session || activeViewMode === "six") {
      hideHoverTooltip(true);
      return;
    }
    fetchAndShowTooltip(hit, clientX, clientY, true);
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && pinnedHover !== null) {
      hideHoverTooltip(true);
    }
  });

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
  renderer.setOnFrameSync?.((raDeg, decDeg, betaDeg) => {
    frameDeg = {
      raDeg: ((raDeg % 360) + 360) % 360,
      decDeg: Math.max(-89, Math.min(89, decDeg)),
      betaDeg: ((betaDeg % 360) + 360) % 360,
    };
    ui?.setFrameAngles(frameDeg);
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
          const prevSizeByMag = Boolean(appearance.sizeByMagnitude);
          appearance = nextAppearance;
          renderer.setAppearance(nextAppearance);
          sixViews.setAppearance(nextAppearance);
          if (nextAppearance.sizeByMagnitude && (!prevSizeByMag || cachedMagsA.length === 0)) {
            dirtyMags = true;
            scheduleRefresh();
          }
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
          const legendBounds =
            session?.isTiledMode() && activeViewMode !== "six"
              ? (renderer.getGpuScalarBounds?.("A") ?? null)
              : computeScalarBounds(cachedScalarsA, nextAppearance.scale, nextAppearance.colorBy, nextAppearance.colormap);
          colorsController?.updateLegend(legendBounds, nextAppearance);
        },
      },
    );
    bindFloatingToggle(colorsToggle, colorsWindow);
  }

  if (filtersToggle && filtersWindowEl) {
    filtersToggle.textContent = t("ui.filters.toggle");
    filtersController = mountFiltersWindow(
      filtersWindowEl,
      () => {
        filtersWindowEl.hidden = true;
        filtersToggle.classList.remove("active");
      },
      {
        onFiltersChange: (next) => {
          filterState = next;
          void syncEpochSliceFilter();
        },
        onEpochChange: (next) => {
          epochSlice = next;
          void syncEpochSliceFilter();
        },
        onApplyPreset: (preset: FilterPresetId) => {
          if (preset === "naked_eye") {
            filterState = {
              ...DEFAULT_FILTER_STATE,
              magMax: 6.5,
              isolate: true,
              hideMissing: true,
              spectralClasses: [],
            };
            colorsController?.setAppearance({
              ...appearance,
              colorBy: "color_index",
              colormap: "stellar_bv",
              sizeByMagnitude: true,
              additive: true,
              opacity: 0.95,
              pointSizePx: 3.4,
            });
          } else if (preset === "spiral_arms") {
            filterState = {
              ...DEFAULT_FILTER_STATE,
              absMagMax: -1.0,
              spectralClasses: ["O", "B", "A"],
              isolate: true,
              hideMissing: true,
            };
            colorsController?.setAppearance({
              ...appearance,
              colorBy: "color_index",
              colormap: "stellar_bv",
              sizeByMagnitude: false,
              additive: true,
              opacity: 0.45,
              pointSizePx: 2.2,
            });
            const geom = buildGalacticReferenceGeometry(GALACTIC_CENTER_DISTANCE_PC);
            renderer.setGalacticCenterOverlay?.(geom.lines, geom.marker, true);
            const galToggle = document.querySelector<HTMLInputElement>(
              "[data-testid='galactic-center-toggle']",
            );
            if (galToggle) galToggle.checked = true;
            if (activeViewMode !== "six") {
              renderer.focusTarget([GALACTIC_CENTER_DISTANCE_PC, 0, 0]);
              updateCameraHud();
            }
          } else {
            filterState = {
              ...DEFAULT_FILTER_STATE,
              magMax: 10.0,
              isolate: true,
              hideMissing: true,
              spectralClasses: [],
            };
            colorsController?.setAppearance({
              ...appearance,
              colorBy: "color_index",
              colormap: "stellar_bv",
              sizeByMagnitude: true,
              additive: true,
              opacity: 0.35,
              pointSizePx: 1.8,
            });
          }
          epochSlice = { ...epochSlice, enabled: false };
          filtersController?.setEpochState(epochSlice, cachedPresentAgeA);
          filtersController?.setFiltersState(filterState);
          void syncEpochSliceFilter();
        },
      },
    );
    bindFloatingToggle(filtersToggle, filtersWindowEl, () => {
      void syncEpochSliceFilter();
    });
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
        onApplyConfigJson: async (slot: ModelSlot, json: string) => {
          if (!session || !ui) return;
          await session.setSandboxConfigJson(slot, json);
          if (slot === "B" && !abEnabled) {
            abEnabled = true;
            renderer.setAbEnabled?.(true);
            ui.setAbEnabled(true);
            diagnosticsWindow.setAbEnabled(true);
          }
          const models = session.models();
          ui.setAvailableModels(
            models.length > 0 ? models : session.modelIds(),
            session.slotModelId("A"),
            session.slotModelId("B"),
          );
          await syncSlotParameters(slot);
          markSlotModelDirty(slot);
        },
        onRequestExportJson: async (slot: ModelSlot) => {
          if (!session) return null;
          return (await session.getSandboxConfigJsonFor(slot)) ?? null;
        },
        onLoadTemplateModel: async (modelId: string) => {
          if (!session) return null;
          return session.exportModelTemplateJson(modelId);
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
        fetchCurve: async (
          slot: ModelSlot,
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
        ): Promise<Curve2DDto | null> => {
          if (!session) return null;
          const aMin = Math.max(
            DIAGNOSTIC_MIN_A_MIN,
            Math.min(DIAGNOSTIC_MAX_A_MIN, 1 / (1 + Math.max(0.05, zMax))),
          );
          try {
            switch (kind) {
              case "distance":
                return await session.computeDistanceCurve(slot, zMax, DIAGNOSTIC_CURVE_SAMPLES);
              case "lookback":
                return await session.computeLookbackCurve(slot, zMax, DIAGNOSTIC_CURVE_SAMPLES);
              case "spacetime":
                return await session.computeSpacetimeCurve(slot, zMax, DIAGNOSTIC_CURVE_SAMPLES);
              case "scale_factor":
                return await session.computeScaleFactorCurve(
                  slot,
                  DIAGNOSTIC_A_MAX,
                  DIAGNOSTIC_CURVE_SAMPLES,
                );
              case "integrand":
                return await session.computeIntegrandCurve(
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
        fetchVolumeDistortion: async (zMax: number): Promise<Curve2DDto | null> => {
          if (!session) return null;
          try {
            return await session.computeVolumeDistortionCurve(zMax, DIAGNOSTIC_CURVE_SAMPLES);
          } catch {
            return null;
          }
        },
        fetchRedshiftHistogram: async (
          bins: number,
          selectionOnly: boolean,
        ): Promise<RedshiftHistogramDto | null> => {
          if (!session || session.objectCount() === 0) return null;
          const mask = selectionOnly && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
          try {
            return await session.computeRedshiftHistogram(mask, bins, abEnabled);
          } catch {
            return null;
          }
        },
        fetchRadialHomogeneity: async (
          bins: number,
          selectionOnly: boolean,
          flux?: { useFluxLimit: boolean; magLimit: number; kAlpha: number },
        ): Promise<RadialHomogeneityReportDto | null> => {
          if (!session || session.objectCount() < 2) return null;
          const mask = selectionOnly && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
          try {
            if (flux?.useFluxLimit) {
              return await session.computeSchmidtVVmax(
                mask,
                bins,
                abEnabled,
                true,
                flux.magLimit,
                flux.kAlpha,
              );
            }
            return await session.computeRadialHomogeneity(mask, bins, abEnabled);
          } catch {
            return null;
          }
        },
        fetchCorrelationXi: async (
          bins: number,
          rMaxMpc: number,
          selectionOnly: boolean,
          opts?: { empiricalNz?: boolean; useExternalRandoms?: boolean },
        ): Promise<CorrelationReportDto | null> => {
          if (!session || session.objectCount() < 2) return null;
          const mask = selectionOnly && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
          try {
            return await session.computeCorrelationXi(
              mask,
              bins,
              rMaxMpc,
              abEnabled,
              opts?.empiricalNz ?? false,
              opts?.useExternalRandoms ?? false,
            );
          } catch {
            return null;
          }
        },
        fetchCorrelationXi2d: async (
          bins: number,
          rMaxMpc: number,
          selectionOnly: boolean,
          opts?: { empiricalNz?: boolean; useExternalRandoms?: boolean },
        ): Promise<Correlation2DReportDto | null> => {
          if (!session || session.objectCount() < 2) return null;
          const mask = selectionOnly && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
          try {
            return await session.computeCorrelationXi2d(
              mask,
              bins,
              bins,
              rMaxMpc,
              abEnabled,
              opts?.empiricalNz ?? false,
              opts?.useExternalRandoms ?? false,
            );
          } catch {
            return null;
          }
        },
        fetchHrDiagram: async (selectionOnly: boolean): Promise<HrDiagramReportDto | null> => {
          if (!session || session.objectCount() === 0) return null;
          const mask = selectionOnly && selectionLockedMask ? selectionLockedMask : new Uint8Array(0);
          try {
            return await session.computeHrDiagram(mask, 12_000);
          } catch {
            return null;
          }
        },
        loadRandomCatalogFile: async (file: File): Promise<number> => {
          if (!session) return 0;
          const bytes = await readCatalogFileBytes(file);
          const format = inferCatalogFormat(file.name);
          return session.loadRandomCatalogBytes(bytes, format, true);
        },
        clearRandomCatalog: async (): Promise<void> => {
          if (!session) return;
          await session.clearRandomCatalog();
        },
        isTiledPartialSample: (): boolean =>
          Boolean(session && session.isTiledMode() && session.objectCount() === 0),
        hasStratifiedSample: (): boolean =>
          Boolean(session && session.isTiledMode() && session.objectCount() > 0),
        getStratifiedSampleCount: (): number => session?.objectCount() ?? 0,
        requestStratifiedSample: async (): Promise<number> => {
          if (!session) return 0;
          const csv = await fetchAllSkyStratifiedSampleCsv(lastOnlineQueryParams, 6, 1200);
          const diagCount = await session.loadDiagnosticCatalog(csv, FORMAT_CSV);
          diagnosticsWindow.refresh();
          return diagCount;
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
        getLoadedCount: (): number => session?.objectCount() ?? 0,
        onLoadCsvSlice: async (
          csv: string,
          isFirstSlice: boolean,
          dedup = false,
        ): Promise<number> => {
          if (!session) {
            return 0;
          }
          const count = isFirstSlice
            ? (tileScheduler?.stop(), await session.loadCatalog(csv, FORMAT_CSV))
            : dedup
              ? await session.appendCatalogDedup(csv, FORMAT_CSV)
              : await session.appendCatalog(csv, FORMAT_CSV);
          markCatalogLoaded();
          return count;
        },
        onStartCameraStream: (streamParams) => {
          lastOnlineQueryParams = { ...streamParams };
          if (!tileScheduler) {
            return;
          }
          tileScheduler.start(streamParams);
        },
        onStopCameraStream: () => {
          tileScheduler?.stop();
        },
        onPersistCache: async (syncState) => {
          updateSyncState(syncState);
          if (!session || !ui || session.objectCount() === 0) {
            return;
          }
          const count = session.objectCount();
          const persistedSync: OnlineSyncState = {
            ...syncState,
            loadedObjects: count,
          };
          updateSyncState(persistedSync);
          const { bytes, compressed } = await exportSessionCsvCompressed(
            serializeSyncHeader(persistedSync),
          );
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
        onResetSyncAndCache: async () => {
          tileScheduler?.stop();
          updateSyncState(null);
          try {
            await session?.clearTileRegistry();
            await clearCachedCatalog();
            await tileCache.clearAll();
          } catch {
            // Non-fatal if IndexedDB/OPFS is blocked in private browsing.
          }
          markTilesLoaded();
          ui?.setCachedCatalogInfo(null);
          if (tileScheduler) {
            onlineController?.setTileStreamStatus?.(tileScheduler.getStatus());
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
      opt.textContent = code.toUpperCase();
      opt.title = t(`ui.locale.${code}`);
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
        const val = cachedParamValues[activeSlot]?.[spec.id] ?? spec.default_value;
        return Number.isFinite(val) ? `${spec.symbol}=${Number(val.toPrecision(4))}` : "";
      })
      .filter((s) => s.length > 0)
      .join(" · ");
    const total = session?.objectCount() ?? 0;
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
    const bounds = computeScalarBounds(cachedScalarsA, appearance.scale, appearance.colorBy, appearance.colormap);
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
      setStatusBusy();
      void (async () => {
        if (!session || !ui) return;
        const metaHeader = buildExportMetadataHeader();
        const metadata = await session.getReportMetadata();

        const buildSlotData = async (slot: ModelSlot): Promise<ReportModelSlotData> => {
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
          const modelId = session.slotModelId(slot);
          const sel = document.querySelector<HTMLSelectElement>(
            `[data-testid='model-select-${slot}']`,
          );
          const modelName = sel?.selectedOptions[0]?.textContent?.trim() || modelId;
          const geometry = session.slotGeometry(slot);
          const parameters = paramSpecs[slot].map((spec) => {
            const val = cachedParamValues[slot]?.[spec.id] ?? spec.default_value;
            return {
              id: spec.id,
              symbol: spec.symbol,
              label: t(spec.label),
              value: val,
              unit: spec.unit ? t(spec.unit) : "",
            };
          });
          let causalCells: number | null = null;
          try {
            const om0 = await session.getModelParameter(slot, "Om0");
            const ol0 = await session.getModelParameter(slot, "Ode0");
            const rawCells = await session.computeCausalCells(
              om0,
              ol0,
              omegaPlaneParams.zDecoupling,
            );
            causalCells = Number.isFinite(rawCells) ? rawCells : null;
          } catch {
            causalCells = null;
          }
          let sandboxConfig: SandboxFormulaSnapshot | null = null;
          try {
            const rawJson =
              (await session.getSlotEquationConfigJson(slot)) ||
              (await session.getSandboxConfigJsonFor(slot));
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
        if (session.objectCount() > 0) {
          diagKinds.push("redshift_hist");
        }
        if (session.objectCount() >= 2) {
          diagKinds.push("radial_homogeneity", "correlation_xi", "correlation_xi_2d");
        }
        const diagnosticsSvg = await diagnosticsWindow.exportSuiteSvg(
          diagKinds,
          undefined,
          undefined,
          undefined,
          false,
          "light",
        );
        const omegaPlaneSvg = ui.exportOmegaPlaneSvg("light");

        let comparisonReport: ComparisonReportDto | null = null;
        if (abEnabled && session.objectCount() > 0) {
          try {
            comparisonReport = await session.compareAb();
          } catch {
            comparisonReport = null;
          }
        }

        let rulerMeasurement: GeodesicMeasurementDto | null = null;
        if (rulerIndices[0] !== null && rulerIndices[1] !== null && session.objectCount() > 0) {
          try {
            rulerMeasurement = await session.measureGeodesic(
              rulerIndices[0],
              rulerIndices[1],
              abEnabled,
            );
          } catch {
            rulerMeasurement = null;
          }
        }

        let radialHomogeneity: RadialHomogeneityReportDto | null = null;
        if (session.objectCount() >= 2) {
          try {
            radialHomogeneity = await session.computeRadialHomogeneity(
              selectionLockedMask ?? new Uint8Array(0),
              16,
              abEnabled,
            );
          } catch {
            radialHomogeneity = null;
          }
        }

        const [slotA, slotB] = await Promise.all([
          buildSlotData("A"),
          abEnabled ? buildSlotData("B") : Promise.resolve(null),
        ]);

        const tileStatsForReport = session.getCachedTileStats();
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
          tiledSummary: tileStatsForReport.tiled_mode
            ? {
                tileCount: tileStatsForReport.tile_count,
                residentObjects: tileStatsForReport.resident_objects,
                hasStratifiedSample: session.objectCount() > 0,
              }
            : null,
          omegaParams: omegaPlaneParams,
          slotA,
          slotB,
          figures: {
            mainSvg,
            diagnosticsSvg,
            omegaPlaneSvg,
          },
        });
        setStatusReady();
      })().catch((err) => {
        statusEl.dataset.state = "error";
        statusEl.textContent = formatErrorMessage(err);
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
        opt.textContent = opt.value.toUpperCase();
        opt.title = t(`ui.locale.${opt.value}`);
      }
    }
    if (omegaToggle) omegaToggle.textContent = t("ui.omega_plane.toggle");
    if (colorsToggle) colorsToggle.textContent = t("ui.colors.toggle");
    if (filtersToggle) filtersToggle.textContent = t("ui.filters.toggle");
    if (sandboxToggle) sandboxToggle.textContent = t("ui.sandbox.toggle");
    if (diagnosticsToggle) diagnosticsToggle.textContent = t("ui.diagnostics.toggle");
    if (exportGroupLabel) exportGroupLabel.textContent = t("ui.export.group");
    if (exportPngBtn) {
      exportPngBtn.textContent = "PNG";
      exportPngBtn.title = t("ui.export_png");
      exportPngBtn.setAttribute("aria-label", t("ui.export_png"));
    }
    if (exportSvgBtn) {
      exportSvgBtn.textContent = "SVG";
      exportSvgBtn.title = t("ui.export_svg");
      exportSvgBtn.setAttribute("aria-label", t("ui.export_svg"));
    }
    if (exportPdfBtn) {
      exportPdfBtn.textContent = t("ui.export_pdf");
      exportPdfBtn.title = t("ui.export_pdf");
    }
    if (shareLinkBtn) shareLinkBtn.textContent = t("ui.share.link");
    if (aboutToggle) aboutToggle.textContent = t("ui.about.toggle");
    if (objectSearchInput) {
      objectSearchInput.placeholder = t("ui.search.placeholder");
      objectSearchInput.setAttribute("aria-label", t("ui.search.aria"));
    }
    if (statusEl.dataset.state === "ready" && wasmVersion) {
      statusEl.textContent = t("ui.wasm.status.ready", { version: wasmVersion });
    } else if (statusEl.dataset.state === "missing-wasm") {
      statusEl.textContent = t("ui.wasm.status.missing");
    } else if (!statusEl.dataset.state) {
      statusEl.textContent = t("ui.wasm.status.loading");
    }
    statusEl.title = statusEl.textContent ?? "";
  };
  syncHeaderLocale();

  if (objectSearchInput && objectSearchResults && objectSearchStatus) {
    interface SearchOption {
      queryId: string;
      primary: string;
      meta: string;
    }
    let searchTimer: ReturnType<typeof setTimeout> | null = null;
    let searchStatusTimer: ReturnType<typeof setTimeout> | null = null;
    let searchSeq = 0;
    let searchOptions: SearchOption[] = [];
    let activeSearchIdx = -1;

    const closeSearchDropdown = (): void => {
      searchOptions = [];
      activeSearchIdx = -1;
      objectSearchResults.hidden = true;
      objectSearchResults.replaceChildren();
    };
    const showSearchStatus = (msg: string): void => {
      closeSearchDropdown();
      if (searchStatusTimer !== null) clearTimeout(searchStatusTimer);
      objectSearchStatus.textContent = msg;
      objectSearchStatus.hidden = false;
      searchStatusTimer = setTimeout(() => {
        objectSearchStatus.hidden = true;
        searchStatusTimer = null;
      }, 3500);
    };
    const hideSearchStatus = (): void => {
      if (searchStatusTimer !== null) {
        clearTimeout(searchStatusTimer);
        searchStatusTimer = null;
      }
      objectSearchStatus.hidden = true;
    };
    const syncActiveOptionClass = (): void => {
      const items = objectSearchResults.querySelectorAll<HTMLLIElement>("li");
      items.forEach((el, idx) => {
        el.classList.toggle("is-active", idx === activeSearchIdx);
      });
    };
    const selectSearchOption = (queryId: string, label: string): void => {
      closeSearchDropdown();
      hideSearchStatus();
      if (!session) {
        showSearchStatus(t("ui.search.not_found", { query: label }));
        return;
      }
      void session.findObjectIndex(queryId).then((idx) => {
        if (idx === null) {
          showSearchStatus(t("ui.search.not_found", { query: label }));
          return;
        }
        objectSearchInput.value = label;
        if (activeViewMode === "six") {
          activeViewMode = "morph";
          if (canvas) canvas.hidden = false;
          if (sixViewsRoot) sixViewsRoot.hidden = true;
          ui?.setProjection3dVisible(true);
          ui?.setViewState(activeViewMode, projection3dMode, currentMorph, isoParams);
          renderer.setViewMode(activeViewMode);
        }
        const hit: HoverHit = { kind: "catalog", index: idx };
        const worldPos = renderer.getObjectWorldPosition(hit);
        if (worldPos) {
          renderer.lookAtPoint(worldPos, true);
          updateCameraHud();
        }
        const vpRect = canvas?.getBoundingClientRect();
        const cx = vpRect ? vpRect.left + vpRect.width * 0.5 + 12 : window.innerWidth * 0.5;
        const cy = vpRect ? vpRect.top + vpRect.height * 0.5 - 24 : window.innerHeight * 0.5;
        fetchAndShowTooltip(hit, cx, cy, true);
      });
    };
    const renderSearchOptions = (opts: SearchOption[]): void => {
      searchOptions = opts;
      activeSearchIdx = opts.length > 0 ? 0 : -1;
      if (opts.length === 0) {
        closeSearchDropdown();
        return;
      }
      const frag = document.createDocumentFragment();
      opts.forEach((opt, idx) => {
        const li = document.createElement("li");
        li.className = idx === activeSearchIdx ? "header-search-item is-active" : "header-search-item";
        li.dataset.testid = "object-search-item";
        li.setAttribute("role", "option");
        const primary = document.createElement("span");
        primary.textContent = opt.primary;
        const meta = document.createElement("span");
        meta.className = "header-search-item-meta";
        meta.textContent = opt.meta;
        li.append(primary, meta);
        li.addEventListener("pointerdown", (ev) => {
          ev.preventDefault();
          selectSearchOption(opt.queryId, opt.primary);
        });
        frag.append(li);
      });
      objectSearchResults.replaceChildren(frag);
      objectSearchResults.hidden = false;
    };
    const refreshSearchSuggestions = (raw: string): void => {
      const q = raw.trim();
      hideSearchStatus();
      if (!q) {
        closeSearchDropdown();
        return;
      }
      const seq = ++searchSeq;
      const named = searchNamedObjects(q, 10);
      const idPromise = session ? session.searchObjectIds(q, 8) : Promise.resolve<string[]>([]);
      void idPromise.then((catalogIds) => {
        if (seq !== searchSeq) return;
        const seen = new Set<string>();
        const merged: SearchOption[] = [];
        const add = (queryId: string, primary: string, meta: string): void => {
          const norm = queryId.toLowerCase().replace(/\s+/g, "").replace(/^hip0*/, "");
          if (seen.has(norm)) return;
          seen.add(norm);
          merged.push({ queryId, primary, meta });
        };
        for (const item of named) {
          const meta = item.source === "iau" ? `HIP ${item.id}` : item.id;
          add(item.id, item.name, meta);
        }
        for (const cid of catalogIds) {
          const common = resolveCommonObjectName(cid);
          add(cid, common ?? cid, common ? cid : "");
        }
        renderSearchOptions(merged.slice(0, 12));
      });
    };

    objectSearchInput.addEventListener("focus", () => {
      void Promise.all([hydrateRemoteObjectNames(), hydrateRemoteOpenNgc()]).then((res) => {
        if ((res[0] || res[1]) && objectSearchInput.value.trim()) {
          refreshSearchSuggestions(objectSearchInput.value);
        }
      });
    });
    objectSearchInput.addEventListener("input", () => {
      if (searchTimer !== null) clearTimeout(searchTimer);
      searchTimer = setTimeout(() => {
        searchTimer = null;
        refreshSearchSuggestions(objectSearchInput.value);
      }, 90);
    });
    objectSearchInput.addEventListener("keydown", (ev) => {
      if (ev.key === "ArrowDown") {
        if (searchOptions.length > 0) {
          ev.preventDefault();
          activeSearchIdx = (activeSearchIdx + 1) % searchOptions.length;
          syncActiveOptionClass();
        }
      } else if (ev.key === "ArrowUp") {
        if (searchOptions.length > 0) {
          ev.preventDefault();
          activeSearchIdx = (activeSearchIdx - 1 + searchOptions.length) % searchOptions.length;
          syncActiveOptionClass();
        }
      } else if (ev.key === "Escape") {
        closeSearchDropdown();
        hideSearchStatus();
      } else if (ev.key === "Enter") {
        ev.preventDefault();
        if (searchOptions.length > 0) {
          const chosen = searchOptions[Math.max(0, activeSearchIdx)];
          selectSearchOption(chosen.queryId, chosen.primary);
        } else if (objectSearchInput.value.trim()) {
          const raw = objectSearchInput.value.trim();
          selectSearchOption(raw, raw);
        }
      }
    });
    document.addEventListener("pointerdown", (ev) => {
      const target = ev.target;
      if (target instanceof Node && !objectSearchInput.parentElement?.contains(target)) {
        closeSearchDropdown();
        hideSearchStatus();
      }
    });
  }

  onLocaleChange(() => {
    syncHeaderLocale();
    updateDomainBanner();
    updateCameraHud();
    ui?.refreshLocale();
    sixViews.refreshLocale();
    colorsController?.refreshLocale();
    filtersController?.refreshLocale();
    diagnosticsWindow.refreshLocale();
    onlineController?.refreshLocale();
    sandboxController?.refreshLocale();
    aboutController?.refreshLocale();
    if (pinnedHover !== null) {
      showHoverTooltip(
        pinnedHover.info,
        pinnedHover.clientX,
        pinnedHover.clientY,
        pinnedHover.simbad,
        pinnedHover.hit,
        true,
      );
    }
  });

  try {
    const client = new WasmSessionClient();
    const initRes = await client.init();
    if (!initRes.ready) {
      statusEl.textContent = t("ui.wasm.status.missing");
      statusEl.dataset.state = "missing-wasm";
      return;
    }

    session = client;
    wasmVersion = initRes.version;
    statusEl.dataset.worker = initRes.usingWorker ? "1" : "0";
    tileScheduler = new CameraTileScheduler({
      session: client,
      tileCache,
      getCameraFrustum: () =>
        renderer.getCameraFrustumState?.() ?? {
          target: [0, 0, 0],
          eye: [0, 0, 12000],
          distance: 12000,
          fovYRad: Math.PI / 3,
          aspect: 16 / 9,
        },
      isSixViews: () => activeViewMode === "six",
      getActiveSlot: () => "A",
      onTilesUpdated: () => {
        markTilesLoaded();
      },
      onStatusChange: (tileStatus) => {
        onlineController?.setTileStreamStatus?.(tileStatus);
      },
      onError: (err) => {
        statusEl.dataset.state = "error";
        statusEl.textContent = formatErrorMessage(err);
      },
    });
    renderer.setOnCameraChange?.(() => {
      updateCameraHud();
      tileScheduler?.notifyCameraMoved();
    });
    updateCameraHud();
    aboutController?.refresh();
    setStatusReady();

    const readSlotParamsMap = (slot: ModelSlot): Record<string, number> => ({
      ...(cachedParamValues[slot] ?? {}),
    });

    const sharedScene = decodeSceneHash(window.location.hash);
    if (sharedScene) {
      if (sharedScene.loc) {
        setLocale(sharedScene.loc);
      }
      const availableIds = new Set(session.modelIds());
      if (sharedScene.mA && availableIds.has(sharedScene.mA)) {
        await session.setSlotModel("A", sharedScene.mA);
      }
      if (sharedScene.pA) {
        for (const [k, v] of Object.entries(sharedScene.pA)) {
          try {
            await session.setModelParameter("A", k, v);
          } catch {
            // Ignore stale or out-of-range shared parameters.
          }
        }
      }
      if (sharedScene.mB && availableIds.has(sharedScene.mB)) {
        await session.setSlotModel("B", sharedScene.mB);
      }
      if (sharedScene.pB) {
        for (const [k, v] of Object.entries(sharedScene.pB)) {
          try {
            await session.setModelParameter("B", k, v);
          } catch {
            // Ignore stale or out-of-range shared parameters.
          }
        }
      }
      if (sharedScene.ab !== undefined) {
        abEnabled = sharedScene.ab;
        renderer.setAbEnabled?.(abEnabled);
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
          mA: session.slotModelId("A"),
          pA: readSlotParamsMap("A"),
          mB: session.slotModelId("B"),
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
          void navigator.clipboard?.writeText?.(window.location.href)?.catch(() => {
            // Clipboard API may be denied in headless or restricted contexts.
          });
        } catch {
          // Clipboard API may be unavailable in restricted contexts.
        }
        statusEl.dataset.state = "ready";
        statusEl.textContent = t("ui.share.copied");
        statusEl.title = statusEl.textContent;
      });
    }

    const initialModels = session.models();
    const fallbackIds = session.modelIds();
    ui.setAvailableModels(
      initialModels.length > 0 ? initialModels : fallbackIds,
      session.slotModelId("A"),
      session.slotModelId("B"),
    );
    sandboxController?.setTemplateModels(initialModels);
    await syncSlotParameters("A");
    await syncSlotParameters("B");
    ui.setOmegaPlaneCurves(
      await session.computeOmegaPlaneCurves(OMEGA_PLANE_OM_MAX, OMEGA_PLANE_SAMPLES),
    );
    await updateIsoAgeCurves();
    syncCurvatureBadge();
    diagnosticsWindow.refresh();
    scheduleRefresh();
    void loadCachedCatalog()
      .then((cached) => {
        ui?.setCachedCatalogInfo(cached ? cached.objectCount : null);
        if (cached?.syncState && cached.syncState.completedSlices < cached.syncState.totalSlices) {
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
