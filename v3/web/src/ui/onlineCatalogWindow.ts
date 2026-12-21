/**
 * Floating tool window for chunked asynchronous catalog fetching from SDSS DR17 and Gaia DR3.
 */

import { t } from "../i18n.js";
import {
  DEFAULT_ONLINE_QUERY_PARAMS,
  MAX_SLICE_SIZE,
  MAX_TOTAL_LIMIT,
  MIN_SLICE_SIZE,
  ONLINE_CATALOG_SOURCES,
  OnlineCatalogError,
  fetchOnlineCatalogChunked,
  type ChunkProgressEvent,
  type OnlineQueryParams,
  type OnlineSourceId,
  type SliceStrategy,
} from "../onlineCatalogs.js";
import { createFloatingTitleBar } from "./floatingWindow.js";

export interface OnlineCatalogCallbacks {
  onLoadCsvSlice: (csv: string, isFirstSlice: boolean) => number;
  onPersistCache?: (sourceId: OnlineSourceId) => Promise<void>;
}

/** Mounts interactive chunked query controls, server tuning settings, and progress bar. */
export function mountOnlineCatalogWindow(
  container: HTMLElement,
  onClose: () => void,
  callbacks: OnlineCatalogCallbacks,
): void {
  container.replaceChildren();
  const titleBar = createFloatingTitleBar(container, t("ui.online.title"), onClose);

  const body = document.createElement("div");
  body.className = "floating-body online-body";

  const note = document.createElement("p");
  note.className = "drop-hint";
  note.textContent = t("ui.online.note");

  const sourceLabel = document.createElement("label");
  sourceLabel.textContent = t("ui.online.source");
  const sourceSelect = document.createElement("select");
  sourceSelect.dataset.testid = "online-source-select";
  for (const src of ONLINE_CATALOG_SOURCES) {
    const opt = document.createElement("option");
    opt.value = src.id;
    opt.textContent = t(src.labelKey);
    sourceSelect.append(opt);
  }
  sourceSelect.value = DEFAULT_ONLINE_QUERY_PARAMS.source;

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
    cap.textContent = t(labelKey);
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
    String(MAX_TOTAL_LIMIT),
  );
  const zMinInput = makeNumberField(grid, "ui.online.z_min", "online-zmin-input", DEFAULT_ONLINE_QUERY_PARAMS.zMin, "0.05", "0", "20");
  const zMaxInput = makeNumberField(grid, "ui.online.z_max", "online-zmax-input", DEFAULT_ONLINE_QUERY_PARAMS.zMax, "0.1", "0.05", "20");

  // Expandable server & chunking settings (slice size, breathing delay, timeout, strategy).
  const settingsDetails = document.createElement("details");
  settingsDetails.className = "online-settings";
  settingsDetails.dataset.testid = "online-settings";
  const settingsSummary = document.createElement("summary");
  settingsSummary.textContent = t("ui.online.settings.title");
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
  modeCap.textContent = t("ui.online.slice_mode");
  const sliceModeSelect = document.createElement("select");
  sliceModeSelect.dataset.testid = "online-slice-mode-select";
  for (const [val, key] of [
    ["auto", "ui.online.slice_mode.auto"],
    ["sky", "ui.online.slice_mode.sky"],
    ["redshift", "ui.online.slice_mode.redshift"],
  ] as const) {
    const opt = document.createElement("option");
    opt.value = val;
    opt.textContent = t(key);
    sliceModeSelect.append(opt);
  }
  sliceModeSelect.value = DEFAULT_ONLINE_QUERY_PARAMS.sliceMode;
  modeWrap.append(modeCap, sliceModeSelect);
  settingsGrid.append(modeWrap);
  settingsDetails.append(settingsSummary, settingsGrid);

  const actionsRow = document.createElement("div");
  actionsRow.className = "online-actions";
  const fetchBtn = document.createElement("button");
  fetchBtn.type = "button";
  fetchBtn.className = "header-btn";
  fetchBtn.dataset.testid = "online-fetch-btn";
  fetchBtn.textContent = t("ui.online.fetch");

  const cancelBtn = document.createElement("button");
  cancelBtn.type = "button";
  cancelBtn.className = "header-btn";
  cancelBtn.dataset.testid = "online-cancel-btn";
  cancelBtn.textContent = t("ui.online.cancel");
  cancelBtn.disabled = true;
  actionsRow.append(fetchBtn, cancelBtn);

  const progressEl = document.createElement("progress");
  progressEl.className = "online-progress";
  progressEl.max = 100;
  progressEl.value = 0;
  progressEl.hidden = true;
  progressEl.dataset.testid = "online-progress";

  const status = document.createElement("p");
  status.className = "online-status";
  status.dataset.testid = "online-status";

  let activeAbort: AbortController | null = null;
  cancelBtn.addEventListener("click", () => {
    activeAbort?.abort();
  });

  fetchBtn.addEventListener("click", () => {
    const params: Required<OnlineQueryParams> = {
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
    };

    const controller = new AbortController();
    activeAbort = controller;
    fetchBtn.disabled = true;
    cancelBtn.disabled = false;
    progressEl.hidden = false;
    progressEl.value = 0;
    status.dataset.state = "loading";
    status.textContent = t("ui.online.fetching");

    const updateProgress = (ev: ChunkProgressEvent): void => {
      if (ev.phase === "fetching") {
        const pct = Math.min(99, Math.round(((ev.sliceIndex - 0.5) / ev.totalSlices) * 100));
        progressEl.value = Math.max(progressEl.value, pct);
        status.textContent = t("ui.online.progress.fetching", {
          slice: ev.sliceIndex,
          total: ev.totalSlices,
          loaded: ev.loadedObjects,
          target: ev.targetObjects,
        });
      } else if (ev.phase === "waiting") {
        const pct = Math.min(99, Math.round((ev.sliceIndex / ev.totalSlices) * 100));
        progressEl.value = pct;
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
    )
      .then(async (result) => {
        if (result.loadedObjects > 0 && callbacks.onPersistCache) {
          try {
            await callbacks.onPersistCache(params.source);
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
        cancelBtn.disabled = true;
      });
  });

  body.append(note, sourceLabel, sourceSelect, grid, settingsDetails, actionsRow, progressEl, status);
  container.append(titleBar, body);
}
