/**
 * Public renderer interfaces, display palette helpers, and A/B crossfade math.
 */

import type { RenderAppearance, ScalarBounds } from "./colormap.js";
import type { ExportMetadataHeader, SvgTheme } from "../svgExport.js";

/**
 * Conservative A/B opacity cross-fade without geometric distortion:
 * - `blend = 0.0` -> A at 1.0, B at 0.0 (only model A)
 * - `blend = 0.5` -> A at 1.0, B at 1.0 (both models overlaid at exact positions)
 * - `blend = 1.0` -> A at 0.0, B at 1.0 (only model B)
 */
export function computeCrossfadeAlphas(blend: number): { alphaA: number; alphaB: number } {
  const t = Math.max(0, Math.min(1, blend));
  return {
    alphaA: Math.min(1, 2 * (1 - t)),
    alphaB: Math.min(1, 2 * t),
  };
}

export interface DisplayPalette {
  modelA: string;
  modelB: string;
  background: string;
  hypercube: string;
}

export const DEFAULT_DISPLAY_PALETTE: DisplayPalette = {
  modelA: "#59c7ff",
  modelB: "#ffa640",
  background: "#080a12",
  hypercube: "#ff5ca8",
};

/** Validates an untrusted palette payload, falling back per key to `DEFAULT_DISPLAY_PALETTE`. */
export function sanitizeDisplayPalette(raw: unknown): DisplayPalette {
  if (!raw || typeof raw !== "object") {
    return { ...DEFAULT_DISPLAY_PALETTE };
  }
  const obj = raw as Record<string, unknown>;
  const pickHex = (val: unknown, fallback: string): string =>
    typeof val === "string" && /^#[0-9a-fA-F]{6}$/.test(val) ? val.toLowerCase() : fallback;
  return {
    modelA: pickHex(obj.modelA, DEFAULT_DISPLAY_PALETTE.modelA),
    modelB: pickHex(obj.modelB, DEFAULT_DISPLAY_PALETTE.modelB),
    background: pickHex(obj.background, DEFAULT_DISPLAY_PALETTE.background),
    hypercube: pickHex(obj.hypercube, DEFAULT_DISPLAY_PALETTE.hypercube),
  };
}

/** Parses a `#rrggbb` hex string into `[r, g, b]` floats in `[0, 1]`. */
export function hexToRgb01(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) {
    return [1, 1, 1];
  }
  return [
    parseInt(clean.slice(0, 2), 16) / 255,
    parseInt(clean.slice(2, 4), 16) / 255,
    parseInt(clean.slice(4, 6), 16) / 255,
  ];
}

/** Converts a `#rrggbb` hex string into an `rgba(r, g, b, a)` CSS color string. */
export function hexToRgbaCss(hex: string, alpha: number): string {
  const [r, g, b] = hexToRgb01(hex);
  return `rgba(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)}, ${alpha})`;
}

export type ViewMode = "morph" | "split" | "six";
export type Projection3DMode = "orthogonal" | "stereographic" | "gnomonic";

export type HoverHit =
  | { kind: "catalog"; index: number }
  | { kind: "tile"; tileId: string; index: number };

export type FrameDragCallback = (
  dRaDeg: number,
  dDecDeg: number,
  dBetaDeg: number,
  rawDxDeg: number,
  rawDyDeg: number,
) => void;

export interface CameraFrustumSnapshot {
  target: [number, number, number];
  eye: [number, number, number];
  distance: number;
  fovYRad: number;
  aspect: number;
}

export interface GpuRenderStats {
  residentTiles: number;
  drawnTiles: number;
  culledTiles: number;
  drawnPoints: number;
  totalTilePoints: number;
  instancedLodActive: boolean;
}

export interface CosmographyRenderer {
  attach(canvas: HTMLCanvasElement): void;
  setPositionsA(positions: Float32Array): void;
  setPositionsB(positions: Float32Array): void;
  setScalarsA(scalars: Float32Array): void;
  setScalarsB(scalars: Float32Array): void;
  setMagnitudesA?(mags: Float32Array): void;
  setMagnitudesB?(mags: Float32Array): void;
  upsertGpuTile?(
    slot: "A" | "B",
    tileId: string,
    positions: Float32Array,
    scalars: Float32Array,
    boundingSphere: readonly [number, number, number, number],
    revision: number,
    lodTier: number,
  ): void;
  syncGpuTiles?(slot: "A" | "B", keepTileIds: readonly string[]): void;
  clearGpuTiles?(slot?: "A" | "B"): void;
  getGpuRenderStats?(): GpuRenderStats;
  getGpuScalarBounds?(slot: "A" | "B"): ScalarBounds | null;
  setIsotropicPositions(positions: Float32Array): void;
  setIsotropicVisible(visible: boolean): void;
  setSelectionMask(mask: Uint8Array | null): void;
  setEpochMask?(mask: Uint8Array | null, isolate: boolean): void;
  setTopologyGeometry?(
    repA: Float32Array,
    repB: Float32Array,
    frameA: Float32Array,
    frameB: Float32Array,
  ): void;
  setOutOfDomainMasks?(
    maskA: Uint8Array | null,
    maskB: Uint8Array | null,
    boundaryRadiusA: number,
    boundaryRadiusB: number,
  ): void;
  setIsolateSelection(isolated: boolean): void;
  setRulerMode(enabled: boolean): void;
  setRulerIndices(indexA: number | null, indexB: number | null): void;
  setOnObjectPick?(cb: ((index: number) => void) | null): void;
  setHoverPickEnabled?(enabled: boolean): void;
  setOnObjectHover?(
    cb: ((hit: HoverHit | null, clientX: number, clientY: number) => void) | null,
  ): void;
  setOnObjectClick?(
    cb: ((hit: HoverHit | null, clientX: number, clientY: number) => void) | null,
  ): void;
  setEarthMarkerVisible?(visible: boolean): void;
  setEarthPositions?(a: readonly [number, number, number], b: readonly [number, number, number]): void;
  setConstellationOverlay?(vertices: Float32Array | null, visible: boolean): void;
  setGalacticCenterOverlay?(
    lines: Float32Array | null,
    marker: Float32Array | null,
    visible: boolean,
  ): void;
  focusTarget?(target: readonly [number, number, number] | null): void;
  getObjectWorldPosition?(hit: HoverHit): [number, number, number] | null;
  lookAtPoint?(target: readonly [number, number, number], zoomIn?: boolean): void;
  setObserverEyeMode?(enabled: boolean, eyePos?: readonly [number, number, number]): void;
  getObserverEyeMode?(): boolean;
  getCameraFrustumState?(): CameraFrustumSnapshot;
  getCameraViewState?(): {
    distance: number;
    zoomFactor: number;
    target: [number, number, number];
    observerMode?: boolean;
    fovDeg?: number;
  };
  setOnCameraChange?(cb: (() => void) | null): void;
  setObserverFrame(raRad: number, decRad: number, betaRad: number): void;
  setOnFrameDrag?(cb: FrameDragCallback | null): void;
  setOnFrameSync?(cb: ((raDeg: number, decDeg: number, betaDeg: number) => void) | null): void;
  setViewMode(mode: ViewMode): void;
  setAbEnabled?(enabled: boolean): void;
  setMorphFactor(alpha: number): void;
  setPalette(palette: DisplayPalette): void;
  setAppearance(appearance: RenderAppearance): void;
  setZoomStep?(step: number): void;
  setDisplayCap?(cap: number): void;
  capturePngDataUrl(legend?: {
    title: string;
    minLabel: string;
    maxLabel: string;
  } | null): string | null;
  captureSvgDocument?(
    meta: ExportMetadataHeader,
    legend?: {
      title: string;
      minLabel: string;
      maxLabel: string;
    } | null,
    theme?: SvgTheme,
    omitHeader?: boolean,
  ): string | null;
  render(): void;
  dispose(): void;
}
