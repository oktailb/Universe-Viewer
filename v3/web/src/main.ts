/**
 * Point d'entrée minimal du frontend Universe Viewer V3 (coquille de démarrage).
 *
 * Responsabilités prévues :
 * - Charger le module WASM généré (`./wasm/uv_wasm.js`) s'il a été compilé
 * - Brancher le renderer GPU (`./renderer`)
 * - Brancher le contrôleur UI & mode A/B (`./ui`)
 */

type WasmModule = {
  default: () => Promise<unknown>;
  crate_version: () => string;
};

async function tryLoadWasm(): Promise<string | null> {
  // Chargement dynamique optionnel : permet de lancer le shell Web même avant `build:wasm`
  const wasmModules = import.meta.glob<WasmModule>("./wasm/uv_wasm.js");
  const loader = wasmModules["./wasm/uv_wasm.js"];
  if (!loader) {
    return null;
  }

  const mod = await loader();
  await mod.default();
  return mod.crate_version();
}

export async function bootstrap(): Promise<void> {
  const statusEl = document.querySelector<HTMLElement>("[data-testid='wasm-status']");
  if (!statusEl) {
    return;
  }

  try {
    const version = await tryLoadWasm();
    statusEl.textContent = version
      ? `Moteur uv-wasm v${version} prêt.`
      : "Module WASM non compilé (lancez `npm run build:wasm`).";
    statusEl.dataset.state = version ? "ready" : "missing-wasm";
  } catch (err) {
    statusEl.textContent = `Erreur d'initialisation WASM : ${String(err)}`;
    statusEl.dataset.state = "error";
  }

  // TODO: instancier CosmographyRenderer et UniverseUiController ici.
}

if (typeof document !== "undefined") {
  void bootstrap();
}
