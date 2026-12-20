/**
 * Declarative UI controller for model A/B selection, auto-generated parameter sliders,
 * catalog file import, morphing control, and quantitative A/B comparison readout.
 */

import { t } from "../i18n.js";
import type { ViewMode } from "../renderer/index.js";

export type ModelSlot = "A" | "B";

export interface ParameterSpecDto {
  id: string;
  label: string;
  symbol: string;
  unit?: string | null;
  default_value: number;
  min: number;
  max: number;
  step: number;
}

export interface ComparisonReportDto {
  model_a_id: string;
  model_b_id: string;
  object_count: number;
  mean_relative_distance_diff: number | null;
  max_relative_distance_diff: number | null;
}

export interface UiCallbacks {
  onCatalogFileSelected: (file: File) => void;
  onModelChange: (slot: ModelSlot, modelId: string) => void;
  onParameterChange: (slot: ModelSlot, paramId: string, value: number) => void;
  onMorphChange: (alpha: number) => void;
  onViewModeChange: (mode: ViewMode) => void;
  onIsotropicToggle: (enabled: boolean) => void;
}

export interface UniverseUiController {
  mount(root: HTMLElement): void;
  setAvailableModels(modelIds: string[], selectedA: string, selectedB: string): void;
  setModelParameters(slot: ModelSlot, specs: ParameterSpecDto[]): void;
  setCatalogCount(count: number): void;
  setComparisonReport(report: ComparisonReportDto | null): void;
}

const MORPH_SLIDER_MIN = 0;
const MORPH_SLIDER_MAX = 1;
const MORPH_SLIDER_STEP = 0.01;
const PERCENT_FACTOR = 100;
const PERCENT_DECIMALS = 2;

export class DomUniverseUiController implements UniverseUiController {
  private readonly callbacks: UiCallbacks;
  private slotASelect: HTMLSelectElement | null = null;
  private slotBSelect: HTMLSelectElement | null = null;
  private slotAParams: HTMLElement | null = null;
  private slotBParams: HTMLElement | null = null;
  private catalogStatus: HTMLElement | null = null;
  private meanDiffEl: HTMLElement | null = null;
  private maxDiffEl: HTMLElement | null = null;

  constructor(callbacks: UiCallbacks) {
    this.callbacks = callbacks;
  }

  mount(root: HTMLElement): void {
    root.innerHTML = "";

    const fileGroup = document.createElement("section");
    fileGroup.className = "panel-group";
    const fileLabel = document.createElement("label");
    fileLabel.textContent = t("ui.catalog.import.label");
    const fileInput = document.createElement("input");
    fileInput.type = "file";
    fileInput.accept = ".txt,.csv,.xml,.vot";
    fileInput.dataset.testid = "catalog-file-input";
    fileInput.addEventListener("change", () => {
      const file = fileInput.files?.[0];
      if (file) {
        this.callbacks.onCatalogFileSelected(file);
      }
    });
    this.catalogStatus = document.createElement("p");
    this.catalogStatus.dataset.testid = "catalog-status";
    this.catalogStatus.textContent = t("ui.catalog.empty");
    fileGroup.append(fileLabel, fileInput, this.catalogStatus);

    const morphGroup = document.createElement("section");
    morphGroup.className = "panel-group";
    const viewModeLabel = document.createElement("label");
    viewModeLabel.textContent = t("ui.view.mode.label");
    const viewModeSelect = document.createElement("select");
    viewModeSelect.dataset.testid = "view-mode-select";
    for (const [value, key] of [
      ["morph", "ui.view.mode.morph"],
      ["split", "ui.view.mode.split"],
    ] as const) {
      const opt = document.createElement("option");
      opt.value = value;
      opt.textContent = t(key);
      viewModeSelect.append(opt);
    }
    viewModeSelect.addEventListener("change", () => {
      this.callbacks.onViewModeChange(viewModeSelect.value as ViewMode);
    });

    const morphLabel = document.createElement("label");
    morphLabel.textContent = t("ui.morph.label");
    const morphInput = document.createElement("input");
    morphInput.type = "range";
    morphInput.min = String(MORPH_SLIDER_MIN);
    morphInput.max = String(MORPH_SLIDER_MAX);
    morphInput.step = String(MORPH_SLIDER_STEP);
    morphInput.value = String(MORPH_SLIDER_MIN);
    morphInput.dataset.testid = "morph-slider";
    morphInput.addEventListener("input", () => {
      this.callbacks.onMorphChange(Number(morphInput.value));
    });

    const isoRow = document.createElement("label");
    isoRow.className = "checkbox-row";
    const isoCheckbox = document.createElement("input");
    isoCheckbox.type = "checkbox";
    isoCheckbox.dataset.testid = "isotropic-toggle";
    isoCheckbox.addEventListener("change", () => {
      this.callbacks.onIsotropicToggle(isoCheckbox.checked);
    });
    const isoText = document.createElement("span");
    isoText.textContent = t("ui.isotropic.toggle.label");
    isoRow.append(isoCheckbox, isoText);

    this.meanDiffEl = document.createElement("p");
    this.maxDiffEl = document.createElement("p");
    this.meanDiffEl.dataset.testid = "ab-mean-diff";
    this.maxDiffEl.dataset.testid = "ab-max-diff";
    this.setComparisonReport(null);
    morphGroup.append(
      viewModeLabel,
      viewModeSelect,
      morphLabel,
      morphInput,
      isoRow,
      this.meanDiffEl,
      this.maxDiffEl,
    );

    const slotAGroup = this.createSlotSection("A", t("ui.slot.a.label"));
    const slotBGroup = this.createSlotSection("B", t("ui.slot.b.label"));
    this.slotASelect = slotAGroup.select;
    this.slotAParams = slotAGroup.params;
    this.slotBSelect = slotBGroup.select;
    this.slotBParams = slotBGroup.params;

    root.append(fileGroup, morphGroup, slotAGroup.section, slotBGroup.section);
  }

  private createSlotSection(
    slot: ModelSlot,
    labelText: string,
  ): { section: HTMLElement; select: HTMLSelectElement; params: HTMLElement } {
    const section = document.createElement("section");
    section.className = "panel-group";
    const label = document.createElement("label");
    label.textContent = labelText;
    const select = document.createElement("select");
    select.dataset.testid = `model-select-${slot}`;
    select.addEventListener("change", () => {
      this.callbacks.onModelChange(slot, select.value);
    });
    const params = document.createElement("div");
    params.className = "param-list";
    params.dataset.testid = `model-params-${slot}`;
    section.append(label, select, params);
    return { section, select, params };
  }

  setAvailableModels(modelIds: string[], selectedA: string, selectedB: string): void {
    const fill = (select: HTMLSelectElement | null, selected: string): void => {
      if (!select) {
        return;
      }
      select.innerHTML = "";
      for (const id of modelIds) {
        const opt = document.createElement("option");
        opt.value = id;
        opt.textContent = id;
        opt.selected = id === selected;
        select.append(opt);
      }
    };
    fill(this.slotASelect, selectedA);
    fill(this.slotBSelect, selectedB);
  }

  setModelParameters(slot: ModelSlot, specs: ParameterSpecDto[]): void {
    const container = slot === "A" ? this.slotAParams : this.slotBParams;
    if (!container) {
      return;
    }
    container.innerHTML = "";
    for (const spec of specs) {
      const row = document.createElement("div");
      row.className = "param-row";
      const header = document.createElement("div");
      header.className = "param-header";
      const unitSuffix = spec.unit ? ` (${t(spec.unit)})` : "";
      const title = document.createElement("span");
      title.textContent = `${spec.symbol} — ${t(spec.label)}${unitSuffix}`;
      const valueEl = document.createElement("span");
      valueEl.className = "param-value";
      valueEl.textContent = String(spec.default_value);
      header.append(title, valueEl);

      const input = document.createElement("input");
      input.type = "range";
      input.min = String(spec.min);
      input.max = String(spec.max);
      input.step = String(spec.step);
      input.value = String(spec.default_value);
      input.addEventListener("input", () => {
        const val = Number(input.value);
        valueEl.textContent = String(val);
        this.callbacks.onParameterChange(slot, spec.id, val);
      });

      row.append(header, input);
      container.append(row);
    }
  }

  setCatalogCount(count: number): void {
    if (!this.catalogStatus) {
      return;
    }
    this.catalogStatus.textContent =
      count > 0 ? t("ui.catalog.loaded", { count }) : t("ui.catalog.empty");
  }

  setComparisonReport(report: ComparisonReportDto | null): void {
    const formatPct = (val: number | null | undefined): string =>
      val === null || val === undefined
        ? t("ui.ab.na")
        : `${(val * PERCENT_FACTOR).toFixed(PERCENT_DECIMALS)} %`;
    if (this.meanDiffEl) {
      this.meanDiffEl.textContent = t("ui.ab.mean_diff", {
        value: formatPct(report?.mean_relative_distance_diff),
      });
    }
    if (this.maxDiffEl) {
      this.maxDiffEl.textContent = t("ui.ab.max_diff", {
        value: formatPct(report?.max_relative_distance_diff),
      });
    }
  }
}
