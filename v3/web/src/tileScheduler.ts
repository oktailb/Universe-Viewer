/**
 * Camera-driven asynchronous tile scheduler with debounce, bounded HTTP concurrency,
 * out-of-frustum cancellation, OPFS/IndexedDB caching, and LRU memory eviction.
 */

import {
  computeOnlineFiltersHash,
  countCsvDataRows,
  DEFAULT_SLICE_SIZE,
  fetchPreTiledBinaryTile,
  fetchTileCsvWithRetry,
  type OnlineQueryParams,
} from "./onlineCatalogs.js";
import type { CameraFrustumSnapshot } from "./renderer/index.js";
import type { PersistentTileCache } from "./tileCache.js";
import type { ModelSlot } from "./ui/index.js";
import type {
  PlannedTileDto,
  TileRegistryStatsDto,
  WasmSessionClient,
} from "./wasmClient.js";

const DEFAULT_CAMERA_DEBOUNCE_MS = 150;
const DEFAULT_MAX_CONCURRENT_REQUESTS = 3;
const MIN_TILE_Z_SPLIT_SPAN = 1e-4;
const MAX_TILE_Z_SPLIT_DEPTH = 10;

export interface TileSchedulerStatus {
  running: boolean;
  activeOrder: number;
  inflight: number;
  queued: number;
  cacheHits: number;
  cacheMisses: number;
  stats: TileRegistryStatsDto;
}

export interface TileSchedulerDeps {
  session: WasmSessionClient;
  tileCache: PersistentTileCache;
  getCameraFrustum: () => CameraFrustumSnapshot;
  isSixViews: () => boolean;
  getActiveSlot: () => ModelSlot;
  onStatusChange: (status: TileSchedulerStatus) => void;
  onTilesUpdated: (stats: TileRegistryStatsDto) => void;
  onError?: (err: unknown) => void;
}

export function tileKeyCanonicalId(key: PlannedTileDto["key"]): string {
  return `${key.source_id}:${key.filters_hash}:o${key.healpix_order}_p${key.pix_id}:z${key.z_shell_idx}:l${key.lod_tier}`;
}

/**
 * Coordinates Step 2 live camera streaming over cosmology-invariant HEALPix × redshift tiles.
 */
export class CameraTileScheduler {
  private readonly deps: TileSchedulerDeps;
  private running = false;
  private params: OnlineQueryParams | null = null;
  private filtersHash = "";
  private debounceTimer: ReturnType<typeof setTimeout> | null = null;
  private accessTick = 0;
  private cacheHits = 0;
  private cacheMisses = 0;
  private activeOrder = 1;
  private queue: PlannedTileDto[] = [];
  private readonly inflight = new Map<string, AbortController>();
  private readonly partialTileIds = new Set<string>();
  private lastNetworkDoneMs = 0;
  private planning = false;
  private replanPending = false;
  private maxConcurrent = DEFAULT_MAX_CONCURRENT_REQUESTS;
  private debounceMs = DEFAULT_CAMERA_DEBOUNCE_MS;

  constructor(deps: TileSchedulerDeps, options?: { maxConcurrent?: number; debounceMs?: number }) {
    this.deps = deps;
    if (options?.maxConcurrent && options.maxConcurrent >= 1) {
      this.maxConcurrent = Math.min(4, Math.round(options.maxConcurrent));
    }
    if (options?.debounceMs && options.debounceMs >= 0) {
      this.debounceMs = Math.round(options.debounceMs);
    }
  }

  isRunning(): boolean {
    return this.running;
  }

  getStatus(): TileSchedulerStatus {
    return {
      running: this.running,
      activeOrder: this.activeOrder,
      inflight: this.inflight.size,
      queued: this.queue.length,
      cacheHits: this.cacheHits,
      cacheMisses: this.cacheMisses,
      stats: this.deps.session.getCachedTileStats(),
    };
  }

  start(params: OnlineQueryParams): void {
    this.stopRequestsOnly();
    this.partialTileIds.clear();
    this.params = { ...params };
    this.filtersHash = computeOnlineFiltersHash(params);
    this.running = true;
    this.emitStatus();

    // Non-blocking periodic release check for living archives (e.g. SIMBAD) and frozen DRs.
    void this.deps.tileCache
      .verifySourceVersionIfDue(params.source)
      .catch(() => {});
    void this.replanAndPump();
  }

  stop(): void {
    this.running = false;
    this.stopRequestsOnly();
    this.emitStatus();
  }

  notifyCameraMoved(): void {
    if (!this.running) {
      return;
    }
    if (this.debounceTimer !== null) {
      clearTimeout(this.debounceTimer);
    }
    this.debounceTimer = setTimeout(() => {
      this.debounceTimer = null;
      void this.replanAndPump();
    }, this.debounceMs);
  }

  private stopRequestsOnly(): void {
    if (this.debounceTimer !== null) {
      clearTimeout(this.debounceTimer);
      this.debounceTimer = null;
    }
    this.queue = [];
    for (const ctrl of this.inflight.values()) {
      ctrl.abort();
    }
    this.inflight.clear();
  }

  private emitStatus(): void {
    this.deps.onStatusChange(this.getStatus());
  }

  private async replanAndPump(): Promise<void> {
    if (!this.running || !this.params) {
      return;
    }
    if (this.planning) {
      this.replanPending = true;
      return;
    }
    this.planning = true;
    try {
      const cam = this.deps.getCameraFrustum();
      const plan = await this.deps.session.planCameraTiles(
        this.deps.getActiveSlot(),
        this.params.source,
        this.filtersHash,
        {
          target_xyz: cam.target,
          eye_xyz: cam.eye,
          camera_distance_mpc: cam.distance,
          fov_y_rad: cam.fovYRad,
          aspect: cam.aspect,
          filter_z_min: this.params.zMin,
          filter_z_max: this.params.zMax,
          six_views: this.deps.isSixViews(),
        },
      );
      if (!this.running) {
        return;
      }

      this.activeOrder = plan.active_order;
      this.accessTick += 1;
      const keepSet = new Set(plan.keep_tile_ids);

      // Cancel in-flight HTTP requests whose tiles left the keep hysteresis envelope.
      for (const [id, ctrl] of this.inflight.entries()) {
        if (!keepSet.has(id)) {
          ctrl.abort();
          this.inflight.delete(id);
        }
      }

      await this.deps.session.touchTiles(plan.keep_tile_ids, this.accessTick);
      const evictedStats = await this.deps.session.evictTilesLru(plan.keep_tile_ids, 0);
      if (evictedStats.evictions_total > 0) {
        this.deps.onTilesUpdated(evictedStats);
      }

      const nextQueue: PlannedTileDto[] = [];
      for (const planned of plan.load_tiles) {
        const id = tileKeyCanonicalId(planned.key);
        if (this.inflight.has(id)) {
          continue;
        }
        const resident = !this.partialTileIds.has(id) && (await this.deps.session.hasTile(id));
        if (!resident) {
          nextQueue.push(planned);
        }
      }
      this.queue = nextQueue;
      this.emitStatus();
      this.pumpQueue();
    } catch (err) {
      this.deps.onError?.(err);
    } finally {
      this.planning = false;
      if (this.replanPending && this.running) {
        this.replanPending = false;
        void this.replanAndPump();
      }
    }
  }

  private pumpQueue(): void {
    if (!this.running || !this.params) {
      return;
    }
    while (this.inflight.size < this.maxConcurrent && this.queue.length > 0) {
      const next = this.queue.shift()!;
      const id = tileKeyCanonicalId(next.key);
      if (this.inflight.has(id)) {
        continue;
      }
      const ctrl = new AbortController();
      this.inflight.set(id, ctrl);
      this.emitStatus();
      void this.processTile(id, next, ctrl.signal).finally(() => {
        this.inflight.delete(id);
        this.emitStatus();
        if (this.running) {
          this.pumpQueue();
        }
      });
    }
  }

  private async processTile(
    canonicalId: string,
    planned: PlannedTileDto,
    signal: AbortSignal,
  ): Promise<void> {
    if (!this.running || !this.params || signal.aborted) {
      return;
    }
    const paramsSnapshot = this.params;
    try {
      const cached = await this.deps.tileCache.getFreshTile(canonicalId, paramsSnapshot.source);
      if (signal.aborted || !this.running) {
        return;
      }
      if (cached) {
        this.cacheHits += 1;
        this.accessTick += 1;
        const stats = await this.deps.session.upsertCatalogTile(
          planned.key,
          cached.csvText,
          "csv",
          this.accessTick,
          true,
        );
        this.deps.onTilesUpdated(stats);
        this.emitStatus();
        return;
      }

      this.cacheMisses += 1;
      if (paramsSnapshot.hipsBaseUrl) {
        const binBytes = await fetchPreTiledBinaryTile(
          paramsSnapshot.hipsBaseUrl,
          planned.key,
          (paramsSnapshot.timeoutSec ?? 25) * 1000,
          signal,
        );
        if (signal.aborted || !this.running) {
          return;
        }
        if (binBytes && binBytes.byteLength >= 8) {
          this.accessTick += 1;
          const stats = await this.deps.session.upsertCatalogTileBytes(
            planned.key,
            binBytes,
            this.accessTick,
            true,
          );
          this.deps.onTilesUpdated(stats);
          this.emitStatus();
          return;
        }
      }
      const sliceLimit = paramsSnapshot.sliceSize ?? DEFAULT_SLICE_SIZE;
      const subStack: { z_lo: number; z_hi: number; depth: number }[] = [
        {
          z_lo: planned.query_cone.z_lo,
          z_hi: planned.query_cone.z_hi,
          depth: 0,
        },
      ];
      const mergedCsvLines: string[] = [];
      let headerLine = "id,ra_deg,dec_deg,z,mag";
      let seenHeader = false;
      let firstAcceptedChunk = true;

      while (subStack.length > 0) {
        if (signal.aborted || !this.running) {
          return;
        }
        const sub = subStack.pop()!;
        const delayMs = paramsSnapshot.delayMs ?? 0;
        if (delayMs > 0) {
          const elapsed = Date.now() - this.lastNetworkDoneMs;
          if (elapsed < delayMs) {
            await new Promise<void>((resolve, reject) => {
              const t = setTimeout(() => {
                signal.removeEventListener("abort", onAbort);
                resolve();
              }, delayMs - elapsed);
              const onAbort = () => {
                clearTimeout(t);
                reject(new DOMException("Aborted", "AbortError"));
              };
              signal.addEventListener("abort", onAbort, { once: true });
            });
          }
        }
        const csvChunk = await fetchTileCsvWithRetry(
          paramsSnapshot,
          planned.key,
          { ...planned.query_cone, z_lo: sub.z_lo, z_hi: sub.z_hi },
          signal,
        );
        this.lastNetworkDoneMs = Date.now();
        if (signal.aborted || !this.running) {
          return;
        }

        const rowCount = countCsvDataRows(csvChunk);
        // Reject truncated TOP-capped shell responses and recursively bisect redshift bounds
        // so dense sky tiles never draw "eggshell" layers with empty redshift gaps.
        if (
          rowCount >= sliceLimit &&
          sub.depth < MAX_TILE_Z_SPLIT_DEPTH &&
          sub.z_hi - sub.z_lo >= MIN_TILE_Z_SPLIT_SPAN
        ) {
          const zMid = 0.5 * (sub.z_lo + sub.z_hi);
          subStack.push(
            { z_lo: zMid, z_hi: sub.z_hi, depth: sub.depth + 1 },
            { z_lo: sub.z_lo, z_hi: zMid, depth: sub.depth + 1 },
          );
          continue;
        }

        const lines = csvChunk
          .split(/\r?\n/)
          .map((l) => l.trim())
          .filter((l) => l.length > 0 && !l.startsWith("#"));
        if (lines.length > 0) {
          if (!seenHeader) {
            headerLine = lines[0];
            mergedCsvLines.push(headerLine);
            seenHeader = true;
          }
          for (let i = 1; i < lines.length; i += 1) {
            mergedCsvLines.push(lines[i]);
          }
        }

        this.accessTick += 1;
        const stats = firstAcceptedChunk
          ? await this.deps.session.upsertCatalogTile(
              planned.key,
              csvChunk,
              "csv",
              this.accessTick,
              true,
            )
          : await this.deps.session.appendCatalogTileChunk(
              planned.key,
              csvChunk,
              "csv",
              this.accessTick,
              true,
            );
        firstAcceptedChunk = false;
        if (subStack.length > 0) {
          this.partialTileIds.add(canonicalId);
        }
        if (rowCount > 0 || stats.tile_count > 0) {
          this.deps.onTilesUpdated(stats);
        }
        this.emitStatus();
      }

      if (signal.aborted || !this.running) {
        return;
      }
      this.partialTileIds.delete(canonicalId);
      const completeCsv =
        mergedCsvLines.length > 0 ? mergedCsvLines.join("\n") : `${headerLine}\n`;
      await this.deps.tileCache.putTile(
        canonicalId,
        paramsSnapshot.source,
        planned.key.filters_hash,
        completeCsv,
      );
      this.emitStatus();
    } catch (err) {
      if (signal.aborted || (err instanceof DOMException && err.name === "AbortError")) {
        return;
      }
      this.deps.onError?.(err);
    }
  }
}
