/**
 * Floating draggable Sandbox equation workbench tailored for astrophysicists and cosmologists:
 * - Ready-to-run scientific presets prominently accessible at the top
 * - Live WYSIWYG equation sheet rendering fractions, powers, square roots, integrals, and symbols
 * - Clickable mathematical symbol & variable insertion toolbar targeting the active field
 * - Metric signature (`flat`, `closed`, `open`) and curvature density $\Omega_k$
 * - Primary equation `E(z)` or direct `d(z)`, optional observables (`d_L, d_A, t_L, V_C`),
 *   optional 4D embedding `(x, y, z, t)`, custom parameters table, and advanced JSON import/export
 */

import { formatErrorMessage, t } from "../i18n.js";
import { createFloatingTitleBar, updateFloatingTitleBar } from "./floatingWindow.js";
import type { ModelOptionDto, ModelSlot } from "./index.js";
import {
  buildComovingIntegralNode,
  mathEl,
  mathSym,
  renderMathExpression,
  type MathRenderOptions,
} from "./mathPreview.js";

export interface SandboxWindowController {
  refreshLocale: () => void;
  setTemplateModels: (models: ModelOptionDto[]) => void;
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
  speed_of_light_expr?: string | null;
  etherington_eta_expr?: string | null;
  embed_x_expr?: string | null;
  embed_y_expr?: string | null;
  embed_z_expr?: string | null;
  embed_t_expr?: string | null;
  parameters: CustomParameterDto[];
}

export interface SandboxWindowCallbacks {
  onApplyConfigJson(slot: ModelSlot, json: string): void | Promise<void>;
  onRequestExportJson(slot: ModelSlot): string | null | Promise<string | null>;
  onLoadTemplateModel?(modelId: string): string | null | Promise<string | null>;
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
    speed_of_light_expr: null,
    etherington_eta_expr: null,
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
      hubble_expr: "sqrt(0.3 * (1 + z)^3 + 0.7)",
      speed_of_light_expr: "c * (1 + z)^alpha_vsl",
      parameters: [
        defaultH0Spec(),
        {
          id: "alpha_vsl",
          label: "α_c",
          symbol: "α_c",
          unit: null,
          default_value: 0.25,
          min: -0.5,
          max: 1.5,
          step: 0.05,
        },
      ],
    }),
  },
];

const MATH_TOOLBAR_ITEMS: ReadonlyArray<{
  label: string;
  insert: string;
  cursorBack?: number;
}> = [
  { label: "√( )", insert: "sqrt()", cursorBack: 1 },
  { label: "a / b", insert: "() / ()", cursorBack: 5 },
  { label: "( )ⁿ", insert: "^()", cursorBack: 1 },
  { label: "ln( )", insert: "ln()", cursorBack: 1 },
  { label: "e^( )", insert: "exp()", cursorBack: 1 },
  { label: "sin( )", insert: "sin()", cursorBack: 1 },
  { label: "| |", insert: "abs()", cursorBack: 1 },
  { label: "π", insert: "pi" },
];

const BASE_VAR_CHIPS: ReadonlyArray<{ label: string; insert: string }> = [
  { label: "z", insert: "z" },
  { label: "c", insert: "c" },
  { label: "d_C", insert: "d" },
  { label: "d_M", insert: "dm" },
  { label: "α (ra)", insert: "ra" },
  { label: "δ (dec)", insert: "dec" },
];

function optString(value: string): string | null {
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

function insertSnippetAtCursor(
  input: HTMLInputElement,
  snippet: string,
  cursorBack = 0,
): void {
  const start = input.selectionStart ?? input.value.length;
  const end = input.selectionEnd ?? input.value.length;
  const before = input.value.slice(0, start);
  const after = input.value.slice(end);
  input.value = `${before}${snippet}${after}`;
  const pos = start + snippet.length - cursorBack;
  input.focus();
  input.setSelectionRange(pos, pos);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

function buildWysiwygLine(
  lhsNode: Node,
  rhsNode: Node,
  unit?: string,
): HTMLElement {
  const line = mathEl("div", "sandbox-math-line");
  const eqBody = mathEl("div", "sandbox-math-eq");
  eqBody.append(lhsNode, document.createTextNode(" = "), rhsNode);
  line.append(eqBody);
  if (unit) {
    line.append(mathEl("span", "sandbox-math-unit", `[${unit}]`));
  }
  return line;
}

/** Mounts the interactive floating Sandbox equation workbench inside `container`. */
export function mountSandboxWindow(
  container: HTMLElement,
  onClose: () => void,
  callbacks: SandboxWindowCallbacks,
): SandboxWindowController {
  container.replaceChildren();

  let paramsList: CustomParameterDto[] = [defaultH0Spec(callbacks.getCurrentH0("A"))];
  let formDirtySinceApply = false;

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

  // 1. Starting presets & main-model template loader prominently at the top.
  const presetsSection = document.createElement("div");
  presetsSection.className = "sandbox-presets-section";
  const presetsTitle = document.createElement("span");
  presetsTitle.className = "sandbox-mini-label";
  bindText(presetsTitle, "ui.sandbox.presets.title");
  const presetRow = document.createElement("div");
  presetRow.className = "sandbox-btn-row";

  let templateModels: ModelOptionDto[] = [];
  const templateRow = document.createElement("div");
  templateRow.className = "sandbox-geom-row";
  const templateSelect = document.createElement("select");
  templateSelect.dataset.testid = "sandbox-template-select";
  const syncTemplateAria = (): void => {
    templateSelect.title = t("ui.sandbox.template.label");
    templateSelect.setAttribute("aria-label", t("ui.sandbox.template.label"));
  };
  syncTemplateAria();
  i18nUpdaters.push(syncTemplateAria);
  const templateLoadBtn = document.createElement("button");
  templateLoadBtn.type = "button";
  templateLoadBtn.className = "header-btn sandbox-mini-btn";
  templateLoadBtn.dataset.testid = "sandbox-template-load";
  bindText(templateLoadBtn, "ui.sandbox.template.load");
  templateRow.append(templateSelect, templateLoadBtn);

  const renderTemplateOptions = (): void => {
    const prev = templateSelect.value;
    templateSelect.replaceChildren();
    for (const m of templateModels) {
      if (m.id.startsWith("sandbox_custom")) continue;
      const opt = document.createElement("option");
      opt.value = m.id;
      opt.textContent = t(m.name_key);
      templateSelect.append(opt);
    }
    if (prev && Array.from(templateSelect.options).some((o) => o.value === prev)) {
      templateSelect.value = prev;
    }
  };
  i18nUpdaters.push(renderTemplateOptions);

  presetsSection.append(presetsTitle, presetRow, templateRow);
  body.append(presetsSection);

  // 2. Geometry & curvature.
  const geomLabel = document.createElement("label");
  geomLabel.className = "sandbox-mini-label";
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
  geomRow.append(sigSelect, ok0Wrap);
  body.append(geomLabel, geomRow);

  // 3. Primary equation (E(z) or d_C(z)).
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
  exprLabel.className = "sandbox-primary-field";
  const exprLabelText = document.createElement("span");
  exprLabelText.className = "sandbox-mini-label";
  const exprInput = document.createElement("input");
  exprInput.type = "text";
  exprInput.className = "sandbox-expr";
  exprInput.value = "(1 + z)^1.5";
  exprInput.dataset.testid = "sandbox-expr";
  exprLabel.append(exprLabelText, exprInput);
  body.append(modeSelect, exprLabel);

  let activeExprInput: HTMLInputElement = exprInput;
  const trackFocus = (inp: HTMLInputElement): void => {
    inp.addEventListener("focus", () => {
      activeExprInput = inp;
    });
  };
  trackFocus(exprInput);

  // 4. Clickable scientific symbol & variable insertion bars.
  const paletteWrap = document.createElement("div");
  paletteWrap.className = "sandbox-palette-wrap";
  const paletteRow = document.createElement("div");
  paletteRow.className = "sandbox-chip-row";
  const palettePrefix = document.createElement("span");
  palettePrefix.className = "sandbox-chip-prefix";
  bindText(palettePrefix, "ui.sandbox.palette.label");
  paletteRow.append(palettePrefix);
  for (const item of MATH_TOOLBAR_ITEMS) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = "sandbox-chip-btn";
    chip.textContent = item.label;
    chip.dataset.testid = `sandbox-chip-${item.insert.replace(/[^a-zA-Z0-9]/g, "") || "sym"}`;
    chip.addEventListener("click", () => {
      insertSnippetAtCursor(activeExprInput, item.insert, item.cursorBack ?? 0);
    });
    paletteRow.append(chip);
  }

  const varsRow = document.createElement("div");
  varsRow.className = "sandbox-chip-row";
  paletteWrap.append(paletteRow, varsRow);
  body.append(paletteWrap);

  // 5. Live WYSIWYG equation preview sheet.
  const wysiwygCard = document.createElement("section");
  wysiwygCard.className = "sandbox-wysiwyg-card";
  wysiwygCard.dataset.testid = "sandbox-wysiwyg";
  const wysiwygHeader = document.createElement("div");
  wysiwygHeader.className = "sandbox-wysiwyg-head";
  const wysiwygTitle = document.createElement("span");
  bindText(wysiwygTitle, "ui.sandbox.wysiwyg.title");
  const wysiwygBadge = document.createElement("span");
  wysiwygBadge.className = "sandbox-syntax-badge";
  wysiwygHeader.append(wysiwygTitle, wysiwygBadge);
  const wysiwygSheet = document.createElement("div");
  wysiwygSheet.className = "sandbox-wysiwyg-sheet";
  wysiwygCard.append(wysiwygHeader, wysiwygSheet);
  body.append(wysiwygCard);

  // Helper to create optional equation inputs inside collapsible <details>.
  const makeExprField = (labelKey: string, testId: string): HTMLInputElement => {
    const lbl = document.createElement("label");
    lbl.className = "sandbox-sub-field";
    const span = document.createElement("span");
    bindText(span, labelKey);
    const inp = document.createElement("input");
    inp.type = "text";
    inp.className = "sandbox-expr";
    inp.dataset.testid = testId;
    trackFocus(inp);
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
  const czInput = makeExprField("ui.sandbox.obs.cz", "sandbox-cz");
  const etaInput = makeExprField("ui.sandbox.obs.eta", "sandbox-eta");
  obsDetails.append(
    obsSummary,
    dlInput.parentElement!,
    daInput.parentElement!,
    tlInput.parentElement!,
    vcInput.parentElement!,
    czInput.parentElement!,
    etaInput.parentElement!,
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

  // Custom parameters section with explicit column header row.
  const paramsDetails = document.createElement("details");
  paramsDetails.className = "sandbox-details";
  const paramsSummary = document.createElement("summary");
  bindText(paramsSummary, "ui.sandbox.params.title");
  const paramsHeader = document.createElement("div");
  paramsHeader.className = "sandbox-param-row sandbox-param-header";
  for (const key of [
    "ui.sandbox.params.id",
    "ui.sandbox.params.symbol",
    "ui.sandbox.params.default",
    "ui.sandbox.params.min",
    "ui.sandbox.params.max",
    "ui.sandbox.params.step",
  ]) {
    const col = document.createElement("span");
    bindText(col, key);
    paramsHeader.append(col);
  }
  const spacer = document.createElement("span");
  paramsHeader.append(spacer);
  const paramsContainer = document.createElement("div");
  paramsContainer.className = "sandbox-params-list";

  const syncPrimaryLabel = (): void => {
    exprLabelText.textContent =
      modeSelect.value === "distance"
        ? t("ui.sandbox.expr.label_distance")
        : t("ui.sandbox.expr.label_hubble");
  };
  syncPrimaryLabel();
  i18nUpdaters.push(syncPrimaryLabel);

  const renderVarChips = (): void => {
    varsRow.replaceChildren();
    const prefix = document.createElement("span");
    prefix.className = "sandbox-chip-prefix";
    prefix.textContent = t("ui.sandbox.vars.label");
    varsRow.append(prefix);

    const seen = new Set<string>();
    const appendVarChip = (label: string, insert: string): void => {
      if (!insert || seen.has(insert)) return;
      seen.add(insert);
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "sandbox-chip-btn sandbox-var-chip";
      chip.textContent = label;
      chip.addEventListener("click", () => {
        insertSnippetAtCursor(activeExprInput, insert);
      });
      varsRow.append(chip);
    };

    for (const v of BASE_VAR_CHIPS) {
      appendVarChip(v.label, v.insert);
    }
    for (const p of paramsList) {
      const id = p.id.trim();
      if (!id) continue;
      appendVarChip(p.symbol.trim() || id, id);
    }
  };
  i18nUpdaters.push(renderVarChips);

  const refreshWysiwyg = (): void => {
    wysiwygSheet.replaceChildren();
    const paramSymbols = new Map<string, string>();
    for (const p of paramsList) {
      const id = p.id.trim();
      if (id && p.symbol.trim()) {
        paramSymbols.set(id, p.symbol.trim());
      }
    }
    const mathOpts: MathRenderOptions = {
      paramSymbols,
      whereLabel: t("ui.sandbox.wysiwyg.where"),
      ifLabel: t("ui.sandbox.wysiwyg.if_kw"),
      elseLabel: t("ui.sandbox.wysiwyg.else_kw"),
    };

    let allValid = true;
    const primaryExpr = exprInput.value.trim();
    if (!primaryExpr) {
      wysiwygSheet.append(mathEl("p", "sandbox-wysiwyg-empty", t("ui.sandbox.wysiwyg.empty")));
      allValid = false;
    } else if (modeSelect.value === "distance") {
      const rendered = renderMathExpression(primaryExpr, mathOpts);
      allValid = allValid && rendered.valid;
      wysiwygSheet.append(buildWysiwygLine(mathSym("d", "C", undefined), rendered.node, "Mpc"));
    } else {
      const rendered = renderMathExpression(primaryExpr, mathOpts);
      allValid = allValid && rendered.valid;
      const eLhs = mathEl("span", "math-var", "E(z)");
      const hFrac = mathEl("span", "math-note-eq");
      hFrac.append(mathEl("span", "math-var", "H(z)"), document.createTextNode(" = "), mathSym("H", "0"), document.createTextNode(" · E(z)"));
      wysiwygSheet.append(buildWysiwygLine(eLhs, rendered.node));
      wysiwygSheet.append(buildWysiwygLine(mathSym("d", "C"), buildComovingIntegralNode(), "Mpc"));
    }

    if (sigSelect.value === "closed") {
      wysiwygSheet.append(
        mathEl("div", "sandbox-math-note", t("ui.sandbox.wysiwyg.curvature_closed")),
      );
    } else if (sigSelect.value === "open") {
      wysiwygSheet.append(
        mathEl("div", "sandbox-math-note", t("ui.sandbox.wysiwyg.curvature_open")),
      );
    }

    const optionalFields: ReadonlyArray<[HTMLInputElement, [string, string?], string?]> = [
      [dlInput, ["d", "L"], "Mpc"],
      [daInput, ["d", "A"], "Mpc"],
      [tlInput, ["t", "L"], "Gyr"],
      [vcInput, ["V", "C"], "Mpc³"],
      [czInput, ["c"], "km/s"],
      [etaInput, ["η"], undefined],
      [exInput, ["x"], "Mpc"],
      [eyInput, ["y"], "Mpc"],
      [ezInput, ["z", "coord"], "Mpc"],
      [etInput, ["t"], "Mpc"],
    ];
    for (const [inp, [base, sub], unit] of optionalFields) {
      const raw = inp.value.trim();
      if (!raw) continue;
      const rendered = renderMathExpression(raw, mathOpts);
      allValid = allValid && rendered.valid;
      wysiwygSheet.append(buildWysiwygLine(mathSym(base, sub), rendered.node, unit));
    }

    const hasDualityOverride = Boolean(
      dlInput.value.trim() || daInput.value.trim() || etaInput.value.trim(),
    );
    wysiwygSheet.append(
      mathEl(
        "div",
        "sandbox-math-note",
        t(
          hasDualityOverride
            ? "ui.sandbox.wysiwyg.etherington_overridden"
            : "ui.sandbox.wysiwyg.etherington_assumed",
        ),
      ),
    );

    wysiwygBadge.textContent = allValid
      ? t("ui.sandbox.wysiwyg.valid")
      : t("ui.sandbox.wysiwyg.editing");
    wysiwygBadge.classList.toggle("valid", allValid);
    wysiwygBadge.classList.toggle("editing", !allValid);
  };
  i18nUpdaters.push(refreshWysiwyg);

  const syncOk0Visibility = (): void => {
    const isFlat = sigSelect.value === "flat";
    ok0Wrap.hidden = isFlat;
    if (sigSelect.value === "closed" && Number(ok0Input.value) >= 0) {
      ok0Input.value = String(DEFAULT_OK0_CLOSED);
    } else if (sigSelect.value === "open" && Number(ok0Input.value) <= 0) {
      ok0Input.value = String(DEFAULT_OK0_OPEN);
    }
    refreshWysiwyg();
  };
  sigSelect.addEventListener("change", () => {
    formDirtySinceApply = true;
    syncOk0Visibility();
  });
  ok0Input.addEventListener("input", () => {
    formDirtySinceApply = true;
    refreshWysiwyg();
  });
  modeSelect.addEventListener("change", () => {
    formDirtySinceApply = true;
    syncPrimaryLabel();
    refreshWysiwyg();
  });
  for (const inp of [exprInput, dlInput, daInput, tlInput, vcInput, exInput, eyInput, ezInput, etInput]) {
    inp.addEventListener("input", () => {
      formDirtySinceApply = true;
      refreshWysiwyg();
    });
  }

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
        renderVarChips();
        refreshWysiwyg();
      });

      const symInp = document.createElement("input");
      symInp.type = "text";
      symInp.value = p.symbol;
      symInp.placeholder = t("ui.sandbox.params.symbol");
      symInp.addEventListener("input", () => {
        p.symbol = symInp.value;
        if (p.id !== "H0") p.label = p.symbol || p.id;
        renderVarChips();
        refreshWysiwyg();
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
        renderVarChips();
        refreshWysiwyg();
      });

      row.append(idInp, symInp, defInp, minInp, maxInp, stepInp, rmBtn);
      paramsContainer.append(row);
    });
  };
  renderParamsEditor();
  renderVarChips();
  syncOk0Visibility();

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
    renderVarChips();
    refreshWysiwyg();
  });
  paramsDetails.append(paramsSummary, paramsHeader, paramsContainer, addParamBtn);
  body.append(paramsDetails);

  // Syntax & advanced functions reference (collapsed so main workspace stays clean).
  const syntaxDetails = document.createElement("details");
  syntaxDetails.className = "sandbox-details";
  const syntaxSummary = document.createElement("summary");
  bindText(syntaxSummary, "ui.sandbox.syntax_help");
  const hint = document.createElement("p");
  bindText(hint, "ui.sandbox.hint");
  syntaxDetails.append(syntaxSummary, hint);
  body.append(syntaxDetails);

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
      speed_of_light_expr: optString(czInput.value),
      etherington_eta_expr: optString(etaInput.value),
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
    czInput.value = cfg.speed_of_light_expr ?? "";
    etaInput.value = cfg.etherington_eta_expr ?? "";
    exInput.value = cfg.embed_x_expr ?? "";
    eyInput.value = cfg.embed_y_expr ?? "";
    ezInput.value = cfg.embed_z_expr ?? "";
    etInput.value = cfg.embed_t_expr ?? "";
    paramsList = cfg.parameters.map((p) => ({ ...p }));
    renderParamsEditor();
    renderVarChips();
    syncPrimaryLabel();
    syncOk0Visibility();
    if (
      dlInput.value ||
      daInput.value ||
      tlInput.value ||
      vcInput.value ||
      czInput.value ||
      etaInput.value
    ) {
      obsDetails.open = true;
    }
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

  const tryApply = async (json: string): Promise<void> => {
    formDirtySinceApply = false;
    try {
      await callbacks.onApplyConfigJson(currentTargetSlot(), json);
      errorEl.hidden = true;
      errorEl.textContent = "";
    } catch (err) {
      formDirtySinceApply = true;
      errorEl.textContent = formatErrorMessage(err);
      errorEl.hidden = false;
    }
  };

  // Wire the top preset buttons & main-model template loader now that helpers are ready.
  templateLoadBtn.addEventListener("click", () => {
    const modelId = templateSelect.value;
    if (!modelId || !callbacks.onLoadTemplateModel) return;
    void Promise.resolve(callbacks.onLoadTemplateModel(modelId))
      .then((rawJson) => {
        if (!rawJson) return;
        const parsed = JSON.parse(rawJson) as CustomModelConfigDto;
        parsed.id = "sandbox_custom";
        parsed.name_key = "model.sandbox.name";
        parsed.description_key = "model.sandbox.description";
        loadConfigIntoForm(parsed);
        formDirtySinceApply = true;
        jsonArea.value = JSON.stringify(parsed, null, 2);
        errorEl.hidden = true;
        errorEl.textContent = "";
      })
      .catch((err) => {
        errorEl.textContent = t("error.config.parse", { detail: String(err) });
        errorEl.hidden = false;
      });
  });

  for (const preset of SANDBOX_PRESETS) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "header-btn sandbox-mini-btn";
    bindText(btn, preset.labelKey);
    btn.addEventListener("click", () => {
      loadConfigIntoForm(preset.config);
      jsonArea.value = JSON.stringify(preset.config, null, 2);
      void tryApply(JSON.stringify(preset.config));
    });
    presetRow.append(btn);
  }

  // Advanced JSON import/export section at the bottom.
  const jsonDetails = document.createElement("details");
  jsonDetails.className = "sandbox-details";
  const jsonSummary = document.createElement("summary");
  bindText(jsonSummary, "ui.sandbox.json.title");

  const jsonArea = document.createElement("textarea");
  jsonArea.className = "sandbox-json-area";
  jsonArea.rows = 6;
  jsonArea.dataset.testid = "sandbox-json";

  const resolveExportJson = async (): Promise<string> => {
    if (formDirtySinceApply) {
      return JSON.stringify(buildConfig(), null, 2);
    }
    const exported = await callbacks.onRequestExportJson(currentTargetSlot());
    return exported ?? JSON.stringify(buildConfig(), null, 2);
  };

  const jsonActions = document.createElement("div");
  jsonActions.className = "sandbox-btn-row";
  const exportBtn = document.createElement("button");
  exportBtn.type = "button";
  exportBtn.className = "header-btn sandbox-mini-btn";
  bindText(exportBtn, "ui.sandbox.json.export");
  exportBtn.addEventListener("click", () => {
    void resolveExportJson().then((raw) => {
      jsonArea.value = raw;
    });
  });

  const importBtn = document.createElement("button");
  importBtn.type = "button";
  importBtn.className = "header-btn sandbox-mini-btn";
  bindText(importBtn, "ui.sandbox.json.import");
  importBtn.addEventListener("click", () => {
    try {
      const parsed = JSON.parse(jsonArea.value) as CustomModelConfigDto;
      loadConfigIntoForm(parsed);
      void tryApply(jsonArea.value);
    } catch (err) {
      errorEl.textContent = t("error.config.parse", { detail: String(err) });
      errorEl.hidden = false;
    }
  });

  const triggerJsonDownload = (): void => {
    void resolveExportJson().then((content) => {
      jsonArea.value = content;
      const blob = new Blob([content], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "sandbox_model.json";
      a.click();
      URL.revokeObjectURL(url);
    });
  };

  const downloadBtn = document.createElement("button");
  downloadBtn.type = "button";
  downloadBtn.className = "header-btn sandbox-mini-btn";
  bindText(downloadBtn, "ui.sandbox.json.download");
  downloadBtn.addEventListener("click", triggerJsonDownload);

  jsonActions.append(exportBtn, importBtn, downloadBtn);
  jsonDetails.append(jsonSummary, jsonArea, jsonActions);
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
  const quickExportBtn = document.createElement("button");
  quickExportBtn.type = "button";
  quickExportBtn.className = "header-btn sandbox-mini-btn";
  quickExportBtn.dataset.testid = "sandbox-export-btn";
  bindText(quickExportBtn, "ui.sandbox.export_file");
  quickExportBtn.addEventListener("click", triggerJsonDownload);
  applyRow.append(targetSlotSelect, applyBtn, quickExportBtn);

  body.append(errorEl, applyRow);
  container.append(titleBar, body);

  return {
    refreshLocale: () => {
      for (const fn of i18nUpdaters) {
        fn();
      }
      renderParamsEditor();
    },
    setTemplateModels: (models: ModelOptionDto[]) => {
      templateModels = models;
      renderTemplateOptions();
    },
  };
}
