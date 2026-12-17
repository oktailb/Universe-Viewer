/**
 * Point d'entrée du frontend Universe Viewer V3.
 *
 * Responsabilités prévues :
 * - Initialiser le module WASM (`./wasm/uv_wasm`)
 * - Monter le renderer GPU (`./renderer`)
 * - Monter l'interface de contrôle et le mode A/B (`./ui`)
 */

export async function bootstrap(): Promise<void> {
  // TODO: charger uv-wasm, instancier le renderer et l'UI.
}

void bootstrap();
