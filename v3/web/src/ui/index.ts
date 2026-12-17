/**
 * Contrat de l'interface utilisateur (sélecteur de modèles A/B, paramètres auto-générés,
 * diagrammes interactifs et éditeur d'équations Sandbox).
 */

export type ModelSlot = "A" | "B";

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

export interface UniverseUiController {
  mount(root: HTMLElement): void;
  setModelParameters(slot: ModelSlot, specs: ParameterSpecDto[]): void;
}
