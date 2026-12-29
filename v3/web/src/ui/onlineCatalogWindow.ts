/**
 * Floating tool window for chunked asynchronous catalog fetching, resume, and deduplicated sync.
 */

import { t } from "../i18n.js";
import {
  DEFAULT_ONLINE_QUERY_PARAMS,
  MAX_SLICE_SIZE,
  MIN_SLICE_SIZE,
  ONLINE_CATALOG_SOURCES,
  OnlineCatalogError,
  STELLAR_MIRROR_OPTIONS,
  fetchOnlineCatalogChunked,
  hasOktailMirrorSource,
  isStellarSource,
  type ChunkProgressEvent,
  type OnlineQueryParams,
  type OnlineSourceId,
  type OnlineSyncState,
  type SliceStrategy,
} from "../onlineCatalogs.js";
import type { TileSchedulerStatus } from "../tileScheduler.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";

export interface OnlineCatalogCallbacks {
  getLoadedCount: () => number;
  onLoadCsvSlice: (csv: string, isFirstSlice: boolean, dedup?: boolean) => number | Promise<number>;
  onPersistCache?: (syncState: OnlineSyncState) => Promise<void>;
  onResetSyncAndCache?: () => Promise<void> | void;
  onStartCameraStream?: (params: OnlineQueryParams) => void;
  onStopCameraStream?: () => void;
}

export interface OnlineCatalogController {
  setSyncState: (state: OnlineSyncState | null) => void;
  setTileStreamStatus?: (status: TileSchedulerStatus | null) => void;
  refreshLocale: () => void;
}

/** Mounts interactive chunked query controls, server tuning settings, resume, and progress bar. */
export function mountOnlineCatalogWindow(
  container: HTMLElement,
  onClose: () => void,
  callbacks: OnlineCatalogCallbacks,
): OnlineCatalogController {
  container.replaceChildren();
  const titleBar = createFloatingTitleBar(container, t("ui.online.title"), onClose);
  const i18nUpdaters: (() => void)[] = [
    () => updateFloatingTitleBar(container, t("ui.online.title")),
  ];
  const bindText = (el: HTMLElement, key: string): void => {
    el.textContent = t(key);
    i18nUpdaters.push(() => {
      el.textContent = t(key);
    });
  };

  const body = document.createElement("div");
  body.className = "floating-body online-body";

  const isDevServer =
    typeof import.meta !== "undefined" &&
    Boolean((import.meta as ImportMeta & { env?: { DEV?: boolean } }).env?.DEV);

  const note = document.createElement("p");
  note.className = "drop-hint";
  bindText(note, "ui.online.note");

  const staticGaiaNote = document.createElement("p");
  staticGaiaNote.className = "drop-hint";
  staticGaiaNote.dataset.testid = "online-static-gaia-note";
  bindText(staticGaiaNote, "ui.online.static_gaia_note");
  staticGaiaNote.hidden = true;

  const mirrorWrap = document.createElement("label");
  mirrorWrap.className = "online-field";
  mirrorWrap.hidden = true;
  const mirrorCap = document.createElement("span");
  bindText(mirrorCap, "ui.online.mirror.label");
  const mirrorSelect = document.createElement("select");
  mirrorSelect.dataset.testid = "online-mirror-select";
  mirrorWrap.append(mirrorCap, mirrorSelect);

  const syncMirrorOptions = (srcId: OnlineSourceId): void => {
    const stellar = isStellarSource(srcId);
    const hasOktail = hasOktailMirrorSource(srcId);
    mirrorWrap.hidden = !stellar && !hasOktail;
    if (mirrorWrap.hidden) return;
    const prev = mirrorSelect.value || "auto";
    mirrorSelect.replaceChildren();
    if (!stellar) {
      for (const [val, label] of [
        ["auto", t("ui.online.mirror.auto")],
        ["oktail-mirror", "oktail.org (miroir statique CORS)"],
      ] as const) {
        const opt = document.createElement("option");
        opt.value = val;
        opt.textContent = label;
        mirrorSelect.append(opt);
      }
      const stillExists = Array.from(mirrorSelect.options).some((o) => o.value === prev);
      mirrorSelect.value = stillExists ? prev : "auto";
      return;
    }
    const isGaia = srcId === "gaia_dr3_stars";
    for (const m of STELLAR_MIRROR_OPTIONS) {
      if (m.gaiaOnly && !isGaia) continue;
      if (
        !isDevServer &&
        m.id !== "auto" &&
        m.id !== "oktail-mirror" &&
        m.id !== "vizier-cds-https" &&
        m.id !== "vizier-cds-http"
      ) {
        continue;
      }
      const opt = document.createElement("option");
      opt.value = m.id;
      opt.textContent = m.id === "auto" ? t("ui.online.mirror.auto") : m.label;
      mirrorSelect.append(opt);
    }
    const stillExists = Array.from(mirrorSelect.options).some((o) => o.value === prev);
    mirrorSelect.value = stillExists ? prev : "auto";
  };

  const sourceLabel = document.createElement("label");
  bindText(sourceLabel, "ui.online.source");
  const sourceSelect = document.createElement("select");
  sourceSelect.dataset.testid = "online-source-select";
  for (const src of ONLINE_CATALOG_SOURCES) {
    const opt = document.createElement("option");
    opt.value = src.id;
    const key = src.id === "gaia_qso" && !isDevServer ? "ui.online.source.gaia_qso_static" : src.labelKey;
    bindText(opt, key);
    sourceSelect.append(opt);
  }
  sourceSelect.value = DEFAULT_ONLINE_QUERY_PARAMS.source;
  const syncStaticGaiaHint = (): void => {
    const meta = ONLINE_CATALOG_SOURCES.find((s) => s.id === sourceSelect.value);
    staticGaiaNote.hidden = isDevServer || !meta?.requiresDevProxy;
  };
  sourceSelect.addEventListener("change", syncStaticGaiaHint);
  syncStaticGaiaHint();

  const makeNumberField = (
    parent: HTMLElement,
    labelKey: string,
    testId: string,
    initial: number,
    step: string,
    min?: string,
    max?: string,
  ): HTMLInputElement => {
    const wrap = document.createElement("label");
    wrap.className = "online-field";
    const cap = document.createElement("span");
    bindText(cap, labelKey);
    const input = document.createElement("input");
    input.type = "number";
    input.step = step;
    if (min !== undefined) input.min = min;
    if (max !== undefined) input.max = max;
    input.value = String(initial);
    input.dataset.testid = testId;
    wrap.append(cap, input);
    parent.append(wrap);
    return input;
  };

  const grid = document.createElement("div");
  grid.className = "online-grid";
  const raInput = makeNumberField(grid, "ui.online.ra", "online-ra-input", DEFAULT_ONLINE_QUERY_PARAMS.raDeg, "0.5", "0", "360");
  const decInput = makeNumberField(grid, "ui.online.dec", "online-dec-input", DEFAULT_ONLINE_QUERY_PARAMS.decDeg, "0.5", "-90", "90");
  const radiusInput = makeNumberField(grid, "ui.online.radius", "online-radius-input", DEFAULT_ONLINE_QUERY_PARAMS.radiusDeg, "1", "0.1", "180");
  const limitInput = makeNumberField(
    grid,
    "ui.online.limit",
    "online-limit-input",
    DEFAULT_ONLINE_QUERY_PARAMS.limit,
    "1000",
    "1",
  );
  const zMinInput = makeNumberField(grid, "ui.online.z_min", "online-zmin-input", DEFAULT_ONLINE_QUERY_PARAMS.zMin, "0.05", "0", "20");
  const zMaxInput = makeNumberField(grid, "ui.online.z_max", "online-zmax-input", DEFAULT_ONLINE_QUERY_PARAMS.zMax, "0.1", "0.05", "20");
  const magMaxWrap = document.createElement("label");
  magMaxWrap.className = "online-field";
  magMaxWrap.hidden = true;
  const magMaxCap = document.createElement("span");
  bindText(magMaxCap, "ui.online.mag_max");
  const magMaxInput = document.createElement("input");
  magMaxInput.type = "number";
  magMaxInput.step = "0.5";
  magMaxInput.placeholder = "ex. 10.5";
  magMaxInput.dataset.testid = "online-mag-max-input";
  magMaxWrap.append(magMaxCap, magMaxInput);
  grid.append(magMaxWrap);
  const zMinCap = zMinInput.previousElementSibling as HTMLElement | null;
  const zMaxCap = zMaxInput.previousElementSibling as HTMLElement | null;
  const readMagMax = (): number => {
    const raw = magMaxInput.value.trim();
    if (!raw) return 99;
    const n = Number(raw);
    return Number.isFinite(n) ? n : 99;
  };
  let lastWasStellar = false;
  const syncSourceUnits = (applyDefaults: boolean): void => {
    const srcId = sourceSelect.value as OnlineSourceId;
    const stellar = isStellarSource(srcId);
    if (zMinCap) zMinCap.textContent = t(stellar ? "ui.online.d_min_pc" : "ui.online.z_min");
    if (zMaxCap) zMaxCap.textContent = t(stellar ? "ui.online.d_max_pc" : "ui.online.z_max");
    magMaxWrap.hidden = !stellar;
    if (stellar) {
      zMinInput.step = "any";
      zMinInput.min = "0.1";
      zMinInput.removeAttribute("max");
      zMaxInput.step = "any";
      zMaxInput.min = "1";
      zMaxInput.removeAttribute("max");
      if (applyDefaults && !lastWasStellar) {
        zMinInput.value = "1";
        zMaxInput.value = srcId === "hipparcos_stars" ? "1000" : "500";
        magMaxInput.value = srcId === "gaia_dr3_stars" ? "10.5" : "";
      } else if (applyDefaults && srcId === "hipparcos_stars") {
        magMaxInput.value = "";
      } else if (applyDefaults && srcId === "gaia_dr3_stars" && !magMaxInput.value.trim()) {
        magMaxInput.value = "10.5";
      }
    } else {
      zMinInput.step = "0.05";
      zMinInput.min = "0";
      zMinInput.max = "20";
      zMaxInput.step = "0.1";
      zMaxInput.min = "0.05";
      zMaxInput.max = "20";
      if (applyDefaults && lastWasStellar) {
        zMinInput.value = String(DEFAULT_ONLINE_QUERY_PARAMS.zMin);
        zMaxInput.value = String(DEFAULT_ONLINE_QUERY_PARAMS.zMax);
      }
    }
    syncMirrorOptions(srcId);
    lastWasStellar = stellar;
    const streamEl = container.querySelector<HTMLButtonElement>("[data-testid='online-stream-btn']");
    if (streamEl) {
      streamEl.disabled = stellar;
      streamEl.title = stellar ? t("ui.online.stream_stellar_disabled") : "";
    }
  };
  sourceSelect.addEventListener("change", () => syncSourceUnits(true));
  i18nUpdaters.push(() => syncSourceUnits(false));

  // Expandable server & chunking settings (slice size, breathing delay, timeout, strategy).
  const settingsDetails = document.createElement("details");
  settingsDetails.className = "online-settings";
  settingsDetails.dataset.testid = "online-settings";
  const settingsSummary = document.createElement("summary");
  bindText(settingsSummary, "ui.online.settings.title");
  const settingsGrid = document.createElement("div");
  settingsGrid.className = "online-grid";

  const sliceSizeInput = makeNumberField(
    settingsGrid,
    "ui.online.slice_size",
    "online-slice-size-input",
    DEFAULT_ONLINE_QUERY_PARAMS.sliceSize,
    "500",
    String(MIN_SLICE_SIZE),
    String(MAX_SLICE_SIZE),
  );
  const delayInput = makeNumberField(
    settingsGrid,
    "ui.online.delay_ms",
    "online-delay-input",
    DEFAULT_ONLINE_QUERY_PARAMS.delayMs,
    "50",
    "0",
    "10000",
  );
  const timeoutInput = makeNumberField(
    settingsGrid,
    "ui.online.timeout_sec",
    "online-timeout-input",
    DEFAULT_ONLINE_QUERY_PARAMS.timeoutSec,
    "5",
    "5",
    "120",
  );

  const modeWrap = document.createElement("label");
  modeWrap.className = "online-field";
  const modeCap = document.createElement("span");
  bindText(modeCap, "ui.online.slice_mode");
  const sliceModeSelect = document.createElement("select");
  sliceModeSelect.dataset.testid = "online-slice-mode-select";
  for (const [val, key] of [
    ["auto", "ui.online.slice_mode.auto"],
    ["sky", "ui.online.slice_mode.sky"],
    ["redshift", "ui.online.slice_mode.redshift"],
  ] as const) {
    const opt = document.createElement("option");
    opt.value = val;
    bindText(opt, key);
    sliceModeSelect.append(opt);
  }
  sliceModeSelect.value = DEFAULT_ONLINE_QUERY_PARAMS.sliceMode;
  modeWrap.append(modeCap, sliceModeSelect);
  settingsGrid.append(modeWrap);

  const hipsWrap = document.createElement("label");
  hipsWrap.className = "online-field";
  const hipsCap = document.createElement("span");
  bindText(hipsCap, "ui.online.hips_base_url");
  const hipsInput = document.createElement("input");
  hipsInput.type = "url";
  hipsInput.placeholder = "https://.../hips-tiles";
  hipsInput.dataset.testid = "online-hips-input";
  hipsWrap.append(hipsCap, hipsInput);
  settingsGrid.append(hipsWrap);

  settingsDetails.append(settingsSummary, settingsGrid);

  const mergeRow = document.createElement("label");
  mergeRow.className = "checkbox-row";
  const mergeBox = document.createElement("input");
  mergeBox.type = "checkbox";
  mergeBox.dataset.testid = "online-merge-toggle";
  const mergeText = document.createElement("span");
  bindText(mergeText, "ui.online.merge_existing");
  mergeRow.append(mergeBox, mergeText);

  const actionsRow = document.createElement("div");
  actionsRow.className = "online-actions";
  const fetchBtn = document.createElement("button");
  fetchBtn.type = "button";
  fetchBtn.className = "header-btn";
  fetchBtn.dataset.testid = "online-fetch-btn";
  bindText(fetchBtn, "ui.online.fetch");

  const streamBtn = document.createElement("button");
  streamBtn.type = "button";
  streamBtn.className = "header-btn";
  streamBtn.dataset.testid = "online-stream-btn";
  streamBtn.textContent = t("ui.online.stream_start");

  const resumeBtn = document.createElement("button");
  resumeBtn.type = "button";
  resumeBtn.className = "header-btn";
  resumeBtn.dataset.testid = "online-resume-btn";
  resumeBtn.hidden = true;

  const cancelBtn = document.createElement("button");
  cancelBtn.type = "button";
  cancelBtn.className = "header-btn";
  cancelBtn.dataset.testid = "online-cancel-btn";
  bindText(cancelBtn, "ui.online.cancel");
  cancelBtn.disabled = true;

  const resetBtn = document.createElement("button");
  resetBtn.type = "button";
  resetBtn.className = "header-btn";
  resetBtn.dataset.testid = "online-reset-btn";
  bindText(resetBtn, "ui.online.reset_sync");

  actionsRow.append(fetchBtn, streamBtn, cancelBtn, resetBtn);

  const progressEl = document.createElement("progress");
  progressEl.className = "online-progress";
  progressEl.max = 100;
  progressEl.value = 0;
  progressEl.hidden = true;
  progressEl.dataset.testid = "online-progress";

  const tileStatsEl = document.createElement("p");
  tileStatsEl.className = "drop-hint";
  tileStatsEl.dataset.testid = "online-tile-stats";
  tileStatsEl.hidden = true;

  const status = document.createElement("p");
  status.className = "online-status";
  status.dataset.testid = "online-status";

  let pendingSync: OnlineSyncState | null = null;
  let activeAbort: AbortController | null = null;
  let streamingActive = false;
  let lastStreamStatus: TileSchedulerStatus | null = null;

  const readFormParams = (): OnlineQueryParams => ({
    source: sourceSelect.value as OnlineSourceId,
    raDeg: Number(raInput.value),
    decDeg: Number(decInput.value),
    radiusDeg: Number(radiusInput.value),
    zMin: Number(zMinInput.value),
    zMax: Number(zMaxInput.value),
    limit: Number(limitInput.value),
    sliceSize: Number(sliceSizeInput.value),
    delayMs: Number(delayInput.value),
    timeoutSec: Number(timeoutInput.value),
    sliceMode: sliceModeSelect.value as SliceStrategy,
    hipsBaseUrl: hipsInput.value.trim(),
    mirror: mirrorSelect.value || "auto",
    magMax: readMagMax(),
  });

  const applyTileStreamStatus = (tileStatus: TileSchedulerStatus | null): void => {
    lastStreamStatus = tileStatus;
    streamingActive = Boolean(tileStatus?.running);
    streamBtn.textContent = streamingActive
      ? t("ui.online.stream_stop")
      : t("ui.online.stream_start");
    if (!tileStatus || (!tileStatus.running && !tileStatus.stats.tiled_mode)) {
      tileStatsEl.hidden = true;
      return;
    }
    const mb = (tileStatus.stats.estimated_bytes / (1024 * 1024)).toFixed(1);
    tileStatsEl.hidden = false;
    tileStatsEl.textContent = t("ui.online.tile_stats", {
      tiles: tileStatus.stats.tile_count,
      objects: tileStatus.stats.resident_objects,
      mb,
      hits: tileStatus.cacheHits,
      evictions: tileStatus.stats.evictions_total,
    });
    if (tileStatus.running) {
      status.dataset.state = "loading";
      status.textContent = t("ui.online.stream_running", {
        order: tileStatus.activeOrder,
        inflight: tileStatus.inflight,
        queued: tileStatus.queued,
      });
    } else if (tileStatus.stats.tiled_mode && !activeAbort) {
      status.dataset.state = "ready";
      status.textContent = t("ui.online.stream_stopped", {
        objects: tileStatus.stats.resident_objects,
      });
    }
  };
  i18nUpdaters.push(() => applyTileStreamStatus(lastStreamStatus));

  const applySyncState = (state: OnlineSyncState | null): void => {
    pendingSync = state;
    if (!state || state.completedSlices >= state.totalSlices) {
      resumeBtn.hidden = true;
      if (!state && !activeAbort) {
        progressEl.value = 0;
        progressEl.hidden = true;
      }
      return;
    }
    sourceSelect.value = state.params.source;
    syncStaticGaiaHint();
    syncSourceUnits(false);
    raInput.value = String(state.params.raDeg);
    decInput.value = String(state.params.decDeg);
    radiusInput.value = String(state.params.radiusDeg);
    limitInput.value = String(state.params.limit);
    zMinInput.value = String(state.params.zMin);
    zMaxInput.value = String(state.params.zMax);
    sliceSizeInput.value = String(state.params.sliceSize);
    delayInput.value = String(state.params.delayMs);
    timeoutInput.value = String(state.params.timeoutSec);
    sliceModeSelect.value = state.params.sliceMode;

    resumeBtn.textContent = t("ui.online.resume", {
      next: state.completedSlices + 1,
      total: state.totalSlices,
    });
    resumeBtn.hidden = false;
    if (!activeAbort && (!status.textContent || status.dataset.state !== "error")) {
      status.dataset.state = "ready";
      status.textContent = t("ui.online.sync_ready", {
        done: state.completedSlices,
        total: state.totalSlices,
      });
    }
  };

  cancelBtn.addEventListener("click", () => {
    activeAbort?.abort();
  });

  resetBtn.addEventListener("click", () => {
    activeAbort?.abort();
    callbacks.onStopCameraStream?.();
    pendingSync = null;
    resumeBtn.hidden = true;
    progressEl.value = 0;
    progressEl.hidden = true;
    tileStatsEl.hidden = true;
    void Promise.resolve(callbacks.onResetSyncAndCache?.()).finally(() => {
      status.dataset.state = "ready";
      status.textContent = t("ui.online.reset_done");
    });
  });

  streamBtn.addEventListener("click", () => {
    if (streamingActive) {
      callbacks.onStopCameraStream?.();
      return;
    }
    activeAbort?.abort();
    callbacks.onStartCameraStream?.(readFormParams());
  });

  const startChunkedRun = (resumeFrom: OnlineSyncState | null): void => {
    const params: Required<OnlineQueryParams> = resumeFrom
      ? { ...resumeFrom.params }
      : {
          source: sourceSelect.value as OnlineSourceId,
          raDeg: Number(raInput.value),
          decDeg: Number(decInput.value),
          radiusDeg: Number(radiusInput.value),
          zMin: Number(zMinInput.value),
          zMax: Number(zMaxInput.value),
          limit: Number(limitInput.value),
          sliceSize: Number(sliceSizeInput.value),
          delayMs: Number(delayInput.value),
          timeoutSec: Number(timeoutInput.value),
          sliceMode: sliceModeSelect.value as SliceStrategy,
          hipsBaseUrl: hipsInput.value.trim(),
          mirror: mirrorSelect.value || "auto",
          magMax: readMagMax(),
        };

    const existingCount = callbacks.getLoadedCount();
    const isResuming = resumeFrom !== null;
    if (!isResuming) {
      pendingSync = null;
      resumeBtn.hidden = true;
    }
    const mergeExisting = isResuming || (mergeBox.checked && existingCount > 0);
    const startSliceIndex = isResuming
      ? (resumeFrom.resumeSliceIndex ?? resumeFrom.completedSlices)
      : 0;
    const initialLoadedObjects = mergeExisting ? existingCount : 0;

    const controller = new AbortController();
    callbacks.onStopCameraStream?.();
    activeAbort = controller;
    fetchBtn.disabled = true;
    resumeBtn.disabled = true;
    cancelBtn.disabled = false;
    progressEl.hidden = false;
    progressEl.value = isResuming
      ? Math.round((startSliceIndex / Math.max(1, resumeFrom.totalSlices)) * 100)
      : 0;
    status.dataset.state = "loading";
    status.textContent = t("ui.online.fetching");

    const updateProgress = (ev: ChunkProgressEvent): void => {
      const mirrorTag = ev.mirror ? ` [${ev.mirror}]` : "";
      if (ev.phase === "fetching") {
        const pct = Math.min(99, Math.round(((ev.sliceIndex - 0.5) / ev.totalSlices) * 100));
        progressEl.value = Math.max(progressEl.value, pct);
        status.textContent = `${t("ui.online.progress.fetching", {
          slice: ev.sliceIndex,
          total: ev.totalSlices,
          loaded: ev.loadedObjects,
          target: ev.targetObjects,
        })}${mirrorTag}`;
      } else if (ev.phase === "waiting") {
        const pct = Math.min(99, Math.round((ev.sliceIndex / ev.totalSlices) * 100));
        progressEl.value = Math.max(progressEl.value, pct);
        status.textContent = t("ui.online.progress.waiting", {
          slice: ev.sliceIndex,
          total: ev.totalSlices,
          loaded: ev.loadedObjects,
          delay: params.delayMs,
        });
      } else if (ev.phase === "done") {
        progressEl.value = 100;
      }
    };

    void fetchOnlineCatalogChunked(
      params,
      {
        onSliceCsv: callbacks.onLoadCsvSlice,
        onProgress: updateProgress,
      },
      controller.signal,
      {
        startSliceIndex,
        initialLoadedObjects,
        mergeExisting,
      },
    )
      .then(async (result) => {
        const nextSync: OnlineSyncState = {
          version: 1,
          params,
          completedSlices: result.slicesCompleted,
          totalSlices: result.totalSlices,
          resumeSliceIndex: result.nextCoarseSliceIndex,
          loadedObjects: result.loadedObjects,
          savedAtIso: new Date().toISOString(),
        };
        applySyncState(nextSync);
        if (result.loadedObjects > 0 && callbacks.onPersistCache) {
          try {
            await callbacks.onPersistCache(nextSync);
          } catch {
            // Non-fatal if IndexedDB quota is exceeded or blocked in private browsing.
          }
        }
        if (result.cancelled) {
          status.dataset.state = "ready";
          status.textContent = t("ui.online.cancelled", { count: result.loadedObjects });
          return;
        }
        if (result.partialErrorKey) {
          status.dataset.state = "error";
          status.textContent = t("ui.online.partial_saved", {
            count: result.loadedObjects,
            detail: t(result.partialErrorKey, result.partialErrorParams),
          });
          return;
        }
        const meta = ONLINE_CATALOG_SOURCES.find((s) => s.id === params.source);
        const sourceLabelText = meta ? t(meta.labelKey) : params.source;
        status.dataset.state = "ready";
        status.textContent = t("ui.online.success", {
          count: result.loadedObjects,
          slices: result.slicesCompleted,
          source: sourceLabelText,
        });
      })
      .catch((err) => {
        status.dataset.state = "error";
        if (err instanceof OnlineCatalogError) {
          status.textContent = t(err.key, err.params);
        } else if (typeof err === "object" && err !== null && "key" in err) {
          const dto = err as { key: string; params?: Record<string, string | number> };
          status.textContent = t(dto.key, dto.params);
        } else {
          status.textContent = t(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        activeAbort = null;
        fetchBtn.disabled = false;
        resumeBtn.disabled = false;
        cancelBtn.disabled = true;
      });
  };

  fetchBtn.addEventListener("click", () => startChunkedRun(null));
  resumeBtn.addEventListener("click", () => {
    if (pendingSync) {
      startChunkedRun(pendingSync);
    }
  });

  body.append(
    note,
    sourceLabel,
    sourceSelect,
    mirrorWrap,
    staticGaiaNote,
    grid,
    settingsDetails,
    mergeRow,
    actionsRow,
    resumeBtn,
    progressEl,
    tileStatsEl,
    status,
  );
  container.append(titleBar, body);

  return {
    setSyncState: applySyncState,
    setTileStreamStatus: applyTileStreamStatus,
    refreshLocale: () => {
      for (const fn of i18nUpdaters) {
        fn();
      }
      applySyncState(pendingSync);
    },
  };
}
