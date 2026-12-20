/**
 * Universe Viewer V3 frontend bootstrap.
 *
 * - Dynamically loads `uv-wasm` (`./wasm/uv_wasm.js`) when compiled.
 * - Mounts the WebGL2 morphing renderer and declarative A/B UI controller.
 * - Resolves all user-facing strings through `v3/config/i18n/fr.json`.
 */

import "./style.css";
import { t } from "./i18n.js";
import { WebGl2CosmographyRenderer, type ViewMode } from "./renderer/index.js";
import { SixViewsGridRenderer } from "./renderer/sixViews.js";
import {
  DomUniverseUiController,
  type ComparisonReportDto,
  type ModelSlot,
  type ObserverFrameDeg,
  type ParameterSpecDto,
} from "./ui/index.js";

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
  set_slot_model(slot: string, modelId: string): void;
  get_model_parameters(slot: string): ParameterSpecDto[];
  set_model_parameter(slot: string, paramId: string, value: number): void;
  load_catalog(raw: string, format: string): number;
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
  let ui: DomUniverseUiController | null = null;
  let isoEnabled = false;
  let activeViewMode: ViewMode = "morph";
  let frameDeg: ObserverFrameDeg = { raDeg: 0, decDeg: 0, betaDeg: 0 };

  const refreshSixViews = (): void => {
    if (!session || activeViewMode !== "six" || session.object_count() === 0) {
      return;
    }
    const ra = frameDeg.raDeg * DEG_TO_RAD;
    const dec = frameDeg.decDeg * DEG_TO_RAD;
    const beta = frameDeg.betaDeg * DEG_TO_RAD;
    sixViews.setProjections(
      session.compute_six_projections_f32("A", ra, dec, beta),
      session.compute_six_projections_f32("B", ra, dec, beta),
    );
  };

  const refreshIsotropic = (): void => {
    if (!session || !isoEnabled) {
      return;
    }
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
  };

  const refreshScene = (): void => {
    if (!session || !ui) {
      return;
    }
    refreshIsotropic();
    const count = session.object_count();
    ui.setCatalogCount(count);
    if (count === 0) {
      ui.setComparisonReport(null);
      sixViews.setProjections(new Float32Array(0), new Float32Array(0));
      return;
    }
    renderer.setPositionsA(session.compute_positions_f32("A"));
    renderer.setPositionsB(session.compute_positions_f32("B"));
    ui.setComparisonReport(session.compare_ab());
    refreshSixViews();
  };

  const syncSlotParameters = (slot: ModelSlot): void => {
    if (!session || !ui) {
      return;
    }
    ui.setModelParameters(slot, session.get_model_parameters(slot));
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
          refreshScene();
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
      refreshScene();
    },
    onParameterChange: (slot: ModelSlot, paramId: string, value: number) => {
      if (!session) {
        return;
      }
      session.set_model_parameter(slot, paramId, value);
      refreshScene();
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
      refreshSixViews();
    },
    onIsotropicToggle: (enabled: boolean) => {
      isoEnabled = enabled;
      renderer.setIsotropicVisible(enabled);
      if (enabled) {
        refreshIsotropic();
      }
    },
    onFrameChange: (nextFrame: ObserverFrameDeg) => {
      frameDeg = nextFrame;
      refreshSixViews();
    },
  });

  if (sixViewsRoot) {
    sixViews.mount(sixViewsRoot, (delta) => {
      ui?.applyFrameDelta(
        delta.dRaDeg,
        delta.dDecDeg,
        delta.dBetaDeg,
        delta.rawDxDeg,
        delta.rawDyDeg,
      );
    });
  }

  if (controlsRoot) {
    ui.mount(controlsRoot);
  }

  try {
    const mod = await tryLoadWasm();
    if (!mod) {
      statusEl.textContent = t("ui.wasm.status.missing");
      statusEl.dataset.state = "missing-wasm";
      return;
    }

    session = new mod.UniverseSession();
    const version = mod.crate_version();
    statusEl.textContent = t("ui.wasm.status.ready", { version });
    statusEl.dataset.state = "ready";

    ui.setAvailableModels(
      session.list_model_ids(),
      session.get_slot_model_id("A"),
      session.get_slot_model_id("B"),
    );
    syncSlotParameters("A");
    syncSlotParameters("B");
  } catch (err) {
    statusEl.textContent = t("ui.wasm.status.error", { detail: String(err) });
    statusEl.dataset.state = "error";
  }
}

if (typeof document !== "undefined") {
  void bootstrap();
}
