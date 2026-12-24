/**
 * Thesis-appendix scientific PDF report generator (`@media print` via `#print-export-sheet`).
 *
 * Builds a complete, white-paper publication layout containing:
 * - Generation timestamp, engine version, active observer orientation `(α, δ, β)` and axes
 * - Catalog, 4D hypercube selection, geodesic ruler, and isotropic cone summaries
 * - Active cosmological model parameters, A/B comparison deltas, causal cell counts,
 *   and publication-formatted astrophysical equations (with FLRW, Tired Light, Milne,
 *   $R_h = ct$, Einstein–de Sitter, and live Sandbox custom formulas)
 * - Runtime SI/IAU physical constants and numerical quadrature/tabulation tolerances
 * - Light-theme vector SVG figures (active 3D/6-view projection, multi-panel diagnostics,
 *   and interactive `(Ω_m, Ω_Λ)` plane)
 */

import { activeLocale, t } from "./i18n.js";
import { ensurePrintSheet } from "./svgExport.js";
import type { Projection3DMode, ViewMode } from "./renderer/index.js";
import { buildComovingIntegralNode, renderMathExpression } from "./ui/mathPreview.js";
import type {
  AngleUnit,
  ComparisonReportDto,
  GeodesicMeasurementDto,
  IsotropicConeParams,
  ObserverFrameDeg,
  SelectionSummaryDto,
  SlotDomainStatusDto,
} from "./ui/index.js";
import type { RadialHomogeneityReportDto } from "./ui/diagnosticsWindow.js";
import type { OmegaPlaneParams } from "./ui/omegaPlane.js";

export interface ReportMetadataDto {
  crate_version: string;
  constants: {
    speed_of_light_km_s: number;
    megaparsec_in_km: number;
    julian_year_in_seconds: number;
    years_per_gyr: number;
  };
  numerics: {
    quadrature: {
      abs_tol: number;
      rel_tol: number;
      max_depth: number;
    };
    volume_table_steps: number;
    distance_table_steps: number;
    flat_curvature_epsilon: number;
    small_chi_taylor_threshold: number;
  };
  catalog: {
    name: string;
    count: number;
    z_min: number | null;
    z_max: number | null;
    z_mean: number | null;
    with_magnitude_count: number;
  } | null;
}

export interface ReportParameterEntry {
  id?: string;
  symbol: string;
  label: string;
  value: number;
  unit: string;
}

export interface SandboxFormulaSnapshot {
  signature?: string;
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
  d_l_expr?: string;
  d_a_expr?: string;
  v_c_expr?: string;
  lookback_expr?: string;
  embed_r_expr?: string;
  metric?: string;
}

export interface ReportModelSlotData {
  slot: "A" | "B";
  modelId: string;
  modelName: string;
  geometry: string;
  parameters: ReportParameterEntry[];
  causalCells: number | null;
  sandboxConfig?: SandboxFormulaSnapshot | null;
  domainStatus?: SlotDomainStatusDto | null;
}

export interface CompleteReportInput {
  generatedAt?: Date;
  metadata: ReportMetadataDto;
  viewMode: ViewMode;
  projection3dMode: Projection3DMode;
  angleUnit: AngleUnit;
  frameDeg: ObserverFrameDeg;
  isoParams: IsotropicConeParams;
  selection: SelectionSummaryDto | null;
  rulerMeasurement: GeodesicMeasurementDto | null;
  abEnabled: boolean;
  comparison: ComparisonReportDto | null;
  radialHomogeneity?: RadialHomogeneityReportDto | null;
  tiledSummary?: {
    tileCount: number;
    residentObjects: number;
    hasStratifiedSample: boolean;
  } | null;
  omegaParams: OmegaPlaneParams;
  slotA: ReportModelSlotData;
  slotB: ReportModelSlotData | null;
  figures: {
    mainSvg: string | null;
    diagnosticsSvg: string | null;
    omegaPlaneSvg: string | null;
  };
}

const DEG_TO_RAD = Math.PI / 180;

function createEl<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className?: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

export function formatReportNumber(value: number, sigDigits = 6): string {
  if (!Number.isFinite(value)) return t("ui.ab.na");
  if (value === 0) return "0";
  const abs = Math.abs(value);
  if (abs >= 1e8 || abs < 1e-3) {
    return value.toExponential(sigDigits - 1);
  }
  return Number(value.toPrecision(sigDigits)).toString();
}

function eqFrag(...parts: (Node | string)[]): DocumentFragment {
  const frag = document.createDocumentFragment();
  for (const part of parts) {
    frag.append(typeof part === "string" ? document.createTextNode(part) : part);
  }
  return frag;
}

function eqSym(base: string, sub?: string, sup?: string): HTMLElement {
  const span = createEl("span", "eq-sym");
  span.append(document.createTextNode(base));
  if (sub) {
    const subEl = document.createElement("sub");
    subEl.textContent = sub;
    span.append(subEl);
  }
  if (sup) {
    const supEl = document.createElement("sup");
    supEl.textContent = sup;
    span.append(supEl);
  }
  return span;
}

function eqFrac(num: Node | string, den: Node | string): HTMLElement {
  const wrap = createEl("span", "eq-frac");
  const n = createEl("span", "eq-num");
  const d = createEl("span", "eq-den");
  n.append(num);
  d.append(den);
  wrap.append(n, d);
  return wrap;
}

function eqLine(lhs: Node | string, rhs: Node | string, note?: string): HTMLElement {
  const line = createEl("div", "eq-line");
  const body = createEl("div", "eq-math");
  body.append(lhs, document.createTextNode(" = "), rhs);
  line.append(body);
  if (note) {
    line.append(createEl("span", "eq-note", note));
  }
  return line;
}

function appendFlrwEquations(container: HTMLElement, slotData: ReportModelSlotData): void {
  const pMap = new Map(slotData.parameters.map((p) => [p.symbol, p.value]));
  const w0 = pMap.get("w₀") ?? -1;
  const wa = pMap.get("wₐ") ?? 0;
  const isPureLambda = Math.abs(w0 + 1) < 1e-6 && Math.abs(wa) < 1e-6;

  // Expansion rate E(z) = H(z) / H_0
  const deTerm = isPureLambda
    ? eqSym("Ω", "Λ")
    : Math.abs(wa) < 1e-6
      ? eqFrag(eqSym("Ω", "Λ"), " (1 + z)", eqSym("", undefined, "3(1 + w₀)"))
      : eqFrag(
          eqSym("Ω", "Λ"),
          " (1 + z)",
          eqSym("", undefined, "3(1 + w₀ + wₐ)"),
          " exp[",
          eqFrac("−3 wₐ z", "1 + z"),
          "]",
        );

  const radicand = eqFrag(
    eqSym("Ω", "m"),
    "(1 + z)",
    eqSym("", undefined, "3"),
    " + ",
    eqSym("Ω", "r"),
    "(1 + z)",
    eqSym("", undefined, "4"),
    " + ",
    eqSym("Ω", "k"),
    "(1 + z)",
    eqSym("", undefined, "2"),
    " + ",
    deTerm,
  );
  container.append(
    eqLine(
      eqFrag("E(z) = ", eqFrac("H(z)", eqSym("H", "0"))),
      eqFrag("√( ", radicand, " )"),
      "Ω_k = 1 − Ω_m − Ω_Λ − Ω_r",
    ),
  );

  // Comoving line-of-sight distance & Hubble scales
  container.append(
    eqLine(
      eqSym("D", "C", undefined),
      eqFrag("(z) :  ", eqSym("D", "H"), " ∫₀ᶻ ", eqFrac("dz'", "E(z')")),
      "D_H = c / H₀",
    ),
  );

  // Lookback time
  container.append(
    eqLine(
      eqSym("t", "L"),
      eqFrag("(z) :  ", eqSym("t", "H"), " ∫₀ᶻ ", eqFrac("dz'", "(1 + z') E(z')")),
      "t_H = 1 / H₀",
    ),
  );

  // Transverse comoving distance & FLRW geometry
  const geomText =
    slotData.geometry === "closed"
      ? "S³ (k > 0): R₀ sin(D_C / R₀) · X₄ = (R₀ sin χ n̂, +R₀ cos χ)"
      : slotData.geometry === "open"
        ? "H³ (k < 0): R₀ sinh(D_C / R₀) · X₄ = (R₀ sinh χ n̂, −R₀ cosh χ)"
        : "ℝ³ (k = 0): D_M = D_C · X₄ = (D_C n̂, 0)";
  container.append(
    eqLine(
      eqSym("D", "M"),
      eqFrag(
        "(z) ;  ",
        eqSym("d", "L"),
        " = (1 + z)",
        eqSym("D", "M"),
        " ;  ",
        eqSym("d", "A"),
        " = ",
        eqFrac(eqSym("D", "M"), "1 + z"),
      ),
      geomText,
    ),
  );
}

/** Formats astrophysicist-grade model equations matching the active cosmological model. */
export function buildModelEquationsBlock(slotData: ReportModelSlotData): HTMLElement {
  const box = createEl("div", "eq-block");
  box.append(createEl("div", "eq-block-title", t("ui.report.equations_label")));

  const id = slotData.modelId;
  if (id === "flrw_lcdm") {
    appendFlrwEquations(box, slotData);
    return box;
  }

  if (id === "tired_light") {
    box.append(
      eqLine(
        eqFrag(eqSym("D", "C"), "(z) = ", eqSym("D", "M"), "(z)"),
        eqFrag(eqFrac("c", eqSym("H", "0")), " ln(1 + z)"),
        "Espace statique ℝ³",
      ),
      eqLine(
        eqFrag(eqSym("d", "L"), "(z)"),
        eqFrag("(1 + z)", eqSym("", undefined, "1/2"), " ", eqSym("D", "C"), "(z)"),
        "Test de Tolman (1+z)⁻¹",
      ),
      eqLine(
        eqFrag(eqSym("d", "A"), "(z)"),
        eqFrac(eqFrag(eqSym("D", "C"), "(z)"), "1 + z"),
        "X₄ = (D_C n̂, 0)",
      ),
    );
    return box;
  }

  if (id === "milne") {
    box.append(
      eqLine(
        "E(z)",
        "1 + z",
        "Ω_m = 0, Ω_Λ = 0, Ω_k = 1 (H³)",
      ),
      eqLine(
        eqFrag(eqSym("D", "C"), "(z)"),
        eqFrag(eqSym("D", "H"), " ln(1 + z)"),
        "χ = ln(1 + z)",
      ),
      eqLine(
        eqFrag(eqSym("D", "M"), "(z)"),
        eqFrag(eqSym("D", "H"), " sinh[ln(1 + z)] ;  ", eqSym("t", "L"), "(z) = ", eqSym("t", "H"), " ", eqFrac("z", "1 + z")),
        "X₄ = (D_H sinh χ n̂, −D_H cosh χ)",
      ),
    );
    return box;
  }

  if (id === "rh_ct") {
    box.append(
      eqLine("E(z)", "1 + z", "Expansion linéaire R_h = ct (ℝ³)"),
      eqLine(
        eqFrag(eqSym("D", "C"), "(z) = ", eqSym("D", "M"), "(z)"),
        eqFrag(eqSym("D", "H"), " ln(1 + z)"),
      ),
      eqLine(
        eqFrag(eqSym("t", "L"), "(z)"),
        eqFrag(eqSym("t", "H"), " ", eqFrac("z", "1 + z")),
        "d_L = (1 + z) D_C",
      ),
    );
    return box;
  }

  if (id === "einstein_de_sitter" || id === "eds") {
    box.append(
      eqLine("E(z)", eqFrag("(1 + z)", eqSym("", undefined, "3/2")), "Ω_m = 1, Ω_Λ = 0, Ω_k = 0 (ℝ³)"),
      eqLine(
        eqFrag(eqSym("D", "C"), "(z)"),
        eqFrag("2 ", eqSym("D", "H"), " [ 1 − (1 + z)", eqSym("", undefined, "−1/2"), " ]"),
      ),
      eqLine(
        eqFrag(eqSym("t", "L"), "(z)"),
        eqFrag(eqFrac("2", "3"), " ", eqSym("t", "H"), " [ 1 − (1 + z)", eqSym("", undefined, "−3/2"), " ]"),
      ),
    );
    return box;
  }

  const MODEL_EQUATION_NOTES: Record<string, string> = {
    de_sitter: "Espace plat ℝ³ · Ω_Λ = 1, D_C(z) = D_H z, t_L(z) = t_H ln(1 + z)",
    radiation: "Espace plat ℝ³ · Ω_r = 1, D_C(z) = D_H z / (1 + z)",
    dgp: "Dvali–Gabadadze–Porrati (2000), branche auto-accélérante ℝ³",
    chaplygin: "Bento, Bertolami & Sen (2002), Gaz de Chaplygin généralisé (ℝ³)",
    cardassian: "Freese & Lewis (2002), Cardassian plat (ℝ³)",
    siv: "Maeder (2017) / de Jesus (2018), Invariance d'échelle du vide (ℝ³)",
    cosmography: "Cattoën & Visser (2007), série cosmographique y = z/(1+z)",
    janus: "D'Agostini & Petit (2018), modèle alternatif · domaine 1 + 2 q₀ z > 0",
    vsl: "Vitesse de la lumière variable effective c(z) = c₀ (1+z)^α_c (ℝ³)",
    bounce_torsion: "Cosmologie à rebond non singulière (torsion −Ω_tor (1+z)⁶, ℝ³)",
    mond_effective: "Paramétrisation effective type MOND à grand z (ℝ³)",
  };

  // All remaining registered models (`dgp`, `chaplygin`, `cardassian`, `siv`, `cosmography`, `janus`, `de_sitter`, `radiation`)
  // and user-defined Sandbox models render directly via the WYSIWYG math AST typesetter.
  const sb = slotData.sandboxConfig;
  const paramSymbols = new Map<string, string>();
  for (const p of slotData.parameters) {
    if (p.id && p.symbol) {
      paramSymbols.set(p.id, p.symbol);
    }
  }
  const mathOpts = {
    paramSymbols,
    whereLabel: t("ui.sandbox.wysiwyg.where"),
    ifLabel: t("ui.sandbox.wysiwyg.if_kw"),
    elseLabel: t("ui.sandbox.wysiwyg.else_kw"),
  };
  const metricLabel = MODEL_EQUATION_NOTES[id] ?? sb?.signature ?? sb?.metric ?? slotData.geometry;

  if (sb?.hubble_expr) {
    box.append(
      eqLine(
        "E(z)",
        renderMathExpression(sb.hubble_expr, mathOpts).node,
        metricLabel,
      ),
      eqLine(
        eqFrag(eqSym("D", "C"), "(z)"),
        buildComovingIntegralNode(),
        sb.speed_of_light_expr ? "D_H(z) = c(z) / H₀ [Mpc]" : "D_H = c / H₀ [Mpc]",
      ),
    );
  } else if (sb?.distance_expr) {
    box.append(
      eqLine(
        eqFrag(eqSym("D", "C"), "(z)"),
        renderMathExpression(sb.distance_expr, mathOpts).node,
        metricLabel,
      ),
    );
  }

  const dlExpr = sb?.luminosity_distance_expr ?? sb?.d_l_expr;
  const daExpr = sb?.angular_diameter_distance_expr ?? sb?.d_a_expr;
  const tlExpr = sb?.lookback_time_expr ?? sb?.lookback_expr;
  const vcExpr = sb?.comoving_volume_expr ?? sb?.v_c_expr;
  const czExpr = sb?.speed_of_light_expr;
  const etaExpr = sb?.etherington_eta_expr;

  if (czExpr) box.append(eqLine("c(z)", renderMathExpression(czExpr, mathOpts).node, "km/s"));
  if (etaExpr) {
    box.append(
      eqLine(
        "η(z)",
        renderMathExpression(etaExpr, mathOpts).node,
        "d_L = (1 + z)^(1 + η) D_M",
      ),
    );
  }
  if (dlExpr) box.append(eqLine(eqFrag(eqSym("d", "L"), "(z)"), renderMathExpression(dlExpr, mathOpts).node));
  if (daExpr) box.append(eqLine(eqFrag(eqSym("d", "A"), "(z)"), renderMathExpression(daExpr, mathOpts).node));
  if (tlExpr) box.append(eqLine(eqFrag(eqSym("t", "L"), "(z)"), renderMathExpression(tlExpr, mathOpts).node));
  if (vcExpr) box.append(eqLine(eqFrag(eqSym("V", "C"), "(z)"), renderMathExpression(vcExpr, mathOpts).node));
  box.append(
    createEl(
      "div",
      "eq-note",
      t(
        dlExpr || daExpr || etaExpr
          ? "ui.sandbox.wysiwyg.etherington_overridden"
          : "ui.sandbox.wysiwyg.etherington_assumed",
      ),
    ),
  );

  if (sb?.embed_x_expr || sb?.embed_y_expr || sb?.embed_z_expr || sb?.embed_t_expr) {
    const coords = [
      sb.embed_x_expr ? `x = ${sb.embed_x_expr}` : null,
      sb.embed_y_expr ? `y = ${sb.embed_y_expr}` : null,
      sb.embed_z_expr ? `z = ${sb.embed_z_expr}` : null,
      sb.embed_t_expr ? `t = ${sb.embed_t_expr}` : null,
    ]
      .filter(Boolean)
      .join(" ; ");
    box.append(eqLine("X₄(z, α, δ)", coords));
  } else if (sb?.embed_r_expr || sb?.embed_t_expr) {
    box.append(
      eqLine(
        "X₄(z, n̂)",
        `( (${sb.embed_r_expr ?? "D_C"}) n̂ , ${sb.embed_t_expr ?? "0"} )`,
      ),
    );
  }
  return box;
}

function appendSvgFigure(
  parent: HTMLElement,
  captionText: string,
  svgSource: string | null,
): void {
  if (!svgSource) return;
  const fig = createEl("figure", "report-figure");
  const parsed = new DOMParser().parseFromString(svgSource, "image/svg+xml");
  const svgRoot = parsed.documentElement;
  if (!svgRoot || svgRoot.nodeName.toLowerCase() !== "svg") {
    return;
  }
  fig.append(document.importNode(svgRoot, true));
  fig.append(createEl("figcaption", "report-figcaption", captionText));
  parent.append(fig);
}

/** Builds the complete thesis-appendix report DOM element. */
export function buildCompleteReportDocument(input: CompleteReportInput): HTMLElement {
  const doc = createEl("article", "report-document");
  doc.dataset.testid = "complete-report-doc";

  const now = input.generatedAt ?? new Date();
  const locale = activeLocale();
  const formattedDate = new Intl.DateTimeFormat(locale, {
    dateStyle: "long",
    timeStyle: "medium",
  }).format(now);

  // Header
  const header = createEl("header", "report-header");
  header.append(
    createEl("h1", "report-title", t("ui.report.title")),
    createEl(
      "p",
      "report-subtitle",
      t("ui.report.subtitle", {
        date: `${formattedDate} (${now.toISOString()})`,
        version: input.metadata.crate_version,
      }),
    ),
  );
  doc.append(header);

  // Section 1: Summary
  const sec1 = createEl("section", "report-section");
  sec1.append(createEl("h2", "report-h2", t("ui.report.sec_summary")));
  const grid = createEl("div", "report-summary-grid");

  const addSummaryCard = (label: string, value: string): void => {
    const card = createEl("div", "report-card");
    card.append(createEl("div", "report-card-label", label));
    card.append(createEl("div", "report-card-val", value));
    grid.append(card);
  };

  const cat = input.metadata.catalog;
  if (cat && cat.count > 0) {
    const zSpan =
      cat.z_min !== null && cat.z_max !== null && cat.z_mean !== null
        ? `z ∈ [${cat.z_min.toFixed(4)}, ${cat.z_max.toFixed(4)}] (⟨z⟩ = ${cat.z_mean.toFixed(4)})`
        : t("ui.ab.na");
    addSummaryCard(
      t("ui.report.catalog"),
      `${cat.name || "Catalog"} — ${t("ui.catalog.loaded", { count: cat.count })} · ${zSpan} · mag: ${cat.with_magnitude_count}/${cat.count}`,
    );
  } else {
    addSummaryCard(t("ui.report.catalog"), t("ui.catalog.empty"));
  }
  if (input.tiledSummary) {
    addSummaryCard(
      t("ui.report.tiled_guard"),
      input.tiledSummary.hasStratifiedSample
        ? t("ui.report.tiled_stratified_note", {
            tiles: input.tiledSummary.tileCount,
            objects: input.tiledSummary.residentObjects,
          })
        : t("ui.report.tiled_partial_warning", {
            tiles: input.tiledSummary.tileCount,
            objects: input.tiledSummary.residentObjects,
          }),
    );
  }

  const angleFactor = input.angleUnit === "rad" ? DEG_TO_RAD : 1;
  const angleSuffix = input.angleUnit === "rad" ? " rad" : "°";
  const dec = input.angleUnit === "rad" ? 4 : 2;
  const frameText = `α = ${(input.frameDeg.raDeg * angleFactor).toFixed(dec)}${angleSuffix}, δ = ${(input.frameDeg.decDeg * angleFactor).toFixed(dec)}${angleSuffix}, β = ${(input.frameDeg.betaDeg * angleFactor).toFixed(dec)}${angleSuffix} · ${t(`ui.view.mode.${input.viewMode === "morph" && !input.abEnabled ? "simple" : input.viewMode}`)} · 3D: ${input.projection3dMode} — ${t("ui.report.axes_desc")}`;
  addSummaryCard(t("ui.report.frame"), frameText);

  if (input.selection && input.selection.selected_count > 0) {
    const zRange =
      input.selection.z_min !== null &&
      input.selection.z_max !== null &&
      input.selection.z_mean !== null
        ? ` · ${t("ui.selection.z_range", {
            zMin: input.selection.z_min.toFixed(3),
            zMax: input.selection.z_max.toFixed(3),
            dz: (input.selection.z_max - input.selection.z_min).toFixed(3),
            zMean: input.selection.z_mean.toFixed(3),
          })}`
        : "";
    const centroidStr =
      input.selection.centroid_ra_deg !== null && input.selection.centroid_dec_deg !== null
        ? ` · RA_c=${input.selection.centroid_ra_deg.toFixed(2)}°, Dec_c=${input.selection.centroid_dec_deg.toFixed(2)}°`
        : "";
    addSummaryCard(
      t("ui.report.selection"),
      `${t("ui.selection.count", {
        selected: input.selection.selected_count,
        total: input.selection.total_count,
      })}${zRange}${centroidStr}`,
    );
  }

  if (input.rulerMeasurement) {
    const m = input.rulerMeasurement;
    const sepStr =
      input.angleUnit === "rad"
        ? `${(m.angular_separation_deg * DEG_TO_RAD).toFixed(5)} rad`
        : `${m.angular_separation_deg.toFixed(4)}°`;
    const distA = Number.isFinite(m.distance_a_mpc)
      ? `${m.distance_a_mpc.toFixed(3)} Mpc`
      : t("ui.ab.na");
    const distB =
      m.distance_b_mpc !== null && m.distance_b_mpc !== undefined
        ? ` · d_B = ${Number.isFinite(m.distance_b_mpc) ? `${m.distance_b_mpc.toFixed(3)} Mpc` : t("ui.ab.na")}`
        : "";
    addSummaryCard(
      t("ui.report.ruler"),
      `#${m.first.index + 1} (z=${m.first.redshift.toFixed(4)}) ↔ #${m.second.index + 1} (z=${m.second.redshift.toFixed(4)}) · θ = ${sepStr} · d_A = ${distA}${distB}`,
    );
  }

  if (input.isoParams.enabled) {
    const rsdSuffix =
      input.isoParams.sigmaVKmS > 0 ? `, σ_v=${input.isoParams.sigmaVKmS} km/s` : "";
    addSummaryCard(
      t("ui.report.isotropic"),
      `N = ${input.isoParams.count}, z ∈ [${input.isoParams.zMin}, ${input.isoParams.zMax}], (α₀=${input.isoParams.centerRaDeg}°, δ₀=${input.isoParams.centerDecDeg}°, θ=${input.isoParams.halfAngleDeg}°), seed=${input.isoParams.seed}${rsdSuffix}`,
    );
  }

  if (input.abEnabled && input.comparison) {
    const fmtPct = (v: number | null | undefined): string =>
      v === null || v === undefined ? t("ui.ab.na") : `${(v * 100).toFixed(4)} %`;
    addSummaryCard(
      t("ui.report.ab_comparison"),
      `${t("ui.ab.mean_diff", { value: fmtPct(input.comparison.mean_relative_distance_diff) })} · ${t("ui.ab.max_diff", { value: fmtPct(input.comparison.max_relative_distance_diff) })}`,
    );
  }

  if (input.radialHomogeneity && input.radialHomogeneity.v_vmax_mean_a !== null) {
    const rh = input.radialHomogeneity;
    const meanA = rh.v_vmax_mean_a;
    if (meanA !== null) {
      const base = t("ui.diagnostics.radial_summary", {
        valid: rh.valid_count_a,
        total: rh.total_count,
        mean: meanA.toFixed(3),
        sigma: (rh.v_vmax_sigma_a ?? 0).toFixed(3),
        ks: (rh.ks_stat_a ?? 0).toFixed(3),
        chi2: (rh.chi2_reduced_a ?? 0).toFixed(2),
      });
      const bSuffix =
        input.abEnabled && rh.v_vmax_mean_b !== null ? ` · B: ${rh.v_vmax_mean_b.toFixed(3)}` : "";
      const caveat = rh.flux_limited ? "" : ` — ${t("ui.diagnostics.radial_volume_warning")}`;
      addSummaryCard(t("ui.report.radial_homogeneity"), `${base}${bSuffix}${caveat}`);
    }
  }

  sec1.append(grid);
  doc.append(sec1);

  // Section 2: Cosmological models & analytical equations
  const sec2 = createEl("section", "report-section");
  sec2.append(createEl("h2", "report-h2", t("ui.report.sec_models")));

  const renderSlotCard = (slotData: ReportModelSlotData): void => {
    const slotWrap = createEl("div", "report-model-card");
    const geomLabel = t(`ui.curvature.${slotData.geometry}`);
    const slotHeading = `${t(slotData.slot === "A" ? "ui.slot.a.label" : "ui.slot.b.label")} : ${slotData.modelName} (${slotData.modelId}) — ${geomLabel}`;
    slotWrap.append(createEl("h3", "report-h3", slotHeading));

    if (slotData.causalCells !== null && Number.isFinite(slotData.causalCells)) {
      const cellStr =
        slotData.causalCells >= 100
          ? Math.round(slotData.causalCells).toString()
          : slotData.causalCells.toFixed(1);
      slotWrap.append(
        createEl(
          "p",
          "report-causal",
          t("ui.report.causal_cells", {
            z: Math.round(input.omegaParams.zDecoupling),
            count: cellStr,
          }),
        ),
      );
    }

    if (slotData.parameters.length > 0) {
      const tbl = createEl("table", "report-table");
      const thead = document.createElement("thead");
      const hRow = document.createElement("tr");
      for (const hKey of [
        "ui.report.col_symbol",
        "ui.report.col_name",
        "ui.report.col_value",
        "ui.report.col_unit",
      ]) {
        hRow.append(createEl("th", undefined, t(hKey)));
      }
      thead.append(hRow);
      tbl.append(thead);

      const tbody = document.createElement("tbody");
      for (const p of slotData.parameters) {
        const tr = document.createElement("tr");
        tr.append(
          createEl("td", "mono", p.symbol),
          createEl("td", undefined, p.label),
          createEl("td", "num", formatReportNumber(p.value, 7)),
          createEl("td", undefined, p.unit || "—"),
        );
        tbody.append(tr);
      }
      tbl.append(tbody);
      slotWrap.append(tbl);
    }

    if (slotData.domainStatus && slotData.domainStatus.out_of_domain_count > 0) {
      const ds = slotData.domainStatus;
      slotWrap.append(
        createEl(
          "p",
          "report-domain-warning",
          t("ui.report.domain_warning", {
            valid: ds.valid_count,
            total: ds.total_count,
            oob: ds.out_of_domain_count,
            zMin: ds.oob_min_z !== null ? ds.oob_min_z.toFixed(3) : t("ui.ab.na"),
            radius: Math.round(ds.boundary_radius_mpc),
          }),
        ),
      );
    }

    slotWrap.append(buildModelEquationsBlock(slotData));
    sec2.append(slotWrap);
  };

  renderSlotCard(input.slotA);
  if (input.abEnabled && input.slotB) {
    renderSlotCard(input.slotB);
  }
  doc.append(sec2);

  // Section 3: Physical constants & numerical setup
  const sec3 = createEl("section", "report-section");
  sec3.append(createEl("h2", "report-h2", t("ui.report.sec_constants")));
  const constTbl = createEl("table", "report-table");
  const cHead = document.createElement("thead");
  const cHRow = document.createElement("tr");
  for (const hKey of [
    "ui.report.col_symbol",
    "ui.report.col_name",
    "ui.report.col_value",
    "ui.report.col_unit",
  ]) {
    cHRow.append(createEl("th", undefined, t(hKey)));
  }
  cHead.append(cHRow);
  constTbl.append(cHead);

  const cBody = document.createElement("tbody");
  const c = input.metadata.constants;
  const num = input.metadata.numerics;
  const constRows: [string, string, string, string][] = [
    ["c", "speed_of_light_km_s", formatReportNumber(c.speed_of_light_km_s, 9), "km·s⁻¹"],
    ["1 Mpc", "megaparsec_in_km", formatReportNumber(c.megaparsec_in_km, 10), "km"],
    ["1 yr", "julian_year_in_seconds", formatReportNumber(c.julian_year_in_seconds, 8), "s"],
    ["1 Gyr", "years_per_gyr", formatReportNumber(c.years_per_gyr, 4), "yr"],
    [
      "ε_abs, ε_rel, depth",
      t("ui.report.quadrature"),
      `${num.quadrature.abs_tol.toExponential(1)} / ${num.quadrature.rel_tol.toExponential(1)} / d=${num.quadrature.max_depth}`,
      "—",
    ],
    [
      "N_d, N_V, ε_k, χ_T",
      t("ui.report.tabulation"),
      `${num.distance_table_steps} / ${num.volume_table_steps} / ${num.flat_curvature_epsilon.toExponential(1)} / ${num.small_chi_taylor_threshold.toExponential(1)}`,
      "—",
    ],
  ];
  for (const [sym, name, val, unit] of constRows) {
    const tr = document.createElement("tr");
    tr.append(
      createEl("td", "mono", sym),
      createEl("td", undefined, name),
      createEl("td", "num", val),
      createEl("td", undefined, unit),
    );
    cBody.append(tr);
  }
  constTbl.append(cBody);
  sec3.append(constTbl);
  doc.append(sec3);

  // Section 4: Vector Figures
  const sec4 = createEl("section", "report-section");
  sec4.append(createEl("h2", "report-h2", t("ui.report.sec_figures")));

  const viewModeLabel = t(
    `ui.view.mode.${input.viewMode === "morph" && !input.abEnabled ? "simple" : input.viewMode}`,
  );
  appendSvgFigure(
    sec4,
    t("ui.report.fig_projection", { mode: viewModeLabel }),
    input.figures.mainSvg,
  );
  appendSvgFigure(sec4, t("ui.report.fig_diagnostics"), input.figures.diagnosticsSvg);
  appendSvgFigure(sec4, t("ui.report.fig_omega"), input.figures.omegaPlaneSvg);
  doc.append(sec4);

  return doc;
}

/** Mounts the complete report into `#print-export-sheet` and invokes `window.print()`. */
export function printCompleteReport(input: CompleteReportInput): HTMLElement {
  const sheet = ensurePrintSheet();
  const doc = buildCompleteReportDocument(input);
  sheet.replaceChildren(doc);
  window.print();
  return doc;
}
