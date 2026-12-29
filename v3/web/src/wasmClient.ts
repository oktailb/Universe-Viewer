/**
 * Typed asynchronous client for the `uv-wasm` `UniverseSession`, running inside
 * a dedicated ES Module Web Worker with zero-copy `Transferable` typed arrays
 * and cached lightweight metadata for instant synchronous UI reads.
 */

import type { ReportMetadataDto } from "./reportExport.js";
import type {
  CatalogObjectInfoDto,
  ComparisonReportDto,
  GeodesicMeasurementDto,
  ModelOptionDto,
  ModelSlot,
  ParameterSpecDto,
  SelectionSummaryDto,
  SlotDomainStatusDto,
  TopologyStatusDto,
} from "./ui/index.js";
import type {
  Correlation2DReportDto,
  CorrelationReportDto,
  HrDiagramReportDto,
  RadialHomogeneityReportDto,
  RedshiftHistogramDto,
} from "./ui/diagnosticsWindow.js";
import type { Curve2DDto, OmegaPlaneCurvesDto } from "./ui/omegaPlane.js";
import type {
  SerializedWorkerError,
  WorkerRequestMessage,
  WorkerResponseMessage,
} from "./wasmWorker.js";

export interface RawSelectionHandle {
  meta(): Omit<SelectionSummaryDto, "mask">;
  take_mask(): Uint8Array;
  free(): void;
}

export interface ClosureStateDto {
  parameters: string[];
  target: string | null;
  flat_locked: boolean;
}

export interface WasmSessionHandle {
  list_model_ids(): string[];
  list_models?(): ModelOptionDto[];
  get_slot_model_id(slot: string): string;
  get_slot_geometry(slot: string): string;
  set_slot_model(slot: string, modelId: string): void;
  get_report_metadata(): ReportMetadataDto;
  get_model_parameters(slot: string): ParameterSpecDto[];
  get_model_parameter(slot: string, paramId: string): number;
  set_model_parameter(slot: string, paramId: string, value: number): void;
  get_closure_state(slot: string): ClosureStateDto;
  set_closure_target(slot: string, paramId: string): void;
  set_flat_universe(slot: string, flat: boolean): void;
  load_catalog(raw: string, format: string): number;
  load_diagnostic_catalog(raw: string, format: string): number;
  append_catalog(raw: string, format: string): number;
  append_catalog_dedup(raw: string, format: string): number;
  export_catalog_csv(mask: Uint8Array): string;
  export_catalog_csv_chunk(
    mask: Uint8Array,
    start: number,
    limit: number,
    includeHeader: boolean,
  ): string;
  export_catalog_votable_xml(mask: Uint8Array): string;
  export_catalog_json(mask: Uint8Array): string;
  export_catalog_uvcol_bytes(mask: Uint8Array, compactF32: boolean): Uint8Array;
  export_catalog_arrow_bytes(mask: Uint8Array): Uint8Array;
  load_catalog_bytes(bytes: Uint8Array, format: string): number;
  set_sandbox_model(
    slot: string,
    hubbleExpr: string | undefined,
    distanceExpr: string | undefined,
    h0: number,
  ): void;
  set_sandbox_config_json(slot: string, configJson: string): void;
  get_sandbox_config_json(): string | null | undefined;
  get_sandbox_config_json_for(slot: string): string | undefined;
  export_model_template_json(modelId: string): string;
  get_slot_equation_config_json(slot: string): string;
  object_count(): number;
  compute_positions_f32(slot: string): Float32Array;
  compute_positions_projected_f32(slot: string, projection: string): Float32Array;
  compute_positions_4d_f32(slot: string): Float32Array;
  compute_observer_basis_f32(
    slot: string,
    raRad: number,
    decRad: number,
    betaRad: number,
  ): Float32Array;
  compute_six_projections_f32(
    slot: string,
    raRad: number,
    decRad: number,
    betaRad: number,
  ): Float32Array;
  compute_object_scalars_f32(slot: string, metric: string): Float32Array;
  generate_isotropic_cone_f32(
    slot: string,
    count: number,
    zMin: number,
    zMax: number,
    centerRaRad: number,
    centerDecRad: number,
    halfAngleRad: number,
    seed: bigint,
    sigmaVKmS?: number,
  ): Float32Array;
  generate_isotropic_cone_projected_f32(
    slot: string,
    count: number,
    zMin: number,
    zMax: number,
    centerRaRad: number,
    centerDecRad: number,
    halfAngleRad: number,
    seed: bigint,
    projection: string,
    sigmaVKmS?: number,
  ): Float32Array;
  generate_isotropic_six_projections_f32(
    slot: string,
    count: number,
    zMin: number,
    zMax: number,
    centerRaRad: number,
    centerDecRad: number,
    halfAngleRad: number,
    seed: bigint,
    obsRaRad: number,
    obsDecRad: number,
    obsBetaRad: number,
    sigmaVKmS?: number,
  ): Float32Array;
  compute_distance_curve(slot: string, zMax: number, samples: number): Curve2DDto;
  compute_volume_distortion_curve(zMax: number, samples: number): Curve2DDto;
  compute_lookback_curve(slot: string, zMax: number, samples: number): Curve2DDto;
  compute_spacetime_curve(slot: string, zMax: number, samples: number): Curve2DDto;
  compute_scale_factor_curve(slot: string, aMax: number, samples: number): Curve2DDto;
  compute_integrand_curve(slot: string, aMin: number, aMax: number, samples: number): Curve2DDto;
  set_radial_mode(mode: string): void;
  get_radial_mode(): string;
  set_spatial_mode?(mode: string): void;
  get_spatial_mode?(): string;
  compute_lookback_times_f32(slot: string): Float32Array;
  get_present_age_gyr(slot: string): number | undefined;
  compute_iso_age_curve(
    omMax: number,
    targetAgeGyr: number,
    h0: number,
    samples: number,
  ): Curve2DDto;
  compute_causal_cells(om0: number, ol0: number, zDec: number): number;
  compute_iso_causal_cells_curve(
    omMax: number,
    targetCells: number,
    zDec: number,
    samples: number,
  ): Curve2DDto;
  get_earth_marker(
    slot: string,
    raRad: number,
    decRad: number,
    betaRad: number,
    projection: string,
  ): { xyz: [number, number, number]; proj_xyzt: [number, number, number, number] };
  compute_omega_plane_curves(omMax: number, samples: number): OmegaPlaneCurvesDto;
  get_object_info(index: number): CatalogObjectInfoDto;
  find_object_index?(query: string): number | undefined;
  search_object_ids?(query: string, limit: number): string[];
  get_tile_object_info?(
    slot: string,
    canonicalId: string,
    objIndex: number,
  ): CatalogObjectInfoDto;
  measure_geodesic(
    indexA: number,
    indexB: number,
    includeB: boolean,
  ): GeodesicMeasurementDto;
  compute_redshift_histogram(
    mask: Uint8Array,
    bins: number,
    includeB: boolean,
  ): RedshiftHistogramDto;
  compute_radial_homogeneity(
    mask: Uint8Array,
    bins: number,
    includeB: boolean,
  ): RadialHomogeneityReportDto;
  compute_schmidt_v_vmax(
    mask: Uint8Array,
    bins: number,
    includeB: boolean,
    useFluxLimit: boolean,
    apparentMagLimit: number,
    kCorrAlpha: number,
  ): RadialHomogeneityReportDto;
  compute_correlation_xi(
    mask: Uint8Array,
    bins: number,
    rMaxMpc: number,
    includeB: boolean,
  ): CorrelationReportDto;
  compute_correlation_xi_with_options(
    mask: Uint8Array,
    bins: number,
    rMaxMpc: number,
    includeB: boolean,
    empiricalNz: boolean,
    useExternalRandoms: boolean,
  ): CorrelationReportDto;
  compute_correlation_xi_2d(
    mask: Uint8Array,
    binsPerp: number,
    binsPara: number,
    rMaxMpc: number,
    includeB: boolean,
  ): Correlation2DReportDto;
  compute_correlation_xi_2d_with_options(
    mask: Uint8Array,
    binsPerp: number,
    binsPara: number,
    rMaxMpc: number,
    includeB: boolean,
    empiricalNz: boolean,
    useExternalRandoms: boolean,
  ): Correlation2DReportDto;
  compute_hr_diagram?(mask: Uint8Array, maxPoints: number): HrDiagramReportDto;
  load_random_catalog(raw: string, format: string): number;
  load_random_catalog_bytes(bytes: Uint8Array, format: string): number;
  clear_random_catalog(): void;
  random_catalog_count(): number;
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
  select_hypercube_fast?(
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
  ): RawSelectionHandle;
  release_slot_cache?(slot: string): void;
  compare_ab(): ComparisonReportDto;
  get_slot_domain_status(slot: string): SlotDomainStatusDto;
  get_slot_oob_mask_u8(slot: string): Uint8Array;
  set_topology_config(mode: string, lxMpc: number, lyMpc: number, lzMpc: number): void;
  get_topology_status(slot: string): TopologyStatusDto;
  get_topology_wireframe_3d_f32(slot: string, projection: string): Float32Array;
  get_topology_wireframe_4d_f32(slot: string): Float32Array;
  compute_topology_replicas_3d_f32(
    slot: string,
    projection: string,
    maxTotalPoints: number,
  ): Float32Array;
  compute_topology_replicas_4d_f32(slot: string, maxTotalPoints: number): Float32Array;
  plan_camera_tiles(
    slot: string,
    sourceId: string,
    filtersHash: string,
    requestJson: string,
  ): CameraTilePlanDto;
  upsert_catalog_tile(
    keyJson: string,
    raw: string,
    format: string,
    accessTick: number | bigint,
    clipToTile: boolean,
  ): TileRegistryStatsDto;
  upsert_catalog_tile_bytes(
    keyJson: string,
    bytes: Uint8Array,
    accessTick: number | bigint,
    clipToTile: boolean,
  ): TileRegistryStatsDto;
  append_catalog_tile_chunk(
    keyJson: string,
    raw: string,
    format: string,
    accessTick: number | bigint,
    clipToTile: boolean,
  ): TileRegistryStatsDto;
  touch_tiles(tileIdsJson: string, accessTick: number | bigint): TileRegistryStatsDto;
  evict_tiles_lru(protectedIdsJson: string, maxObjects: number): TileRegistryStatsDto;
  has_tile(canonicalId: string): boolean;
  clear_tile_registry(): TileRegistryStatsDto;
  get_tile_registry_stats(): TileRegistryStatsDto;
  compute_tiled_positions_projected_f32(
    slot: string,
    projection: string,
    maxPoints: number,
  ): Float32Array;
  compute_tiled_positions_4d_f32(slot: string, maxPoints: number): Float32Array;
  compute_tiled_six_projections_f32(
    slot: string,
    raRad: number,
    decRad: number,
    betaRad: number,
    maxPoints: number,
  ): Float32Array;
  compute_tiled_scalars_f32(slot: string, metric: string, maxPoints: number): Float32Array;
  get_tile_gpu_descriptors(): TileGpuDescriptorDto[];
  compute_single_tile_gpu_payload_fast?(
    slot: string,
    canonicalId: string,
    projection: string,
    metric: string,
  ): {
    meta(): TileGpuPayloadDto["meta"];
    take_positions(): Float32Array;
    take_scalars(): Float32Array;
    free(): void;
  };
}

type WasmModule = {
  default: () => Promise<unknown>;
  crate_version: () => string;
  UniverseSession: new () => WasmSessionHandle;
};

export interface FastSelectionOutput {
  summary: Omit<SelectionSummaryDto, "mask">;
  mask: Uint8Array;
}

export interface CatalogTileKeyDto {
  source_id: string;
  filters_hash: string;
  healpix_order: number;
  pix_id: number;
  z_shell_idx: number;
  lod_tier: number;
}

export interface TileSkyConeDegDto {
  ra_deg: number;
  dec_deg: number;
  cone_radius_deg: number;
  z_lo: number;
  z_hi: number;
}

export interface PlannedTileDto {
  key: CatalogTileKeyDto;
  query_cone: TileSkyConeDegDto;
  angular_offset_deg: number;
  priority_score: number;
}

export interface CameraTilePlanDto {
  active_order: number;
  load_center_ra_deg: number;
  load_center_dec_deg: number;
  load_radius_deg: number;
  keep_radius_deg: number;
  load_z_min: number;
  load_z_max: number;
  keep_z_min: number;
  keep_z_max: number;
  load_tiles: PlannedTileDto[];
  keep_tile_ids: string[];
}

export interface TileRegistryStatsDto {
  tiled_mode: boolean;
  tile_count: number;
  resident_objects: number;
  estimated_bytes: number;
  max_resident_objects: number;
  max_gpu_points: number;
  evictions_total: number;
  tile_ids: string[];
}

export interface TileGpuDescriptorDto {
  canonical_id: string;
  revision: number;
  lod_tier: number;
  point_count: number;
}

export interface TileGpuPayloadDto {
  meta: {
    canonical_id: string;
    revision: number;
    lod_tier: number;
    point_count: number;
    bounding_sphere: [number, number, number, number];
  };
  positions: Float32Array;
  scalars: Float32Array;
}

export interface CameraFrustumRequestDto {
  target_xyz: [number, number, number];
  eye_xyz: [number, number, number];
  camera_distance_mpc: number;
  fov_y_rad: number;
  aspect: number;
  filter_z_min: number;
  filter_z_max: number;
  six_views: boolean;
}

function deserializeWorkerError(err: SerializedWorkerError): Error {
  const error = new Error(err.message) as Error & {
    key?: string;
    params?: Record<string, string | number>;
  };
  if (err.key) {
    error.key = err.key;
  }
  if (err.params) {
    error.params = err.params;
  }
  return error;
}

/**
 * Asynchronous RPC wrapper for `UniverseSession` backed by a Web Worker when
 * supported (with transparent direct in-thread fallback otherwise).
 */
export class WasmSessionClient {
  private worker: Worker | null = null;
  private directSession: WasmSessionHandle | null = null;
  private nextId = 1;
  private readonly pending = new Map<
    number,
    { resolve: (value: unknown) => void; reject: (reason?: unknown) => void }
  >();
  private version = "";
  private cachedCount = 0;
  private cachedTileStats: TileRegistryStatsDto = {
    tiled_mode: false,
    tile_count: 0,
    resident_objects: 0,
    estimated_bytes: 0,
    max_resident_objects: 2_000_000,
    max_gpu_points: 2_000_000,
    evictions_total: 0,
    tile_ids: [],
  };
  private cachedModelIds: string[] = [];
  private cachedModels: ModelOptionDto[] = [];
  private readonly cachedSlotModel: Record<ModelSlot, string> = {
    A: "flrw_lcdm",
    B: "tired_light",
  };
  private readonly cachedSlotGeom: Record<ModelSlot, string> = {
    A: "flat",
    B: "flat",
  };
  private readonly cachedSlotH0: Record<ModelSlot, number> = {
    A: 67.66,
    B: 67.66,
  };

  /** Initializes WASM in the background Worker (or direct fallback) and warms snapshot state. */
  async init(): Promise<{ ready: boolean; version: string; usingWorker: boolean }> {
    if (typeof Worker !== "undefined") {
      try {
        const worker = new Worker(new URL("./wasmWorker.ts", import.meta.url), {
          type: "module",
        });
        worker.addEventListener("message", (event: MessageEvent<WorkerResponseMessage>) => {
          const msg = event.data;
          const entry = this.pending.get(msg.id);
          if (!entry) {
            return;
          }
          this.pending.delete(msg.id);
          if (msg.ok) {
            entry.resolve(msg.result);
          } else {
            entry.reject(deserializeWorkerError(msg.error));
          }
        });
        worker.addEventListener("error", (err) => {
          for (const entry of this.pending.values()) {
            entry.reject(new Error(err.message || "error.wasm.worker_failure"));
          }
          this.pending.clear();
        });
        this.worker = worker;
        const res = await this.rpc<{ ready: boolean; version: string }>("__init__", []);
        if (!res.ready) {
          this.dispose();
          return { ready: false, version: "", usingWorker: false };
        }
        this.version = res.version;
        await this.refreshSnapshots();
        return { ready: true, version: res.version, usingWorker: true };
      } catch {
        this.dispose();
      }
    }

    const wasmModules = import.meta.glob<WasmModule>("./wasm/uv_wasm.js");
    const loader = wasmModules["./wasm/uv_wasm.js"];
    if (!loader) {
      return { ready: false, version: "", usingWorker: false };
    }
    const mod = await loader();
    await mod.default();
    this.version = mod.crate_version();
    this.directSession = new mod.UniverseSession();
    await this.refreshSnapshots();
    return { ready: true, version: this.version, usingWorker: false };
  }

  /** Terminates the underlying Worker and rejects any in-flight requests cleanly. */
  dispose(): void {
    if (this.worker) {
      this.worker.terminate();
      this.worker = null;
    }
    this.directSession = null;
    for (const entry of this.pending.values()) {
      entry.reject(new Error("error.wasm.disposed"));
    }
    this.pending.clear();
  }

  isWorkerActive(): boolean {
    return this.worker !== null;
  }

  crateVersion(): string {
    return this.version;
  }

  /** Instantaneous cached catalog size kept synchronized after every load/append. */
  objectCount(): number {
    return this.cachedCount;
  }

  slotModelId(slot: ModelSlot): string {
    return this.cachedSlotModel[slot];
  }

  slotGeometry(slot: ModelSlot): string {
    return this.cachedSlotGeom[slot];
  }

  slotH0(slot: ModelSlot): number {
    return this.cachedSlotH0[slot];
  }

  modelIds(): string[] {
    return this.cachedModelIds;
  }

  models(): ModelOptionDto[] {
    return this.cachedModels;
  }

  async refreshSnapshots(): Promise<void> {
    this.cachedModelIds = await this.rpc<string[]>("list_model_ids", []);
    try {
      this.cachedModels = await this.rpc<ModelOptionDto[]>("list_models", []);
    } catch {
      this.cachedModels = [];
    }
    await Promise.all([this.refreshSlotSnapshot("A"), this.refreshSlotSnapshot("B")]);
    this.cachedCount = await this.rpc<number>("object_count", []);
  }

  async refreshSlotSnapshot(slot: ModelSlot): Promise<void> {
    this.cachedSlotModel[slot] = await this.rpc<string>("get_slot_model_id", [slot]);
    this.cachedSlotGeom[slot] = await this.rpc<string>("get_slot_geometry", [slot]);
    try {
      this.cachedSlotH0[slot] = await this.rpc<number>("get_model_parameter", [slot, "H0"]);
    } catch {
      this.cachedSlotH0[slot] = 67.66;
    }
  }

  private rpc<T>(method: string, args: unknown[], transfer: Transferable[] = []): Promise<T> {
    if (this.worker) {
      return new Promise<T>((resolve, reject) => {
        const id = this.nextId++;
        this.pending.set(id, {
          resolve: resolve as (v: unknown) => void,
          reject,
        });
        const msg: WorkerRequestMessage = { id, method, args };
        this.worker?.postMessage(msg, transfer);
      });
    }
    if (!this.directSession) {
      return Promise.reject(new Error("error.wasm.not_initialized"));
    }
    try {
      if (
        method === "select_hypercube_fast" &&
        typeof this.directSession.select_hypercube_fast === "function"
      ) {
        const handle = this.directSession.select_hypercube_fast(
          ...(args as Parameters<NonNullable<WasmSessionHandle["select_hypercube_fast"]>>),
        );
        try {
          const meta = handle.meta();
          const mask = handle.take_mask();
          return Promise.resolve({ meta, mask } as T);
        } finally {
          handle.free();
        }
      }
      if (
        method === "compute_single_tile_gpu_payload_fast" &&
        typeof this.directSession.compute_single_tile_gpu_payload_fast === "function"
      ) {
        const handle = this.directSession.compute_single_tile_gpu_payload_fast(
          ...(args as Parameters<
            NonNullable<WasmSessionHandle["compute_single_tile_gpu_payload_fast"]>
          >),
        );
        try {
          const meta = handle.meta();
          const positions = handle.take_positions();
          const scalars = handle.take_scalars();
          return Promise.resolve({ meta, positions, scalars } as T);
        } finally {
          handle.free();
        }
      }
      const fn = (this.directSession as unknown as Record<string, (...a: unknown[]) => unknown>)[
        method
      ];
      if (typeof fn !== "function") {
        return Promise.reject(new Error(`error.wasm.unknown_method:${method}`));
      }
      return Promise.resolve(fn.apply(this.directSession, args) as T);
    } catch (err) {
      return Promise.reject(err);
    }
  }

  async setSlotModel(slot: ModelSlot, modelId: string): Promise<void> {
    await this.rpc<void>("set_slot_model", [slot, modelId]);
    await this.refreshSlotSnapshot(slot);
  }

  async setModelParameter(slot: ModelSlot, paramId: string, value: number): Promise<void> {
    await this.rpc<void>("set_model_parameter", [slot, paramId, value]);
    this.cachedSlotGeom[slot] = await this.rpc<string>("get_slot_geometry", [slot]);
    if (paramId === "H0") {
      this.cachedSlotH0[slot] = value;
    }
  }

  async getClosureState(slot: ModelSlot): Promise<ClosureStateDto> {
    return this.rpc<ClosureStateDto>("get_closure_state", [slot]);
  }

  async setClosureTarget(slot: ModelSlot, paramId: string): Promise<void> {
    await this.rpc<void>("set_closure_target", [slot, paramId]);
  }

  async setFlatUniverse(slot: ModelSlot, flat: boolean): Promise<void> {
    await this.rpc<void>("set_flat_universe", [slot, flat]);
    this.cachedSlotGeom[slot] = await this.rpc<string>("get_slot_geometry", [slot]);
  }

  getModelParameters(slot: ModelSlot): Promise<ParameterSpecDto[]> {
    return this.rpc("get_model_parameters", [slot]);
  }

  getModelParameter(slot: ModelSlot, paramId: string): Promise<number> {
    return this.rpc("get_model_parameter", [slot, paramId]);
  }

  async setSandboxConfigJson(slot: ModelSlot, json: string): Promise<void> {
    await this.rpc<void>("set_sandbox_config_json", [slot, json]);
    await this.refreshSnapshots();
  }

  getSandboxConfigJsonFor(slot: ModelSlot): Promise<string | undefined> {
    return this.rpc("get_sandbox_config_json_for", [slot]);
  }

  exportModelTemplateJson(modelId: string): Promise<string> {
    return this.rpc("export_model_template_json", [modelId]);
  }

  getSlotEquationConfigJson(slot: ModelSlot): Promise<string> {
    return this.rpc("get_slot_equation_config_json", [slot]);
  }

  async loadCatalog(raw: string, format: string): Promise<number> {
    const count = await this.rpc<number>("load_catalog", [raw, format]);
    this.cachedCount = count;
    this.cachedTileStats = {
      ...this.cachedTileStats,
      tiled_mode: false,
      tile_count: 0,
      resident_objects: 0,
      estimated_bytes: 0,
      tile_ids: [],
    };
    return count;
  }

  /** Loads an independent all-sky stratified diagnostic catalog without clearing camera tiles. */
  async loadDiagnosticCatalog(raw: string, format: string): Promise<number> {
    const count = await this.rpc<number>("load_diagnostic_catalog", [raw, format]);
    this.cachedCount = count;
    return count;
  }

  async appendCatalog(raw: string, format: string): Promise<number> {
    const count = await this.rpc<number>("append_catalog", [raw, format]);
    this.cachedCount = count;
    return count;
  }

  async appendCatalogDedup(raw: string, format: string): Promise<number> {
    const count = await this.rpc<number>("append_catalog_dedup", [raw, format]);
    this.cachedCount = count;
    return count;
  }

  /** Transfers `bytes.buffer` zero-copy to the Worker when `transferBuffer` is `true`. */
  async loadCatalogBytes(
    bytes: Uint8Array,
    format: string,
    transferBuffer = true,
  ): Promise<number> {
    const transfer =
      transferBuffer && bytes.buffer instanceof ArrayBuffer && bytes.byteOffset === 0
        ? [bytes.buffer]
        : [];
    const count = await this.rpc<number>("load_catalog_bytes", [bytes, format], transfer);
    this.cachedCount = count;
    this.cachedTileStats = {
      ...this.cachedTileStats,
      tiled_mode: false,
      tile_count: 0,
      resident_objects: 0,
      estimated_bytes: 0,
      tile_ids: [],
    };
    return count;
  }

  exportCatalogCsv(mask: Uint8Array): Promise<string> {
    return this.rpc("export_catalog_csv", [mask]);
  }

  exportCatalogCsvChunk(
    mask: Uint8Array,
    start: number,
    limit: number,
    includeHeader: boolean,
  ): Promise<string> {
    return this.rpc("export_catalog_csv_chunk", [mask, start, limit, includeHeader]);
  }

  exportCatalogVotableXml(mask: Uint8Array): Promise<string> {
    return this.rpc("export_catalog_votable_xml", [mask]);
  }

  exportCatalogJson(mask: Uint8Array): Promise<string> {
    return this.rpc("export_catalog_json", [mask]);
  }

  computePositionsProjectedF32(slot: ModelSlot, projection: string): Promise<Float32Array> {
    return this.rpc("compute_positions_projected_f32", [slot, projection]);
  }

  computePositions4dF32(slot: ModelSlot): Promise<Float32Array> {
    return this.rpc("compute_positions_4d_f32", [slot]);
  }

  computeObserverBasisF32(
    slot: ModelSlot,
    raRad: number,
    decRad: number,
    betaRad: number,
  ): Promise<Float32Array> {
    return this.rpc("compute_observer_basis_f32", [slot, raRad, decRad, betaRad]);
  }

  computeObjectScalarsF32(slot: ModelSlot, metric: string): Promise<Float32Array> {
    return this.rpc("compute_object_scalars_f32", [slot, metric]);
  }

  computeLookbackTimesF32(slot: ModelSlot): Promise<Float32Array> {
    return this.rpc("compute_lookback_times_f32", [slot]);
  }

  getPresentAgeGyr(slot: ModelSlot): Promise<number | undefined> {
    return this.rpc("get_present_age_gyr", [slot]);
  }

  generateIsotropicConeProjectedF32(
    slot: ModelSlot,
    count: number,
    zMin: number,
    zMax: number,
    centerRaRad: number,
    centerDecRad: number,
    halfAngleRad: number,
    seed: bigint,
    projection: string,
    sigmaVKmS: number,
  ): Promise<Float32Array> {
    return this.rpc("generate_isotropic_cone_projected_f32", [
      slot,
      count,
      zMin,
      zMax,
      centerRaRad,
      centerDecRad,
      halfAngleRad,
      seed,
      projection,
      sigmaVKmS,
    ]);
  }

  generateIsotropicSixProjectionsF32(
    slot: ModelSlot,
    count: number,
    zMin: number,
    zMax: number,
    centerRaRad: number,
    centerDecRad: number,
    halfAngleRad: number,
    seed: bigint,
    obsRaRad: number,
    obsDecRad: number,
    obsBetaRad: number,
    sigmaVKmS: number,
  ): Promise<Float32Array> {
    return this.rpc("generate_isotropic_six_projections_f32", [
      slot,
      count,
      zMin,
      zMax,
      centerRaRad,
      centerDecRad,
      halfAngleRad,
      seed,
      obsRaRad,
      obsDecRad,
      obsBetaRad,
      sigmaVKmS,
    ]);
  }

  getSlotDomainStatus(slot: ModelSlot): Promise<SlotDomainStatusDto> {
    return this.rpc("get_slot_domain_status", [slot]);
  }

  getSlotOobMaskU8(slot: ModelSlot): Promise<Uint8Array> {
    return this.rpc("get_slot_oob_mask_u8", [slot]);
  }

  getEarthMarker(
    slot: ModelSlot,
    raRad: number,
    decRad: number,
    betaRad: number,
    projection: string,
  ): Promise<{ xyz: [number, number, number]; proj_xyzt: [number, number, number, number] }> {
    return this.rpc("get_earth_marker", [slot, raRad, decRad, betaRad, projection]);
  }

  getObjectInfo(index: number): Promise<CatalogObjectInfoDto> {
    return this.rpc("get_object_info", [index]);
  }

  async findObjectIndex(query: string): Promise<number | null> {
    const res = await this.rpc<number | null | undefined>("find_object_index", [query]);
    return typeof res === "number" && Number.isFinite(res) ? res : null;
  }

  async searchObjectIds(query: string, limit = 8): Promise<string[]> {
    const res = await this.rpc<string[]>("search_object_ids", [query, limit]);
    return Array.isArray(res) ? res : [];
  }

  getTileObjectInfo(
    slot: ModelSlot,
    canonicalId: string,
    objIndex: number,
  ): Promise<CatalogObjectInfoDto> {
    return this.rpc("get_tile_object_info", [slot, canonicalId, objIndex]);
  }

  measureGeodesic(
    indexA: number,
    indexB: number,
    includeB: boolean,
  ): Promise<GeodesicMeasurementDto> {
    return this.rpc("measure_geodesic", [indexA, indexB, includeB]);
  }

  async selectHypercubeFast(
    slot: ModelSlot,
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
  ): Promise<FastSelectionOutput> {
    const res = await this.rpc<{ meta: Omit<SelectionSummaryDto, "mask">; mask: Uint8Array }>(
      "select_hypercube_fast",
      [slot, raRad, decRad, betaRad, minX, minY, minZ, minT, maxX, maxY, maxZ, maxT],
    );
    return { summary: res.meta, mask: res.mask };
  }

  releaseSlotCache(slot: ModelSlot): Promise<void> {
    return this.rpc("release_slot_cache", [slot]);
  }

  setRadialMode(mode: string): Promise<void> {
    return this.rpc("set_radial_mode", [mode]);
  }

  getSpatialMode(): Promise<"cosmology" | "galactic_pc"> {
    return this.rpc("get_spatial_mode", []);
  }

  setSpatialMode(mode: "cosmology" | "galactic_pc"): Promise<void> {
    return this.rpc("set_spatial_mode", [mode]);
  }

  setTopologyConfig(mode: string, lxMpc: number, lyMpc: number, lzMpc: number): Promise<void> {
    return this.rpc("set_topology_config", [mode, lxMpc, lyMpc, lzMpc]);
  }

  getTopologyStatus(slot: ModelSlot): Promise<TopologyStatusDto> {
    return this.rpc("get_topology_status", [slot]);
  }

  getTopologyWireframe3dF32(slot: ModelSlot, projection: string): Promise<Float32Array> {
    return this.rpc("get_topology_wireframe_3d_f32", [slot, projection]);
  }

  getTopologyWireframe4dF32(slot: ModelSlot): Promise<Float32Array> {
    return this.rpc("get_topology_wireframe_4d_f32", [slot]);
  }

  computeTopologyReplicas3dF32(
    slot: ModelSlot,
    projection: string,
    maxTotalPoints: number,
  ): Promise<Float32Array> {
    return this.rpc("compute_topology_replicas_3d_f32", [slot, projection, maxTotalPoints]);
  }

  computeTopologyReplicas4dF32(slot: ModelSlot, maxTotalPoints: number): Promise<Float32Array> {
    return this.rpc("compute_topology_replicas_4d_f32", [slot, maxTotalPoints]);
  }

  compareAb(): Promise<ComparisonReportDto> {
    return this.rpc("compare_ab", []);
  }

  getReportMetadata(): Promise<ReportMetadataDto> {
    return this.rpc("get_report_metadata", []);
  }

  computeOmegaPlaneCurves(omMax: number, samples: number): Promise<OmegaPlaneCurvesDto> {
    return this.rpc("compute_omega_plane_curves", [omMax, samples]);
  }

  computeCausalCells(om0: number, ol0: number, zDec: number): Promise<number> {
    return this.rpc("compute_causal_cells", [om0, ol0, zDec]);
  }

  computeIsoAgeCurve(
    omMax: number,
    targetAgeGyr: number,
    h0: number,
    samples: number,
  ): Promise<Curve2DDto> {
    return this.rpc("compute_iso_age_curve", [omMax, targetAgeGyr, h0, samples]);
  }

  computeIsoCausalCellsCurve(
    omMax: number,
    targetCells: number,
    zDec: number,
    samples: number,
  ): Promise<Curve2DDto> {
    return this.rpc("compute_iso_causal_cells_curve", [omMax, targetCells, zDec, samples]);
  }

  computeDistanceCurve(slot: ModelSlot, zMax: number, samples: number): Promise<Curve2DDto> {
    return this.rpc("compute_distance_curve", [slot, zMax, samples]);
  }

  computeLookbackCurve(slot: ModelSlot, zMax: number, samples: number): Promise<Curve2DDto> {
    return this.rpc("compute_lookback_curve", [slot, zMax, samples]);
  }

  computeSpacetimeCurve(slot: ModelSlot, zMax: number, samples: number): Promise<Curve2DDto> {
    return this.rpc("compute_spacetime_curve", [slot, zMax, samples]);
  }

  computeScaleFactorCurve(slot: ModelSlot, aMax: number, samples: number): Promise<Curve2DDto> {
    return this.rpc("compute_scale_factor_curve", [slot, aMax, samples]);
  }

  computeIntegrandCurve(
    slot: ModelSlot,
    aMin: number,
    aMax: number,
    samples: number,
  ): Promise<Curve2DDto> {
    return this.rpc("compute_integrand_curve", [slot, aMin, aMax, samples]);
  }

  computeVolumeDistortionCurve(zMax: number, samples: number): Promise<Curve2DDto> {
    return this.rpc("compute_volume_distortion_curve", [zMax, samples]);
  }

  computeRedshiftHistogram(
    mask: Uint8Array,
    bins: number,
    includeB: boolean,
  ): Promise<RedshiftHistogramDto> {
    return this.rpc("compute_redshift_histogram", [mask, bins, includeB]);
  }

  computeRadialHomogeneity(
    mask: Uint8Array,
    bins: number,
    includeB: boolean,
  ): Promise<RadialHomogeneityReportDto> {
    return this.rpc("compute_radial_homogeneity", [mask, bins, includeB]);
  }

  computeSchmidtVVmax(
    mask: Uint8Array,
    bins: number,
    includeB: boolean,
    useFluxLimit: boolean,
    apparentMagLimit: number,
    kCorrAlpha: number,
  ): Promise<RadialHomogeneityReportDto> {
    return this.rpc("compute_schmidt_v_vmax", [
      mask,
      bins,
      includeB,
      useFluxLimit,
      apparentMagLimit,
      kCorrAlpha,
    ]);
  }

  async loadRandomCatalogBytes(
    bytes: Uint8Array,
    format: string,
    transferBuffer = true,
  ): Promise<number> {
    const transfer =
      transferBuffer && bytes.buffer instanceof ArrayBuffer && bytes.byteOffset === 0
        ? [bytes.buffer]
        : [];
    return this.rpc<number>("load_random_catalog_bytes", [bytes, format], transfer);
  }

  clearRandomCatalog(): Promise<void> {
    return this.rpc<void>("clear_random_catalog", []);
  }

  randomCatalogCount(): Promise<number> {
    return this.rpc<number>("random_catalog_count", []);
  }

  computeCorrelationXi(
    mask: Uint8Array,
    bins: number,
    rMaxMpc: number,
    includeB: boolean,
    empiricalNz = false,
    useExternalRandoms = false,
  ): Promise<CorrelationReportDto> {
    if (empiricalNz || useExternalRandoms) {
      return this.rpc("compute_correlation_xi_with_options", [
        mask,
        bins,
        rMaxMpc,
        includeB,
        empiricalNz,
        useExternalRandoms,
      ]);
    }
    return this.rpc("compute_correlation_xi", [mask, bins, rMaxMpc, includeB]);
  }

  computeCorrelationXi2d(
    mask: Uint8Array,
    binsPerp: number,
    binsPara: number,
    rMaxMpc: number,
    includeB: boolean,
    empiricalNz = false,
    useExternalRandoms = false,
  ): Promise<Correlation2DReportDto> {
    if (empiricalNz || useExternalRandoms) {
      return this.rpc("compute_correlation_xi_2d_with_options", [
        mask,
        binsPerp,
        binsPara,
        rMaxMpc,
        includeB,
        empiricalNz,
        useExternalRandoms,
      ]);
    }
    return this.rpc("compute_correlation_xi_2d", [mask, binsPerp, binsPara, rMaxMpc, includeB]);
  }

  computeHrDiagram(mask: Uint8Array, maxPoints = 12_000): Promise<HrDiagramReportDto> {
    return this.rpc("compute_hr_diagram", [mask, maxPoints]);
  }

  /** Synchronously returns the latest cached tile registry snapshot. */
  getCachedTileStats(): TileRegistryStatsDto {
    return this.cachedTileStats;
  }

  /** Returns `true` while camera-driven tiled mode holds active resident tiles. */
  isTiledMode(): boolean {
    return this.cachedTileStats.tiled_mode;
  }

  async planCameraTiles(
    slot: ModelSlot,
    sourceId: string,
    filtersHash: string,
    request: CameraFrustumRequestDto,
  ): Promise<CameraTilePlanDto> {
    return this.rpc("plan_camera_tiles", [
      slot,
      sourceId,
      filtersHash,
      JSON.stringify(request),
    ]);
  }

  exportCatalogArrowBytes(mask: Uint8Array): Promise<Uint8Array> {
    return this.rpc("export_catalog_arrow_bytes", [mask]);
  }

  exportCatalogUvcolBytes(mask: Uint8Array, compactF32 = false): Promise<Uint8Array> {
    return this.rpc("export_catalog_uvcol_bytes", [mask, compactF32]);
  }

  async upsertCatalogTileBytes(
    key: CatalogTileKeyDto,
    bytes: Uint8Array,
    accessTick: number,
    clipToTile = true,
    transferBuffer = true,
  ): Promise<TileRegistryStatsDto> {
    const transfer =
      transferBuffer && bytes.buffer instanceof ArrayBuffer && bytes.byteOffset === 0
        ? [bytes.buffer]
        : [];
    const stats = await this.rpc<TileRegistryStatsDto>(
      "upsert_catalog_tile_bytes",
      [JSON.stringify(key), bytes, BigInt(Math.max(0, Math.trunc(accessTick))), clipToTile],
      transfer,
    );
    this.cachedTileStats = stats;
    return stats;
  }

  async upsertCatalogTile(
    key: CatalogTileKeyDto,
    raw: string,
    format: string,
    accessTick: number,
    clipToTile = true,
  ): Promise<TileRegistryStatsDto> {
    const stats = await this.rpc<TileRegistryStatsDto>("upsert_catalog_tile", [
      JSON.stringify(key),
      raw,
      format,
      BigInt(Math.max(0, Math.trunc(accessTick))),
      clipToTile,
    ]);
    this.cachedTileStats = stats;
    return stats;
  }

  async appendCatalogTileChunk(
    key: CatalogTileKeyDto,
    raw: string,
    format: string,
    accessTick: number,
    clipToTile = true,
  ): Promise<TileRegistryStatsDto> {
    const stats = await this.rpc<TileRegistryStatsDto>("append_catalog_tile_chunk", [
      JSON.stringify(key),
      raw,
      format,
      BigInt(Math.max(0, Math.trunc(accessTick))),
      clipToTile,
    ]);
    this.cachedTileStats = stats;
    return stats;
  }

  async touchTiles(tileIds: readonly string[], accessTick: number): Promise<TileRegistryStatsDto> {
    const stats = await this.rpc<TileRegistryStatsDto>("touch_tiles", [
      JSON.stringify(tileIds),
      BigInt(Math.max(0, Math.trunc(accessTick))),
    ]);
    this.cachedTileStats = stats;
    return stats;
  }

  async evictTilesLru(
    protectedIds: readonly string[],
    maxObjects = 0,
  ): Promise<TileRegistryStatsDto> {
    const stats = await this.rpc<TileRegistryStatsDto>("evict_tiles_lru", [
      JSON.stringify(protectedIds),
      maxObjects,
    ]);
    this.cachedTileStats = stats;
    return stats;
  }

  hasTile(canonicalId: string): Promise<boolean> {
    return this.rpc<boolean>("has_tile", [canonicalId]);
  }

  async clearTileRegistry(): Promise<TileRegistryStatsDto> {
    const stats = await this.rpc<TileRegistryStatsDto>("clear_tile_registry", []);
    this.cachedTileStats = stats;
    return stats;
  }

  async getTileRegistryStats(): Promise<TileRegistryStatsDto> {
    const stats = await this.rpc<TileRegistryStatsDto>("get_tile_registry_stats", []);
    this.cachedTileStats = stats;
    return stats;
  }

  computeTiledPositionsProjected(
    slot: ModelSlot,
    projection: string,
    maxPoints = 0,
  ): Promise<Float32Array> {
    return this.rpc("compute_tiled_positions_projected_f32", [slot, projection, maxPoints]);
  }

  computeTiledPositions4d(slot: ModelSlot, maxPoints = 0): Promise<Float32Array> {
    return this.rpc("compute_tiled_positions_4d_f32", [slot, maxPoints]);
  }

  computeTiledSixProjections(
    slot: ModelSlot,
    raRad: number,
    decRad: number,
    betaRad: number,
    maxPoints = 0,
  ): Promise<Float32Array> {
    return this.rpc("compute_tiled_six_projections_f32", [
      slot,
      raRad,
      decRad,
      betaRad,
      maxPoints,
    ]);
  }

  computeTiledScalars(slot: ModelSlot, metric: string, maxPoints = 0): Promise<Float32Array> {
    return this.rpc("compute_tiled_scalars_f32", [slot, metric, maxPoints]);
  }

  getTileGpuDescriptors(): Promise<TileGpuDescriptorDto[]> {
    return this.rpc("get_tile_gpu_descriptors", []);
  }

  computeSingleTileGpuPayload(
    slot: ModelSlot,
    canonicalId: string,
    projection: string,
    metric: string,
  ): Promise<TileGpuPayloadDto> {
    return this.rpc("compute_single_tile_gpu_payload_fast", [
      slot,
      canonicalId,
      projection,
      metric,
    ]);
  }
}
