/**
 * Floating draggable Sandbox equation editor supporting:
 * - Metric signature (`flat`, `closed`, `open`) and curvature density $\Omega_k$
 * - Primary equation `E(z)` or direct `d(z)`
 * - Optional observable overrides: `d_L(z)`, `d_A(z)`, `t_L(z)`, `V_C(z)`
 * - Optional free 4D embedding coordinates: `x`, `y`, `z`, `t`
 * - User-declared custom parameters (auto-generating sliders in the control panel)
 * - JSON import/export (including live tuned parameter values) & ready-to-run examples
 */

import { t } from "../i18n.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";
import type { ModelSlot } from "./index.js";

export interface SandboxWindowController {
  refreshLocale: () => void;
}

const DEFAULT_H0 = 67.66;
const DEFAULT_H0_MIN = 10.0;
const DEFAULT_H0_MAX = 200.0;
const DEFAULT_H0_STEP = 0.1;
const DEFAULT_OK0_CLOSED = -0.5;
const DEFAULT_OK0_OPEN = 1.0;

export interface CustomParameterDto {
  id: string;
  label: string;
  symbol: string;
  unit: string | null;
  default_value: number;
  min: number;
  max: number;
  step: number;
}

export interface CustomModelConfigDto {
  id: string;
  name_key: string;
  description_key: string;
  signature: "flat" | "closed" | "open";
  curvature_ok0?: number | null;
  hubble_expr?: string | null;
  distance_expr?: string | null;
  luminosity_distance_expr?: string | null;
  angular_diameter_distance_expr?: string | null;
  lookback_time_expr?: string | null;
  comoving_volume_expr?: string | null;
  embed_x_expr?: string | null;
  embed_y_expr?: string | null;
  embed_z_expr?: string | null;
  embed_t_expr?: string | null;
  parameters: CustomParameterDto[];
}

export interface SandboxWindowCallbacks {
  onApplyConfigJson(slot: ModelSlot, json: string): void;
  onRequestExportJson(slot: ModelSlot): string | null;
  getCurrentH0(slot: ModelSlot): number;
}

function defaultH0Spec(h0 = DEFAULT_H0): CustomParameterDto {
  return {
    id: "H0",
    label: "param.h0.label",
    symbol: "H₀",
    unit: "unit.km_s_mpc",
    default_value: h0,
    min: DEFAULT_H0_MIN,
    max: DEFAULT_H0_MAX,
    step: DEFAULT_H0_STEP,
  };
}

function makePresetConfig(
  id: string,
  partial: Partial<CustomModelConfigDto>,
): CustomModelConfigDto {
  return {
    id,
    name_key: "model.sandbox.name",
    description_key: "model.sandbox.description",
    signature: "flat",
    curvature_ok0: null,
    hubble_expr: null,
    distance_expr: null,
    luminosity_distance_expr: null,
    angular_diameter_distance_expr: null,
    lookback_time_expr: null,
    comoving_volume_expr: null,
    embed_x_expr: null,
    embed_y_expr: null,
    embed_z_expr: null,
    embed_t_expr: null,
    parameters: [defaultH0Spec()],
    ...partial,
  };
}

const SANDBOX_PRESETS: Array<{ labelKey: string; config: CustomModelConfigDto }> = [
  {
    labelKey: "ui.sandbox.preset.tired_light",
    config: makePresetConfig("sandbox_custom", {
      signature: "flat",
      distance_expr: "(c / H0) * ln(1 + z)",
      luminosity_distance_expr: "sqrt(1 + z) * d",
      angular_diameter_distance_expr: "d",
      comoving_volume_expr: "(4 / 3) * pi * d^3",
    }),
  },
  {
    labelKey: "ui.sandbox.preset.power_law",
    config: makePresetConfig("sandbox_custom", {
      signature: "flat",
      hubble_expr: "(1 + z)^n",
      parameters: [
        defaultH0Spec(),
        {
          id: "n",
          label: "n",
          symbol: "n",
          unit: null,
          default_value: 1.5,
          min: 0.1,
          max: 4.0,
          step: 0.05,
        },
      ],
    }),
  },
  {
    labelKey: "ui.sandbox.preset.warp_t",
    config: makePresetConfig("sandbox_custom", {
      signature: "flat",
      hubble_expr: "(1 + z)^1.5",
      embed_t_expr: "alpha * d * sin(ra)",
      parameters: [
        defaultH0Spec(),
        {
          id: "alpha",
          label: "α_warp",
          symbol: "α",
          unit: null,
          default_value: 0.35,
          min: -2.0,
          max: 2.0,
          step: 0.05,
        },
      ],
    }),
  },
  {
    labelKey: "ui.sandbox.preset.vsl",
    config: makePresetConfig("sandbox_custom", {
      signature: "flat",
      distance_expr: "let cz = c * (1 + beta_c * z); (cz / H0) * ln(1 + z)",
      parameters: [
        defaultH0Spec(),
        {
          id: "beta_c",
          label: "β_c",
          symbol: "β_c",
          unit: null,
          default_value: 0.25,
          min: -0.4,
          max: 2.0,
          step: 0.05,
        },
      ],
    }),
  },
];

function optString(value: string): string | null {
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

/** Mounts the interactive floating Sandbox editor inside `container`. */
export function mountSandboxWindow(
  container: HTMLElement,
  onClose: () => void,
  callbacks: SandboxWindowCallbacks,
): SandboxWindowController {
  container.replaceChildren();

  let paramsList: CustomParameterDto[] = [defaultH0Spec(callbacks.getCurrentH0("A"))];

  const titleBar = createFloatingTitleBar(container, t("ui.sandbox.title"), onClose);
  const i18nUpdaters: (() => void)[] = [
    () => updateFloatingTitleBar(container, t("ui.sandbox.title")),
  ];
  const bindText = (el: HTMLElement, key: string): void => {
    el.textContent = t(key);
    i18nUpdaters.push(() => {
      el.textContent = t(key);
    });
  };

  const body = document.createElement("div");
  body.className = "floating-body sandbox-body";

  // Geometry & curvature.
  const geomLabel = document.createElement("label");
  bindText(geomLabel, "ui.sandbox.geometry.title");
  const geomRow = document.createElement("div");
  geomRow.className = "sandbox-geom-row";
  const sigSelect = document.createElement("select");
  sigSelect.dataset.testid = "sandbox-signature";
  for (const [val, key] of [
    ["flat", "ui.sandbox.signature.flat"],
    ["closed", "ui.sandbox.signature.closed"],
    ["open", "ui.sandbox.signature.open"],
  ] as const) {
    const opt = document.createElement("option");
    opt.value = val;
    bindText(opt, key);
    sigSelect.append(opt);
  }
  const ok0Wrap = document.createElement("label");
  ok0Wrap.className = "sandbox-ok0-wrap";
  const ok0Span = document.createElement("span");
  bindText(ok0Span, "ui.sandbox.ok0.label");
  const ok0Input = document.createElement("input");
  ok0Input.type = "number";
  ok0Input.step = "0.05";
  ok0Input.value = String(DEFAULT_OK0_OPEN);
  ok0Input.className = "param-number";
  ok0Input.dataset.testid = "sandbox-ok0";
  ok0Wrap.append(ok0Span, ok0Input);
  const syncOk0Visibility = (): void => {
    const isFlat = sigSelect.value === "flat";
    ok0Wrap.hidden = isFlat;
    if (sigSelect.value === "closed" && Number(ok0Input.value) >= 0) {
      ok0Input.value = String(DEFAULT_OK0_CLOSED);
    } else if (sigSelect.value === "open" && Number(ok0Input.value) <= 0) {
      ok0Input.value = String(DEFAULT_OK0_OPEN);
    }
  };
  sigSelect.addEventListener("change", syncOk0Visibility);
  syncOk0Visibility();
  geomRow.append(sigSelect, ok0Wrap);
  body.append(geomLabel, geomRow);

  // Primary equation (E(z) or d(z)).
  const modeSelect = document.createElement("select");
  modeSelect.dataset.testid = "sandbox-mode";
  const optHubble = document.createElement("option");
  optHubble.value = "hubble";
  bindText(optHubble, "ui.sandbox.mode.hubble");
  const optDistance = document.createElement("option");
  optDistance.value = "distance";
  bindText(optDistance, "ui.sandbox.mode.distance");
  modeSelect.append(optHubble, optDistance);

  const exprLabel = document.createElement("label");
  const exprLabelText = document.createElement("span");
  bindText(exprLabelText, "ui.sandbox.expr.label");
  const exprInput = document.createElement("input");
  exprInput.type = "text";
  exprInput.className = "sandbox-expr";
  exprInput.value = "(1 + z)^1.5";
  exprInput.dataset.testid = "sandbox-expr";
  exprLabel.append(exprLabelText, exprInput);

  const hint = document.createElement("p");
  bindText(hint, "ui.sandbox.hint");
  body.append(modeSelect, exprLabel, hint);

  // Helper to create an optional equation input inside a collapsible <details>.
  const makeExprField = (labelKey: string, testId: string): HTMLInputElement => {
    const lbl = document.createElement("label");
    lbl.className = "sandbox-sub-field";
    const span = document.createElement("span");
    bindText(span, labelKey);
    const inp = document.createElement("input");
    inp.type = "text";
    inp.className = "sandbox-expr";
    inp.dataset.testid = testId;
    lbl.append(span, inp);
    return inp;
  };

  // Observables section.
  const obsDetails = document.createElement("details");
  obsDetails.className = "sandbox-details";
  const obsSummary = document.createElement("summary");
  bindText(obsSummary, "ui.sandbox.observables.title");
  const dlInput = makeExprField("ui.sandbox.obs.dl", "sandbox-dl");
  const daInput = makeExprField("ui.sandbox.obs.da", "sandbox-da");
  const tlInput = makeExprField("ui.sandbox.obs.tl", "sandbox-tl");
  const vcInput = makeExprField("ui.sandbox.obs.vc", "sandbox-vc");
  obsDetails.append(
    obsSummary,
    dlInput.parentElement!,
    daInput.parentElement!,
    tlInput.parentElement!,
    vcInput.parentElement!,
  );
  body.append(obsDetails);

  // 4D embedding section.
  const embedDetails = document.createElement("details");
  embedDetails.className = "sandbox-details";
  const embedSummary = document.createElement("summary");
  bindText(embedSummary, "ui.sandbox.embed.title");
  const embedHint = document.createElement("p");
  bindText(embedHint, "ui.sandbox.embed.hint");
  const exInput = makeExprField("ui.sandbox.embed.x", "sandbox-embed-x");
  const eyInput = makeExprField("ui.sandbox.embed.y", "sandbox-embed-y");
  const ezInput = makeExprField("ui.sandbox.embed.z", "sandbox-embed-z");
  const etInput = makeExprField("ui.sandbox.embed.t", "sandbox-embed-t");
  embedDetails.append(
    embedSummary,
    embedHint,
    exInput.parentElement!,
    eyInput.parentElement!,
    ezInput.parentElement!,
    etInput.parentElement!,
  );
  body.append(embedDetails);

  // Custom parameters section.
  const paramsDetails = document.createElement("details");
  paramsDetails.className = "sandbox-details";
  const paramsSummary = document.createElement("summary");
  bindText(paramsSummary, "ui.sandbox.params.title");
  const paramsContainer = document.createElement("div");
  paramsContainer.className = "sandbox-params-list";

  const renderParamsEditor = (): void => {
    paramsContainer.replaceChildren();
    paramsList.forEach((p, idx) => {
      const row = document.createElement("div");
      row.className = "sandbox-param-row";

      const idInp = document.createElement("input");
      idInp.type = "text";
      idInp.value = p.id;
      idInp.placeholder = t("ui.sandbox.params.id");
      idInp.addEventListener("input", () => {
        p.id = idInp.value.trim();
        if (p.id !== "H0") p.label = p.symbol || p.id;
      });

      const symInp = document.createElement("input");
      symInp.type = "text";
      symInp.value = p.symbol;
      symInp.placeholder = t("ui.sandbox.params.symbol");
      symInp.addEventListener("input", () => {
        p.symbol = symInp.value;
        if (p.id !== "H0") p.label = p.symbol || p.id;
      });

      const defInp = document.createElement("input");
      defInp.type = "number";
      defInp.step = "any";
      defInp.value = String(p.default_value);
      defInp.title = t("ui.sandbox.params.default");
      defInp.addEventListener("input", () => {
        p.default_value = Number(defInp.value);
      });

      const minInp = document.createElement("input");
      minInp.type = "number";
      minInp.step = "any";
      minInp.value = String(p.min);
      minInp.title = t("ui.sandbox.params.min");
      minInp.addEventListener("input", () => {
        p.min = Number(minInp.value);
      });

      const maxInp = document.createElement("input");
      maxInp.type = "number";
      maxInp.step = "any";
      maxInp.value = String(p.max);
      maxInp.title = t("ui.sandbox.params.max");
      maxInp.addEventListener("input", () => {
        p.max = Number(maxInp.value);
      });

      const stepInp = document.createElement("input");
      stepInp.type = "number";
      stepInp.step = "any";
      stepInp.value = String(p.step);
      stepInp.title = t("ui.sandbox.params.step");
      stepInp.addEventListener("input", () => {
        p.step = Number(stepInp.value);
      });

      const rmBtn = document.createElement("button");
      rmBtn.type = "button";
      rmBtn.className = "floating-close";
      rmBtn.textContent = "×";
      rmBtn.title = t("ui.sandbox.params.remove");
      rmBtn.addEventListener("click", () => {
        paramsList.splice(idx, 1);
        renderParamsEditor();
      });

      row.append(idInp, symInp, defInp, minInp, maxInp, stepInp, rmBtn);
      paramsContainer.append(row);
    });
  };
  renderParamsEditor();

  const addParamBtn = document.createElement("button");
  addParamBtn.type = "button";
  addParamBtn.className = "header-btn";
  bindText(addParamBtn, "ui.sandbox.params.add");
  addParamBtn.addEventListener("click", () => {
    const idx = paramsList.length;
    paramsList.push({
      id: `p${idx}`,
      label: `p${idx}`,
      symbol: `p${idx}`,
      unit: null,
      default_value: 1.0,
      min: -5.0,
      max: 5.0,
      step: 0.05,
    });
    renderParamsEditor();
  });
  paramsDetails.append(paramsSummary, paramsContainer, addParamBtn);
  body.append(paramsDetails);

  // Build config object from current form state.
  const buildConfig = (): CustomModelConfigDto => {
    const sig = sigSelect.value as "flat" | "closed" | "open";
    const expr = optString(exprInput.value);
    return {
      id: "sandbox_custom",
      name_key: "model.sandbox.name",
      description_key: "model.sandbox.description",
      signature: sig,
      curvature_ok0: sig === "flat" ? null : Number(ok0Input.value),
      hubble_expr: modeSelect.value === "hubble" ? expr : null,
      distance_expr: modeSelect.value === "distance" ? expr : null,
      luminosity_distance_expr: optString(dlInput.value),
      angular_diameter_distance_expr: optString(daInput.value),
      lookback_time_expr: optString(tlInput.value),
      comoving_volume_expr: optString(vcInput.value),
      embed_x_expr: optString(exInput.value),
      embed_y_expr: optString(eyInput.value),
      embed_z_expr: optString(ezInput.value),
      embed_t_expr: optString(etInput.value),
      parameters: paramsList.map((p) => ({ ...p })),
    };
  };

  const loadConfigIntoForm = (cfg: CustomModelConfigDto): void => {
    sigSelect.value = cfg.signature;
    if (cfg.curvature_ok0 !== null && cfg.curvature_ok0 !== undefined) {
      ok0Input.value = String(cfg.curvature_ok0);
    }
    syncOk0Visibility();
    if (cfg.distance_expr) {
      modeSelect.value = "distance";
      exprInput.value = cfg.distance_expr;
    } else {
      modeSelect.value = "hubble";
      exprInput.value = cfg.hubble_expr ?? "";
    }
    dlInput.value = cfg.luminosity_distance_expr ?? "";
    daInput.value = cfg.angular_diameter_distance_expr ?? "";
    tlInput.value = cfg.lookback_time_expr ?? "";
    vcInput.value = cfg.comoving_volume_expr ?? "";
    exInput.value = cfg.embed_x_expr ?? "";
    eyInput.value = cfg.embed_y_expr ?? "";
    ezInput.value = cfg.embed_z_expr ?? "";
    etInput.value = cfg.embed_t_expr ?? "";
    paramsList = cfg.parameters.map((p) => ({ ...p }));
    renderParamsEditor();
    if (dlInput.value || daInput.value || tlInput.value || vcInput.value) obsDetails.open = true;
    if (exInput.value || eyInput.value || ezInput.value || etInput.value) embedDetails.open = true;
  };

  const errorEl = document.createElement("p");
  errorEl.className = "sandbox-error";
  errorEl.dataset.testid = "sandbox-error";
  errorEl.hidden = true;

  const targetSlotSelect = document.createElement("select");
  targetSlotSelect.dataset.testid = "sandbox-target-slot";
  const syncTargetSlotAttrs = (): void => {
    targetSlotSelect.title = t("ui.sandbox.target_slot");
    targetSlotSelect.setAttribute("aria-label", t("ui.sandbox.target_slot"));
  };
  syncTargetSlotAttrs();
  i18nUpdaters.push(syncTargetSlotAttrs);
  for (const [val, key] of [
    ["A", "ui.slot.a.label"],
    ["B", "ui.slot.b.label"],
  ] as const) {
    const opt = document.createElement("option");
    opt.value = val;
    bindText(opt, key);
    targetSlotSelect.append(opt);
  }
  const currentTargetSlot = (): ModelSlot => (targetSlotSelect.value === "B" ? "B" : "A");

  const tryApply = (json: string): void => {
    try {
      callbacks.onApplyConfigJson(currentTargetSlot(), json);
      errorEl.hidden = true;
      errorEl.textContent = "";
    } catch (err) {
      errorEl.textContent = t(String(err));
      errorEl.hidden = false;
    }
  };

  // JSON import/export & ready-made examples.
  const jsonDetails = document.createElement("details");
  jsonDetails.className = "sandbox-details";
  const jsonSummary = document.createElement("summary");
  bindText(jsonSummary, "ui.sandbox.json.title");

  const presetRow = document.createElement("div");
  presetRow.className = "sandbox-btn-row";
  for (const preset of SANDBOX_PRESETS) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "header-btn sandbox-mini-btn";
    bindText(btn, preset.labelKey);
    btn.addEventListener("click", () => {
      loadConfigIntoForm(preset.config);
      tryApply(JSON.stringify(preset.config));
    });
    presetRow.append(btn);
  }

  const jsonArea = document.createElement("textarea");
  jsonArea.className = "sandbox-json-area";
  jsonArea.rows = 6;
  jsonArea.dataset.testid = "sandbox-json";

  const jsonActions = document.createElement("div");
  jsonActions.className = "sandbox-btn-row";
  const exportBtn = document.createElement("button");
  exportBtn.type = "button";
  exportBtn.className = "header-btn sandbox-mini-btn";
  bindText(exportBtn, "ui.sandbox.json.export");
  exportBtn.addEventListener("click", () => {
    jsonArea.value =
      callbacks.onRequestExportJson(currentTargetSlot()) ?? JSON.stringify(buildConfig(), null, 2);
  });

  const importBtn = document.createElement("button");
  importBtn.type = "button";
  importBtn.className = "header-btn sandbox-mini-btn";
  bindText(importBtn, "ui.sandbox.json.import");
  importBtn.addEventListener("click", () => {
    try {
      const parsed = JSON.parse(jsonArea.value) as CustomModelConfigDto;
      loadConfigIntoForm(parsed);
      tryApply(jsonArea.value);
    } catch (err) {
      errorEl.textContent = t("error.config.parse", { detail: String(err) });
      errorEl.hidden = false;
    }
  });

  const downloadBtn = document.createElement("button");
  downloadBtn.type = "button";
  downloadBtn.className = "header-btn sandbox-mini-btn";
  bindText(downloadBtn, "ui.sandbox.json.download");
  downloadBtn.addEventListener("click", () => {
    const content =
      callbacks.onRequestExportJson(currentTargetSlot()) ?? JSON.stringify(buildConfig(), null, 2);
    jsonArea.value = content;
    const blob = new Blob([content], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "sandbox_model.json";
    a.click();
    URL.revokeObjectURL(url);
  });

  jsonActions.append(exportBtn, importBtn, downloadBtn);
  jsonDetails.append(jsonSummary, presetRow, jsonArea, jsonActions);
  body.append(jsonDetails);

  const applyRow = document.createElement("div");
  applyRow.className = "sandbox-apply-row";
  const applyBtn = document.createElement("button");
  applyBtn.type = "button";
  applyBtn.className = "header-btn";
  bindText(applyBtn, "ui.sandbox.apply_slot");
  applyBtn.dataset.testid = "sandbox-apply";
  applyBtn.addEventListener("click", () => {
    tryApply(JSON.stringify(buildConfig()));
  });
  applyRow.append(targetSlotSelect, applyBtn);

  body.append(errorEl, applyRow);
  container.append(titleBar, body);

  return {
    refreshLocale: () => {
      for (const fn of i18nUpdaters) {
        fn();
      }
      renderParamsEditor();
    },
  };
}
