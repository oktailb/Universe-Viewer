/**
 * Floating "Couleurs & rendu" window managing the display palette, per-object
 * scalar colorization (`z`, comoving distance, apparent/absolute magnitude, A/B diff),
 * colormap LUTs, linear/log scaling, point size/opacity, additive density blending,
 * and live gradient legend bar.
 */

import { t } from "../i18n.js";
import {
  DEFAULT_RENDER_APPEARANCE,
  buildColormapGradientCss,
  sanitizeRenderAppearance,
  type ColorByMode,
  type ColorScaleMode,
  type ColormapPreset,
  type RenderAppearance,
  type ScalarBounds,
} from "../renderer/colormap.js";
import {
  DEFAULT_DISPLAY_PALETTE,
  sanitizeDisplayPalette,
  type DisplayPalette,
} from "../renderer/index.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";

const COLOR_BY_OPTIONS: readonly { value: ColorByMode; labelKey: string }[] = [
  { value: "solid", labelKey: "ui.colors.by.solid" },
  { value: "redshift", labelKey: "ui.colors.by.redshift" },
  { value: "distance", labelKey: "ui.colors.by.distance" },
  { value: "magnitude", labelKey: "ui.colors.by.magnitude" },
  { value: "abs_magnitude", labelKey: "ui.colors.by.abs_magnitude" },
  { value: "color_index", labelKey: "ui.colors.by.color_index" },
  { value: "ab_diff", labelKey: "ui.colors.by.ab_diff" },
];

const COLORMAP_OPTIONS: readonly { value: ColormapPreset; labelKey: string }[] = [
  { value: "spectrum", labelKey: "ui.colors.palette.spectrum" },
  { value: "viridis", labelKey: "ui.colors.palette.viridis" },
  { value: "plasma", labelKey: "ui.colors.palette.plasma" },
  { value: "thermal", labelKey: "ui.colors.palette.thermal" },
  { value: "doppler", labelKey: "ui.colors.palette.doppler" },
  { value: "stellar_bv", labelKey: "ui.colors.palette.stellar_bv" },
];

const SCALE_OPTIONS: readonly { value: ColorScaleMode; labelKey: string }[] = [
  { value: "linear", labelKey: "ui.colors.scale.linear" },
  { value: "log", labelKey: "ui.colors.scale.log" },
];

const PALETTE_PICKERS: readonly { key: keyof DisplayPalette; labelKey: string }[] = [
  { key: "modelA", labelKey: "ui.colors.model_a" },
  { key: "modelB", labelKey: "ui.colors.model_b" },
  { key: "background", labelKey: "ui.colors.background" },
  { key: "hypercube", labelKey: "ui.colors.hypercube" },
];

const POINT_SIZE_MIN = 0.8;
const POINT_SIZE_MAX = 6.0;
const POINT_SIZE_STEP = 0.2;
const OPACITY_MIN = 0.05;
const OPACITY_MAX = 1.0;
const OPACITY_STEP = 0.05;

function formatBoundValue(value: number, mode: ColorByMode): string {
  if (!Number.isFinite(value)) {
    return "—";
  }
  const abs = Math.abs(value);
  if (mode === "distance") {
    return abs >= 100 ? Math.round(value).toString() : value.toFixed(1);
  }
  if (mode === "ab_diff") {
    return abs >= 10 ? value.toFixed(1) : value.toFixed(2);
  }
  if (mode === "magnitude" || mode === "abs_magnitude") {
    return value.toFixed(1);
  }
  return abs >= 10 ? value.toFixed(2) : value.toFixed(3);
}

function unitForColorBy(mode: ColorByMode, distanceUnit: "Mpc" | "pc" = "Mpc"): string {
  switch (mode) {
    case "distance":
      return distanceUnit;
    case "ab_diff":
      return "%";
    case "magnitude":
    case "abs_magnitude":
    case "color_index":
      return "mag";
    case "redshift":
      return "z";
    default:
      return "";
  }
}

export interface ColorsWindowCallbacks {
  onPaletteChange: (palette: DisplayPalette) => void;
  onAppearanceChange: (appearance: RenderAppearance) => void;
}

export interface ColorsWindowController {
  updateLegend: (bounds: ScalarBounds | null, appearance: RenderAppearance) => void;
  setDistanceUnit?: (unit: "Mpc" | "pc") => void;
  setPalette: (next: DisplayPalette) => void;
  setAppearance: (next: RenderAppearance) => void;
  refreshLocale: () => void;
}

const PALETTE_STORAGE_KEY = "uv3.palette";
const APPEARANCE_STORAGE_KEY = "uv3.appearance";

function loadStoredJson<T>(key: string, sanitize: (raw: unknown) => T, fallback: T): T {
  try {
    if (typeof window !== "undefined" && window.localStorage) {
      const raw = window.localStorage.getItem(key);
      if (raw) {
        return sanitize(JSON.parse(raw));
      }
    }
  } catch {
    // Ignore storage/parse failures in restricted contexts.
  }
  return { ...fallback };
}

function saveStoredJson(key: string, value: unknown): void {
  try {
    if (typeof window !== "undefined" && window.localStorage) {
      window.localStorage.setItem(key, JSON.stringify(value));
    }
  } catch {
    // Ignore storage errors in restricted contexts.
  }
}

export function mountColorsWindow(
  container: HTMLElement,
  onClose: () => void,
  callbacks: ColorsWindowCallbacks,
): ColorsWindowController {
  container.innerHTML = "";
  const palette: DisplayPalette = loadStoredJson(
    PALETTE_STORAGE_KEY,
    sanitizeDisplayPalette,
    DEFAULT_DISPLAY_PALETTE,
  );
  const appearance: RenderAppearance = loadStoredJson(
    APPEARANCE_STORAGE_KEY,
    sanitizeRenderAppearance,
    DEFAULT_RENDER_APPEARANCE,
  );
  let lastBounds: ScalarBounds | null = null;
  const i18nUpdaters: (() => void)[] = [
    () => updateFloatingTitleBar(container, t("ui.colors.title")),
  ];
  const bindText = (el: HTMLElement, key: string): void => {
    el.textContent = t(key);
    i18nUpdaters.push(() => {
      el.textContent = t(key);
    });
  };

  const titleBar = createFloatingTitleBar(container, t("ui.colors.title"), onClose);
  const body = document.createElement("div");
  body.className = "floating-body colors-body";

  // 1. Solid theme pickers (model A, model B, background, hypercube selection).
  const pickerInputs: Partial<Record<keyof DisplayPalette, HTMLInputElement>> = {};
  for (const { key, labelKey } of PALETTE_PICKERS) {
    const row = document.createElement("label");
    row.className = "color-row";
    const text = document.createElement("span");
    bindText(text, labelKey);
    const picker = document.createElement("input");
    picker.type = "color";
    picker.value = palette[key];
    picker.dataset.testid = `color-picker-${key}`;
    picker.addEventListener("input", () => {
      palette[key] = picker.value;
      saveStoredJson(PALETTE_STORAGE_KEY, palette);
      callbacks.onPaletteChange({ ...palette });
    });
    pickerInputs[key] = picker;
    row.append(text, picker);
    body.append(row);
  }

  // 2. Scientific color mapping & point-cloud appearance controls.
  const sectionTitle = document.createElement("div");
  sectionTitle.className = "colors-section-title";
  bindText(sectionTitle, "ui.colors.mapping.title");
  body.append(sectionTitle);

  const colorByRow = document.createElement("label");
  colorByRow.className = "color-control-col";
  const colorByLbl = document.createElement("span");
  bindText(colorByLbl, "ui.colors.by.label");
  const colorBySelect = document.createElement("select");
  colorBySelect.dataset.testid = "color-by-select";
  for (const opt of COLOR_BY_OPTIONS) {
    const option = document.createElement("option");
    option.value = opt.value;
    bindText(option, opt.labelKey);
    colorBySelect.append(option);
  }
  colorBySelect.value = appearance.colorBy;
  colorByRow.append(colorByLbl, colorBySelect);
  body.append(colorByRow);

  const cmapScaleGrid = document.createElement("div");
  cmapScaleGrid.className = "colors-two-col";

  const colormapRow = document.createElement("label");
  colormapRow.className = "color-control-col";
  const colormapLbl = document.createElement("span");
  bindText(colormapLbl, "ui.colors.palette.label");
  const colormapSelect = document.createElement("select");
  colormapSelect.dataset.testid = "colormap-select";
  for (const opt of COLORMAP_OPTIONS) {
    const option = document.createElement("option");
    option.value = opt.value;
    bindText(option, opt.labelKey);
    colormapSelect.append(option);
  }
  colormapSelect.value = appearance.colormap;
  colormapRow.append(colormapLbl, colormapSelect);

  const scaleRow = document.createElement("label");
  scaleRow.className = "color-control-col";
  const scaleLbl = document.createElement("span");
  bindText(scaleLbl, "ui.colors.scale.label");
  const scaleSelect = document.createElement("select");
  scaleSelect.dataset.testid = "color-scale-select";
  for (const opt of SCALE_OPTIONS) {
    const option = document.createElement("option");
    option.value = opt.value;
    bindText(option, opt.labelKey);
    scaleSelect.append(option);
  }
  scaleSelect.value = appearance.scale;
  scaleRow.append(scaleLbl, scaleSelect);

  cmapScaleGrid.append(colormapRow, scaleRow);
  body.append(cmapScaleGrid);

  // Point size slider
  const sizeWrap = document.createElement("label");
  sizeWrap.className = "color-slider-row";
  const sizeHeader = document.createElement("span");
  sizeHeader.className = "color-slider-head";
  const sizeText = document.createElement("span");
  bindText(sizeText, "ui.colors.point_size");
  const sizeValEl = document.createElement("strong");
  sizeValEl.dataset.testid = "point-size-val";
  sizeHeader.append(sizeText, sizeValEl);
  const sizeInput = document.createElement("input");
  sizeInput.type = "range";
  sizeInput.min = String(POINT_SIZE_MIN);
  sizeInput.max = String(POINT_SIZE_MAX);
  sizeInput.step = String(POINT_SIZE_STEP);
  sizeInput.value = String(appearance.pointSizePx);
  sizeInput.dataset.testid = "point-size-input";
  sizeWrap.append(sizeHeader, sizeInput);
  body.append(sizeWrap);

  // Opacity slider
  const opacityWrap = document.createElement("label");
  opacityWrap.className = "color-slider-row";
  const opacityHeader = document.createElement("span");
  opacityHeader.className = "color-slider-head";
  const opacityText = document.createElement("span");
  bindText(opacityText, "ui.colors.opacity");
  const opacityValEl = document.createElement("strong");
  opacityValEl.dataset.testid = "point-opacity-val";
  opacityHeader.append(opacityText, opacityValEl);
  const opacityInput = document.createElement("input");
  opacityInput.type = "range";
  opacityInput.min = String(OPACITY_MIN);
  opacityInput.max = String(OPACITY_MAX);
  opacityInput.step = String(OPACITY_STEP);
  opacityInput.value = String(appearance.opacity);
  opacityInput.dataset.testid = "point-opacity-input";
  opacityWrap.append(opacityHeader, opacityInput);
  body.append(opacityWrap);

  // Additive density blending checkbox
  const additiveRow = document.createElement("label");
  additiveRow.className = "checkbox-row";
  const additiveBox = document.createElement("input");
  additiveBox.type = "checkbox";
  additiveBox.checked = appearance.additive;
  additiveBox.dataset.testid = "additive-blend-toggle";
  const additiveLbl = document.createElement("span");
  bindText(additiveLbl, "ui.colors.additive");
  additiveRow.append(additiveBox, additiveLbl);
  body.append(additiveRow);

  // Magnitude-scaled point sizing checkbox
  const sizeByMagRow = document.createElement("label");
  sizeByMagRow.className = "checkbox-row";
  const sizeByMagBox = document.createElement("input");
  sizeByMagBox.type = "checkbox";
  sizeByMagBox.checked = Boolean(appearance.sizeByMagnitude);
  sizeByMagBox.dataset.testid = "size-by-mag-toggle";
  const sizeByMagLbl = document.createElement("span");
  bindText(sizeByMagLbl, "ui.colors.size_by_mag");
  sizeByMagRow.append(sizeByMagBox, sizeByMagLbl);
  body.append(sizeByMagRow);

  // Live gradient legend box
  const legendBox = document.createElement("div");
  legendBox.className = "color-legend-box";
  legendBox.dataset.testid = "color-legend";
  legendBox.hidden = true;
  const legendBar = document.createElement("div");
  legendBar.className = "color-legend-bar";
  const legendTicks = document.createElement("div");
  legendTicks.className = "color-legend-ticks";
  const legendLeft = document.createElement("span");
  const legendUnit = document.createElement("span");
  const legendRight = document.createElement("span");
  legendTicks.append(legendLeft, legendUnit, legendRight);
  const legendNote = document.createElement("p");
  legendNote.className = "color-legend-note";
  legendNote.hidden = true;
  legendBox.append(legendBar, legendTicks, legendNote);
  body.append(legendBox);

  const syncControlReadouts = (): void => {
    const isSolid = appearance.colorBy === "solid";
    colormapSelect.disabled = isSolid;
    scaleSelect.disabled = isSolid;
    sizeValEl.textContent = `${appearance.pointSizePx.toFixed(1)} px`;
    opacityValEl.textContent = `${Math.round(appearance.opacity * 100)} %`;
    legendBar.style.background = buildColormapGradientCss(appearance.colormap);
  };

  const syncFormControls = (): void => {
    for (const k of Object.keys(DEFAULT_DISPLAY_PALETTE) as (keyof DisplayPalette)[]) {
      const inp = pickerInputs[k];
      if (inp) inp.value = palette[k];
    }
    colorBySelect.value = appearance.colorBy;
    colormapSelect.value = appearance.colormap;
    scaleSelect.value = appearance.scale;
    sizeInput.value = String(appearance.pointSizePx);
    opacityInput.value = String(appearance.opacity);
    additiveBox.checked = appearance.additive;
    sizeByMagBox.checked = Boolean(appearance.sizeByMagnitude);
    syncControlReadouts();
  };

  const emitAppearance = (): void => {
    syncControlReadouts();
    saveStoredJson(APPEARANCE_STORAGE_KEY, appearance);
    callbacks.onAppearanceChange({ ...appearance });
  };

  colorBySelect.addEventListener("change", () => {
    appearance.colorBy = colorBySelect.value as ColorByMode;
    emitAppearance();
  });
  colormapSelect.addEventListener("change", () => {
    appearance.colormap = colormapSelect.value as ColormapPreset;
    emitAppearance();
  });
  scaleSelect.addEventListener("change", () => {
    appearance.scale = scaleSelect.value as ColorScaleMode;
    emitAppearance();
  });
  sizeInput.addEventListener("input", () => {
    appearance.pointSizePx = Number.parseFloat(sizeInput.value) || DEFAULT_RENDER_APPEARANCE.pointSizePx;
    emitAppearance();
  });
  opacityInput.addEventListener("input", () => {
    appearance.opacity = Number.parseFloat(opacityInput.value) || DEFAULT_RENDER_APPEARANCE.opacity;
    emitAppearance();
  });
  additiveBox.addEventListener("change", () => {
    appearance.additive = additiveBox.checked;
    emitAppearance();
  });
  sizeByMagBox.addEventListener("change", () => {
    appearance.sizeByMagnitude = sizeByMagBox.checked;
    emitAppearance();
  });

  const resetBtn = document.createElement("button");
  resetBtn.type = "button";
  resetBtn.className = "header-btn";
  resetBtn.dataset.testid = "color-reset-btn";
  bindText(resetBtn, "ui.colors.reset");
  resetBtn.addEventListener("click", () => {
    Object.assign(palette, DEFAULT_DISPLAY_PALETTE);
    Object.assign(appearance, DEFAULT_RENDER_APPEARANCE);
    syncFormControls();
    saveStoredJson(PALETTE_STORAGE_KEY, palette);
    callbacks.onPaletteChange({ ...palette });
    emitAppearance();
  });
  body.append(resetBtn);
  container.append(titleBar, body);

  syncControlReadouts();
  callbacks.onPaletteChange({ ...palette });
  callbacks.onAppearanceChange({ ...appearance });

  let distanceUnit: "Mpc" | "pc" = "Mpc";
  const updateLegend = (bounds: ScalarBounds | null, nextAppearance: RenderAppearance): void => {
    lastBounds = bounds;
    legendBar.style.background = buildColormapGradientCss(nextAppearance.colormap);
    if (nextAppearance.colorBy === "solid" || !bounds || bounds.totalCount === 0) {
      legendBox.hidden = true;
      return;
    }
    legendBox.hidden = false;
    if (bounds.validCount === 0) {
      legendLeft.textContent = "—";
      legendUnit.textContent = unitForColorBy(nextAppearance.colorBy, distanceUnit);
      legendRight.textContent = "—";
      legendNote.hidden = false;
      legendNote.textContent = t("ui.colors.legend.none_available");
      return;
    }
    const leftVal = bounds.invert ? bounds.max : bounds.min;
    const rightVal = bounds.invert ? bounds.min : bounds.max;
    legendLeft.textContent = formatBoundValue(leftVal, nextAppearance.colorBy);
    legendUnit.textContent = unitForColorBy(nextAppearance.colorBy, distanceUnit);
    legendRight.textContent = formatBoundValue(rightVal, nextAppearance.colorBy);
    const missing = Math.max(0, bounds.totalCount - bounds.validCount);
    const notes: string[] = [];
    if (nextAppearance.colorBy === "ab_diff") {
      notes.push(t("ui.colors.legend.ab_diff_formula"));
    } else if (nextAppearance.colorBy === "color_index") {
      notes.push(t("ui.colors.legend.stellar_note"));
    } else if (nextAppearance.colormap === "doppler" && nextAppearance.colorBy === "redshift") {
      notes.push(t("ui.colors.legend.doppler_note"));
    }
    if (missing > 0) {
      notes.push(t("ui.colors.legend.missing", { missing }));
    }
    if (notes.length > 0) {
      legendNote.hidden = false;
      legendNote.textContent = notes.join(" · ");
    } else {
      legendNote.hidden = true;
    }
  };

  return {
    updateLegend,
    setDistanceUnit: (unit: "Mpc" | "pc") => {
      if (distanceUnit === unit) return;
      distanceUnit = unit;
      updateLegend(lastBounds, appearance);
    },
    setPalette: (next: DisplayPalette) => {
      Object.assign(palette, sanitizeDisplayPalette(next));
      syncFormControls();
      saveStoredJson(PALETTE_STORAGE_KEY, palette);
      callbacks.onPaletteChange({ ...palette });
    },
    setAppearance: (next: RenderAppearance) => {
      Object.assign(appearance, sanitizeRenderAppearance(next));
      syncFormControls();
      emitAppearance();
    },
    refreshLocale: () => {
      for (const fn of i18nUpdaters) {
        fn();
      }
      updateLegend(lastBounds, appearance);
    },
  };
}
