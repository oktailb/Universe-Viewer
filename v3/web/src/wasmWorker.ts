/// <reference lib="webworker" />

/**
 * Dedicated ES Module Web Worker hosting the `uv-wasm` `UniverseSession`.
 *
 * All heavy parsing (>10^6 catalog rows), distance integration tables, 4D embeddings,
 * hypercube selections, and pair-correlation statistics execute off the UI thread,
 * returning large `Float32Array` / `Uint8Array` buffers zero-copy via `Transferable`.
 */

export interface WorkerRequestMessage {
  id: number;
  method: string;
  args: unknown[];
}

export interface SerializedWorkerError {
  message: string;
  key?: string;
  params?: Record<string, string | number>;
}

export type WorkerResponseMessage =
  | {
      id: number;
      ok: true;
      result: unknown;
    }
  | {
      id: number;
      ok: false;
      error: SerializedWorkerError;
    };

export interface SelectionFastWorkerResult {
  meta: unknown;
  mask: Uint8Array;
}

export interface TileGpuPayloadWorkerResult {
  meta: unknown;
  positions: Float32Array;
  scalars: Float32Array;
}

interface RawTileGpuPayloadHandle {
  meta(): unknown;
  take_positions(): Float32Array;
  take_scalars(): Float32Array;
  free(): void;
}

interface RawSelectionResult {
  meta(): unknown;
  take_mask(): Uint8Array;
  free(): void;
}

interface RawUniverseSession {
  [method: string]: ((...args: unknown[]) => unknown) | undefined;
  select_hypercube_fast?(...args: unknown[]): RawSelectionResult;
  compute_single_tile_gpu_payload_fast?(...args: unknown[]): RawTileGpuPayloadHandle;
}

interface RawWasmModule {
  default: () => Promise<unknown>;
  crate_version: () => string;
  UniverseSession: new () => RawUniverseSession;
}

/** Collects unique transferable `ArrayBuffer` instances embedded in a worker payload. */
export function collectTransferables(value: unknown, maxDepth = 4): Transferable[] {
  const seen = new Set<ArrayBuffer>();
  const walk = (node: unknown, depth: number): void => {
    if (node === null || node === undefined || depth > maxDepth) {
      return;
    }
    if (node instanceof ArrayBuffer) {
      seen.add(node);
      return;
    }
    if (ArrayBuffer.isView(node)) {
      const buf = node.buffer;
      if (buf instanceof ArrayBuffer) {
        seen.add(buf);
      }
      return;
    }
    if (Array.isArray(node)) {
      for (const item of node) {
        walk(item, depth + 1);
      }
      return;
    }
    if (typeof node === "object") {
      for (const val of Object.values(node as Record<string, unknown>)) {
        walk(val, depth + 1);
      }
    }
  };
  walk(value, 0);
  return Array.from(seen);
}

/** Normalizes any thrown WASM/JS error into a structured postMessage-safe payload. */
export function serializeWorkerError(err: unknown): SerializedWorkerError {
  if (typeof err === "string") {
    return { message: err, key: err };
  }
  if (err && typeof err === "object") {
    const rec = err as {
      message?: unknown;
      key?: unknown;
      params?: Record<string, string | number>;
    };
    const key = typeof rec.key === "string" ? rec.key : undefined;
    const message =
      typeof rec.message === "string"
        ? rec.message
        : key ?? "error.internal";
    return {
      message,
      ...(key ? { key } : {}),
      ...(rec.params ? { params: rec.params } : {}),
    };
  }
  return { message: String(err) };
}

let session: RawUniverseSession | null = null;
let wasmVersion = "";
let firstFatalTrap: string | null = null;

function isWasmTrapMessage(msg: string): boolean {
  return (
    msg.includes("recursive use of an object detected") ||
    msg.includes("unreachable") ||
    msg.includes("memory access out of bounds") ||
    msg.includes("out of memory") ||
    msg.includes("BorrowMutError") ||
    msg.includes("already borrowed")
  );
}

/**
 * Normalizes a worker error while preserving the first fatal WASM trap that poisoned
 * `wasm-bindgen`'s `WasmRefCell` borrow flag, preventing later aliasing errors from hiding it.
 */
export function serializeWorkerTrapError(
  err: unknown,
  method: string,
  prevTrap: string | null,
): { serialized: SerializedWorkerError; nextTrap: string | null } {
  const serialized = serializeWorkerError(err);
  const raw = serialized.message;
  const isRuntimeErr = err instanceof WebAssembly.RuntimeError;
  const isTrap = isRuntimeErr || isWasmTrapMessage(raw);
  if (!isTrap) {
    return { serialized, nextTrap: prevTrap };
  }
  const isPoisonFollowUp = raw.includes("recursive use of an object detected");
  const nextTrap = prevTrap ?? `${method}: ${raw}`;
  if (isPoisonFollowUp && prevTrap) {
    return {
      serialized: {
        message: `${raw} [initial trap: ${prevTrap}]`,
      },
      nextTrap,
    };
  }
  return {
    serialized: {
      message: `${raw} [${method}]`,
    },
    nextTrap,
  };
}

async function initSession(): Promise<{ ready: boolean; version: string }> {
  if (session) {
    return { ready: true, version: wasmVersion };
  }
  const wasmModules = import.meta.glob<RawWasmModule>("./wasm/uv_wasm.js");
  const loader = wasmModules["./wasm/uv_wasm.js"];
  if (!loader) {
    return { ready: false, version: "" };
  }
  const mod = await loader();
  await mod.default();
  wasmVersion = mod.crate_version();
  session = new mod.UniverseSession();
  return { ready: true, version: wasmVersion };
}

async function handleRequest(msg: WorkerRequestMessage): Promise<unknown> {
  if (msg.method === "__init__") {
    return initSession();
  }
  if (!session) {
    throw new Error("error.wasm.not_initialized");
  }
  if (msg.method === "select_hypercube_fast" && typeof session.select_hypercube_fast === "function") {
    const handle = session.select_hypercube_fast(...msg.args);
    try {
      const meta = handle.meta();
      const mask = handle.take_mask();
      return { meta, mask } satisfies SelectionFastWorkerResult;
    } finally {
      handle.free();
    }
  }
  if (
    msg.method === "compute_single_tile_gpu_payload_fast" &&
    typeof session.compute_single_tile_gpu_payload_fast === "function"
  ) {
    const handle = session.compute_single_tile_gpu_payload_fast(...msg.args);
    try {
      const meta = handle.meta();
      const positions = handle.take_positions();
      const scalars = handle.take_scalars();
      return { meta, positions, scalars } satisfies TileGpuPayloadWorkerResult;
    } finally {
      handle.free();
    }
  }
  const fn = session[msg.method];
  if (typeof fn !== "function") {
    throw new Error(`error.wasm.unknown_method:${msg.method}`);
  }
  return fn.apply(session, msg.args);
}

const workerScope = typeof self !== "undefined" ? (self as DedicatedWorkerGlobalScope) : null;

if (workerScope && typeof workerScope.postMessage === "function" && typeof DedicatedWorkerGlobalScope !== "undefined") {
  workerScope.addEventListener("message", (event: MessageEvent<WorkerRequestMessage>) => {
    const req = event.data;
    void handleRequest(req)
      .then((result) => {
        const transfer = collectTransferables(result);
        const reply: WorkerResponseMessage = { id: req.id, ok: true, result };
        workerScope.postMessage(reply, transfer);
      })
      .catch((err: unknown) => {
        const { serialized, nextTrap } = serializeWorkerTrapError(
          err,
          req.method,
          firstFatalTrap,
        );
        if (nextTrap !== firstFatalTrap || serialized.message.includes("recursive use of an object detected")) {
          console.error("[wasmWorker] WASM trap", {
            method: req.method,
            error: err,
            initialTrap: nextTrap,
          });
        }
        firstFatalTrap = nextTrap;
        const reply: WorkerResponseMessage = {
          id: req.id,
          ok: false,
          error: serialized,
        };
        workerScope.postMessage(reply);
      });
  });
}
