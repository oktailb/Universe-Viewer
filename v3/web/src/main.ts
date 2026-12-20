/**
 * Universe Viewer V3 frontend bootstrap.
 *
 * - Dynamically loads `uv-wasm` (`./wasm/uv_wasm.js`) when compiled.
 * - Mounts the WebGL2 morphing renderer and declarative A/B UI controller.
 * - Resolves all user-facing strings through `v3/config/i18n/fr.json`.
 */

import "./style.css";
import { t } from "./i18n.js";
import {
  DEFAULT_DISPLAY_PALETTE,
  WebGl2CosmographyRenderer,
  type DisplayPalette,
  type ViewMode,
} from "./renderer/index.js";
import { SixViewsGridRenderer, type AxisBoxSelection, type HypercubeAxis } from "./renderer/sixViews.js";
import {
  DomUniverseUiController,
  type ComparisonReportDto,
  type ModelSlot,
  type ObserverFrameDeg,
  type ParameterSpecDto,
  type SelectionSummaryDto,
} from "./ui/index.js";
import {
  OMEGA_PLANE_OM_MAX,
  OMEGA_PLANE_SAMPLES,
  type OmegaPlaneCurvesDto,
} from "./ui/omegaPlane.js";

const DEG_TO_RAD = Math.PI / 180;

const FORMAT_ASCII = "ascii_legacy";
const FORMAT_CSV = "csv";
const FORMAT_VOTABLE = "votable_xml";

/** Default isotropic cone overlay settings (radians / redshift / seed). */
const DEFAULT_ISO_COUNT = 2500;
const DEFAULT_ISO_Z_MIN = 0.1;
const DEFAULT_ISO_Z_MAX = 3.5;
const DEFAULT_ISO_CENTER_RA_RAD = 0.0;
const DEFAULT_ISO_CENTER_DEC_RAD = 0.0;
const DEFAULT_ISO_HALF_ANGLE_RAD = Math.PI;
const DEFAULT_ISO_SEED = 42n;

interface WasmSessionHandle {
  list_model_ids(): string[];
  get_slot_model_id(slot: string): string;
  get_slot_geometry(slot: string): string;
  set_slot_model(slot: string, modelId: string): void;
  get_model_parameters(slot: string): ParameterSpecDto[];
  get_model_parameter(slot: string, paramId: string): number;
  set_model_parameter(slot: string, paramId: string, value: number): void;
  load_catalog(raw: string, format: string): number;
  set_sandbox_model(
    slot: string,
    hubbleExpr: string | undefined,
    distanceExpr: string | undefined,
    h0: number,
  ): void;
  object_count(): number;
  compute_positions_f32(slot: string): Float32Array;
  compute_six_projections_f32(
    slot: string,
    raRad: number,
    decRad: number,
    betaRad: number,
  ): Float32Array;
  generate_isotropic_cone_f32(
    slot: string,
    count: number,
    zMin: number,
    zMax: number,
    centerRaRad: number,
    centerDecRad: number,
    halfAngleRad: number,
    seed: bigint,
  ): Float32Array;
  compute_distance_curve?(slot: string, zMax: number, samples: number): unknown;
  compute_omega_plane_curves(omMax: number, samples: number): OmegaPlaneCurvesDto;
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
}

type WasmModule = {
  default: () => Promise<unknown>;
  crate_version: () => string;
  UniverseSession: new () => WasmSessionHandle;
};

/** Infers the catalog format token expected by `uv-wasm` from a filename extension. */
export function inferCatalogFormat(filename: string): string {
  const lower = filename.toLowerCase();
  if (lower.endsWith(".csv")) {
    return FORMAT_CSV;
  }
  if (lower.endsWith(".xml") || lower.endsWith(".vot") || lower.endsWith(".votable")) {
    return FORMAT_VOTABLE;
  }
  return FORMAT_ASCII;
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
  if (!statusEl) {
    return;
  }

  statusEl.textContent = t("ui.wasm.status.loading");
  const renderer = new WebGl2CosmographyRenderer();
  const sixViews = new SixViewsGridRenderer();
  if (canvas) {
    renderer.attach(canvas);
  }

  let session: WasmSessionHandle | null = null;
  let wasmVersion = "";
  let ui: DomUniverseUiController | null = null;
  let abEnabled = false;
  let isoEnabled = false;
  let activeViewMode: ViewMode = "morph";
  let frameDeg: ObserverFrameDeg = { raDeg: 0, decDeg: 0, betaDeg: 0 };
  const paramSpecs: Record<ModelSlot, ParameterSpecDto[]> = { A: [], B: [] };

  // Dirty flags prevent redundant WASM recomputation when only one slot or the view mode changes.
  let dirtyA = true;
  let dirtyB = true;
  let dirtyCompare = true;
  let dirtyIso = false;
  let dirtySixA = true;
  let dirtySixB = true;
  let cachedSixA: Float32Array = new Float32Array(0);
  let cachedSixB: Float32Array = new Float32Array(0);
  let rafHandle: number | null = null;

  const UNBOUNDED_BOUND = 1e12;
  let activeCube: Record<HypercubeAxis, [number, number]> | null = null;
  let cubeFrameRad: { ra: number; dec: number; beta: number } | null = null;
  let lastSelection: SelectionSummaryDto | null = null;
  let selectionLockedMask: Uint8Array | null = null;

  const clearSelectionState = (): void => {
    activeCube = null;
    cubeFrameRad = null;
    lastSelection = null;
    selectionLockedMask = null;
    sixViews.setSelectionMask(null);
    ui?.setSelectionSummary(null);
  };

  const evaluateSelection = (): void => {
    if (!session || !ui || !activeCube || !cubeFrameRad || session.object_count() === 0) {
      clearSelectionState();
      return;
    }
    const summary = session.select_hypercube(
      "A",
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
    sixViews.setSelectionMask(selectionLockedMask);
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
    if (abEnabled) {
      ui.setCurvatureInfo(session.get_slot_geometry("A"), session.get_slot_geometry("B"));
    } else {
      ui.setCurvatureInfo(session.get_slot_geometry("A"));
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
    }
  };

  const flushScene = (): void => {
    rafHandle = null;
    if (!session || !ui) {
      return;
    }
    syncCurvatureBadge();
    const count = session.object_count();
    ui.setCatalogCount(count);

    try {
      if (isoEnabled && dirtyIso) {
        const isoPositions = session.generate_isotropic_cone_f32(
          "A",
          DEFAULT_ISO_COUNT,
          DEFAULT_ISO_Z_MIN,
          DEFAULT_ISO_Z_MAX,
          DEFAULT_ISO_CENTER_RA_RAD,
          DEFAULT_ISO_CENTER_DEC_RAD,
          DEFAULT_ISO_HALF_ANGLE_RAD,
          DEFAULT_ISO_SEED,
        );
        renderer.setIsotropicPositions(isoPositions);
        dirtyIso = false;
      }

      if (count === 0) {
        ui.setComparisonReport(null);
        sixViews.setProjections(new Float32Array(0), new Float32Array(0));
        dirtyA = false;
        dirtyB = false;
        dirtyCompare = false;
        dirtySixA = false;
        dirtySixB = false;
        return;
      }

      if (activeViewMode === "six") {
        const ra = frameDeg.raDeg * DEG_TO_RAD;
        const dec = frameDeg.decDeg * DEG_TO_RAD;
        const beta = frameDeg.betaDeg * DEG_TO_RAD;
        if (dirtySixA || (abEnabled && dirtySixB)) {
          if (dirtySixA) {
            cachedSixA = session.compute_six_projections_f32("A", ra, dec, beta);
            dirtySixA = false;
          }
          if (abEnabled && dirtySixB) {
            cachedSixB = session.compute_six_projections_f32("B", ra, dec, beta);
            dirtySixB = false;
          }
          sixViews.setProjections(cachedSixA, abEnabled ? cachedSixB : cachedSixA);
        }
      } else {
        if (dirtyA) {
          renderer.setPositionsA(session.compute_positions_f32("A"));
          dirtyA = false;
        }
        if (abEnabled && dirtyB) {
          renderer.setPositionsB(session.compute_positions_f32("B"));
          dirtyB = false;
        }
      }

      if (abEnabled && dirtyCompare) {
        ui.setComparisonReport(session.compare_ab());
        dirtyCompare = false;
      }

      // Preserve the selected object identities when cosmological parameters change
      // (their Mpc coordinates move across models, so re-applying the old box would drop them).
      if (selectionLockedMask) {
        sixViews.setSelectionMask(selectionLockedMask);
      }
      statusEl.dataset.state = "ready";
      statusEl.textContent = t("ui.wasm.status.ready", { version: wasmVersion });
    } catch (err) {
      statusEl.dataset.state = "error";
      statusEl.textContent = t(String(err));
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

  ui = new DomUniverseUiController({
    onCatalogFileSelected: (file: File) => {
      if (!session) {
        return;
      }
      void file.text().then((raw) => {
        if (!session) {
          return;
        }
        try {
          session.load_catalog(raw, inferCatalogFormat(file.name));
          clearSelectionState();
          dirtyA = true;
          dirtyB = true;
          dirtyCompare = true;
          dirtySixA = true;
          dirtySixB = true;
          scheduleRefresh();
        } catch (err) {
          statusEl.textContent = t(String(err));
          statusEl.dataset.state = "error";
        }
      });
    },
    onModelChange: (slot: ModelSlot, modelId: string) => {
      if (!session) {
        return;
      }
      session.set_slot_model(slot, modelId);
      syncSlotParameters(slot);
      if (slot === "A") {
        dirtyA = true;
        dirtySixA = true;
        dirtyIso = isoEnabled;
      } else {
        dirtyB = true;
        dirtySixB = true;
      }
      dirtyCompare = true;
      scheduleRefresh();
    },
    onParameterChange: (slot: ModelSlot, paramId: string, value: number) => {
      if (!session) {
        return;
      }
      session.set_model_parameter(slot, paramId, value);
      // Keep linked closure parameters (e.g. Ω_k, Ω_Λ) synchronized with WASM state.
      syncSlotValues(slot);
      if (slot === "A") {
        dirtyA = true;
        dirtySixA = true;
        dirtyIso = isoEnabled;
      } else {
        dirtyB = true;
        dirtySixB = true;
      }
      dirtyCompare = true;
      scheduleRefresh();
    },
    onMorphChange: (alpha: number) => {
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
      renderer.setViewMode(mode);
      scheduleRefresh();
    },
    onAbToggle: (enabled: boolean) => {
      abEnabled = enabled;
      if (!enabled) {
        renderer.setMorphFactor(0);
        sixViews.setMorphFactor(0);
        ui?.setComparisonReport(null);
      } else {
        dirtyB = true;
        dirtySixB = true;
        dirtyCompare = true;
      }
      scheduleRefresh();
    },
    onIsotropicToggle: (enabled: boolean) => {
      isoEnabled = enabled;
      renderer.setIsotropicVisible(enabled);
      if (enabled) {
        dirtyIso = true;
        scheduleRefresh();
      }
    },
    onFrameChange: (nextFrame: ObserverFrameDeg) => {
      frameDeg = nextFrame;
      dirtySixA = true;
      dirtySixB = true;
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
        dirtyA = true;
        dirtySixA = true;
        dirtyIso = isoEnabled;
        dirtyCompare = true;
        scheduleRefresh();
      } catch {
        // Ignore clicks on models that do not expose Om0 / Ode0 (e.g. tired light).
      }
    },
    onSelectionModeToggle: (enabled: boolean) => {
      sixViews.setSelectMode(enabled);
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
      dirtySixA = true;
      dirtySixB = true;
      scheduleRefresh();
    },
    onSelectionClear: () => {
      clearSelectionState();
    },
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
    );
  }

  if (controlsRoot) {
    ui.mount(controlsRoot);
  }

  if (omegaToggle && omegaWindow) {
    omegaToggle.textContent = t("ui.omega_plane.toggle");
    const syncToggleState = (): void => {
      omegaToggle.classList.toggle("active", !omegaWindow.hidden);
    };
    ui.mountOmegaWindow(omegaWindow, () => {
      omegaWindow.hidden = true;
      syncToggleState();
    });
    omegaToggle.addEventListener("click", () => {
      omegaWindow.hidden = !omegaWindow.hidden;
      syncToggleState();
    });
    syncToggleState();
  }

  if (colorsToggle && colorsWindow) {
    const palette: DisplayPalette = { ...DEFAULT_DISPLAY_PALETTE };
    const applyPalette = (): void => {
      renderer.setPalette(palette);
      sixViews.setPalette(palette);
    };

    colorsToggle.textContent = t("ui.colors.toggle");
    const titleBar = document.createElement("div");
    titleBar.className = "floating-titlebar";
    const title = document.createElement("span");
    title.textContent = t("ui.colors.title");
    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "floating-close";
    closeBtn.textContent = "×";
    closeBtn.title = t("ui.omega_plane.close");
    closeBtn.addEventListener("click", () => {
      colorsWindow.hidden = true;
      colorsToggle.classList.remove("active");
    });
    titleBar.append(title, closeBtn);

    const body = document.createElement("div");
    body.className = "floating-body";
    const inputs: Partial<Record<keyof DisplayPalette, HTMLInputElement>> = {};
    for (const [key, labelKey] of [
      ["modelA", "ui.colors.model_a"],
      ["modelB", "ui.colors.model_b"],
      ["background", "ui.colors.background"],
      ["hypercube", "ui.colors.hypercube"],
    ] as const) {
      const row = document.createElement("label");
      row.className = "color-row";
      const text = document.createElement("span");
      text.textContent = t(labelKey);
      const picker = document.createElement("input");
      picker.type = "color";
      picker.value = palette[key];
      picker.dataset.testid = `color-picker-${key}`;
      picker.addEventListener("input", () => {
        palette[key] = picker.value;
        applyPalette();
      });
      inputs[key] = picker;
      row.append(text, picker);
      body.append(row);
    }

    const resetBtn = document.createElement("button");
    resetBtn.type = "button";
    resetBtn.className = "header-btn";
    resetBtn.textContent = t("ui.colors.reset");
    resetBtn.addEventListener("click", () => {
      Object.assign(palette, DEFAULT_DISPLAY_PALETTE);
      for (const k of Object.keys(DEFAULT_DISPLAY_PALETTE) as (keyof DisplayPalette)[]) {
        const inp = inputs[k];
        if (inp) inp.value = palette[k];
      }
      applyPalette();
    });
    body.append(resetBtn);
    colorsWindow.append(titleBar, body);

    colorsToggle.addEventListener("click", () => {
      colorsWindow.hidden = !colorsWindow.hidden;
      colorsToggle.classList.toggle("active", !colorsWindow.hidden);
    });
    applyPalette();
  }

  if (sandboxToggle && sandboxWindow) {
    sandboxToggle.textContent = t("ui.sandbox.toggle");
    const DEFAULT_SANDBOX_HUBBLE_EXPR = "(1 + z)^1.5";
    const DEFAULT_SANDBOX_DISTANCE_EXPR = "(c / H0) * ln(1 + z)";
    const DEFAULT_SANDBOX_H0 = 67.66;

    const titleBar = document.createElement("div");
    titleBar.className = "floating-titlebar";
    const title = document.createElement("span");
    title.textContent = t("ui.sandbox.title");
    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "floating-close";
    closeBtn.textContent = "×";
    closeBtn.title = t("ui.omega_plane.close");
    closeBtn.addEventListener("click", () => {
      sandboxWindow.hidden = true;
      sandboxToggle.classList.remove("active");
    });
    titleBar.append(title, closeBtn);

    // Make the Sandbox window draggable by its title bar.
    let dragging = false;
    let dragStartX = 0;
    let dragStartY = 0;
    let startLeft = 0;
    let startTop = 0;
    titleBar.addEventListener("pointerdown", (ev) => {
      if (ev.target === closeBtn) {
        return;
      }
      const rect = sandboxWindow.getBoundingClientRect();
      dragging = true;
      dragStartX = ev.clientX;
      dragStartY = ev.clientY;
      startLeft = rect.left;
      startTop = rect.top;
      sandboxWindow.style.left = `${startLeft}px`;
      sandboxWindow.style.top = `${startTop}px`;
      sandboxWindow.style.right = "auto";
      sandboxWindow.style.bottom = "auto";
      titleBar.setPointerCapture(ev.pointerId);
    });
    titleBar.addEventListener("pointermove", (ev) => {
      if (!dragging) {
        return;
      }
      sandboxWindow.style.left = `${startLeft + (ev.clientX - dragStartX)}px`;
      sandboxWindow.style.top = `${startTop + (ev.clientY - dragStartY)}px`;
    });
    titleBar.addEventListener("pointerup", () => {
      dragging = false;
    });

    const body = document.createElement("div");
    body.className = "floating-body";

    const modeSelect = document.createElement("select");
    modeSelect.dataset.testid = "sandbox-mode";
    const optHubble = document.createElement("option");
    optHubble.value = "hubble";
    optHubble.textContent = t("ui.sandbox.mode.hubble");
    const optDistance = document.createElement("option");
    optDistance.value = "distance";
    optDistance.textContent = t("ui.sandbox.mode.distance");
    modeSelect.append(optHubble, optDistance);

    const exprLabel = document.createElement("label");
    exprLabel.textContent = t("ui.sandbox.expr.label");
    const exprInput = document.createElement("input");
    exprInput.type = "text";
    exprInput.className = "sandbox-expr";
    exprInput.value = DEFAULT_SANDBOX_HUBBLE_EXPR;
    exprInput.dataset.testid = "sandbox-expr";
    exprLabel.append(exprInput);

    modeSelect.addEventListener("change", () => {
      exprInput.value =
        modeSelect.value === "hubble"
          ? DEFAULT_SANDBOX_HUBBLE_EXPR
          : DEFAULT_SANDBOX_DISTANCE_EXPR;
    });

    const hint = document.createElement("p");
    hint.textContent = t("ui.sandbox.hint");

    const errorEl = document.createElement("p");
    errorEl.className = "sandbox-error";
    errorEl.dataset.testid = "sandbox-error";
    errorEl.hidden = true;

    const applyBtn = document.createElement("button");
    applyBtn.type = "button";
    applyBtn.className = "header-btn";
    applyBtn.textContent = t("ui.sandbox.apply");
    applyBtn.dataset.testid = "sandbox-apply";
    applyBtn.addEventListener("click", () => {
      if (!session || !ui) {
        return;
      }
      const expr = exprInput.value.trim();
      let h0 = DEFAULT_SANDBOX_H0;
      try {
        h0 = session.get_model_parameter("A", "H0");
      } catch {
        h0 = DEFAULT_SANDBOX_H0;
      }
      try {
        if (modeSelect.value === "hubble") {
          session.set_sandbox_model("A", expr, undefined, h0);
        } else {
          session.set_sandbox_model("A", undefined, expr, h0);
        }
        errorEl.hidden = true;
        errorEl.textContent = "";
        ui.setAvailableModels(
          session.list_model_ids(),
          session.get_slot_model_id("A"),
          session.get_slot_model_id("B"),
        );
        syncSlotParameters("A");
        dirtyA = true;
        dirtySixA = true;
        dirtyIso = isoEnabled;
        dirtyCompare = true;
        scheduleRefresh();
      } catch (err) {
        errorEl.textContent = t(String(err));
        errorEl.hidden = false;
      }
    });

    body.append(modeSelect, exprLabel, hint, errorEl, applyBtn);
    sandboxWindow.append(titleBar, body);

    sandboxToggle.addEventListener("click", () => {
      sandboxWindow.hidden = !sandboxWindow.hidden;
      sandboxToggle.classList.toggle("active", !sandboxWindow.hidden);
    });
  }

  try {
    const mod = await tryLoadWasm();
    if (!mod) {
      statusEl.textContent = t("ui.wasm.status.missing");
      statusEl.dataset.state = "missing-wasm";
      return;
    }

    session = new mod.UniverseSession();
    wasmVersion = mod.crate_version();
    statusEl.textContent = t("ui.wasm.status.ready", { version: wasmVersion });
    statusEl.dataset.state = "ready";

    ui.setAvailableModels(
      session.list_model_ids(),
      session.get_slot_model_id("A"),
      session.get_slot_model_id("B"),
    );
    syncSlotParameters("A");
    syncSlotParameters("B");
    ui.setOmegaPlaneCurves(
      session.compute_omega_plane_curves(OMEGA_PLANE_OM_MAX, OMEGA_PLANE_SAMPLES),
    );
    syncCurvatureBadge();
  } catch (err) {
    statusEl.textContent = t("ui.wasm.status.error", { detail: String(err) });
    statusEl.dataset.state = "error";
  }
}

if (typeof document !== "undefined") {
  void bootstrap();
}
