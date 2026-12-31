/**
 * Declarative UI controller for model A/B selection, auto-generated parameter sliders,
 * catalog file import, morphing control, and quantitative A/B comparison readout.
 */

import { t } from "../i18n.js";
import type { Projection3DMode, ViewMode } from "../renderer/index.js";
import {
  OmegaPlaneWidget,
  type Curve2DDto,
  type OmegaPlaneCurvesDto,
  type OmegaPlaneParams,
} from "./omegaPlane.js";
import type { SvgTheme } from "../svgExport.js";

import {
  ANGLE_DECIMALS,
  ANGLE_STEP_DEG,
  DEFAULT_ISOTROPIC_PARAMS,
  DEFAULT_WHEEL_ZOOM_STEP,
  DEG_TO_RAD,
  FULL_CIRCLE_DEG,
  MAX_DEC_DEG,
  MIN_DEC_DEG,
  MORPH_SLIDER_MAX,
  MORPH_SLIDER_MIN,
  MORPH_SLIDER_STEP,
  PERCENT_DECIMALS,
  PERCENT_FACTOR,
  RAD_DECIMALS,
  SANDBOX_SLOT_B_ID,
  SANDBOX_SLOT_B_SUFFIX,
  clampDecDeg,
  wrapDeg360,
  type AngleUnit,
  type CatalogObjectInfoDto,
  type ClosureUiState,
  type ComparisonReportDto,
  type ControlsTabId,
  type EpochSliceState,
  type GeodesicMeasurementDto,
  type IsotropicConeParams,
  type ModelOptionDto,
  type ModelSlot,
  type ObserverFrameDeg,
  type ObserverLocks,
  type ParameterSpecDto,
  type RadialMode,
  type RadialModeOptionDto,
  type SelectionSummaryDto,
  type SlotDomainStatusDto,
  type TopologyMode,
  type TopologyState,
  type TopologyStatusDto,
  type UiCallbacks,
  type UniverseUiController,
} from "./types.js";

export {
  DEFAULT_ISOTROPIC_PARAMS,
  type AngleUnit,
  type CatalogObjectInfoDto,
  type ClosureUiState,
  type ComparisonReportDto,
  type ControlsTabId,
  type EpochSliceState,
  type GeodesicMeasurementDto,
  type IsotropicConeParams,
  type ModelOptionDto,
  type ModelSlot,
  type ObserverFrameDeg,
  type ObserverLocks,
  type ParameterSpecDto,
  type RadialMode,
  type RadialModeOptionDto,
  type SelectionSummaryDto,
  type SlotDomainStatusDto,
  type TopologyMode,
  type TopologyState,
  type TopologyStatusDto,
  type UiCallbacks,
  type UniverseUiController,
} from "./types.js";

export class DomUniverseUiController implements UniverseUiController {
  private readonly callbacks: UiCallbacks;
  private slotASelect: HTMLSelectElement | null = null;
  private slotBSelect: HTMLSelectElement | null = null;
  private availableModels: ModelOptionDto[] = [];
  private slotAParams: HTMLElement | null = null;
  private slotBParams: HTMLElement | null = null;
  private slotBSection: HTMLElement | null = null;
  private abCheckboxEl: HTMLInputElement | null = null;
  private abControlsEl: HTMLElement | null = null;
  private projection3dRowEl: HTMLElement | null = null;
  private proj3dSelectEl: HTMLSelectElement | null = null;
  private proj3dFlatHintEl: HTMLElement | null = null;
  private radialModeSelectEl: HTMLSelectElement | null = null;
  private topologyModeSelectEl: HTMLSelectElement | null = null;
  private topologyPoincareOptEl: HTMLOptionElement | null = null;
  private topologyPoincareHintEl: HTMLElement | null = null;
  private topologyTorusBoxEl: HTMLElement | null = null;
  private topologyOptsBoxEl: HTMLElement | null = null;
  private topologyStatusEl: HTMLElement | null = null;
  private topologyCubeBoxEl: HTMLInputElement | null = null;
  private topologyLxInput: HTMLInputElement | null = null;
  private topologyLyInput: HTMLInputElement | null = null;
  private topologyLzInput: HTMLInputElement | null = null;
  private topologyWireframeBox: HTMLInputElement | null = null;
  private topologyReplicasBox: HTMLInputElement | null = null;
  private topologyState: TopologyState = {
    mode: "none",
    lxMpc: 3000,
    lyMpc: 3000,
    lzMpc: 3000,
    showWireframe: true,
    showReplicas: true,
  };
  private lastTopologyStatus: TopologyStatusDto | null = null;
  private epochToggleBox: HTMLInputElement | null = null;
  private epochMinInput: HTMLInputElement | null = null;
  private epochMaxInput: HTMLInputElement | null = null;
  private epochIsolateBox: HTMLInputElement | null = null;
  private epochStatusEl: HTMLElement | null = null;
  private epochState: EpochSliceState = { enabled: false, minGyr: 0, maxGyr: 14, isolate: false };
  private epochBoundsGyr = 14;
  private lastEpochStatus: {
    maxGyr: number | null;
    matchedCount: number | null;
    totalCount: number;
  } = { maxGyr: null, matchedCount: null, totalCount: 0 };
  private viewModeSelect: HTMLSelectElement | null = null;
  private splitOptionEl: HTMLOptionElement | null = null;
  private morphOptionEl: HTMLOptionElement | null = null;
  private morphInputEl: HTMLInputElement | null = null;
  private catalogStatus: HTMLElement | null = null;
  private exportCatalogBtn: HTMLButtonElement | null = null;
  private exportVotableBtn: HTMLButtonElement | null = null;
  private exportJsonBtn: HTMLButtonElement | null = null;
  private selectionExportJsonBtn: HTMLButtonElement | null = null;
  private restoreCacheBtn: HTMLButtonElement | null = null;
  private meanDiffEl: HTMLElement | null = null;
  private maxDiffEl: HTMLElement | null = null;
  private curvatureEl: HTMLElement | null = null;
  private selectionCountEl: HTMLElement | null = null;
  private selectionZEl: HTMLElement | null = null;
  private selectionIsolateBox: HTMLInputElement | null = null;
  private selectionModeBox: HTMLInputElement | null = null;
  private selectionCenterBtn: HTMLButtonElement | null = null;
  private selectionClearBtn: HTMLButtonElement | null = null;
  private centerSelectionBtn: HTMLButtonElement | null = null;
  private rulerModeBox: HTMLInputElement | null = null;
  private rulerReadoutEl: HTMLElement | null = null;
  private rulerClearBtn: HTMLButtonElement | null = null;
  private readonly tabButtons = new Map<ControlsTabId, HTMLButtonElement>();
  private readonly tabPanels = new Map<ControlsTabId, HTMLElement>();
  private readonly i18nUpdaters: (() => void)[] = [];
  private readonly paramTitleUpdaters: Record<ModelSlot, (() => void)[]> = { A: [], B: [] };
  private abEnabledState = false;
  private lastCurvature: [string, string | undefined] | null = null;
  private lastCatalogCount = 0;
  private lastCachedCount: number | null = null;
  private lastComparisonReport: ComparisonReportDto | null = null;
  private lastSelectionSummary: SelectionSummaryDto | null = null;
  private lastRulerFirst: CatalogObjectInfoDto | null = null;
  private lastRulerMeasurement: GeodesicMeasurementDto | null = null;
  private readonly omegaPlane = new OmegaPlaneWidget();
  private readonly paramControls: Record<
    ModelSlot,
    Map<
      string,
      {
        slider: HTMLInputElement;
        numberInput: HTMLInputElement;
        baseStep: number;
        closureRadio?: HTMLInputElement;
      }
    >
  > = {
    A: new Map(),
    B: new Map(),
  };
  private readonly flatToggleInputs: Partial<Record<ModelSlot, HTMLInputElement>> = {};
  private readonly closureStates: Record<ModelSlot, ClosureUiState | null> = { A: null, B: null };
  private frame: ObserverFrameDeg = { raDeg: 0, decDeg: 0, betaDeg: 0 };
  private angleUnit: AngleUnit = "deg";
  private cosmoStepFactor = 1;
  private angleStepDeg = ANGLE_STEP_DEG;
  private zoomStep = DEFAULT_WHEEL_ZOOM_STEP;
  private displayCap = 0;
  private isoParams: IsotropicConeParams = { ...DEFAULT_ISOTROPIC_PARAMS };
  private isoCheckboxEl: HTMLInputElement | null = null;
  private isoParamsEl: HTMLElement | null = null;
  private readonly isoInputs = new Map<keyof Omit<IsotropicConeParams, "enabled">, HTMLInputElement>();
  private locks: ObserverLocks = { ra: false, dec: false, beta: false };
  private readonly frameCtrls: Partial<
    Record<
      keyof ObserverLocks,
      {
        input: HTMLInputElement;
        valEl: HTMLElement;
        labelEl: HTMLElement;
        minDeg: number;
        maxDeg: number;
        degKey: string;
        radKey: string;
      }
    >
  > = {};

  constructor(callbacks: UiCallbacks) {
    this.callbacks = callbacks;
  }

  private bindText(el: HTMLElement, key: string): void {
    el.textContent = t(key);
    this.i18nUpdaters.push(() => {
      el.textContent = t(key);
    });
  }

  mount(root: HTMLElement): void {
    root.innerHTML = "";
    this.i18nUpdaters.length = 0;

    const fileGroup = document.createElement("section");
    fileGroup.className = "panel-group";
    const fileLabel = document.createElement("label");
    this.bindText(fileLabel, "ui.catalog.import.label");
    const fileInput = document.createElement("input");
    fileInput.type = "file";
    fileInput.accept = ".txt,.csv,.tsv,.tab,.json,.xml,.vot,.votable,.html,.htm,.fits,.fit,.gz";
    fileInput.dataset.testid = "catalog-file-input";
    fileInput.addEventListener("change", () => {
      const file = fileInput.files?.[0];
      if (file) {
        this.callbacks.onCatalogFileSelected(file);
      }
    });
    const dropHint = document.createElement("p");
    dropHint.className = "drop-hint";
    dropHint.dataset.testid = "catalog-drop-hint";
    this.bindText(dropHint, "ui.catalog.drop_hint");
    const sampleBtn = document.createElement("button");
    sampleBtn.type = "button";
    sampleBtn.className = "header-btn online-toggle-btn";
    sampleBtn.dataset.testid = "catalog-sample-btn";
    this.bindText(sampleBtn, "ui.catalog.sample");
    sampleBtn.addEventListener("click", () => {
      this.callbacks.onLoadSampleCatalog();
    });
    const onlineBtn = document.createElement("button");
    onlineBtn.type = "button";
    onlineBtn.className = "header-btn online-toggle-btn";
    onlineBtn.dataset.testid = "online-catalog-toggle";
    this.bindText(onlineBtn, "ui.online.toggle");
    onlineBtn.addEventListener("click", () => {
      this.callbacks.onOpenOnlineCatalog();
    });
    const ioRow = document.createElement("div");
    ioRow.className = "catalog-io-actions";
    const exportBtn = document.createElement("button");
    exportBtn.type = "button";
    exportBtn.className = "header-btn";
    exportBtn.dataset.testid = "catalog-export-btn";
    this.bindText(exportBtn, "ui.catalog.export");
    exportBtn.disabled = true;
    exportBtn.addEventListener("click", () => {
      this.callbacks.onExportCatalog();
    });
    const exportVotBtn = document.createElement("button");
    exportVotBtn.type = "button";
    exportVotBtn.className = "header-btn";
    exportVotBtn.dataset.testid = "catalog-export-votable-btn";
    this.bindText(exportVotBtn, "ui.catalog.export_votable");
    exportVotBtn.disabled = true;
    exportVotBtn.addEventListener("click", () => {
      this.callbacks.onExportVotable?.();
    });
    const exportJsonBtn = document.createElement("button");
    exportJsonBtn.type = "button";
    exportJsonBtn.className = "header-btn";
    exportJsonBtn.dataset.testid = "catalog-export-json-btn";
    this.bindText(exportJsonBtn, "ui.catalog.export_json");
    exportJsonBtn.disabled = true;
    exportJsonBtn.addEventListener("click", () => {
      this.callbacks.onExportJson?.();
    });
    const restoreBtn = document.createElement("button");
    restoreBtn.type = "button";
    restoreBtn.className = "header-btn";
    restoreBtn.dataset.testid = "catalog-cache-restore-btn";
    restoreBtn.hidden = true;
    restoreBtn.addEventListener("click", () => {
      this.callbacks.onRestoreCache();
    });
    ioRow.append(exportBtn, exportVotBtn, exportJsonBtn, restoreBtn);
    this.exportCatalogBtn = exportBtn;
    this.exportVotableBtn = exportVotBtn;
    this.exportJsonBtn = exportJsonBtn;
    this.restoreCacheBtn = restoreBtn;

    this.catalogStatus = document.createElement("p");
    this.catalogStatus.dataset.testid = "catalog-status";
    this.catalogStatus.textContent = t("ui.catalog.empty");
    this.curvatureEl = document.createElement("p");
    this.curvatureEl.className = "curvature-badge";
    this.curvatureEl.dataset.testid = "curvature-badge";
    fileGroup.append(fileLabel, fileInput, dropHint, sampleBtn, onlineBtn, ioRow, this.catalogStatus, this.curvatureEl);

    const tabBar = document.createElement("div");
    tabBar.className = "controls-tabs";
    tabBar.setAttribute("role", "tablist");
    tabBar.dataset.testid = "controls-tabs";

    this.tabButtons.clear();
    this.tabPanels.clear();
    const createTab = (id: ControlsTabId, labelKey: string): HTMLElement => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "controls-tab-btn";
      this.bindText(btn, labelKey);
      btn.setAttribute("role", "tab");
      btn.dataset.testid = `tab-${id}`;
      btn.addEventListener("click", () => this.setActiveTab(id));
      tabBar.append(btn);

      const panel = document.createElement("div");
      panel.className = "controls-tabpanel";
      panel.setAttribute("role", "tabpanel");
      panel.dataset.testid = `panel-${id}`;
      this.tabButtons.set(id, btn);
      this.tabPanels.set(id, panel);
      return panel;
    };

    const modelsPanel = createTab("models", "ui.tab.models");
    const viewPanel = createTab("view", "ui.tab.view");
    const analysisPanel = createTab("analysis", "ui.tab.analysis");

    const viewGroup = document.createElement("section");
    viewGroup.className = "panel-group";
    const viewModeLabel = document.createElement("label");
    this.bindText(viewModeLabel, "ui.view.mode.label");
    const viewModeSelect = document.createElement("select");
    viewModeSelect.dataset.testid = "view-mode-select";
    const morphOpt = document.createElement("option");
    morphOpt.value = "morph";
    morphOpt.textContent = t("ui.view.mode.simple");
    const splitOpt = document.createElement("option");
    splitOpt.value = "split";
    this.bindText(splitOpt, "ui.view.mode.split");
    splitOpt.hidden = true;
    const sixOpt = document.createElement("option");
    sixOpt.value = "six";
    this.bindText(sixOpt, "ui.view.mode.six");
    viewModeSelect.append(morphOpt, splitOpt, sixOpt);
    viewModeSelect.addEventListener("change", () => {
      this.callbacks.onViewModeChange(viewModeSelect.value as ViewMode);
    });
    this.viewModeSelect = viewModeSelect;
    this.morphOptionEl = morphOpt;
    this.splitOptionEl = splitOpt;

    const proj3dWrap = document.createElement("div");
    const proj3dLabel = document.createElement("label");
    this.bindText(proj3dLabel, "ui.projection3d.label");
    const proj3dSelect = document.createElement("select");
    proj3dSelect.dataset.testid = "projection-3d-select";
    for (const [val, key] of [
      ["orthogonal", "ui.projection3d.orthogonal"],
      ["stereographic", "ui.projection3d.stereographic"],
      ["gnomonic", "ui.projection3d.gnomonic"],
    ] as const) {
      const opt = document.createElement("option");
      opt.value = val;
      this.bindText(opt, key);
      proj3dSelect.append(opt);
    }
    proj3dSelect.addEventListener("change", () => {
      this.callbacks.onProjection3dChange(proj3dSelect.value as Projection3DMode);
    });
    const proj3dFlatHint = document.createElement("p");
    this.bindText(proj3dFlatHint, "ui.projection3d.flat_hint");
    proj3dFlatHint.dataset.testid = "projection-3d-flat-hint";
    proj3dWrap.append(proj3dLabel, proj3dSelect, proj3dFlatHint);
    this.projection3dRowEl = proj3dWrap;
    this.proj3dSelectEl = proj3dSelect;
    this.proj3dFlatHintEl = proj3dFlatHint;

    const radialLabel = document.createElement("label");
    this.bindText(radialLabel, "ui.view.radial_mode.label");
    const radialSelect = document.createElement("select");
    radialSelect.dataset.testid = "radial-mode-select";
    for (const [val, key] of [
      ["comoving", "ui.view.radial_mode.comoving"],
      ["angular_diameter", "ui.view.radial_mode.angular_diameter"],
    ] as const) {
      const opt = document.createElement("option");
      opt.value = val;
      this.bindText(opt, key);
      radialSelect.append(opt);
    }
    radialSelect.addEventListener("change", () => {
      this.callbacks.onRadialModeChange?.(radialSelect.value as RadialMode);
    });
    this.radialModeSelectEl = radialSelect;

    const abGroup = document.createElement("section");
    abGroup.className = "panel-group";
    const abRow = document.createElement("label");
    abRow.className = "checkbox-row";
    const abCheckbox = document.createElement("input");
    abCheckbox.type = "checkbox";
    abCheckbox.checked = false;
    abCheckbox.dataset.testid = "ab-toggle";
    abCheckbox.addEventListener("change", () => {
      this.applyAbVisibility(abCheckbox.checked);
      this.callbacks.onAbToggle(abCheckbox.checked);
    });
    this.abCheckboxEl = abCheckbox;
    const abText = document.createElement("span");
    this.bindText(abText, "ui.ab.enable.label");
    abRow.append(abCheckbox, abText);

    const abControls = document.createElement("div");
    abControls.className = "ab-controls";
    abControls.hidden = true;
    const morphLabel = document.createElement("label");
    this.bindText(morphLabel, "ui.morph.label");
    const morphInput = document.createElement("input");
    morphInput.type = "range";
    morphInput.min = String(MORPH_SLIDER_MIN);
    morphInput.max = String(MORPH_SLIDER_MAX);
    morphInput.step = String(MORPH_SLIDER_STEP);
    morphInput.value = String(MORPH_SLIDER_MIN);
    morphInput.dataset.testid = "morph-slider";
    morphInput.addEventListener("input", () => {
      this.callbacks.onMorphChange(Number(morphInput.value));
    });
    this.morphInputEl = morphInput;
    this.meanDiffEl = document.createElement("p");
    this.maxDiffEl = document.createElement("p");
    this.meanDiffEl.dataset.testid = "ab-mean-diff";
    this.maxDiffEl.dataset.testid = "ab-max-diff";
    this.setComparisonReport(null);
    abControls.append(morphLabel, morphInput, this.meanDiffEl, this.maxDiffEl);
    this.abControlsEl = abControls;
    abGroup.append(abRow, abControls);

    const isoParamsEl = document.createElement("div");
    isoParamsEl.className = "iso-params";
    isoParamsEl.hidden = true;
    isoParamsEl.dataset.testid = "iso-params";

    const addIsoField = (
      key: keyof Omit<IsotropicConeParams, "enabled">,
      labelKey: string,
      min: number,
      max: number,
      step: number,
      integer = false,
    ): void => {
      const wrap = document.createElement("label");
      wrap.className = "iso-field";
      const span = document.createElement("span");
      this.bindText(span, labelKey);
      const input = document.createElement("input");
      input.type = "number";
      input.min = String(min);
      input.max = String(max);
      input.step = String(step);
      input.value = String(this.isoParams[key]);
      input.dataset.testid = `iso-${key}`;
      const commitValue = (clampToInput: boolean): void => {
        const raw = Number(input.value);
        if (!Number.isFinite(raw)) {
          if (clampToInput) {
            input.value = String(this.isoParams[key]);
          }
          return;
        }
        if (!clampToInput && (raw < min || raw > max)) {
          return;
        }
        const clamped = Math.max(min, Math.min(max, integer ? Math.round(raw) : raw));
        this.isoParams[key] = clamped;
        if (this.isoParams.zMax < this.isoParams.zMin + 0.01) {
          this.isoParams.zMax = Math.min(25, this.isoParams.zMin + 0.01);
        }
        if (clampToInput) {
          input.value = String(this.isoParams[key]);
        }
        this.callbacks.onIsotropicChange({ ...this.isoParams });
      };
      input.addEventListener("input", () => commitValue(false));
      input.addEventListener("change", () => commitValue(true));
      wrap.append(span, input);
      isoParamsEl.append(wrap);
      this.isoInputs.set(key, input);
    };

    addIsoField("count", "ui.isotropic.count", 10, 20000, 100, true);
    addIsoField("seed", "ui.isotropic.seed", 0, 999999, 1, true);
    addIsoField("zMin", "ui.isotropic.z_min", 0, 20, 0.05);
    addIsoField("zMax", "ui.isotropic.z_max", 0.05, 25, 0.1);
    addIsoField("centerRaDeg", "ui.isotropic.ra", 0, FULL_CIRCLE_DEG, 1);
    addIsoField("centerDecDeg", "ui.isotropic.dec", MIN_DEC_DEG, MAX_DEC_DEG, 1);
    addIsoField("halfAngleDeg", "ui.isotropic.half_angle", 1, 180, 1);
    addIsoField("sigmaVKmS", "ui.isotropic.sigma_v", 0, 5000, 100, true);

    const isoRow = document.createElement("label");
    isoRow.className = "checkbox-row";
    const isoCheckbox = document.createElement("input");
    isoCheckbox.type = "checkbox";
    isoCheckbox.dataset.testid = "isotropic-toggle";
    isoCheckbox.addEventListener("change", () => {
      this.isoParams.enabled = isoCheckbox.checked;
      isoParamsEl.hidden = !isoCheckbox.checked;
      this.callbacks.onIsotropicChange({ ...this.isoParams });
    });
    const isoText = document.createElement("span");
    this.bindText(isoText, "ui.isotropic.toggle.label");
    isoRow.append(isoCheckbox, isoText);
    this.isoCheckboxEl = isoCheckbox;
    this.isoParamsEl = isoParamsEl;

    const earthRow = document.createElement("label");
    earthRow.className = "checkbox-row";
    const earthCheckbox = document.createElement("input");
    earthCheckbox.type = "checkbox";
    earthCheckbox.checked = false;
    earthCheckbox.dataset.testid = "earth-marker-toggle";
    earthCheckbox.addEventListener("change", () => {
      this.callbacks.onEarthMarkerToggle?.(earthCheckbox.checked);
    });
    const earthText = document.createElement("span");
    this.bindText(earthText, "ui.view.earth_marker");
    earthRow.append(earthCheckbox, earthText);

    const localizeRow = document.createElement("label");
    localizeRow.className = "checkbox-row";
    const localizeCheckbox = document.createElement("input");
    localizeCheckbox.type = "checkbox";
    localizeCheckbox.checked = false;
    localizeCheckbox.dataset.testid = "localize-zoom-toggle";
    localizeCheckbox.addEventListener("change", () => {
      this.callbacks.onLocalizeZoomToggle?.(localizeCheckbox.checked);
    });
    const localizeText = document.createElement("span");
    this.bindText(localizeText, "ui.view.localize_zoom");
    localizeRow.append(localizeCheckbox, localizeText);

    const hoverRow = document.createElement("label");
    hoverRow.className = "checkbox-row";
    const hoverCheckbox = document.createElement("input");
    hoverCheckbox.type = "checkbox";
    hoverCheckbox.checked = false;
    hoverCheckbox.dataset.testid = "hover-info-toggle";
    const hoverText = document.createElement("span");
    this.bindText(hoverText, "ui.view.hover_info");
    hoverRow.append(hoverCheckbox, hoverText);

    const simbadRow = document.createElement("label");
    simbadRow.className = "checkbox-row";
    const simbadCheckbox = document.createElement("input");
    simbadCheckbox.type = "checkbox";
    simbadCheckbox.checked = true;
    simbadCheckbox.disabled = true;
    simbadCheckbox.dataset.testid = "simbad-lookup-toggle";
    simbadCheckbox.addEventListener("change", () => {
      this.callbacks.onSimbadLookupToggle?.(simbadCheckbox.checked);
    });
    const simbadText = document.createElement("span");
    this.bindText(simbadText, "ui.view.simbad_lookup");
    simbadRow.append(simbadCheckbox, simbadText);

    hoverCheckbox.addEventListener("change", () => {
      simbadCheckbox.disabled = !hoverCheckbox.checked;
      this.callbacks.onHoverInfoToggle?.(hoverCheckbox.checked);
    });

    const constRow = document.createElement("label");
    constRow.className = "checkbox-row";
    const constCheckbox = document.createElement("input");
    constCheckbox.type = "checkbox";
    constCheckbox.checked = false;
    constCheckbox.dataset.testid = "constellations-toggle";
    constCheckbox.addEventListener("change", () => {
      this.callbacks.onConstellationsToggle?.(constCheckbox.checked);
    });
    const constText = document.createElement("span");
    this.bindText(constText, "ui.view.show_constellations");
    constRow.append(constCheckbox, constText);

    const galCenterRow = document.createElement("label");
    galCenterRow.className = "checkbox-row";
    const galCenterCheckbox = document.createElement("input");
    galCenterCheckbox.type = "checkbox";
    galCenterCheckbox.checked = false;
    galCenterCheckbox.dataset.testid = "galactic-center-toggle";
    galCenterCheckbox.addEventListener("change", () => {
      this.callbacks.onGalacticCenterToggle?.(galCenterCheckbox.checked);
    });
    const galCenterText = document.createElement("span");
    this.bindText(galCenterText, "ui.view.show_galactic_center");
    galCenterRow.append(galCenterCheckbox, galCenterText);

    const centerLabel = document.createElement("label");
    this.bindText(centerLabel, "ui.view.center_label");
    const centerRow = document.createElement("div");
    centerRow.className = "selection-actions";

    const centerOriginBtn = document.createElement("button");
    centerOriginBtn.type = "button";
    centerOriginBtn.className = "header-btn";
    centerOriginBtn.dataset.testid = "center-origin-btn";
    this.bindText(centerOriginBtn, "ui.view.center_origin");
    centerOriginBtn.addEventListener("click", () => this.callbacks.onCenterOrigin?.());

    const centerEarthBtn = document.createElement("button");
    centerEarthBtn.type = "button";
    centerEarthBtn.className = "header-btn";
    centerEarthBtn.dataset.testid = "center-earth-btn";
    this.bindText(centerEarthBtn, "ui.view.center_earth");
    centerEarthBtn.addEventListener("click", () => this.callbacks.onCenterEarth?.());

    const centerSelBtn = document.createElement("button");
    centerSelBtn.type = "button";
    centerSelBtn.className = "header-btn";
    centerSelBtn.dataset.testid = "center-selection-btn";
    centerSelBtn.disabled = true;
    this.bindText(centerSelBtn, "ui.view.center_selection");
    centerSelBtn.addEventListener("click", () => this.callbacks.onCenterSelectionCamera?.());
    this.centerSelectionBtn = centerSelBtn;

    const centerSgrABtn = document.createElement("button");
    centerSgrABtn.type = "button";
    centerSgrABtn.className = "header-btn";
    centerSgrABtn.dataset.testid = "center-sgr-a-btn";
    this.bindText(centerSgrABtn, "ui.view.center_sgr_a");
    centerSgrABtn.addEventListener("click", () => this.callbacks.onCenterGalacticCenter?.());

    centerRow.append(centerOriginBtn, centerEarthBtn, centerSgrABtn, centerSelBtn);

    const placeLabel = document.createElement("label");
    this.bindText(placeLabel, "ui.view.place_label");
    const placeRow = document.createElement("div");
    placeRow.className = "selection-actions";

    const placeOriginBtn = document.createElement("button");
    placeOriginBtn.type = "button";
    placeOriginBtn.className = "header-btn";
    placeOriginBtn.dataset.testid = "place-origin-btn";
    this.bindText(placeOriginBtn, "ui.view.place_origin");
    placeOriginBtn.addEventListener("click", () => this.callbacks.onPlaceCameraOrigin?.());

    const placeEarthBtn = document.createElement("button");
    placeEarthBtn.type = "button";
    placeEarthBtn.className = "header-btn";
    placeEarthBtn.dataset.testid = "place-earth-btn";
    this.bindText(placeEarthBtn, "ui.view.place_earth");
    placeEarthBtn.addEventListener("click", () => this.callbacks.onPlaceCameraEarth?.());

    placeRow.append(placeOriginBtn, placeEarthBtn);

    viewGroup.append(
      viewModeLabel,
      viewModeSelect,
      proj3dWrap,
      radialLabel,
      radialSelect,
      earthRow,
      localizeRow,
      hoverRow,
      simbadRow,
      constRow,
      galCenterRow,
      centerLabel,
      centerRow,
      placeLabel,
      placeRow,
      isoRow,
      isoParamsEl,
    );

    const frameGroup = this.createFrameSection();
    const topologyGroup = this.createTopologySection();
    const prefsGroup = this.createPreferencesSection();
    const selectionGroup = this.createSelectionSection();
    const epochGroup = this.createEpochSection();
    const rulerGroup = this.createRulerSection();
    const slotAGroup = this.createSlotSection("A", "ui.slot.a.label");
    const slotBGroup = this.createSlotSection("B", "ui.slot.b.label");
    slotBGroup.section.hidden = true;
    this.slotASelect = slotAGroup.select;
    this.slotAParams = slotAGroup.params;
    this.slotBSelect = slotBGroup.select;
    this.slotBParams = slotBGroup.params;
    this.slotBSection = slotBGroup.section;

    modelsPanel.append(abGroup, slotAGroup.section, slotBGroup.section);
    viewPanel.append(viewGroup, topologyGroup, frameGroup, prefsGroup);
    analysisPanel.append(selectionGroup, epochGroup, rulerGroup);

    this.setActiveTab("models");
    root.append(fileGroup, tabBar, modelsPanel, viewPanel, analysisPanel);
  }

  setActiveTab(tab: ControlsTabId): void {
    for (const [id, btn] of this.tabButtons.entries()) {
      const active = id === tab;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-selected", String(active));
    }
    for (const [id, panel] of this.tabPanels.entries()) {
      panel.hidden = id !== tab;
    }
  }

  private createSelectionSection(): HTMLElement {
    const section = document.createElement("section");
    section.className = "panel-group";
    section.dataset.testid = "selection-controls";

    const title = document.createElement("label");
    this.bindText(title, "ui.selection.title");

    const modeRow = document.createElement("label");
    modeRow.className = "checkbox-row";
    const modeBox = document.createElement("input");
    modeBox.type = "checkbox";
    modeBox.dataset.testid = "selection-mode-toggle";
    modeBox.addEventListener("change", () => {
      if (modeBox.checked && this.rulerModeBox?.checked) {
        this.rulerModeBox.checked = false;
        this.callbacks.onRulerModeToggle(false);
      }
      this.callbacks.onSelectionModeToggle(modeBox.checked);
    });
    this.selectionModeBox = modeBox;
    const modeText = document.createElement("span");
    this.bindText(modeText, "ui.selection.mode");
    modeRow.append(modeBox, modeText);

    const isolateRow = document.createElement("label");
    isolateRow.className = "checkbox-row";
    const isolateBox = document.createElement("input");
    isolateBox.type = "checkbox";
    isolateBox.disabled = true;
    isolateBox.dataset.testid = "selection-isolate-toggle";
    isolateBox.addEventListener("change", () => {
      this.callbacks.onSelectionIsolateChange(isolateBox.checked);
    });
    const isolateText = document.createElement("span");
    this.bindText(isolateText, "ui.selection.isolate");
    isolateRow.append(isolateBox, isolateText);
    this.selectionIsolateBox = isolateBox;

    this.selectionCountEl = document.createElement("p");
    this.selectionCountEl.dataset.testid = "selection-count";
    this.selectionZEl = document.createElement("p");
    this.selectionZEl.dataset.testid = "selection-z";

    const btnRow = document.createElement("div");
    btnRow.className = "selection-actions";
    const centerBtn = document.createElement("button");
    centerBtn.type = "button";
    centerBtn.className = "header-btn";
    this.bindText(centerBtn, "ui.selection.center");
    centerBtn.dataset.testid = "selection-center-btn";
    centerBtn.disabled = true;
    centerBtn.addEventListener("click", () => this.callbacks.onSelectionCenter());
    const clearBtn = document.createElement("button");
    clearBtn.type = "button";
    clearBtn.className = "header-btn";
    this.bindText(clearBtn, "ui.selection.clear");
    clearBtn.dataset.testid = "selection-clear-btn";
    clearBtn.disabled = true;
    clearBtn.addEventListener("click", () => this.callbacks.onSelectionClear());
    const selJsonBtn = document.createElement("button");
    selJsonBtn.type = "button";
    selJsonBtn.className = "header-btn";
    this.bindText(selJsonBtn, "ui.selection.export_json");
    selJsonBtn.dataset.testid = "selection-export-json-btn";
    selJsonBtn.disabled = true;
    selJsonBtn.addEventListener("click", () => this.callbacks.onExportJson?.());
    btnRow.append(centerBtn, selJsonBtn, clearBtn);
    this.selectionCenterBtn = centerBtn;
    this.selectionExportJsonBtn = selJsonBtn;
    this.selectionClearBtn = clearBtn;

    const hint = document.createElement("p");
    this.bindText(hint, "ui.selection.hint");

    this.setSelectionSummary(null);
    section.append(title, modeRow, isolateRow, this.selectionCountEl, this.selectionZEl, btnRow, hint);
    return section;
  }

  private createTopologySection(): HTMLElement {
    const section = document.createElement("section");
    section.className = "panel-group";
    section.dataset.testid = "topology-controls";

    const title = document.createElement("label");
    this.bindText(title, "ui.topology.title");

    const modeSelect = document.createElement("select");
    modeSelect.dataset.testid = "topology-mode-select";
    for (const [val, key] of [
      ["none", "ui.topology.mode.none"],
      ["flat_torus", "ui.topology.mode.flat_torus"],
      ["poincare_s3", "ui.topology.mode.poincare_s3"],
    ] as const) {
      const opt = document.createElement("option");
      opt.value = val;
      this.bindText(opt, key);
      if (val === "poincare_s3") {
        this.topologyPoincareOptEl = opt;
        opt.disabled = true;
      }
      modeSelect.append(opt);
    }
    this.topologyModeSelectEl = modeSelect;

    const torusBox = document.createElement("div");
    torusBox.hidden = true;
    this.topologyTorusBoxEl = torusBox;

    const cubeRow = document.createElement("label");
    cubeRow.className = "checkbox-row";
    const cubeCheck = document.createElement("input");
    cubeCheck.type = "checkbox";
    cubeCheck.checked = true;
    cubeCheck.dataset.testid = "topology-cube-toggle";
    this.topologyCubeBoxEl = cubeCheck;
    const cubeLabel = document.createElement("span");
    this.bindText(cubeLabel, "ui.topology.cube_lock");
    cubeRow.append(cubeCheck, cubeLabel);

    const dimsWrap = document.createElement("div");
    dimsWrap.className = "iso-params";
    const makeDim = (
      labelKey: string,
      testId: string,
      prop: "lxMpc" | "lyMpc" | "lzMpc",
    ): HTMLInputElement => {
      const lbl = document.createElement("label");
      lbl.className = "iso-field";
      const sp = document.createElement("span");
      this.bindText(sp, labelKey);
      const inp = document.createElement("input");
      inp.type = "number";
      inp.min = "50";
      inp.max = "30000";
      inp.step = "100";
      inp.value = String(this.topologyState[prop]);
      inp.dataset.testid = testId;
      inp.addEventListener("change", () => {
        const raw = Number(inp.value);
        const clamped = Number.isFinite(raw) ? Math.max(50, Math.min(30000, raw)) : this.topologyState[prop];
        this.topologyState[prop] = clamped;
        inp.value = String(clamped);
        if (cubeCheck.checked && prop === "lxMpc") {
          this.topologyState.lyMpc = clamped;
          this.topologyState.lzMpc = clamped;
          if (this.topologyLyInput) this.topologyLyInput.value = String(clamped);
          if (this.topologyLzInput) this.topologyLzInput.value = String(clamped);
        }
        this.callbacks.onTopologyChange?.({ ...this.topologyState });
      });
      lbl.append(sp, inp);
      dimsWrap.append(lbl);
      return inp;
    };
    this.topologyLxInput = makeDim("ui.topology.lx", "topology-lx-input", "lxMpc");
    this.topologyLyInput = makeDim("ui.topology.ly", "topology-ly-input", "lyMpc");
    this.topologyLzInput = makeDim("ui.topology.lz", "topology-lz-input", "lzMpc");

    const syncCubeDisabled = (): void => {
      const locked = cubeCheck.checked;
      if (this.topologyLyInput) this.topologyLyInput.disabled = locked;
      if (this.topologyLzInput) this.topologyLzInput.disabled = locked;
      if (locked && this.topologyLxInput) {
        const lx = this.topologyState.lxMpc;
        this.topologyState.lyMpc = lx;
        this.topologyState.lzMpc = lx;
        if (this.topologyLyInput) this.topologyLyInput.value = String(lx);
        if (this.topologyLzInput) this.topologyLzInput.value = String(lx);
      }
    };
    cubeCheck.addEventListener("change", () => {
      syncCubeDisabled();
      this.callbacks.onTopologyChange?.({ ...this.topologyState });
    });
    syncCubeDisabled();
    torusBox.append(cubeRow, dimsWrap);

    const optsBox = document.createElement("div");
    optsBox.hidden = true;
    this.topologyOptsBoxEl = optsBox;
    const wireRow = document.createElement("label");
    wireRow.className = "checkbox-row";
    const wireCheck = document.createElement("input");
    wireCheck.type = "checkbox";
    wireCheck.checked = true;
    wireCheck.dataset.testid = "topology-wireframe-toggle";
    wireCheck.addEventListener("change", () => {
      this.topologyState.showWireframe = wireCheck.checked;
      this.callbacks.onTopologyChange?.({ ...this.topologyState });
    });
    this.topologyWireframeBox = wireCheck;
    const wireLbl = document.createElement("span");
    this.bindText(wireLbl, "ui.topology.show_wireframe");
    wireRow.append(wireCheck, wireLbl);

    const repRow = document.createElement("label");
    repRow.className = "checkbox-row";
    const repCheck = document.createElement("input");
    repCheck.type = "checkbox";
    repCheck.checked = true;
    repCheck.dataset.testid = "topology-replicas-toggle";
    repCheck.addEventListener("change", () => {
      this.topologyState.showReplicas = repCheck.checked;
      this.callbacks.onTopologyChange?.({ ...this.topologyState });
    });
    this.topologyReplicasBox = repCheck;
    const repLbl = document.createElement("span");
    this.bindText(repLbl, "ui.topology.show_replicas");
    repRow.append(repCheck, repLbl);
    optsBox.append(wireRow, repRow);

    const poincareHint = document.createElement("p");
    poincareHint.dataset.testid = "topology-poincare-hint";
    this.bindText(poincareHint, "ui.topology.poincare_locked_hint");
    this.topologyPoincareHintEl = poincareHint;

    const status = document.createElement("p");
    status.dataset.testid = "topology-status";
    status.textContent = t("ui.topology.hint");
    this.topologyStatusEl = status;

    modeSelect.addEventListener("change", () => {
      const next = modeSelect.value as TopologyMode;
      this.topologyState.mode = next;
      torusBox.hidden = next !== "flat_torus";
      optsBox.hidden = next === "none";
      this.callbacks.onTopologyChange?.({ ...this.topologyState });
    });

    section.append(title, modeSelect, poincareHint, torusBox, optsBox, status);
    return section;
  }

  setTopologyStatus(status: TopologyStatusDto | null): void {
    this.lastTopologyStatus = status;
    if (this.topologyModeSelectEl && status) {
      this.topologyModeSelectEl.value = status.mode;
      if (this.topologyTorusBoxEl) {
        this.topologyTorusBoxEl.hidden = status.mode !== "flat_torus";
      }
      if (this.topologyOptsBoxEl) {
        this.topologyOptsBoxEl.hidden = status.mode === "none";
      }
    }
    if (!this.topologyStatusEl) return;
    if (!status || status.mode === "none") {
      this.topologyStatusEl.textContent = t("ui.topology.hint");
      return;
    }
    const volGpc3 =
      status.fundamental_volume_mpc3 !== null
        ? (status.fundamental_volume_mpc3 / 1e9).toFixed(2)
        : t("ui.ab.na");
    if (status.mode === "flat_torus") {
      this.topologyStatusEl.textContent = t("ui.topology.status_torus", {
        shells: status.replica_shells,
        vol: volGpc3,
      });
    } else if (status.compatible) {
      this.topologyStatusEl.textContent = t("ui.topology.status_poincare", {
        shells: status.replica_shells,
        vol: volGpc3,
      });
    } else {
      this.topologyStatusEl.textContent = t("ui.topology.poincare_incompatible");
    }
  }

  private createEpochSection(): HTMLElement {
    const section = document.createElement("section");
    section.className = "panel-group";
    section.dataset.testid = "epoch-controls";

    const title = document.createElement("label");
    this.bindText(title, "ui.epoch.title");

    const toggleRow = document.createElement("label");
    toggleRow.className = "checkbox-row";
    const toggleBox = document.createElement("input");
    toggleBox.type = "checkbox";
    toggleBox.dataset.testid = "epoch-slice-toggle";
    toggleBox.addEventListener("change", () => {
      this.epochState.enabled = toggleBox.checked;
      this.syncEpochInputsEnabled();
      this.callbacks.onEpochSliceChange?.({ ...this.epochState });
    });
    this.epochToggleBox = toggleBox;
    const toggleText = document.createElement("span");
    this.bindText(toggleText, "ui.epoch.enable");
    toggleRow.append(toggleBox, toggleText);

    const makeRangeField = (
      labelKey: string,
      testId: string,
      isMin: boolean,
    ): { row: HTMLElement; input: HTMLInputElement } => {
      const row = document.createElement("div");
      row.className = "param-row";
      const lbl = document.createElement("label");
      this.bindText(lbl, labelKey);
      const input = document.createElement("input");
      input.type = "range";
      input.min = "0";
      input.max = String(this.epochBoundsGyr);
      input.step = "0.05";
      input.value = isMin ? "0" : String(this.epochBoundsGyr);
      input.dataset.testid = testId;
      input.disabled = true;
      input.addEventListener("input", () => {
        const val = Number(input.value);
        if (!Number.isFinite(val)) return;
        if (isMin) {
          this.epochState.minGyr = Math.min(val, this.epochState.maxGyr);
          if (this.epochState.minGyr !== val) input.value = String(this.epochState.minGyr);
        } else {
          this.epochState.maxGyr = Math.max(val, this.epochState.minGyr);
          if (this.epochState.maxGyr !== val) input.value = String(this.epochState.maxGyr);
        }
        this.callbacks.onEpochSliceChange?.({ ...this.epochState });
      });
      row.append(lbl, input);
      return { row, input };
    };

    const minField = makeRangeField("ui.epoch.min_label", "epoch-min-input", true);
    const maxField = makeRangeField("ui.epoch.max_label", "epoch-max-input", false);
    this.epochMinInput = minField.input;
    this.epochMaxInput = maxField.input;

    const isolateRow = document.createElement("label");
    isolateRow.className = "checkbox-row";
    const isolateBox = document.createElement("input");
    isolateBox.type = "checkbox";
    isolateBox.disabled = true;
    isolateBox.dataset.testid = "epoch-isolate-toggle";
    isolateBox.addEventListener("change", () => {
      this.epochState.isolate = isolateBox.checked;
      this.callbacks.onEpochSliceChange?.({ ...this.epochState });
    });
    this.epochIsolateBox = isolateBox;
    const isolateText = document.createElement("span");
    this.bindText(isolateText, "ui.epoch.isolate");
    isolateRow.append(isolateBox, isolateText);

    const status = document.createElement("p");
    status.dataset.testid = "epoch-status";
    status.textContent = t("ui.epoch.hint");
    this.epochStatusEl = status;

    section.append(title, toggleRow, minField.row, maxField.row, isolateRow, status);
    return section;
  }

  private syncEpochInputsEnabled(): void {
    const active = this.epochState.enabled && this.lastEpochStatus.maxGyr !== null;
    if (this.epochMinInput) this.epochMinInput.disabled = !active;
    if (this.epochMaxInput) this.epochMaxInput.disabled = !active;
    if (this.epochIsolateBox) this.epochIsolateBox.disabled = !active;
  }

  setRadialMode(mode: RadialMode): void {
    if (this.radialModeSelectEl) {
      this.radialModeSelectEl.value = mode;
    }
  }

  setEpochBounds(
    maxGyr: number | null,
    matchedCount: number | null,
    totalCount: number,
  ): void {
    this.lastEpochStatus = { maxGyr, matchedCount, totalCount };
    if (maxGyr !== null && Number.isFinite(maxGyr) && maxGyr > 0) {
      const roundedMax = Number(maxGyr.toFixed(2));
      const wasFull = this.epochState.maxGyr >= this.epochBoundsGyr - 0.05;
      this.epochBoundsGyr = roundedMax;
      if (this.epochMinInput && this.epochMaxInput) {
        this.epochMinInput.max = String(roundedMax);
        this.epochMaxInput.max = String(roundedMax);
        this.epochState.minGyr = Math.min(this.epochState.minGyr, roundedMax);
        this.epochState.maxGyr = wasFull
          ? roundedMax
          : Math.min(Math.max(this.epochState.minGyr, this.epochState.maxGyr), roundedMax);
        this.epochMinInput.value = String(this.epochState.minGyr);
        this.epochMaxInput.value = String(this.epochState.maxGyr);
      }
    }
    this.syncEpochInputsEnabled();
    if (!this.epochStatusEl) return;
    if (!this.epochState.enabled) {
      this.epochStatusEl.textContent = t("ui.epoch.hint");
    } else if (maxGyr === null) {
      this.epochStatusEl.textContent = t("ui.epoch.unavailable");
    } else if (matchedCount !== null) {
      this.epochStatusEl.textContent = t("ui.epoch.count", {
        matched: matchedCount,
        total: totalCount,
        tMin: this.epochState.minGyr.toFixed(2),
        tMax: this.epochState.maxGyr.toFixed(2),
      });
    }
  }

  private createRulerSection(): HTMLElement {
    const section = document.createElement("section");
    section.className = "panel-group";
    section.dataset.testid = "ruler-controls";

    const title = document.createElement("label");
    this.bindText(title, "ui.ruler.title");

    const modeRow = document.createElement("label");
    modeRow.className = "checkbox-row";
    const modeBox = document.createElement("input");
    modeBox.type = "checkbox";
    modeBox.dataset.testid = "ruler-mode-toggle";
    modeBox.addEventListener("change", () => {
      if (modeBox.checked && this.selectionModeBox?.checked) {
        this.selectionModeBox.checked = false;
        this.callbacks.onSelectionModeToggle(false);
      }
      this.callbacks.onRulerModeToggle(modeBox.checked);
    });
    this.rulerModeBox = modeBox;
    const modeText = document.createElement("span");
    this.bindText(modeText, "ui.ruler.mode");
    modeRow.append(modeBox, modeText);

    const readout = document.createElement("div");
    readout.className = "param-list";
    readout.dataset.testid = "ruler-readout";
    this.rulerReadoutEl = readout;

    const clearBtn = document.createElement("button");
    clearBtn.type = "button";
    clearBtn.className = "header-btn";
    this.bindText(clearBtn, "ui.ruler.clear");
    clearBtn.dataset.testid = "ruler-clear-btn";
    clearBtn.disabled = true;
    clearBtn.addEventListener("click", () => this.callbacks.onRulerClear());
    this.rulerClearBtn = clearBtn;

    this.setRulerState(null, null);
    section.append(title, modeRow, readout, clearBtn);
    return section;
  }

  setRulerState(
    first: CatalogObjectInfoDto | null,
    measurement: GeodesicMeasurementDto | null,
  ): void {
    this.lastRulerFirst = first;
    this.lastRulerMeasurement = measurement;
    const el = this.rulerReadoutEl;
    if (!el) {
      return;
    }
    const formatId = (info: CatalogObjectInfoDto): string => (info.id ? ` · ${info.id}` : "");
    const makeLine = (text: string): HTMLParagraphElement => {
      const p = document.createElement("p");
      p.textContent = text;
      return p;
    };
    if (!first && !measurement) {
      el.replaceChildren(makeLine(t("ui.ruler.hint")));
      if (this.rulerClearBtn) this.rulerClearBtn.disabled = true;
      return;
    }
    if (this.rulerClearBtn) this.rulerClearBtn.disabled = false;
    const formatCosmologyLine = (info: CatalogObjectInfoDto, prefix = ""): HTMLParagraphElement | null => {
      const parts: string[] = [];
      if (info.angular_diameter_distance_mpc !== null && info.angular_diameter_distance_mpc !== undefined) {
        parts.push(`d_A=${info.angular_diameter_distance_mpc.toFixed(1)} Mpc`);
      }
      if (info.cosmic_age_gyr !== null && info.cosmic_age_gyr !== undefined) {
        parts.push(`t(z)=${info.cosmic_age_gyr.toFixed(2)} Gyr`);
      } else if (info.lookback_time_gyr !== null && info.lookback_time_gyr !== undefined) {
        parts.push(`t_L=${info.lookback_time_gyr.toFixed(2)} Gyr`);
      }
      if (info.kpc_per_arcsec !== null && info.kpc_per_arcsec !== undefined) {
        parts.push(`${info.kpc_per_arcsec.toFixed(2)} kpc/″`);
      }
      if (parts.length === 0) return null;
      return makeLine(`${prefix}${parts.join(" · ")}`);
    };
    if (first && !measurement) {
      const magStr =
        first.magnitude !== null && first.magnitude !== undefined
          ? first.magnitude.toFixed(2)
          : t("ui.ab.na");
      const inRad = this.angleUnit === "rad";
      const lines = [
        makeLine(
          t(inRad ? "ui.ruler.first_selected_rad" : "ui.ruler.first_selected", {
            index: first.index + 1,
            id: formatId(first),
            ra: inRad ? (first.ra_deg * DEG_TO_RAD).toFixed(4) : first.ra_deg.toFixed(2),
            dec: inRad ? (first.dec_deg * DEG_TO_RAD).toFixed(4) : first.dec_deg.toFixed(2),
            z: first.redshift.toFixed(3),
            mag: magStr,
          }),
        ),
      ];
      const cosmoLine = formatCosmologyLine(first);
      if (cosmoLine) lines.push(cosmoLine);
      el.replaceChildren(...lines);
      return;
    }
    if (measurement) {
      const inRad = this.angleUnit === "rad";
      const lines = [
        makeLine(
          t("ui.ruler.summary_header", {
            idx1: measurement.first.index + 1,
            id1: formatId(measurement.first),
            z1: measurement.first.redshift.toFixed(3),
            idx2: measurement.second.index + 1,
            id2: formatId(measurement.second),
            z2: measurement.second.redshift.toFixed(3),
          }),
        ),
        makeLine(
          inRad
            ? t("ui.ruler.angular_sep_rad", {
                rad: (measurement.angular_separation_deg * DEG_TO_RAD).toFixed(4),
              })
            : t("ui.ruler.angular_sep", { deg: measurement.angular_separation_deg.toFixed(3) }),
        ),
        makeLine(
          Number.isFinite(measurement.distance_a_mpc)
            ? t("ui.ruler.distance_a", { mpc: measurement.distance_a_mpc.toFixed(2) })
            : t("ui.ruler.distance_a_oob"),
        ),
      ];
      if (measurement.distance_b_mpc !== null && measurement.distance_b_mpc !== undefined) {
        lines.push(
          makeLine(
            Number.isFinite(measurement.distance_b_mpc)
              ? t("ui.ruler.distance_b", { mpc: measurement.distance_b_mpc.toFixed(2) })
              : t("ui.ruler.distance_b_oob"),
          ),
        );
      }
      const c1 = formatCosmologyLine(measurement.first, "#1: ");
      if (c1) lines.push(c1);
      const c2 = formatCosmologyLine(measurement.second, "#2: ");
      if (c2) lines.push(c2);
      el.replaceChildren(...lines);
    }
  }

  setIsolateSelection(isolated: boolean): void {
    if (this.selectionIsolateBox) {
      this.selectionIsolateBox.checked = isolated;
    }
  }

  setSelectionSummary(summary: SelectionSummaryDto | null): void {
    this.lastSelectionSummary = summary;
    if (!this.selectionCountEl || !this.selectionZEl) {
      return;
    }
    if (!summary) {
      this.selectionCountEl.textContent = t("ui.selection.none");
      this.selectionZEl.textContent = "";
      if (this.selectionIsolateBox) {
        this.selectionIsolateBox.checked = false;
        this.selectionIsolateBox.disabled = true;
      }
      if (this.selectionCenterBtn) this.selectionCenterBtn.disabled = true;
      if (this.centerSelectionBtn) this.centerSelectionBtn.disabled = true;
      if (this.selectionExportJsonBtn) this.selectionExportJsonBtn.disabled = true;
      if (this.selectionClearBtn) this.selectionClearBtn.disabled = true;
      return;
    }
    if (this.selectionIsolateBox) {
      const hasSelected = summary.selected_count > 0;
      this.selectionIsolateBox.disabled = !hasSelected;
      if (!hasSelected) {
        this.selectionIsolateBox.checked = false;
      }
    }
    this.selectionCountEl.textContent = t("ui.selection.count", {
      selected: summary.selected_count,
      total: summary.total_count,
    });
    if (summary.z_min !== null && summary.z_max !== null && summary.z_mean !== null) {
      this.selectionZEl.textContent = t("ui.selection.z_range", {
        zMin: summary.z_min.toFixed(3),
        zMax: summary.z_max.toFixed(3),
        dz: (summary.z_max - summary.z_min).toFixed(3),
        zMean: summary.z_mean.toFixed(3),
      });
    } else {
      this.selectionZEl.textContent = "";
    }
    if (this.selectionCenterBtn) {
      this.selectionCenterBtn.disabled =
        summary.centroid_ra_deg === null || summary.centroid_dec_deg === null;
    }
    if (this.centerSelectionBtn) {
      this.centerSelectionBtn.disabled =
        summary.selected_count === 0 || !summary.centroid_xyz;
    }
    if (this.selectionExportJsonBtn) {
      this.selectionExportJsonBtn.disabled = summary.selected_count === 0;
    }
    if (this.selectionClearBtn) {
      this.selectionClearBtn.disabled = false;
    }
  }

  setFrameAngles(frame: ObserverFrameDeg): void {
    this.frame = {
      raDeg: wrapDeg360(frame.raDeg),
      decDeg: clampDecDeg(frame.decDeg),
      betaDeg: wrapDeg360(frame.betaDeg),
    };
    this.syncAllFrameAxes();
  }

  private getFrameAxisDeg(axis: keyof ObserverLocks): number {
    if (axis === "ra") return this.frame.raDeg;
    if (axis === "dec") return this.frame.decDeg;
    return this.frame.betaDeg;
  }

  private syncFrameAxis(axis: keyof ObserverLocks): void {
    const ctrl = this.frameCtrls[axis];
    if (!ctrl) {
      return;
    }
    const factor = this.angleUnit === "rad" ? DEG_TO_RAD : 1;
    const decimals = this.angleUnit === "rad" ? RAD_DECIMALS : ANGLE_DECIMALS;
    const valDeg = this.getFrameAxisDeg(axis);
    ctrl.labelEl.textContent = t(this.angleUnit === "rad" ? ctrl.radKey : ctrl.degKey);
    ctrl.input.min = String(ctrl.minDeg * factor);
    ctrl.input.max = String(ctrl.maxDeg * factor);
    ctrl.input.step = String(this.angleStepDeg * factor);
    ctrl.input.value = String(valDeg * factor);
    ctrl.valEl.textContent = (valDeg * factor).toFixed(decimals);
  }

  private syncAllFrameAxes(): void {
    this.syncFrameAxis("ra");
    this.syncFrameAxis("dec");
    this.syncFrameAxis("beta");
  }

  private syncCosmoSliderSteps(): void {
    for (const slot of ["A", "B"] as const) {
      for (const ctrl of this.paramControls[slot].values()) {
        ctrl.slider.step = String(ctrl.baseStep * this.cosmoStepFactor);
      }
    }
  }

  setViewState(
    viewMode: ViewMode,
    projection3d: Projection3DMode,
    morph: number,
    isoParams: IsotropicConeParams,
  ): void {
    if (this.viewModeSelect) {
      this.viewModeSelect.value = viewMode;
    }
    if (this.proj3dSelectEl) {
      this.proj3dSelectEl.value = projection3d;
    }
    if (this.morphInputEl) {
      this.morphInputEl.value = String(morph);
    }
    this.isoParams = { ...isoParams };
    if (this.isoCheckboxEl) {
      this.isoCheckboxEl.checked = isoParams.enabled;
    }
    if (this.isoParamsEl) {
      this.isoParamsEl.hidden = !isoParams.enabled;
    }
    for (const [key, input] of this.isoInputs.entries()) {
      input.value = String(isoParams[key]);
    }
  }

  setAbEnabled(enabled: boolean): void {
    if (this.abCheckboxEl) {
      this.abCheckboxEl.checked = enabled;
    }
    this.applyAbVisibility(enabled);
  }

  setProjection3dVisible(visible: boolean): void {
    if (this.projection3dRowEl) {
      this.projection3dRowEl.hidden = !visible;
    }
  }

  setProjection3dCurvedActive(curved: boolean): void {
    if (this.proj3dSelectEl) {
      this.proj3dSelectEl.disabled = !curved;
    }
    if (this.proj3dFlatHintEl) {
      this.proj3dFlatHintEl.hidden = curved;
    }
  }

  private applyAbVisibility(enabled: boolean): void {
    this.abEnabledState = enabled;
    if (this.abControlsEl) {
      this.abControlsEl.hidden = !enabled;
    }
    if (this.slotBSection) {
      this.slotBSection.hidden = !enabled;
    }
    if (this.splitOptionEl) {
      this.splitOptionEl.hidden = !enabled;
    }
    if (this.morphOptionEl) {
      this.morphOptionEl.textContent = t(
        enabled ? "ui.view.mode.morph" : "ui.view.mode.simple",
      );
    }
    if (!enabled) {
      if (this.morphInputEl) {
        this.morphInputEl.value = String(MORPH_SLIDER_MIN);
      }
      if (this.viewModeSelect && this.viewModeSelect.value === "split") {
        this.viewModeSelect.value = "morph";
        this.callbacks.onViewModeChange("morph");
      }
    }
  }

  private createFrameSection(): HTMLElement {
    const section = document.createElement("section");
    section.className = "panel-group";
    section.dataset.testid = "frame-controls";

    const title = document.createElement("label");
    this.bindText(title, "ui.frame.title");
    section.append(title);

    const buildAxis = (
      axis: keyof ObserverLocks,
      degKey: string,
      radKey: string,
      minDeg: number,
      maxDeg: number,
    ): void => {
      const row = document.createElement("div");
      row.className = "param-row";

      const header = document.createElement("div");
      header.className = "param-header";
      const labelEl = document.createElement("span");
      const valEl = document.createElement("span");
      valEl.className = "param-value";
      header.append(labelEl, valEl);

      const controls = document.createElement("div");
      controls.className = "axis-row";
      const input = document.createElement("input");
      input.type = "range";
      input.dataset.testid = `frame-slider-${axis}`;

      const lockLabel = document.createElement("label");
      lockLabel.className = "lock-toggle";
      lockLabel.title = t("ui.frame.lock");
      this.i18nUpdaters.push(() => {
        lockLabel.title = t("ui.frame.lock");
        this.syncFrameAxis(axis);
      });
      const lockBox = document.createElement("input");
      lockBox.type = "checkbox";
      lockBox.dataset.testid = `frame-lock-${axis}`;
      lockBox.addEventListener("change", () => {
        this.locks[axis] = lockBox.checked;
        input.disabled = lockBox.checked;
      });
      const lockIcon = document.createElement("span");
      lockIcon.textContent = "🔒";
      lockLabel.append(lockBox, lockIcon);

      input.addEventListener("input", () => {
        if (this.locks[axis]) {
          return;
        }
        const factor = this.angleUnit === "rad" ? DEG_TO_RAD : 1;
        const raw = Number(input.value);
        const deg = raw / factor;
        if (axis === "ra") this.frame.raDeg = deg;
        if (axis === "dec") this.frame.decDeg = deg;
        if (axis === "beta") this.frame.betaDeg = deg;
        const decimals = this.angleUnit === "rad" ? RAD_DECIMALS : ANGLE_DECIMALS;
        valEl.textContent = raw.toFixed(decimals);
        this.callbacks.onFrameChange({ ...this.frame });
      });

      this.frameCtrls[axis] = { input, valEl, labelEl, minDeg, maxDeg, degKey, radKey };
      this.syncFrameAxis(axis);

      controls.append(input, lockLabel);
      row.append(header, controls);
      section.append(row);
    };

    buildAxis("ra", "ui.frame.ra", "ui.frame.ra_rad", 0, FULL_CIRCLE_DEG);
    buildAxis("dec", "ui.frame.dec", "ui.frame.dec_rad", MIN_DEC_DEG, MAX_DEC_DEG);
    buildAxis("beta", "ui.frame.beta", "ui.frame.beta_rad", 0, FULL_CIRCLE_DEG);

    const hint = document.createElement("p");
    this.bindText(hint, "ui.frame.drag_hint");
    section.append(hint);
    return section;
  }

  private createPreferencesSection(): HTMLElement {
    const section = document.createElement("section");
    section.className = "panel-group";
    section.dataset.testid = "prefs-controls";

    const title = document.createElement("label");
    this.bindText(title, "ui.prefs.title");

    const grid = document.createElement("div");
    grid.className = "iso-params";

    const addSelectField = (
      labelKey: string,
      testId: string,
      options: readonly { value: string; label?: string; labelKey?: string }[],
      selected: string,
      onChange: (value: string) => void,
    ): HTMLSelectElement => {
      const wrap = document.createElement("label");
      wrap.className = "iso-field";
      const span = document.createElement("span");
      this.bindText(span, labelKey);
      const select = document.createElement("select");
      select.dataset.testid = testId;
      for (const optSpec of options) {
        const opt = document.createElement("option");
        opt.value = optSpec.value;
        if (optSpec.labelKey) {
          this.bindText(opt, optSpec.labelKey);
        } else {
          opt.textContent = optSpec.label ?? optSpec.value;
        }
        opt.selected = optSpec.value === selected;
        select.append(opt);
      }
      select.addEventListener("change", () => onChange(select.value));
      wrap.append(span, select);
      grid.append(wrap);
      return select;
    };

    const addNumberField = (
      labelKey: string,
      testId: string,
      min: number,
      max: number,
      step: number,
      initial: number,
      onChange: (val: number) => void,
    ): HTMLInputElement => {
      const wrap = document.createElement("label");
      wrap.className = "iso-field";
      const span = document.createElement("span");
      this.bindText(span, labelKey);
      const input = document.createElement("input");
      input.type = "number";
      input.min = String(min);
      input.max = String(max);
      input.step = String(step);
      input.value = String(initial);
      input.dataset.testid = testId;
      const commit = (): void => {
        const raw = Number(input.value);
        if (!Number.isFinite(raw)) {
          return;
        }
        const clamped = Math.max(min, Math.min(max, raw));
        input.value = String(clamped);
        onChange(clamped);
      };
      input.addEventListener("change", commit);
      input.addEventListener("input", () => {
        const raw = Number(input.value);
        if (Number.isFinite(raw) && raw >= min && raw <= max) {
          onChange(raw);
        }
      });
      wrap.append(span, input);
      grid.append(wrap);
      return input;
    };

    addSelectField(
      "ui.prefs.angle_unit",
      "prefs-angle-unit",
      [
        { value: "deg", labelKey: "ui.prefs.angle_deg" },
        { value: "rad", labelKey: "ui.prefs.angle_rad" },
      ],
      this.angleUnit,
      (val) => {
        this.angleUnit = val === "rad" ? "rad" : "deg";
        this.syncAllFrameAxes();
        this.setRulerState(this.lastRulerFirst, this.lastRulerMeasurement);
        this.callbacks.onAngleUnitChange?.(this.angleUnit);
      },
    );

    addSelectField(
      "ui.prefs.cosmo_step",
      "prefs-cosmo-step",
      [
        { value: "0.1", label: "×0.1" },
        { value: "0.25", label: "×0.25" },
        { value: "1", label: "×1" },
        { value: "2", label: "×2" },
        { value: "5", label: "×5" },
        { value: "10", label: "×10" },
      ],
      String(this.cosmoStepFactor),
      (val) => {
        const parsed = Number(val);
        if (Number.isFinite(parsed) && parsed > 0) {
          this.cosmoStepFactor = parsed;
          this.syncCosmoSliderSteps();
        }
      },
    );

    addNumberField(
      "ui.prefs.angle_step",
      "prefs-angle-step",
      0.05,
      45,
      0.05,
      this.angleStepDeg,
      (val) => {
        this.angleStepDeg = val;
        this.syncAllFrameAxes();
      },
    );

    addNumberField(
      "ui.prefs.zoom_step",
      "prefs-zoom-step",
      1.02,
      2.5,
      0.02,
      this.zoomStep,
      (val) => {
        this.zoomStep = val;
        this.callbacks.onZoomStepChange?.(val);
      },
    );

    addSelectField(
      "ui.prefs.display_cap",
      "prefs-display-cap",
      [
        { value: "0", labelKey: "ui.prefs.display_cap_all" },
        { value: "5000", label: "5 000" },
        { value: "25000", label: "25 000" },
        { value: "50000", label: "50 000" },
        { value: "100000", label: "100 000" },
        { value: "200000", label: "200 000" },
        { value: "500000", label: "500 000" },
        { value: "1000000", label: "1 000 000" },
        { value: "2000000", label: "2 000 000" },
        { value: "5000000", label: "5 000 000" },
      ],
      String(this.displayCap),
      (val) => {
        const parsed = Math.max(0, Math.round(Number(val)));
        if (Number.isFinite(parsed)) {
          this.displayCap = parsed;
          this.callbacks.onDisplayCapChange?.(parsed);
        }
      },
    );

    section.append(title, grid);
    return section;
  }

  applyFrameDelta(
    dRaDeg: number,
    dDecDeg: number,
    dBetaDeg: number,
    rawDxDeg = 0,
    rawDyDeg = 0,
  ): void {
    let effRa = dRaDeg;
    let effDec = dDecDeg;
    let effBeta = dBetaDeg;

    // When α or δ is locked, seamlessly redirect that drag axis to β if β is unlocked.
    if (!this.locks.beta && effBeta === 0) {
      if (this.locks.ra && rawDxDeg !== 0) {
        effBeta += rawDxDeg;
        effRa = 0;
      }
      if (this.locks.dec && rawDyDeg !== 0) {
        effBeta += rawDyDeg;
        effDec = 0;
      }
    }

    let changed = false;
    if (!this.locks.ra && effRa !== 0) {
      this.frame.raDeg = wrapDeg360(this.frame.raDeg + effRa);
      this.syncFrameAxis("ra");
      changed = true;
    }
    if (!this.locks.dec && effDec !== 0) {
      this.frame.decDeg = clampDecDeg(this.frame.decDeg + effDec);
      this.syncFrameAxis("dec");
      changed = true;
    }
    if (!this.locks.beta && effBeta !== 0) {
      this.frame.betaDeg = wrapDeg360(this.frame.betaDeg + effBeta);
      this.syncFrameAxis("beta");
      changed = true;
    }
    if (changed) {
      this.callbacks.onFrameChange({ ...this.frame });
    }
  }

  private createSlotSection(
    slot: ModelSlot,
    labelKey: string,
  ): { section: HTMLElement; select: HTMLSelectElement; params: HTMLElement } {
    const section = document.createElement("section");
    section.className = "panel-group";
    const label = document.createElement("label");
    this.bindText(label, labelKey);
    const select = document.createElement("select");
    select.dataset.testid = `model-select-${slot}`;
    select.addEventListener("change", () => {
      this.callbacks.onModelChange(slot, select.value);
    });
    const params = document.createElement("div");
    params.className = "param-list";
    params.dataset.testid = `model-params-${slot}`;
    section.append(label, select, params);
    return { section, select, params };
  }

  setAvailableModels(
    models: Array<string | ModelOptionDto>,
    selectedA: string,
    selectedB: string,
  ): void {
    this.availableModels = models.map((entry) =>
      typeof entry === "string"
        ? { id: entry, name_key: entry, description_key: "" }
        : entry,
    );
    const fill = (select: HTMLSelectElement | null, selected: string): void => {
      if (!select) {
        return;
      }
      select.innerHTML = "";
      for (const model of this.availableModels) {
        const opt = document.createElement("option");
        opt.value = model.id;
        opt.selected = model.id === selected;
        select.append(opt);
      }
    };
    fill(this.slotASelect, selectedA);
    fill(this.slotBSelect, selectedB);
    this.refreshModelOptions();
  }

  private refreshModelOptions(): void {
    const byId = new Map(this.availableModels.map((m) => [m.id, m]));
    for (const select of [this.slotASelect, this.slotBSelect]) {
      if (!select) {
        continue;
      }
      for (const opt of Array.from(select.options)) {
        const info = byId.get(opt.value);
        if (!info) {
          continue;
        }
        const suffix = info.id === SANDBOX_SLOT_B_ID ? SANDBOX_SLOT_B_SUFFIX : "";
        opt.textContent = `${t(info.name_key)}${suffix}`;
        if (info.description_key) {
          opt.title = t(info.description_key);
        }
      }
    }
  }

  setModelParameters(
    slot: ModelSlot,
    specs: ParameterSpecDto[],
    closure: ClosureUiState | null = null,
  ): void {
    const container = slot === "A" ? this.slotAParams : this.slotBParams;
    if (!container) {
      return;
    }
    container.innerHTML = "";
    this.paramControls[slot].clear();
    this.paramTitleUpdaters[slot] = [];
    this.closureStates[slot] = closure && closure.parameters.length > 0 ? closure : null;
    delete this.flatToggleInputs[slot];

    const closureSet = new Set(closure?.parameters ?? []);
    if (closure && closure.parameters.length > 0) {
      const flatRow = document.createElement("label");
      flatRow.className = "flat-universe-row";
      const flatBox = document.createElement("input");
      flatBox.type = "checkbox";
      flatBox.checked = closure.flat_locked;
      flatBox.dataset.testid = `flat-universe-toggle-${slot}`;
      const flatText = document.createElement("span");
      const updateFlatText = (): void => {
        flatText.textContent = t("ui.closure.flat_universe");
      };
      updateFlatText();
      this.paramTitleUpdaters[slot].push(updateFlatText);
      flatBox.addEventListener("change", () => {
        this.callbacks.onFlatUniverseToggle?.(slot, flatBox.checked);
      });
      flatRow.append(flatBox, flatText);
      container.append(flatRow);
      this.flatToggleInputs[slot] = flatBox;
    }

    for (const spec of specs) {
      const row = document.createElement("div");
      row.className = "param-row";
      const header = document.createElement("div");
      header.className = "param-header";
      const title = document.createElement("span");
      const updateParamTitle = (): void => {
        const unitSuffix = spec.unit ? ` (${t(spec.unit)})` : "";
        title.textContent = `${spec.symbol} — ${t(spec.label)}${unitSuffix}`;
      };
      updateParamTitle();
      this.paramTitleUpdaters[slot].push(updateParamTitle);

      let closureRadio: HTMLInputElement | undefined;
      if (closureSet.has(spec.id) && closure) {
        const radioLabel = document.createElement("label");
        radioLabel.className = "closure-radio-label";
        const updateRadioTip = (): void => {
          radioLabel.title = t("ui.closure.radio_hint");
        };
        updateRadioTip();
        this.paramTitleUpdaters[slot].push(updateRadioTip);
        closureRadio = document.createElement("input");
        closureRadio.type = "radio";
        closureRadio.name = `closure-${slot}`;
        closureRadio.value = spec.id;
        closureRadio.checked = closure.target === spec.id;
        closureRadio.disabled = closure.flat_locked && spec.id === "Ok0";
        closureRadio.dataset.testid = `closure-radio-${slot}-${spec.id}`;
        closureRadio.addEventListener("change", () => {
          if (closureRadio?.checked) {
            this.callbacks.onClosureTargetChange?.(slot, spec.id);
          }
        });
        radioLabel.append(closureRadio, title);
        header.append(radioLabel);
      } else {
        header.append(title);
      }

      const inputRow = document.createElement("div");
      inputRow.className = "param-input-row";

      const slider = document.createElement("input");
      slider.type = "range";
      slider.min = String(spec.min);
      slider.max = String(spec.max);
      slider.step = String(spec.step * this.cosmoStepFactor);
      slider.value = String(spec.default_value);

      const numberInput = document.createElement("input");
      numberInput.type = "number";
      numberInput.className = "param-number";
      numberInput.min = String(spec.min);
      numberInput.max = String(spec.max);
      numberInput.step = "any";
      numberInput.value = String(spec.default_value);
      numberInput.dataset.testid = `param-input-${slot}-${spec.id}`;

      if (closure?.flat_locked && spec.id === "Ok0") {
        slider.disabled = true;
        numberInput.disabled = true;
      }

      const applyValue = (rawVal: number): void => {
        if (!Number.isFinite(rawVal)) {
          return;
        }
        const clamped = Math.max(spec.min, Math.min(spec.max, rawVal));
        slider.value = String(clamped);
        numberInput.value = String(clamped);
        this.callbacks.onParameterChange(slot, spec.id, clamped);
      };

      slider.addEventListener("input", () => applyValue(Number(slider.value)));
      numberInput.addEventListener("change", () => applyValue(Number(numberInput.value)));

      inputRow.append(slider, numberInput);
      row.append(header, inputRow);
      container.append(row);
      this.paramControls[slot].set(spec.id, {
        slider,
        numberInput,
        baseStep: spec.step,
        closureRadio,
      });
    }
  }

  setClosureState(slot: ModelSlot, closure: ClosureUiState | null): void {
    this.closureStates[slot] = closure && closure.parameters.length > 0 ? closure : null;
    const flatBox = this.flatToggleInputs[slot];
    const flatLocked = Boolean(closure?.flat_locked);
    if (flatBox) {
      flatBox.checked = flatLocked;
    }
    for (const [id, ctrl] of this.paramControls[slot].entries()) {
      const lockOk = flatLocked && id === "Ok0";
      ctrl.slider.disabled = lockOk;
      ctrl.numberInput.disabled = lockOk;
      if (ctrl.closureRadio) {
        ctrl.closureRadio.checked = closure?.target === id;
        ctrl.closureRadio.disabled = lockOk;
      }
    }
  }

  syncParameterValues(slot: ModelSlot, values: Record<string, number>): void {
    const map = this.paramControls[slot];
    for (const [id, val] of Object.entries(values)) {
      const ctrl = map.get(id);
      if (!ctrl) {
        continue;
      }
      ctrl.slider.value = String(val);
      // Avoid overwriting the exact text while the user is actively typing in this input.
      if (document.activeElement !== ctrl.numberInput) {
        ctrl.numberInput.value = Number(val.toPrecision(7)).toString();
      }
    }
  }

  mountOmegaWindow(root: HTMLElement, onClose: () => void): void {
    this.omegaPlane.mount(
      root,
      (om0, ode0) => {
        this.callbacks.onOmegaPlanePick(om0, ode0);
      },
      onClose,
      (params) => {
        this.callbacks.onOmegaPlaneParamsChange?.(params);
      },
    );
  }

  setOmegaPlaneCurves(curves: OmegaPlaneCurvesDto): void {
    this.omegaPlane.setCurves(curves);
  }

  setOmegaPlaneIsoAgeBand(
    center: Curve2DDto | null,
    low: Curve2DDto | null,
    high: Curve2DDto | null,
  ): void {
    this.omegaPlane.setIsoAgeBand(center, low, high);
  }

  setOmegaPlaneCausalCurve(curve: Curve2DDto | null): void {
    this.omegaPlane.setIsoCausalCurve(curve);
  }

  setOmegaPlaneCausalCount(count: number | null): void {
    this.omegaPlane.setCausalCellsCount(count);
  }

  setOmegaPlanePoint(om0: number, ode0: number): void {
    this.omegaPlane.setPoint(om0, ode0);
  }

  exportOmegaPlaneSvg(theme: SvgTheme = "light"): string {
    return this.omegaPlane.exportSvg(theme);
  }

  setCurvatureInfo(geomA: string, geomB?: string): void {
    this.lastCurvature = [geomA, geomB];
    const isClosed = geomA === "closed";
    if (this.topologyPoincareOptEl) {
      this.topologyPoincareOptEl.disabled = !isClosed;
    }
    if (this.topologyPoincareHintEl) {
      this.topologyPoincareHintEl.hidden = isClosed;
    }
    if (!this.curvatureEl) {
      return;
    }
    this.curvatureEl.textContent = geomB
      ? t("ui.curvature.badge", {
          geomA: t(`ui.curvature.${geomA}`),
          geomB: t(`ui.curvature.${geomB}`),
        })
      : `${t("ui.slot.a.label")} : ${t(`ui.curvature.${geomA}`)}`;
  }

  setCatalogCount(count: number): void {
    this.lastCatalogCount = count;
    if (this.exportCatalogBtn) {
      this.exportCatalogBtn.disabled = count === 0;
    }
    if (this.exportVotableBtn) {
      this.exportVotableBtn.disabled = count === 0;
    }
    if (this.exportJsonBtn) {
      this.exportJsonBtn.disabled = count === 0;
    }
    if (!this.catalogStatus) {
      return;
    }
    this.catalogStatus.textContent =
      count > 0 ? t("ui.catalog.loaded", { count }) : t("ui.catalog.empty");
  }

  setCachedCatalogInfo(count: number | null): void {
    this.lastCachedCount = count;
    if (!this.restoreCacheBtn) {
      return;
    }
    if (count === null || count <= 0) {
      this.restoreCacheBtn.hidden = true;
      return;
    }
    this.restoreCacheBtn.textContent = t("ui.catalog.cache_restore", { count });
    this.restoreCacheBtn.hidden = false;
  }

  setComparisonReport(report: ComparisonReportDto | null): void {
    this.lastComparisonReport = report;
    const formatPct = (val: number | null | undefined): string =>
      val === null || val === undefined
        ? t("ui.ab.na")
        : `${(val * PERCENT_FACTOR).toFixed(PERCENT_DECIMALS)} %`;
    if (this.meanDiffEl) {
      this.meanDiffEl.textContent = t("ui.ab.mean_diff", {
        value: formatPct(report?.mean_relative_distance_diff),
      });
    }
    if (this.maxDiffEl) {
      this.maxDiffEl.textContent = t("ui.ab.max_diff", {
        value: formatPct(report?.max_relative_distance_diff),
      });
    }
  }

  refreshLocale(): void {
    for (const fn of this.i18nUpdaters) {
      fn();
    }
    for (const fn of this.paramTitleUpdaters.A) {
      fn();
    }
    for (const fn of this.paramTitleUpdaters.B) {
      fn();
    }
    this.applyAbVisibility(this.abEnabledState);
    if (this.lastCurvature) {
      this.setCurvatureInfo(this.lastCurvature[0], this.lastCurvature[1]);
    }
    this.setCatalogCount(this.lastCatalogCount);
    this.setCachedCatalogInfo(this.lastCachedCount);
    this.setComparisonReport(this.lastComparisonReport);
    this.setSelectionSummary(this.lastSelectionSummary);
    this.setRulerState(this.lastRulerFirst, this.lastRulerMeasurement);
    this.refreshModelOptions();
    this.omegaPlane.refreshLocale();
  }
}
