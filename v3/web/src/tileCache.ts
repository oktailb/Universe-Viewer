/**
 * Persistent binary tile cache (`OPFS` primary with `IndexedDB` fallback), per-source TTL
 * dating policy, and non-blocking upstream release/version verification.
 */

import type { OnlineSourceId } from "./onlineCatalogs.js";

export interface SourceFreshnessPolicy {
  releaseTag: string;
  ttlMs: number;
  versionCheckIntervalMs: number;
  isFrozenRelease: boolean;
}

export interface TileCacheMeta {
  canonicalId: string;
  sourceId: string;
  filtersHash: string;
  releaseTag: string;
  fetchedAtMs: number;
  ttlMs: number;
  compressed: boolean;
  byteLength: number;
}

export interface CachedTilePayload {
  meta: TileCacheMeta;
  csvText: string;
}

export interface SourceVersionCheckResult {
  sourceId: OnlineSourceId;
  checkedAtMs: number;
  signature: string;
  changed: boolean;
  invalidatedTiles: number;
}

const HOUR_MS = 3_600_000;
const DAY_MS = 24 * HOUR_MS;
const LONG_TTL_MS = 30 * DAY_MS;
const MEDIUM_TTL_MS = 7 * DAY_MS;
const SHORT_TTL_MS = 6 * HOUR_MS;

const OPFS_DIR_NAME = "uv_v3_tiles";
const IDB_NAME = "uv_v3_tile_cache";
const IDB_VERSION = 1;
const IDB_TILE_STORE = "tiles";
const IDB_SOURCE_STORE = "sources";
const VERSION_CHECK_TIMEOUT_MS = 6000;

/**
 * Per-source cache dating and upstream refresh policies.
 * Frozen Data Releases (SDSS DR17, DESI DR1, Gaia DR3, 2MRS, 6dFGS, 2dFGRS, Milliquas)
 * retain long TTLs, whereas living databases (SIMBAD) trigger frequent lightweight checks.
 */
export const SOURCE_FRESHNESS_POLICIES: Readonly<Record<OnlineSourceId, SourceFreshnessPolicy>> = {
  sdss_qso: { releaseTag: "SDSS-DR17", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  sdss_galaxy: { releaseTag: "SDSS-DR17", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  milliquas_qso: { releaseTag: "Milliquas-v8", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  glade_plus: { releaseTag: "GLADE+-v2.4", ttlMs: MEDIUM_TTL_MS, versionCheckIntervalMs: DAY_MS, isFrozenRelease: false },
  twomrs_galaxy: { releaseTag: "2MRS-v2.4", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  sixdfgs_galaxy: { releaseTag: "6dFGS-DR3", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  twodfgrs_galaxy: { releaseTag: "2dFGRS-final", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  desi_dr1_galaxy: { releaseTag: "DESI-DR1", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  desi_dr1_qso: { releaseTag: "DESI-DR1", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  simbad_extragal: { releaseTag: "SIMBAD-live", ttlMs: SHORT_TTL_MS, versionCheckIntervalMs: 2 * HOUR_MS, isFrozenRelease: false },
  gaia_qso: { releaseTag: "Gaia-DR3", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  hipparcos_stars: { releaseTag: "Hipparcos-1997", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  gaia_dr3_stars: { releaseTag: "Gaia-DR3", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
  globular_clusters: { releaseTag: "Harris-2010", ttlMs: LONG_TTL_MS, versionCheckIntervalMs: 7 * DAY_MS, isFrozenRelease: true },
};

export function getSourceFreshnessPolicy(sourceId: string): SourceFreshnessPolicy {
  return (
    (SOURCE_FRESHNESS_POLICIES as Record<string, SourceFreshnessPolicy>)[sourceId] ?? {
      releaseTag: "custom",
      ttlMs: MEDIUM_TTL_MS,
      versionCheckIntervalMs: DAY_MS,
      isFrozenRelease: false,
    }
  );
}

function encodeSafeFileStem(canonicalId: string): string {
  return canonicalId.replace(/[^a-zA-Z0-9_-]/g, "_");
}

async function compressText(text: string): Promise<{ bytes: Uint8Array; compressed: boolean }> {
  const raw = new TextEncoder().encode(text);
  if (typeof CompressionStream === "function" && typeof Response === "function") {
    try {
      const stream = new Blob([raw]).stream().pipeThrough(new CompressionStream("gzip"));
      const gz = new Uint8Array(await new Response(stream).arrayBuffer());
      return { bytes: gz, compressed: true };
    } catch {
      // Fallback to uncompressed UTF-8 bytes if stream compression fails.
    }
  }
  return { bytes: raw, compressed: false };
}

async function decompressText(bytes: Uint8Array, compressed: boolean): Promise<string> {
  if (compressed && typeof DecompressionStream === "function" && typeof Response === "function") {
    const copy = new Uint8Array(bytes.byteLength);
    copy.set(bytes);
    const stream = new Blob([copy]).stream().pipeThrough(new DecompressionStream("gzip"));
    const buf = await new Response(stream).arrayBuffer();
    return new TextDecoder().decode(buf);
  }
  return new TextDecoder().decode(bytes);
}

async function getOpfsDir(): Promise<FileSystemDirectoryHandle | null> {
  try {
    const storage = typeof navigator !== "undefined" ? navigator.storage : undefined;
    if (!storage || typeof storage.getDirectory !== "function") {
      return null;
    }
    const root = await storage.getDirectory();
    return await root.getDirectoryHandle(OPFS_DIR_NAME, { create: true });
  } catch {
    return null;
  }
}

function openTileDb(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") {
    return Promise.resolve(null);
  }
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(IDB_NAME, IDB_VERSION);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(IDB_TILE_STORE)) {
        db.createObjectStore(IDB_TILE_STORE, { keyPath: "canonicalId" });
      }
      if (!db.objectStoreNames.contains(IDB_SOURCE_STORE)) {
        db.createObjectStore(IDB_SOURCE_STORE, { keyPath: "sourceId" });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error ?? new Error("tileCache IDB open failed"));
  });
}

interface StoredTileRecord extends TileCacheMeta {
  bytes: Uint8Array;
}

interface StoredSourceRecord {
  sourceId: string;
  signature: string;
  checkedAtMs: number;
}

/**
 * Dual-backend (`OPFS` + `IndexedDB`) persistent tile cache supporting expiration checks,
 * per-source selective invalidation, and non-blocking upstream release probes.
 */
export class PersistentTileCache {
  private readonly memoryFallback = new Map<string, StoredTileRecord>();
  private readonly sourceFallback = new Map<string, StoredSourceRecord>();

  /** Writes one compressed tile payload + freshness metadata to OPFS or IndexedDB. */
  async putTile(
    canonicalId: string,
    sourceId: string,
    filtersHash: string,
    csvText: string,
    nowMs = Date.now(),
  ): Promise<TileCacheMeta> {
    const policy = getSourceFreshnessPolicy(sourceId);
    const { bytes, compressed } = await compressText(csvText);
    const meta: TileCacheMeta = {
      canonicalId,
      sourceId,
      filtersHash,
      releaseTag: policy.releaseTag,
      fetchedAtMs: nowMs,
      ttlMs: policy.ttlMs,
      compressed,
      byteLength: bytes.byteLength,
    };
    const record: StoredTileRecord = { ...meta, bytes };

    const opfs = await getOpfsDir();
    if (opfs) {
      try {
        const stem = encodeSafeFileStem(canonicalId);
        const dataHandle = await opfs.getFileHandle(`${stem}.bin`, { create: true });
        const dataWritable = await dataHandle.createWritable();
        await dataWritable.write(bytes as unknown as BufferSource);
        await dataWritable.close();

        const metaHandle = await opfs.getFileHandle(`${stem}.meta.json`, { create: true });
        const metaWritable = await metaHandle.createWritable();
        await metaWritable.write(JSON.stringify(meta));
        await metaWritable.close();
        return meta;
      } catch {
        // Fall through to IndexedDB if OPFS quota/locks fail.
      }
    }

    const db = await openTileDb();
    if (db) {
      await new Promise<void>((resolve, reject) => {
        const tx = db.transaction(IDB_TILE_STORE, "readwrite");
        tx.objectStore(IDB_TILE_STORE).put(record);
        tx.oncomplete = () => {
          db.close();
          resolve();
        };
        tx.onerror = () => {
          db.close();
          reject(tx.error ?? new Error("tileCache put failed"));
        };
      });
      return meta;
    }

    this.memoryFallback.set(canonicalId, record);
    return meta;
  }

  /** Reads a cached tile if present, not expired (`ttlMs`), and matching active `releaseTag`. */
  async getFreshTile(
    canonicalId: string,
    sourceId: string,
    nowMs = Date.now(),
  ): Promise<CachedTilePayload | null> {
    const policy = getSourceFreshnessPolicy(sourceId);
    let record: StoredTileRecord | null = null;

    const opfs = await getOpfsDir();
    if (opfs) {
      try {
        const stem = encodeSafeFileStem(canonicalId);
        const metaHandle = await opfs.getFileHandle(`${stem}.meta.json`);
        const metaFile = await metaHandle.getFile();
        const meta = JSON.parse(await metaFile.text()) as TileCacheMeta;
        const dataHandle = await opfs.getFileHandle(`${stem}.bin`);
        const dataFile = await dataHandle.getFile();
        const bytes = new Uint8Array(await dataFile.arrayBuffer());
        record = { ...meta, bytes };
      } catch {
        record = null;
      }
    }

    if (!record) {
      const db = await openTileDb();
      if (db) {
        record = await new Promise<StoredTileRecord | null>((resolve, reject) => {
          const tx = db.transaction(IDB_TILE_STORE, "readonly");
          const req = tx.objectStore(IDB_TILE_STORE).get(canonicalId);
          req.onsuccess = () => {
            db.close();
            resolve((req.result as StoredTileRecord | undefined) ?? null);
          };
          req.onerror = () => {
            db.close();
            reject(req.error ?? new Error("tileCache get failed"));
          };
        });
      }
    }

    if (!record) {
      record = this.memoryFallback.get(canonicalId) ?? null;
    }
    if (!record) {
      return null;
    }
    const expired = nowMs - record.fetchedAtMs > record.ttlMs;
    const tagMismatch = record.releaseTag !== policy.releaseTag;
    if (expired || tagMismatch) {
      await this.deleteTile(canonicalId);
      return null;
    }
    const csvText = await decompressText(record.bytes, record.compressed);
    const { bytes: _bytes, ...meta } = record;
    return { meta, csvText };
  }

  /** Removes a single tile from persistent cache backends. */
  async deleteTile(canonicalId: string): Promise<void> {
    this.memoryFallback.delete(canonicalId);
    const opfs = await getOpfsDir();
    if (opfs) {
      const stem = encodeSafeFileStem(canonicalId);
      await opfs.removeEntry(`${stem}.bin`).catch(() => {});
      await opfs.removeEntry(`${stem}.meta.json`).catch(() => {});
    }
    const db = await openTileDb();
    if (db) {
      await new Promise<void>((resolve) => {
        const tx = db.transaction(IDB_TILE_STORE, "readwrite");
        tx.objectStore(IDB_TILE_STORE).delete(canonicalId);
        tx.oncomplete = () => {
          db.close();
          resolve();
        };
        tx.onerror = () => {
          db.close();
          resolve();
        };
      });
    }
  }

  /** Invalidates all cached tiles belonging to `sourceId`, returning the number of deleted tiles. */
  async invalidateSource(sourceId: string): Promise<number> {
    let removed = 0;
    for (const [id, rec] of this.memoryFallback.entries()) {
      if (rec.sourceId === sourceId) {
        this.memoryFallback.delete(id);
        removed += 1;
      }
    }

    const opfs = await getOpfsDir();
    if (opfs) {
      try {
        const dirWithEntries = opfs as FileSystemDirectoryHandle & {
          entries?: () => AsyncIterableIterator<[string, FileSystemHandle]>;
        };
        if (typeof dirWithEntries.entries === "function") {
          const toDelete: string[] = [];
          for await (const [name, handle] of dirWithEntries.entries()) {
            if (handle.kind === "file" && name.endsWith(".meta.json")) {
              const file = await (handle as FileSystemFileHandle).getFile();
              const meta = JSON.parse(await file.text()) as Partial<TileCacheMeta>;
              if (meta.sourceId === sourceId) {
                const stem = name.slice(0, -".meta.json".length);
                toDelete.push(`${stem}.meta.json`, `${stem}.bin`);
                removed += 1;
              }
            }
          }
          for (const filename of toDelete) {
            await opfs.removeEntry(filename).catch(() => {});
          }
        }
      } catch {
        // Ignore OPFS iteration errors cleanly.
      }
    }

    const db = await openTileDb();
    if (db) {
      removed += await new Promise<number>((resolve) => {
        let count = 0;
        const tx = db.transaction(IDB_TILE_STORE, "readwrite");
        const store = tx.objectStore(IDB_TILE_STORE);
        const cursorReq = store.openCursor();
        cursorReq.onsuccess = () => {
          const cursor = cursorReq.result;
          if (!cursor) {
            return;
          }
          const rec = cursor.value as TileCacheMeta;
          if (rec.sourceId === sourceId) {
            cursor.delete();
            count += 1;
          }
          cursor.continue();
        };
        tx.oncomplete = () => {
          db.close();
          resolve(count);
        };
        tx.onerror = () => {
          db.close();
          resolve(count);
        };
      });
    }
    return removed;
  }

  /** Deletes every persisted tile and source freshness stamp across all backends. */
  async clearAll(): Promise<void> {
    this.memoryFallback.clear();
    this.sourceFallback.clear();
    const opfs = await getOpfsDir();
    if (opfs) {
      try {
        const dirWithKeys = opfs as FileSystemDirectoryHandle & {
          keys?: () => AsyncIterableIterator<string>;
        };
        if (typeof dirWithKeys.keys === "function") {
          for await (const name of dirWithKeys.keys()) {
            await opfs.removeEntry(name).catch(() => {});
          }
        }
      } catch {
        // Ignore OPFS cleanup error.
      }
    }
    const db = await openTileDb();
    if (db) {
      await new Promise<void>((resolve) => {
        const tx = db.transaction([IDB_TILE_STORE, IDB_SOURCE_STORE], "readwrite");
        tx.objectStore(IDB_TILE_STORE).clear();
        tx.objectStore(IDB_SOURCE_STORE).clear();
        tx.oncomplete = () => {
          db.close();
          resolve();
        };
        tx.onerror = () => {
          db.close();
          resolve();
        };
      });
    }
  }

  private async getSourceStamp(sourceId: string): Promise<StoredSourceRecord | null> {
    const db = await openTileDb();
    if (db) {
      return new Promise((resolve) => {
        const tx = db.transaction(IDB_SOURCE_STORE, "readonly");
        const req = tx.objectStore(IDB_SOURCE_STORE).get(sourceId);
        req.onsuccess = () => {
          db.close();
          resolve((req.result as StoredSourceRecord | undefined) ?? null);
        };
        req.onerror = () => {
          db.close();
          resolve(null);
        };
      });
    }
    return this.sourceFallback.get(sourceId) ?? null;
  }

  private async putSourceStamp(rec: StoredSourceRecord): Promise<void> {
    this.sourceFallback.set(rec.sourceId, rec);
    const db = await openTileDb();
    if (db) {
      await new Promise<void>((resolve) => {
        const tx = db.transaction(IDB_SOURCE_STORE, "readwrite");
        tx.objectStore(IDB_SOURCE_STORE).put(rec);
        tx.oncomplete = () => {
          db.close();
          resolve();
        };
        tx.onerror = () => {
          db.close();
          resolve();
        };
      });
    }
  }

  /**
   * Checks upstream metadata / row count when `versionCheckIntervalMs` has elapsed and
   * selectively invalidates cached tiles for `sourceId` if the remote signature changed.
   */
  async verifySourceVersionIfDue(
    sourceId: OnlineSourceId,
    nowMs = Date.now(),
    signal?: AbortSignal,
  ): Promise<SourceVersionCheckResult | null> {
    const policy = getSourceFreshnessPolicy(sourceId);
    const prev = await this.getSourceStamp(sourceId);
    if (prev && nowMs - prev.checkedAtMs < policy.versionCheckIntervalMs) {
      return {
        sourceId,
        checkedAtMs: prev.checkedAtMs,
        signature: prev.signature,
        changed: false,
        invalidatedTiles: 0,
      };
    }

    const remoteSig = await probeRemoteSourceSignature(sourceId, policy.releaseTag, signal);
    if (!remoteSig) {
      return null;
    }

    const changed = Boolean(prev && prev.signature !== remoteSig);
    let invalidatedTiles = 0;
    if (changed) {
      invalidatedTiles = await this.invalidateSource(sourceId);
    }
    await this.putSourceStamp({
      sourceId,
      signature: remoteSig,
      checkedAtMs: nowMs,
    });
    return {
      sourceId,
      checkedAtMs: nowMs,
      signature: remoteSig,
      changed,
      invalidatedTiles,
    };
  }
}

async function probeRemoteSourceSignature(
  sourceId: OnlineSourceId,
  fallbackTag: string,
  userSignal?: AbortSignal,
): Promise<string | null> {
  if (typeof fetch !== "function") {
    return fallbackTag;
  }
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), VERSION_CHECK_TIMEOUT_MS);
  const onAbort = () => ctrl.abort();
  userSignal?.addEventListener("abort", onAbort, { once: true });

  try {
    let url: string | null = null;
    if (sourceId === "sdss_qso" || sourceId === "sdss_galaxy") {
      const sql =
        sourceId === "sdss_qso"
          ? "SELECT COUNT(*) AS n FROM SpecObjAll WHERE class='QSO' AND zWarning=0"
          : "SELECT COUNT(*) AS n FROM SpecObjAll WHERE class='GALAXY' AND zWarning=0";
      const qs = new URLSearchParams({ cmd: sql, format: "csv" });
      url = `https://skyserver.sdss.org/dr17/SkyServerWS/SearchTools/SqlSearch?${qs.toString()}`;
    } else if (sourceId === "simbad_extragal") {
      const params = new URLSearchParams({
        REQUEST: "doQuery",
        LANG: "ADQL",
        FORMAT: "csv",
        QUERY: "SELECT COUNT(*) AS n FROM basic WHERE rvz_redshift IS NOT NULL",
      });
      url = `/api/tap-proxy/simbad?${params.toString()}`;
    } else if (sourceId === "glade_plus") {
      const params = new URLSearchParams({
        REQUEST: "doQuery",
        LANG: "ADQL",
        FORMAT: "csv",
        QUERY: 'SELECT COUNT(*) AS n FROM "VII/291/gladep" WHERE zcmb IS NOT NULL',
      });
      url = `https://tapvizier.cds.unistra.fr/TAPVizieR/tap/sync?${params.toString()}`;
    } else {
      return fallbackTag;
    }

    const res = await fetch(url, { signal: ctrl.signal });
    if (!res.ok) {
      return null;
    }
    const text = (await res.text()).trim();
    const lines = text.split(/\r?\n/).filter((l) => l.length > 0 && !l.startsWith("#"));
    const last = lines[lines.length - 1]?.trim() ?? "";
    if (!last || !/^\d+/.test(last)) {
      return null;
    }
    return `${fallbackTag}:count=${last}`;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
    userSignal?.removeEventListener("abort", onAbort);
  }
}
