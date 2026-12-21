/**
 * Floating tool window for fetching public catalogs directly from SDSS DR17 and Gaia DR3.
 */

import { t } from "../i18n.js";
import {
  DEFAULT_ONLINE_QUERY_PARAMS,
  ONLINE_CATALOG_SOURCES,
  OnlineCatalogError,
  fetchOnlineCatalogCsv,
  type OnlineQueryParams,
  type OnlineSourceId,
} from "../onlineCatalogs.js";
import { createFloatingTitleBar } from "./floatingWindow.js";

export interface OnlineCatalogCallbacks {
  onLoadCsv: (csv: string) => number;
}

/** Mounts interactive query controls inside `container` and wires live fetching. */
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

  const grid = document.createElement("div");
  grid.className = "online-grid";

  const makeNumberField = (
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
    grid.append(wrap);
    return input;
  };

  const raInput = makeNumberField("ui.online.ra", "online-ra-input", DEFAULT_ONLINE_QUERY_PARAMS.raDeg, "0.5", "0", "360");
  const decInput = makeNumberField("ui.online.dec", "online-dec-input", DEFAULT_ONLINE_QUERY_PARAMS.decDeg, "0.5", "-90", "90");
  const radiusInput = makeNumberField("ui.online.radius", "online-radius-input", DEFAULT_ONLINE_QUERY_PARAMS.radiusDeg, "1", "0.1", "180");
  const limitInput = makeNumberField("ui.online.limit", "online-limit-input", DEFAULT_ONLINE_QUERY_PARAMS.limit, "100", "1", "20000");
  const zMinInput = makeNumberField("ui.online.z_min", "online-zmin-input", DEFAULT_ONLINE_QUERY_PARAMS.zMin, "0.05", "0", "20");
  const zMaxInput = makeNumberField("ui.online.z_max", "online-zmax-input", DEFAULT_ONLINE_QUERY_PARAMS.zMax, "0.1", "0.05", "20");

  const fetchBtn = document.createElement("button");
  fetchBtn.type = "button";
  fetchBtn.className = "header-btn";
  fetchBtn.dataset.testid = "online-fetch-btn";
  fetchBtn.textContent = t("ui.online.fetch");

  const status = document.createElement("p");
  status.className = "online-status";
  status.dataset.testid = "online-status";

  fetchBtn.addEventListener("click", () => {
    const params: OnlineQueryParams = {
      source: sourceSelect.value as OnlineSourceId,
      raDeg: Number(raInput.value),
      decDeg: Number(decInput.value),
      radiusDeg: Number(radiusInput.value),
      zMin: Number(zMinInput.value),
      zMax: Number(zMaxInput.value),
      limit: Number(limitInput.value),
    };

    fetchBtn.disabled = true;
    status.dataset.state = "loading";
    status.textContent = t("ui.online.fetching");

    void fetchOnlineCatalogCsv(params)
      .then((csv) => {
        const count = callbacks.onLoadCsv(csv);
        const meta = ONLINE_CATALOG_SOURCES.find((s) => s.id === params.source);
        const sourceLabelText = meta ? t(meta.labelKey) : params.source;
        status.dataset.state = "ready";
        status.textContent = t("ui.online.success", {
          count,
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
        fetchBtn.disabled = false;
      });
  });

  body.append(note, sourceLabel, sourceSelect, grid, fetchBtn, status);
  container.append(titleBar, body);
}
