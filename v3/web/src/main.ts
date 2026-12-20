/**
 * Universe Viewer V3 frontend bootstrap.
 *
 * - Dynamically loads `uv-wasm` (`./wasm/uv_wasm.js`) when compiled.
 * - Mounts the WebGL2 morphing renderer and declarative A/B UI controller.
 * - Resolves all user-facing strings through `v3/config/i18n/fr.json`.
 */

import "./style.css";
import { t } from "./i18n.js";
import { WebGl2CosmographyRenderer } from "./renderer/index.js";
import {
  DomUniverseUiController,
  type ComparisonReportDto,
  type ModelSlot,
  type ParameterSpecDto,
} from "./ui/index.js";

const FORMAT_ASCII = "ascii_legacy";
const FORMAT_CSV = "csv";
const FORMAT_VOTABLE = "votable_xml";

interface WasmSessionHandle {
  list_model_ids(): string[];
  get_slot_model_id(slot: string): string;
  set_slot_model(slot: string, modelId: string): void;
  get_model_parameters(slot: string): ParameterSpecDto[];
  set_model_parameter(slot: string, paramId: string, value: number): void;
  load_catalog(raw: string, format: string): number;
  object_count(): number;
  compute_positions_f32(slot: string): Float32Array;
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
  const controlsRoot = document.querySelector<HTMLElement>("[data-testid='uv-controls']");
  if (!statusEl) {
    return;
  }

  statusEl.textContent = t("ui.wasm.status.loading");
  const renderer = new WebGl2CosmographyRenderer();
  if (canvas) {
    renderer.attach(canvas);
  }

  let session: WasmSessionHandle | null = null;
  let ui: DomUniverseUiController | null = null;

  const refreshScene = (): void => {
    if (!session || !ui) {
      return;
    }
    const count = session.object_count();
    ui.setCatalogCount(count);
    if (count === 0) {
      ui.setComparisonReport(null);
      return;
    }
    renderer.setPositionsA(session.compute_positions_f32("A"));
    renderer.setPositionsB(session.compute_positions_f32("B"));
    ui.setComparisonReport(session.compare_ab());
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
    },
  });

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
