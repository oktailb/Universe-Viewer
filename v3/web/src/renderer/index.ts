/**
 * Contrat du moteur de rendu GPU (WebGL2 / WebGPU).
 *
 * Prévu pour afficher :
 * - Les 6 projections 2D synchronisées + sélection hypercube 4D
 * - La vue 3D interactive
 * - Le mode A/B (split-screen ou morphing continu entre deux buffers de positions)
 */

export interface CosmographyRenderer {
  attach(canvas: HTMLCanvasElement): void;
  setPositionsA(positions: Float32Array): void;
  setPositionsB(positions: Float32Array): void;
  setMorphFactor(alpha: number): void;
  render(): void;
  dispose(): void;
}
