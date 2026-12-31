/**
 * Floating "Filtres" window providing non-destructive, multi-criteria visual filtering across
 * cosmic epoch (`t_L`), apparent/absolute magnitude (`m`, `M`), distance (`pc` / `Mpc`),
 * redshift (`z`), color index (`BP-RP` / `B-V`), and Harvard spectral classes (`O/B/A/F/G/K/M`),
 * plus 1-click naked-eye and galactic-disk presets.
 */

import { t } from "../i18n.js";
import { estimateSpectralInfo } from "../starNames.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";
import type { EpochSliceState } from "./types.js";

export const SPECTRAL_CLASSES = ["O", "B", "A", "F", "G", "K", "M"] as const;
export type SpectralClass = (typeof SPECTRAL_CLASSES)[number];

export interface CatalogFilterState {
  magMin: number | null;
  magMax: number | null;
  absMagMin: number | null;
  absMagMax: number | null;
  distMin: number | null;
  distMax: number | null;
  zMin: number | null;
  zMax: number | null;
  colorMin: number | null;
  colorMax: number | null;
  /** Empty array = all spectral classes allowed. */
  spectralClasses: SpectralClass[];
  /** When `true`, excluded objects are completely hidden instead of dimmed. */
  isolate: boolean;
  /** When `true`, objects lacking a value for an active criterion are excluded. */
  hideMissing: boolean;
}

export const DEFAULT_FILTER_STATE: CatalogFilterState = {
  magMin: null,
  magMax: null,
  absMagMin: null,
  absMagMax: null,
  distMin: null,
  distMax: null,
  zMin: null,
  zMax: null,
  colorMin: null,
  colorMax: null,
  spectralClasses: [],
  isolate: true,
  hideMissing: true,
};

export interface FilterScalarBuffers {
  magnitude?: Float32Array;
  absMagnitude?: Float32Array;
  distance?: Float32Array;
  redshift?: Float32Array;
  colorIndex?: Float32Array;
  lookbackGyr?: Float32Array;
}

export function hasActiveCatalogFilters(
  filters: CatalogFilterState,
  epoch: EpochSliceState,
): boolean {
  return (
    epoch.enabled ||
    filters.magMin !== null ||
    filters.magMax !== null ||
    filters.absMagMin !== null ||
    filters.absMagMax !== null ||
    filters.distMin !== null ||
    filters.distMax !== null ||
    filters.zMin !== null ||
    filters.zMax !== null ||
    filters.colorMin !== null ||
    filters.colorMax !== null ||
    filters.spectralClasses.length > 0
  );
}

/**
 * Evaluates a combined non-destructive `Uint8Array` visibility mask (`1` = kept, `0` = excluded)
 * over `count` objects using all active filter criteria and optional epoch slice.
 */
export function evaluateCatalogFilterMask(
  count: number,
  filters: CatalogFilterState,
  epoch: EpochSliceState,
  buffers: FilterScalarBuffers,
): { mask: Uint8Array | null; matched: number } {
  if (count <= 0 || !hasActiveCatalogFilters(filters, epoch)) {
    return { mask: null, matched: count };
  }
  const mask = new Uint8Array(count);
  const checkRange = (
    buf: Float32Array | undefined,
    i: number,
    minVal: number | null,
    maxVal: number | null,
  ): boolean => {
    if (minVal === null && maxVal === null) return true;
    if (!buf || i >= buf.length) return !filters.hideMissing;
    const v = buf[i];
    if (!Number.isFinite(v)) return !filters.hideMissing;
    if (minVal !== null && v < minVal) return false;
    if (maxVal !== null && v > maxVal) return false;
    return true;
  };
  const spSet =
    filters.spectralClasses.length > 0 ? new Set<string>(filters.spectralClasses) : null;
  const epochLo = Math.min(epoch.minGyr, epoch.maxGyr);
  const epochHi = Math.max(epoch.minGyr, epoch.maxGyr);

  let matched = 0;
  for (let i = 0; i < count; i += 1) {
    if (epoch.enabled) {
      const lb = buffers.lookbackGyr;
      if (!lb || i >= lb.length || !Number.isFinite(lb[i]) || lb[i] < epochLo || lb[i] > epochHi) {
        continue;
      }
    }
    if (!checkRange(buffers.magnitude, i, filters.magMin, filters.magMax)) continue;
    if (!checkRange(buffers.absMagnitude, i, filters.absMagMin, filters.absMagMax)) continue;
    if (!checkRange(buffers.distance, i, filters.distMin, filters.distMax)) continue;
    if (!checkRange(buffers.redshift, i, filters.zMin, filters.zMax)) continue;
    if (!checkRange(buffers.colorIndex, i, filters.colorMin, filters.colorMax)) continue;
    if (spSet) {
      const ci = buffers.colorIndex;
      if (!ci || i >= ci.length || !Number.isFinite(ci[i])) {
        if (filters.hideMissing) continue;
      } else {
        const spec = estimateSpectralInfo(ci[i]);
        if (!spec || !spSet.has(spec.spectralClass)) continue;
      }
    }
    mask[i] = 1;
    matched += 1;
  }
  return { mask, matched };
}

export type FilterPresetId = "naked_eye" | "galactic_disk" | "spiral_arms";

export interface FiltersWindowCallbacks {
  onFiltersChange: (next: CatalogFilterState) => void;
  onEpochChange: (next: EpochSliceState) => void;
  onApplyPreset: (preset: FilterPresetId) => void;
}

export interface FiltersWindowController {
  setSpatialMode: (mode: "cosmology" | "galactic_pc") => void;
  setEpochState: (state: EpochSliceState, maxGyr: number | null) => void;
  setFiltersState: (state: CatalogFilterState) => void;
  setMatchSummary: (matched: number | null, total: number) => void;
  refreshLocale: () => void;
}

function parseOptionalNumber(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const n = Number(trimmed);
  return Number.isFinite(n) ? n : null;
}

export function mountFiltersWindow(
  container: HTMLElement,
  onClose: () => void,
  callbacks: FiltersWindowCallbacks,
): FiltersWindowController {
  container.replaceChildren();
  const titleBar = createFloatingTitleBar(container, t("ui.filters.title"), onClose);
  const body = document.createElement("div");
  body.className = "floating-body filters-body";

  const i18nUpdaters: (() => void)[] = [
    () => updateFloatingTitleBar(container, t("ui.filters.title")),
  ];
  const bindText = (el: HTMLElement, key: string): void => {
    el.textContent = t(key);
    i18nUpdaters.push(() => {
      el.textContent = t(key);
    });
  };

  const state: CatalogFilterState = {
    ...DEFAULT_FILTER_STATE,
    spectralClasses: [],
  };
  let epochState: EpochSliceState = { enabled: false, minGyr: 0, maxGyr: 14, isolate: false };
  let spatialMode: "cosmology" | "galactic_pc" = "cosmology";
  let lastMatched: number | null = null;
  let lastTotal = 0;

  // Quick presets for realistic starfield checks
  const presetSection = document.createElement("div");
  presetSection.className = "filter-presets";
  const nakedEyeBtn = document.createElement("button");
  nakedEyeBtn.type = "button";
  nakedEyeBtn.className = "header-btn";
  nakedEyeBtn.dataset.testid = "filter-preset-naked-eye";
  bindText(nakedEyeBtn, "ui.filters.preset.naked_eye");
  nakedEyeBtn.addEventListener("click", () => callbacks.onApplyPreset("naked_eye"));

  const diskBtn = document.createElement("button");
  diskBtn.type = "button";
  diskBtn.className = "header-btn";
  diskBtn.dataset.testid = "filter-preset-disk";
  bindText(diskBtn, "ui.filters.preset.disk");
  diskBtn.addEventListener("click", () => callbacks.onApplyPreset("galactic_disk"));

  const spiralBtn = document.createElement("button");
  spiralBtn.type = "button";
  spiralBtn.className = "header-btn filter-preset-wide";
  spiralBtn.dataset.testid = "filter-preset-spiral-arms";
  bindText(spiralBtn, "ui.filters.preset.spiral_arms");
  spiralBtn.addEventListener("click", () => callbacks.onApplyPreset("spiral_arms"));

  presetSection.append(nakedEyeBtn, diskBtn, spiralBtn);
  body.append(presetSection);

  const mwTipWrap = document.createElement("div");
  mwTipWrap.className = "filter-mw-tip";
  mwTipWrap.dataset.testid = "filter-mw-tip";
  const mwTipTitle = document.createElement("div");
  mwTipTitle.className = "filter-mw-tip-title";
  bindText(mwTipTitle, "ui.filters.mw_tip.title");
  const mwTipList = document.createElement("ul");
  mwTipList.className = "filter-mw-tip-list";
  for (const key of [
    "ui.filters.mw_tip.bias",
    "ui.filters.mw_tip.arms",
    "ui.filters.mw_tip.bulge",
    "ui.filters.mw_tip.dust",
  ]) {
    const li = document.createElement("li");
    bindText(li, key);
    mwTipList.append(li);
  }
  mwTipWrap.append(mwTipTitle, mwTipList);

  const makePair = (
    titleKey: string,
    minTestId: string,
    maxTestId: string,
    step: string,
    onChange: (lo: number | null, hi: number | null) => void,
  ): { wrap: HTMLElement; titleEl: HTMLElement; minInput: HTMLInputElement; maxInput: HTMLInputElement } => {
    const wrap = document.createElement("div");
    wrap.className = "filter-group";
    const titleEl = document.createElement("div");
    titleEl.className = "colors-section-title";
    bindText(titleEl, titleKey);
    const grid = document.createElement("div");
    grid.className = "colors-two-col";

    const mkInput = (lblKey: string, testId: string): HTMLInputElement => {
      const col = document.createElement("label");
      col.className = "color-control-col";
      const sp = document.createElement("span");
      bindText(sp, lblKey);
      const inp = document.createElement("input");
      inp.type = "number";
      inp.step = step;
      inp.placeholder = "—";
      inp.dataset.testid = testId;
      col.append(sp, inp);
      grid.append(col);
      return inp;
    };
    const minInput = mkInput("ui.filters.min", minTestId);
    const maxInput = mkInput("ui.filters.max", maxTestId);
    const emit = (): void => onChange(parseOptionalNumber(minInput.value), parseOptionalNumber(maxInput.value));
    minInput.addEventListener("input", emit);
    maxInput.addEventListener("input", emit);
    wrap.append(titleEl, grid);
    return { wrap, titleEl, minInput, maxInput };
  };

  const emitFilters = (): void => {
    callbacks.onFiltersChange({
      ...state,
      spectralClasses: [...state.spectralClasses],
    });
  };

  const magPair = makePair(
    "ui.filters.mag",
    "filter-mag-min",
    "filter-mag-max",
    "0.1",
    (lo, hi) => {
      state.magMin = lo;
      state.magMax = hi;
      emitFilters();
    },
  );
  const absMagPair = makePair(
    "ui.filters.abs_mag",
    "filter-abs-mag-min",
    "filter-abs-mag-max",
    "0.1",
    (lo, hi) => {
      state.absMagMin = lo;
      state.absMagMax = hi;
      emitFilters();
    },
  );
  const distPair = makePair(
    "ui.filters.distance_mpc",
    "filter-dist-min",
    "filter-dist-max",
    "any",
    (lo, hi) => {
      state.distMin = lo;
      state.distMax = hi;
      emitFilters();
    },
  );
  const zPair = makePair(
    "ui.filters.redshift",
    "filter-z-min",
    "filter-z-max",
    "0.05",
    (lo, hi) => {
      state.zMin = lo;
      state.zMax = hi;
      emitFilters();
    },
  );
  const colorPair = makePair(
    "ui.filters.color_index",
    "filter-color-min",
    "filter-color-max",
    "0.05",
    (lo, hi) => {
      state.colorMin = lo;
      state.colorMax = hi;
      emitFilters();
    },
  );

  // Spectral class selector chips
  const spectralWrap = document.createElement("div");
  spectralWrap.className = "filter-group";
  const spectralTitle = document.createElement("div");
  spectralTitle.className = "colors-section-title";
  bindText(spectralTitle, "ui.filters.spectral");
  const spectralRow = document.createElement("div");
  spectralRow.className = "spectral-chips";
  const spectralBtns = new Map<SpectralClass, HTMLButtonElement>();
  for (const cls of SPECTRAL_CLASSES) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "spectral-chip";
    btn.textContent = cls;
    btn.dataset.testid = `filter-spectral-${cls}`;
    btn.addEventListener("click", () => {
      const idx = state.spectralClasses.indexOf(cls);
      if (idx >= 0) state.spectralClasses.splice(idx, 1);
      else state.spectralClasses.push(cls);
      btn.classList.toggle("active", idx < 0);
      emitFilters();
    });
    spectralBtns.set(cls, btn);
    spectralRow.append(btn);
  }
  spectralWrap.append(spectralTitle, spectralRow);

  // Cosmic epoch slice (synchronized with sidebar controls)
  const epochWrap = document.createElement("div");
  epochWrap.className = "filter-group";
  const epochTitle = document.createElement("div");
  epochTitle.className = "colors-section-title";
  bindText(epochTitle, "ui.epoch.title");
  const epochEnableRow = document.createElement("label");
  epochEnableRow.className = "checkbox-row";
  const epochEnableBox = document.createElement("input");
  epochEnableBox.type = "checkbox";
  epochEnableBox.dataset.testid = "filter-epoch-toggle";
  const epochEnableLbl = document.createElement("span");
  bindText(epochEnableLbl, "ui.epoch.enable");
  epochEnableRow.append(epochEnableBox, epochEnableLbl);
  const epochGrid = document.createElement("div");
  epochGrid.className = "colors-two-col";
  const mkEpochNum = (lblKey: string, testId: string): HTMLInputElement => {
    const col = document.createElement("label");
    col.className = "color-control-col";
    const sp = document.createElement("span");
    bindText(sp, lblKey);
    const inp = document.createElement("input");
    inp.type = "number";
    inp.min = "0";
    inp.step = "0.1";
    inp.dataset.testid = testId;
    col.append(sp, inp);
    epochGrid.append(col);
    return inp;
  };
  const epochMinInp = mkEpochNum("ui.epoch.min_label", "filter-epoch-min");
  const epochMaxInp = mkEpochNum("ui.epoch.max_label", "filter-epoch-max");
  const syncEpochDisabled = (): void => {
    epochMinInp.disabled = !epochState.enabled;
    epochMaxInp.disabled = !epochState.enabled;
  };
  const emitEpoch = (): void => {
    epochState.isolate = state.isolate;
    syncEpochDisabled();
    callbacks.onEpochChange({ ...epochState });
  };
  epochEnableBox.addEventListener("change", () => {
    epochState.enabled = epochEnableBox.checked;
    emitEpoch();
  });
  epochMinInp.addEventListener("input", () => {
    const v = parseOptionalNumber(epochMinInp.value);
    if (v !== null) {
      epochState.minGyr = Math.max(0, v);
      emitEpoch();
    }
  });
  epochMaxInp.addEventListener("input", () => {
    const v = parseOptionalNumber(epochMaxInp.value);
    if (v !== null) {
      epochState.maxGyr = Math.max(0, v);
      emitEpoch();
    }
  });
  epochWrap.append(epochTitle, epochEnableRow, epochGrid);

  // Isolate / missing-value toggles
  const isolateRow = document.createElement("label");
  isolateRow.className = "checkbox-row";
  const isolateBox = document.createElement("input");
  isolateBox.type = "checkbox";
  isolateBox.checked = state.isolate;
  isolateBox.dataset.testid = "filter-isolate-toggle";
  const isolateLbl = document.createElement("span");
  bindText(isolateLbl, "ui.filters.isolate");
  isolateBox.addEventListener("change", () => {
    state.isolate = isolateBox.checked;
    epochState.isolate = state.isolate;
    emitFilters();
  });
  isolateRow.append(isolateBox, isolateLbl);

  const missingRow = document.createElement("label");
  missingRow.className = "checkbox-row";
  const missingBox = document.createElement("input");
  missingBox.type = "checkbox";
  missingBox.checked = state.hideMissing;
  missingBox.dataset.testid = "filter-hide-missing-toggle";
  const missingLbl = document.createElement("span");
  bindText(missingLbl, "ui.filters.hide_missing");
  missingBox.addEventListener("change", () => {
    state.hideMissing = missingBox.checked;
    emitFilters();
  });
  missingRow.append(missingBox, missingLbl);

  const statusEl = document.createElement("p");
  statusEl.className = "drop-hint";
  statusEl.dataset.testid = "filter-status";

  const resetBtn = document.createElement("button");
  resetBtn.type = "button";
  resetBtn.className = "header-btn";
  resetBtn.dataset.testid = "filter-reset-btn";
  bindText(resetBtn, "ui.filters.reset");
  resetBtn.addEventListener("click", () => {
    Object.assign(state, DEFAULT_FILTER_STATE, { spectralClasses: [] });
    epochState = { ...epochState, enabled: false };
    syncInputs();
    emitEpoch();
    emitFilters();
  });

  const syncModeVisibility = (): void => {
    const isGalactic = spatialMode === "galactic_pc";
    distPair.titleEl.textContent = t(
      isGalactic ? "ui.filters.distance_pc" : "ui.filters.distance_mpc",
    );
    zPair.wrap.hidden = isGalactic;
    epochWrap.hidden = isGalactic;
    colorPair.wrap.hidden = !isGalactic;
    spectralWrap.hidden = !isGalactic;
    spiralBtn.hidden = !isGalactic;
    mwTipWrap.hidden = !isGalactic;
  };

  const syncInputs = (): void => {
    const setVal = (el: HTMLInputElement, v: number | null): void => {
      el.value = v === null ? "" : String(v);
    };
    setVal(magPair.minInput, state.magMin);
    setVal(magPair.maxInput, state.magMax);
    setVal(absMagPair.minInput, state.absMagMin);
    setVal(absMagPair.maxInput, state.absMagMax);
    setVal(distPair.minInput, state.distMin);
    setVal(distPair.maxInput, state.distMax);
    setVal(zPair.minInput, state.zMin);
    setVal(zPair.maxInput, state.zMax);
    setVal(colorPair.minInput, state.colorMin);
    setVal(colorPair.maxInput, state.colorMax);
    isolateBox.checked = state.isolate;
    missingBox.checked = state.hideMissing;
    for (const [cls, btn] of spectralBtns.entries()) {
      btn.classList.toggle("active", state.spectralClasses.includes(cls));
    }
    epochEnableBox.checked = epochState.enabled;
    epochMinInp.value = String(Number(epochState.minGyr.toFixed(2)));
    epochMaxInp.value = String(Number(epochState.maxGyr.toFixed(2)));
    syncEpochDisabled();
    syncModeVisibility();
  };

  const renderSummary = (): void => {
    if (lastTotal === 0) {
      statusEl.textContent = t("ui.filters.empty");
      return;
    }
    if (lastMatched === null || !hasActiveCatalogFilters(state, epochState)) {
      statusEl.textContent = t("ui.filters.summary_all", { total: lastTotal });
      return;
    }
    statusEl.textContent = t("ui.filters.summary", {
      matched: lastMatched,
      total: lastTotal,
    });
  };

  body.append(
    magPair.wrap,
    absMagPair.wrap,
    distPair.wrap,
    zPair.wrap,
    colorPair.wrap,
    spectralWrap,
    epochWrap,
    isolateRow,
    missingRow,
    mwTipWrap,
    statusEl,
    resetBtn,
  );
  container.append(titleBar, body);
  syncInputs();
  renderSummary();

  return {
    setSpatialMode: (mode) => {
      spatialMode = mode;
      syncModeVisibility();
    },
    setEpochState: (next, maxGyr) => {
      epochState = { ...next };
      if (maxGyr !== null && Number.isFinite(maxGyr) && maxGyr > 0) {
        epochMinInp.max = String(Number(maxGyr.toFixed(2)));
        epochMaxInp.max = String(Number(maxGyr.toFixed(2)));
      }
      epochEnableBox.checked = epochState.enabled;
      epochMinInp.value = String(Number(epochState.minGyr.toFixed(2)));
      epochMaxInp.value = String(Number(epochState.maxGyr.toFixed(2)));
      syncEpochDisabled();
      renderSummary();
    },
    setFiltersState: (next) => {
      Object.assign(state, next, { spectralClasses: [...next.spectralClasses] });
      syncInputs();
      renderSummary();
    },
    setMatchSummary: (matched, total) => {
      lastMatched = matched;
      lastTotal = total;
      renderSummary();
    },
    refreshLocale: () => {
      for (const fn of i18nUpdaters) fn();
      syncModeVisibility();
      renderSummary();
    },
  };
}
