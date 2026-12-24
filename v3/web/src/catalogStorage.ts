/**
 * Persistent browser catalog cache (IndexedDB + gzip compression) and local `.csv.gz` export.
 */

import type { OnlineSyncState } from "./onlineCatalogs.js";

export interface CachedCatalogEntry {
  key: string;
  filename: string;
  format: string;
  bytes: Uint8Array;
  objectCount: number;
  savedAtIso: string;
  syncState?: OnlineSyncState | null;
}

const DB_NAME = "uv_v3_catalog_cache";
const DB_VERSION = 1;
const STORE_NAME = "catalogs";
const LATEST_KEY = "latest";

function concatByteChunks(chunks: Uint8Array[]): Uint8Array {
  let total = 0;
  for (const chunk of chunks) total += chunk.byteLength;
  const out = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return out;
}

/**
 * Compresses streamed CSV string slices into `.gz` bytes (keeping constant JS heap memory for
 * multi-million object catalogs without creating one monolithic UTF-16 string).
 */
export async function compressCatalogCsvStream(
  chunks: AsyncIterable<string> | Iterable<string>,
): Promise<{ bytes: Uint8Array; compressed: boolean }> {
  const encoder = new TextEncoder();
  if (typeof CompressionStream === "function" && typeof ReadableStream === "function") {
    const rawStream = new ReadableStream<BufferSource>({
      async start(controller) {
        try {
          for await (const text of chunks) {
            if (text.length > 0) {
              controller.enqueue(encoder.encode(text));
            }
          }
          controller.close();
        } catch (err) {
          controller.error(err);
        }
      },
    });
    const gzStream = rawStream.pipeThrough(new CompressionStream("gzip"));
    const compressedBytes = new Uint8Array(await new Response(gzStream).arrayBuffer());
    return { bytes: compressedBytes, compressed: true };
  }
  const encoded: Uint8Array[] = [];
  for await (const text of chunks) {
    if (text.length > 0) {
      encoded.push(encoder.encode(text));
    }
  }
  return { bytes: concatByteChunks(encoded), compressed: false };
}

/** Compresses a UTF-8 CSV catalog string into `.gz` bytes when `CompressionStream` is available. */
export async function compressCatalogCsv(
  csv: string,
): Promise<{ bytes: Uint8Array; compressed: boolean }> {
  return compressCatalogCsvStream([csv]);
}

/** Triggers a local browser file download from raw bytes without blocking the UI thread. */
export function triggerBlobDownload(bytes: Uint8Array, filename: string, mimeType: string): void {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const blob = new Blob([copy.buffer], { type: mimeType });
  const url = URL.createObjectURL(blob);
  triggerDataUrlDownload(url, filename, () => setTimeout(() => URL.revokeObjectURL(url), 1000));
}

/** Triggers a local browser file download from a `data:` or `blob:` URL. */
export function triggerDataUrlDownload(
  url: string,
  filename: string,
  onAfterClick?: () => void,
): void {
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.style.display = "none";
  document.body.append(link);
  link.click();
  link.remove();
  onAfterClick?.();
}

function openCacheDb(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === "undefined") {
    return Promise.resolve(null);
  }
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, DB_VERSION);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(STORE_NAME)) {
        db.createObjectStore(STORE_NAME, { keyPath: "key" });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error ?? new Error("indexedDB open failed"));
  });
}

/** Saves compressed catalog bytes + metadata into IndexedDB under key `"latest"`. */
export async function saveCachedCatalog(
  entry: Omit<CachedCatalogEntry, "key">,
): Promise<boolean> {
  const db = await openCacheDb();
  if (!db) {
    return false;
  }
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, "readwrite");
    const store = tx.objectStore(STORE_NAME);
    store.put({
      key: LATEST_KEY,
      filename: entry.filename,
      format: entry.format,
      bytes: entry.bytes,
      objectCount: entry.objectCount,
      savedAtIso: entry.savedAtIso,
      syncState: entry.syncState ?? null,
    });
    tx.oncomplete = () => {
      db.close();
      resolve(true);
    };
    tx.onerror = () => {
      db.close();
      reject(tx.error ?? new Error("indexedDB write failed"));
    };
  });
}

/** Reads the latest cached catalog entry from IndexedDB, or `null` if unavailable. */
export async function loadCachedCatalog(): Promise<CachedCatalogEntry | null> {
  const db = await openCacheDb();
  if (!db) {
    return null;
  }
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, "readonly");
    const store = tx.objectStore(STORE_NAME);
    const req = store.get(LATEST_KEY);
    req.onsuccess = () => {
      db.close();
      const res = req.result as CachedCatalogEntry | undefined;
      if (!res || !(res.bytes instanceof Uint8Array)) {
        resolve(null);
        return;
      }
      resolve(res);
    };
    req.onerror = () => {
      db.close();
      reject(req.error ?? new Error("indexedDB read failed"));
    };
  });
}

/** Deletes the cached catalog entry and any stored sync checkpoint from IndexedDB. */
export async function clearCachedCatalog(): Promise<boolean> {
  const db = await openCacheDb();
  if (!db) {
    return false;
  }
  return new Promise((resolve, reject) => {
    const tx = db.transaction(STORE_NAME, "readwrite");
    const store = tx.objectStore(STORE_NAME);
    store.delete(LATEST_KEY);
    tx.oncomplete = () => {
      db.close();
      resolve(true);
    };
    tx.onerror = () => {
      db.close();
      reject(tx.error ?? new Error("indexedDB delete failed"));
    };
  });
}
