import { describe, expect, it } from "vitest";
import {
  SUPPORTED_LOCALES,
  activeLocale,
  detectPreferredLocale,
  onLocaleChange,
  setLocale,
  t,
} from "../../src/i18n.js";
import { formatErrorMessage, inferCatalogFormat } from "../../src/main.js";
import {
  GALACTIC_CENTER_DISTANCE_PC,
  buildConstellationVerticesPc,
  buildGalacticReferenceGeometry,
} from "../../src/constellations.js";
import {
  estimateSpectralInfo,
  hydrateRemoteObjectNames,
  hydrateRemoteOpenNgc,
  resolveCommonObjectName,
  resolveObjectTypeHint,
  searchNamedObjects,
} from "../../src/starNames.js";
import {
  buildSimbadQueryUrl,
  getSimbadStatus,
  lookupSimbadObject,
  parseSimbadCsvResponse,
  resetSimbadCache,
} from "../../src/simbadLookup.js";
import {
  DEFAULT_FILTER_STATE,
  evaluateCatalogFilterMask,
} from "../../src/ui/filtersWindow.js";
import {
  buildOnlineQueryPlan,
  buildOnlineQuerySpec,
  buildStellarMirrorCandidates,
  buildTileQuerySpec,
  computeOnlineFiltersHash,
  decodeMaybeGzipBytes,
  filterStellarCsv,
  isStellarSource,
  DEFAULT_ONLINE_QUERY_PARAMS,
  extractSyncStateFromText,
  fetchHttpByteRange,
  fetchOnlineCatalogChunked,
  filterExtragalacticCsv,
  hasOktailMirrorSource,
  normalizeAsuTsv,
  resetVizierFallbackState,
  resolveVizierFallbackUrl,
  serializeSyncHeader,
} from "../../src/onlineCatalogs.js";
import { CameraTileScheduler, tileKeyCanonicalId } from "../../src/tileScheduler.js";
import { compressCatalogCsv, compressCatalogCsvStream } from "../../src/catalogStorage.js";
import { getSourceFreshnessPolicy, PersistentTileCache } from "../../src/tileCache.js";
import {
  DEFAULT_CAMERA_DISTANCE_MPC,
  MAX_CAMERA_DISTANCE_MPC,
  MIN_CAMERA_DISTANCE_MPC,
  WebGl2CosmographyRenderer,
  buildMvpMatrix,
  buildObserverMvpMatrix,
  computeCameraDragDeltas,
  computeClipPlanes,
  computeCrossfadeAlphas,
  computeLookAtAngles,
  computeObserverBasis,
  computeObserverCursorZoomAngles,
  computeOrbitCursorZoomShift,
  computeTileLodStride,
  extractFrustumPlanes,
  hexToRgb01,
  hexToRgbaCss,
  isPickableObjectIndex,
  normalizeWheelZoomFactor,
  sanitizeDisplayPalette,
  sphereIntersectsFrustum,
  type Projection3DMode,
} from "../../src/renderer/index.js";
import {
  MISSING_SCALAR_RGB,
  buildColormapGradientCss,
  buildColormapLutRgba,
  computeMagnitudeSizeMultiplier,
  computeMagnitudeSizingBounds,
  computeScalarBounds,
  normalizeScalarToT,
  sampleLutRgbBytes,
  sanitizeRenderAppearance,
} from "../../src/renderer/colormap.js";
import { decodeSceneHash, encodeSceneHash } from "../../src/sceneState.js";
import { escapeSvgText, renderMetadataCartoucheSvg } from "../../src/svgExport.js";
import { formatReportNumber } from "../../src/reportExport.js";
import { DEFAULT_ISOTROPIC_PARAMS, type ModelSlot, type ParameterSpecDto } from "../../src/ui/index.js";
import { SixViewsGridRenderer, projectXyztToBasis } from "../../src/renderer/sixViews.js";
import type { DiagnosticCurveKind } from "../../src/ui/diagnosticsWindow.js";
import { parseMathAst } from "../../src/ui/mathPreview.js";
import {
  collectTransferables,
  serializeWorkerError,
  serializeWorkerTrapError,
} from "../../src/wasmWorker.js";

describe("Frontend contracts", () => {
  it("supports A/B model slots and declarative parameter specs", () => {
    const slots: ModelSlot[] = ["A", "B"];
    const spec: ParameterSpecDto = {
      id: "Om0",
      label: "param.om0.label",
      symbol: "Ω_m",
      default_value: 0.315,
      min: 0.0,
      max: 5.0,
      step: 0.01,
    };

    expect(slots).toEqual(["A", "B"]);
    expect(spec.default_value).toBeGreaterThanOrEqual(spec.min);
    expect(spec.default_value).toBeLessThanOrEqual(spec.max);
  });

  it("resolves i18n keys, switches locales at runtime, and checks parity across fr/en/es/de", () => {
    expect(activeLocale()).toBe("fr");
    expect(t("ui.wasm.status.ready", { version: "0.1.0" })).toContain("0.1.0");
    expect(t("missing.key.fallback")).toBe("missing.key.fallback");

    let notifications = 0;
    const unsubscribe = onLocaleChange(() => {
      notifications += 1;
    });
    try {
      for (const locale of SUPPORTED_LOCALES) {
        setLocale(locale);
        expect(activeLocale()).toBe(locale);
        expect(t("ui.diagnostics.toggle")).not.toBe("ui.diagnostics.toggle");
        expect(t("ui.diagnostics.multi_mode")).not.toBe("ui.diagnostics.multi_mode");
        expect(t("ui.diagnostics.schmidt_flux_mode")).not.toBe("ui.diagnostics.schmidt_flux_mode");
        expect(t("ui.diagnostics.radial_volume_warning")).not.toBe("ui.diagnostics.radial_volume_warning");
        expect(t("ui.diagnostics.kind.spacetime")).not.toBe("ui.diagnostics.kind.spacetime");
        expect(t("ui.view.radial_mode.comoving")).not.toBe("ui.view.radial_mode.comoving");
        expect(t("ui.view.radial_mode.angular_diameter")).not.toBe("ui.view.radial_mode.angular_diameter");
        expect(t("ui.epoch.title")).not.toBe("ui.epoch.title");
        expect(t("ui.epoch.count", { matched: 1, total: 2, tMin: "0.00", tMax: "5.00" })).toContain("1 / 2");
        expect(t("ui.topology.title")).not.toBe("ui.topology.title");
        expect(t("ui.topology.mode.flat_torus")).not.toBe("ui.topology.mode.flat_torus");
        expect(t("ui.topology.mode.poincare_s3")).not.toBe("ui.topology.mode.poincare_s3");
        expect(t("ui.topology.status_torus", { shells: 26, vol: "27.00" })).toContain("26");
        expect(t("ui.topology.poincare_locked_hint")).not.toBe("ui.topology.poincare_locked_hint");
        expect(t("ui.report.title")).not.toBe("ui.report.title");
        expect(t("ui.report.sec_models")).not.toBe("ui.report.sec_models");
        expect(t("ui.about.toggle")).not.toBe("ui.about.toggle");
        expect(t("ui.about.title")).not.toBe("ui.about.title");
        expect(t("ui.about.credits_heading")).not.toBe("ui.about.credits_heading");
        expect(t("ui.sandbox.wysiwyg.title")).not.toBe("ui.sandbox.wysiwyg.title");
        expect(t("ui.sandbox.wysiwyg.etherington_assumed")).not.toBe("ui.sandbox.wysiwyg.etherington_assumed");
        expect(t("ui.sandbox.wysiwyg.etherington_overridden")).not.toBe("ui.sandbox.wysiwyg.etherington_overridden");
        expect(t("ui.sandbox.presets.title")).not.toBe("ui.sandbox.presets.title");
        expect(t("ui.sandbox.palette.label")).not.toBe("ui.sandbox.palette.label");
        expect(t("ui.sandbox.template.load")).not.toBe("ui.sandbox.template.load");
        expect(t("ui.sandbox.export_file")).not.toBe("ui.sandbox.export_file");
        expect(t("model.janus.name")).not.toBe("model.janus.name");
        expect(t("model.dgp.name")).not.toBe("model.dgp.name");
        expect(t("model.chaplygin.name")).not.toBe("model.chaplygin.name");
        expect(t("model.cardassian.name")).not.toBe("model.cardassian.name");
        expect(t("model.siv.name")).not.toBe("model.siv.name");
        expect(t("model.cosmography.name")).not.toBe("model.cosmography.name");
        expect(t("model.de_sitter.name")).not.toBe("model.de_sitter.name");
        expect(t("model.radiation.name")).not.toBe("model.radiation.name");
        expect(t("model.vsl.name")).not.toBe("model.vsl.name");
        expect(t("model.bounce_torsion.name")).not.toBe("model.bounce_torsion.name");
        expect(t("model.mond_effective.name")).not.toBe("model.mond_effective.name");
        expect(t("ui.view.earth_marker")).not.toBe("ui.view.earth_marker");
        expect(t("ui.view.localize_zoom")).not.toBe("ui.view.localize_zoom");
        expect(t("ui.view.center_earth")).not.toBe("ui.view.center_earth");
        expect(t("ui.export_svg")).not.toBe("ui.export_svg");
        expect(t("ui.export_pdf")).not.toBe("ui.export_pdf");
        expect(t("ui.catalog.export_votable")).not.toBe("ui.catalog.export_votable");
        expect(t("ui.catalog.export_json")).not.toBe("ui.catalog.export_json");
        expect(t("ui.selection.export_json")).not.toBe("ui.selection.export_json");
        expect(t("ui.prefs.title")).not.toBe("ui.prefs.title");
        expect(t("ui.frame.ra_rad")).not.toBe("ui.frame.ra_rad");
        expect(t("ui.ruler.angular_sep_rad")).not.toBe("ui.ruler.angular_sep_rad");
        expect(t("model.flrw.name")).not.toBe("model.flrw.name");
        expect(t("model.tired_light.name")).not.toBe("model.tired_light.name");
        expect(t("model.milne.name")).not.toBe("model.milne.name");
        expect(t("model.rh_ct.name")).not.toBe("model.rh_ct.name");
        expect(t("model.eds.name")).not.toBe("model.eds.name");
        expect(t("model.sandbox.name")).not.toBe("model.sandbox.name");
        expect(t("error.renderer.shader_compile", { detail: "err" })).toContain("err");
      }
      expect(notifications).toBe(SUPPORTED_LOCALES.length - 1);
      expect(detectPreferredLocale(["en-US", "fr"], "", false)).toBe("en");
      expect(detectPreferredLocale(["es-419"], "", false)).toBe("es");
      expect(detectPreferredLocale(["ja-JP", "de-DE"], "", false)).toBe("de");
      expect(detectPreferredLocale(["en-US"], "", true)).toBe("fr");
      expect(detectPreferredLocale(["en-US"], "?lang=es", true)).toBe("es");
    } finally {
      unsubscribe();
      setLocale("fr");
    }
  });

  it("infers catalog formats from file extensions", () => {
    expect(inferCatalogFormat("Burbridge-p.txt")).toBe("ascii_legacy");
    expect(inferCatalogFormat("sdss.CSV")).toBe("csv");
    expect(inferCatalogFormat("survey.tsv")).toBe("tsv");
    expect(inferCatalogFormat("vizier.tab.gz")).toBe("tsv");
    expect(inferCatalogFormat("milliquas.json.gz")).toBe("json");
    expect(inferCatalogFormat("Burbridge.xml")).toBe("votable_xml");
    expect(inferCatalogFormat("gaia.vot")).toBe("votable_xml");
    expect(inferCatalogFormat("gaia.vot.gz")).toBe("votable_xml");
    expect(inferCatalogFormat("desi_zcat.fits")).toBe("fits");
    expect(inferCatalogFormat("sdss.FIT")).toBe("fits");
    expect(inferCatalogFormat("catalog.fits.gz")).toBe("fits");
    expect(inferCatalogFormat("survey.uvc")).toBe("uvcol");
    expect(inferCatalogFormat("survey.arrow")).toBe("arrow");
    expect(inferCatalogFormat("1000.html")).toBe("html");
    expect(inferCatalogFormat("export.htm.gz")).toBe("html");
  });

  it("computes conservative A/B opacity crossfade without geometric distortion", () => {
    expect(computeCrossfadeAlphas(0)).toEqual({ alphaA: 1, alphaB: 0 });
    expect(computeCrossfadeAlphas(0.25)).toEqual({ alphaA: 1, alphaB: 0.5 });
    expect(computeCrossfadeAlphas(0.5)).toEqual({ alphaA: 1, alphaB: 1 });
    expect(computeCrossfadeAlphas(0.75)).toEqual({ alphaA: 0.5, alphaB: 1 });
    expect(computeCrossfadeAlphas(1)).toEqual({ alphaA: 0, alphaB: 1 });
  });

  it("converts hex display palette colors accurately", () => {
    expect(hexToRgb01("#ff0080")).toEqual([1, 0, 128 / 255]);
    expect(hexToRgbaCss("#00ff00", 0.5)).toBe("rgba(0, 255, 0, 0.5)");
    expect(hexToRgb01("invalid")).toEqual([1, 1, 1]);

    const lut = buildColormapLutRgba("viridis");
    expect(lut.length).toBe(256 * 4);
    expect(buildColormapGradientCss("spectrum")).toContain("linear-gradient(");
    const bounds = computeScalarBounds(new Float32Array([0.1, 1.0, 10.0, NaN]), "log", "redshift");
    expect(bounds.useLog).toBe(true);
    expect(bounds.invert).toBe(false);
    expect(normalizeScalarToT(NaN, bounds)).toBeNull();
    expect(normalizeScalarToT(0, bounds)).toBe(0);
    expect(sampleLutRgbBytes(lut, null)).toEqual(MISSING_SCALAR_RGB);
    const magBounds = computeScalarBounds(new Float32Array([16, 22]), "log", "magnitude");
    expect(magBounds.invert).toBe(true);
    expect(normalizeScalarToT(16, magBounds)).toBeCloseTo(1, 5);

    expect(sanitizeDisplayPalette({ modelA: "#AABBCC", background: "nope" })).toEqual({
      modelA: "#aabbcc",
      modelB: "#ffa640",
      background: "#080a12",
      hypercube: "#ff5ca8",
    });
    expect(sanitizeRenderAppearance({ colorBy: "redshift", pointSizePx: 99, opacity: -1, additive: true })).toEqual({
      colorBy: "redshift",
      colormap: "spectrum",
      scale: "linear",
      pointSizePx: 6.0,
      opacity: 0.05,
      additive: true,
      sizeByMagnitude: false,
    });

    const hash = encodeSceneHash({
      v: 1,
      loc: "en",
      ab: true,
      mA: "flrw_lcdm",
      pA: { H0: 72.5, Om0: 0.3 },
      view: "six",
      proj: "stereographic",
      morph: 0.5,
      frame: { raDeg: 45, decDeg: -10, betaDeg: 15 },
    });
    expect(hash.startsWith("#scene=")).toBe(true);
    const decoded = decodeSceneHash(hash);
    expect(decoded?.loc).toBe("en");
    expect(decoded?.mA).toBe("flrw_lcdm");
    expect(decoded?.pA).toEqual({ H0: 72.5, Om0: 0.3 });
    expect(decoded?.view).toBe("six");
    expect(decodeSceneHash("#scene=invalid!!!")).toBeNull();
  });

  it("exposes valid Axis 3 defaults and resolves all diagnostic/UI i18n keys", () => {
    const projections: Projection3DMode[] = ["orthogonal", "stereographic", "gnomonic"];
    const kinds: DiagnosticCurveKind[] = [
      "distance",
      "lookback",
      "scale_factor",
      "integrand",
      "redshift_hist",
      "correlation_xi",
    ];
    expect(projections).toHaveLength(3);
    expect(kinds).toHaveLength(6);
    expect(DEFAULT_ISOTROPIC_PARAMS.count).toBeGreaterThan(0);
    expect(DEFAULT_ISOTROPIC_PARAMS.zMin).toBeLessThan(DEFAULT_ISOTROPIC_PARAMS.zMax);
    expect(DEFAULT_ISOTROPIC_PARAMS.halfAngleDeg).toBeGreaterThan(0);
    expect(DEFAULT_ISOTROPIC_PARAMS.halfAngleDeg).toBeLessThanOrEqual(180);

    const requiredKeys = [
      "ui.projection3d.label",
      "ui.projection3d.orthogonal",
      "ui.projection3d.stereographic",
      "ui.projection3d.gnomonic",
      "ui.projection3d.flat_hint",
      "ui.isotropic.count",
      "ui.isotropic.z_min",
      "ui.isotropic.z_max",
      "ui.isotropic.ra",
      "ui.isotropic.dec",
      "ui.isotropic.half_angle",
      "ui.isotropic.seed",
      "ui.sandbox.target_slot",
      "ui.sandbox.apply_slot",
      "ui.omega_plane.iso_age_10",
      "ui.omega_plane.iso_age_13_8",
      "ui.diagnostics.toggle",
      "ui.diagnostics.title",
      "ui.diagnostics.kind.distance",
      "ui.diagnostics.kind.lookback",
      "ui.diagnostics.kind.scale_factor",
      "ui.diagnostics.kind.integrand",
      "ui.diagnostics.kind.redshift_hist",
      "ui.diagnostics.kind.correlation_xi",
      "ui.diagnostics.z_max",
      "ui.diagnostics.r_max",
      "ui.diagnostics.bins",
      "ui.diagnostics.selection_only",
      "ui.diagnostics.observed",
      "ui.diagnostics.no_catalog",
      "ui.diagnostics.no_pairs",
      "ui.diagnostics.hist_summary",
      "ui.diagnostics.corr_summary",
      "ui.diagnostics.unavailable",
      "ui.selection.isolate",
      "ui.tab.models",
      "ui.tab.view",
      "ui.tab.analysis",
      "ui.ruler.title",
      "ui.ruler.mode",
      "ui.ruler.hint",
      "ui.ruler.first_selected",
      "ui.ruler.summary_header",
      "ui.ruler.angular_sep",
      "ui.ruler.distance_a",
      "ui.ruler.distance_b",
      "ui.ruler.clear",
      "ui.catalog.drop_hint",
      "ui.catalog.dropping",
      "ui.catalog.sample",
      "ui.catalog.sample_error",
      "ui.online.source.gaia_qso_static",
      "ui.online.static_gaia_note",
      "error.catalog.gzip_unsupported",
      "ui.online.toggle",
      "ui.online.title",
      "ui.online.source.sdss_qso",
      "ui.online.source.sdss_galaxy",
      "ui.online.source.gaia_qso",
      "ui.online.settings.title",
      "ui.online.slice_size",
      "ui.online.delay_ms",
      "ui.online.timeout_sec",
      "ui.online.slice_mode",
      "ui.online.slice_mode.auto",
      "ui.online.slice_mode.sky",
      "ui.online.slice_mode.redshift",
      "ui.online.merge_existing",
      "ui.online.resume",
      "ui.online.sync_ready",
      "ui.online.cancel",
      "ui.online.progress.fetching",
      "ui.online.progress.waiting",
      "ui.online.cancelled",
      "ui.online.partial_saved",
      "ui.catalog.export",
      "ui.catalog.cache_restore",
      "ui.catalog.cache_restored",
      "error.online.invalid_params",
      "error.online.timeout",
      "error.online.proxy_unavailable",
      "error.wasm.invalid_object_index",
      "error.wasm.invalid_scalar_metric",
      "error.renderer.shader_create",
      "error.renderer.shader_compile",
      "error.renderer.program_create",
      "ui.locale.label",
      "ui.locale.fr",
      "ui.locale.en",
      "ui.locale.es",
      "ui.locale.de",
      "ui.export.group",
      "ui.export_png",
      "ui.share.link",
      "ui.share.copied",
      "ui.colors.mapping.title",
      "ui.colors.by.solid",
      "ui.colors.by.redshift",
      "ui.colors.by.distance",
      "ui.colors.by.magnitude",
      "ui.colors.by.abs_magnitude",
      "ui.colors.by.ab_diff",
      "ui.colors.palette.viridis",
      "ui.colors.scale.log",
      "ui.colors.point_size",
      "ui.colors.opacity",
      "ui.colors.additive",
      "ui.colors.legend.none_available",
      "ui.colors.legend.missing",
      "diagnostic.plane.iso_causal_cells",
      "ui.omega_plane.iso_age_band",
      "ui.omega_plane.iso_causal",
      "ui.omega_plane.age_target",
      "ui.omega_plane.age_delta",
      "ui.omega_plane.z_dec",
      "ui.omega_plane.causal_target",
      "ui.omega_plane.causal_readout",
      "ui.omega_plane.causal_unavailable",
    ];
    for (const key of requiredKeys) {
      const translated = t(key);
      expect(translated).not.toBe(key);
      expect(translated.length).toBeGreaterThan(0);
    }

    const sdss = buildOnlineQuerySpec(DEFAULT_ONLINE_QUERY_PARAMS);
    expect(sdss.requiresDevProxy).toBe(false);
    expect(sdss.url).toContain("https://skyserver.sdss.org/dr17/");
    expect(sdss.sql).toContain("fDistanceArcMinEq");

    const gaia = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "gaia_qso",
      radiusDeg: 180,
    });
    expect(gaia.requiresDevProxy).toBe(true);
    expect(gaia.url).toContain("/api/tap-proxy/gaia");
    expect(gaia.sql).toContain("gaiadr3.qso_candidates");

    const gaiaPlan = buildOnlineQueryPlan({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "gaia_qso",
      radiusDeg: 180,
      limit: 120_000,
      sliceSize: 30_000,
      sliceMode: "auto",
    });
    expect(gaiaPlan).toHaveLength(4);
    expect(gaiaPlan[0].sql).toContain("q.source_id >=");
    expect(gaiaPlan[3].sql).toContain("q.source_id BETWEEN");

    const zPlan = buildOnlineQueryPlan({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "sdss_qso",
      radiusDeg: 25,
      zMin: 0.2,
      zMax: 2.2,
      limit: 10_000,
      sliceSize: 2_500,
      sliceMode: "redshift",
    });
    expect(zPlan).toHaveLength(4);
    expect(zPlan[0].sql).toContain("z >= 0.20000 AND z < 0.70000");
    expect(zPlan[3].sql).toContain("z BETWEEN 1.70000 AND 2.20000");

    // Limits above 1,000,000 and > 200 slices are supported without artificial caps.
    const multiMillionPlan = buildOnlineQueryPlan({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "sdss_qso",
      radiusDeg: 180,
      limit: 12_000_000,
      sliceSize: 50_000,
      sliceMode: "sky",
    });
    expect(multiMillionPlan).toHaveLength(240);
    expect(multiMillionPlan[239].totalSlices).toBe(240);

    // CDS TAPVizieR direct CORS catalog query planning (Milliquas, GLADE+, 2MRS, 6dFGS, 2dFGRS).
    const milliquas = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "milliquas_qso",
      radiusDeg: 180,
    });
    expect(milliquas.requiresDevProxy).toBe(false);
    expect(milliquas.url).toContain("https://tapvizier.cds.unistra.fr/TAPVizieR/tap/sync");
    expect(milliquas.sql).toContain('"VII/294/catalog"');

    const gladePlan = buildOnlineQueryPlan({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "glade_plus",
      radiusDeg: 180,
      limit: 60_000,
      sliceSize: 30_000,
      sliceMode: "sky",
    });
    expect(gladePlan).toHaveLength(2);
    expect(gladePlan[0].sql).toContain("zcmb AS z");
    expect(gladePlan[0].sql).toContain("RAJ2000 >=");

    const twomrs = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "twomrs_galaxy",
      zMin: 0.001,
      zMax: 0.1,
    });
    expect(twomrs.sql).toContain('"J/ApJS/199/26/table3"');
    expect(twomrs.sql).toContain("(cz / 299792.458) AS z");

    const sixdf = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "sixdfgs_galaxy",
      zMin: 0.005,
      zMax: 0.2,
    });
    expect(sixdf.sql).toContain('"VII/259/spectra"');
    expect(sixdf.sql).toContain("q_cz >= 3");

    const twodf = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "twodfgrs_galaxy",
      zMin: 0.01,
      zMax: 0.3,
    });
    expect(twodf.sql).toContain('"VII/250/2dfgrs"');
    expect(twodf.sql).toContain("q_z >= 3");

    // Proxy-backed deep/reference catalogs (DESI DR1 on NOIRLab Data Lab & SIMBAD TAP).
    const desiGal = buildOnlineQueryPlan({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "desi_dr1_galaxy",
      radiusDeg: 180,
      limit: 100_000,
      sliceSize: 50_000,
      sliceMode: "sky",
    });
    expect(desiGal).toHaveLength(2);
    expect(desiGal[0].requiresDevProxy).toBe(true);
    expect(desiGal[0].url).toContain("/api/tap-proxy/datalab");
    expect(desiGal[0].sql).toContain("desi_dr1.zpix");
    expect(desiGal[0].sql).toContain("spectype = 'GALAXY'");
    expect(desiGal[0].sql).toContain("mean_fiber_ra >=");

    const desiQso = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "desi_dr1_qso",
      radiusDeg: 10,
    });
    expect(desiQso.sql).toContain("spectype = 'QSO'");
    expect(desiQso.sql).toContain("POINT('ICRS', mean_fiber_ra, mean_fiber_dec)");

    const simbad = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "simbad_extragal",
      radiusDeg: 20,
    });
    expect(simbad.requiresDevProxy).toBe(true);
    expect(simbad.url).toContain("/api/tap-proxy/simbad");
    expect(simbad.sql).toContain("FROM basic");
    expect(simbad.sql).toContain("rvz_redshift AS z");

    for (const srcKey of [
      "ui.online.source.milliquas_qso",
      "ui.online.source.glade_plus",
      "ui.online.source.twomrs_galaxy",
      "ui.online.source.sixdfgs_galaxy",
      "ui.online.source.twodfgrs_galaxy",
      "ui.online.source.desi_dr1_galaxy",
      "ui.online.source.desi_dr1_qso",
      "ui.online.source.simbad_extragal",
    ]) {
      expect(t(srcKey)).not.toBe(srcKey);
    }
    expect(
      formatErrorMessage({ key: "error.catalog.invalid_format", params: { detail: "votable_xml" } }),
    ).toBe("Format de catalogue invalide : votable_xml");
    expect(formatErrorMessage("error.wasm.no_catalog")).toBe("Aucun catalogue chargé en mémoire");

    // 4D basis projection helper matches exact dot products and metric t sign.
    const xyzt = new Float32Array([10, 20, 30, 50, -5, 0, 10, 25]);
    const basis = new Float32Array([1, 0, 0, 0, 0, 1, 0, -1, 0, -1]);
    const out = new Float32Array(8);
    projectXyztToBasis(xyzt, basis, out);
    expect(Array.from(out.slice(0, 4))).toEqual([10, 30, -20, -50]);
    expect(typeof SixViewsGridRenderer).toBe("function");

    const cartouche = renderMetadataCartoucheSvg(
      {
        title: "Test <SVG & Export>",
        modelSummary: "Modèle A: flrw_lcdm",
        paramsSummary: "H0=67.4",
        frameSummary: "α=0° · δ=0° · β=0°",
        objectCountSummary: "7236 objects",
      },
      640,
    );
    expect(cartouche).toContain("Test &lt;SVG &amp; Export&gt;");
    expect(escapeSvgText("\"quoted'")).toBe("&quot;quoted&apos;");
    expect(formatReportNumber(299792.458, 9)).toBe("299792.458");
    expect(formatReportNumber(1e-12, 6)).toContain("e-12");
  });

  it("retries transient 503 responses and preserves partial slices", async () => {
    const { bytes, compressed } = await compressCatalogCsv("ra,dec,z\n10,20,0.5\n");
    expect(bytes.length).toBeGreaterThan(0);
    expect(typeof compressed).toBe("boolean");
    const streamed = await compressCatalogCsvStream(["id,ra_deg,dec_deg,z,mag\n", "1,10,20,0.5,\n"]);
    expect(streamed.bytes.byteLength).toBeGreaterThan(0);

    // Adaptive bisection recovers 100% of dense redshift slices instead of dropping TOP-truncated rows.
    const clustered = Array.from({ length: 85 }, (_, idx) => ({
      id: String(idx + 1),
      ra: 180 + idx * 0.01,
      dec: 0.5,
      z: idx < 75 ? 0.01 + idx * 0.01 : 1.1 + (idx - 75) * 0.05,
    }));
    const seenIds = new Set<string>();
    const origFetchBisect = globalThis.fetch;
    try {
      globalThis.fetch = (async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        const sql = decodeURIComponent(url.searchParams.get("cmd") ?? "");
        const topMatch = sql.match(/SELECT TOP (\d+)/);
        const top = topMatch ? Number(topMatch[1]) : 50;
        const halfOpen = sql.match(/z >= ([\d.]+) AND z < ([\d.]+)/);
        const closed = sql.match(/z BETWEEN ([\d.]+) AND ([\d.]+)/);
        const zLo = Number(halfOpen?.[1] ?? closed?.[1] ?? 0);
        const zHi = Number(halfOpen?.[2] ?? closed?.[2] ?? 10);
        const matched = clustered
          .filter((o) => (halfOpen ? o.z >= zLo && o.z < zHi : o.z >= zLo && o.z <= zHi))
          .slice(0, top);
        const body =
          matched.length > 0
            ? "objid,ra,dec,z\n" + matched.map((o) => `${o.id},${o.ra},${o.dec},${o.z}`).join("\n")
            : "objid,ra,dec,z\n";
        return new Response(body, { status: 200 });
      }) as typeof fetch;

      const recovered = await fetchOnlineCatalogChunked(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          source: "sdss_galaxy",
          zMin: 0,
          zMax: 2,
          limit: 100,
          sliceSize: 50,
          delayMs: 0,
          sliceMode: "redshift",
        },
        {
          onSliceCsv: (csv) => {
            for (const line of csv.split(/\r?\n/).slice(1)) {
              const id = line.split(",")[0]?.trim();
              if (id) seenIds.add(id);
            }
            return seenIds.size;
          },
        },
      );
      expect(recovered.loadedObjects).toBe(85);
      expect(recovered.totalSlices).toBe(3);
      expect(seenIds.size).toBe(85);
    } finally {
      globalThis.fetch = origFetchBisect;
    }

    const origFetch = globalThis.fetch;
    try {
      let calls = 0;
      globalThis.fetch = (async () => {
        calls += 1;
        // Slice 1 succeeds; slice 2 fails once with 503 then permanently with 503 after retries.
        if (calls === 1) {
          return new Response("ra,dec,z\n10,1,0.5\n", { status: 200 });
        }
        return new Response("Service Unavailable", { status: 503 });
      }) as typeof fetch;

      let total = 0;
      const result = await fetchOnlineCatalogChunked(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          limit: 100,
          sliceSize: 50,
          delayMs: 0,
        },
        {
          onSliceCsv: () => {
            total += 1;
            return total;
          },
        },
      );
      expect(result.loadedObjects).toBe(1);
      expect(result.slicesCompleted).toBe(1);
      expect(result.partialErrorKey).toBe("error.online.http");
      expect(result.partialErrorParams).toEqual({ status: 503 });
    } finally {
      globalThis.fetch = origFetch;
    }

    // Session sync header roundtrip & resume from startSliceIndex = 2.
    const header = serializeSyncHeader({
      version: 1,
      params: DEFAULT_ONLINE_QUERY_PARAMS,
      completedSlices: 2,
      totalSlices: 4,
      loadedObjects: 50,
      savedAtIso: "2026-12-21T06:00:00.000Z",
    });
    const parsedSync = extractSyncStateFromText(`${header}id,ra_deg,dec_deg,z,mag\n1,10,20,0.5,\n`);
    expect(parsedSync?.completedSlices).toBe(2);
    expect(parsedSync?.totalSlices).toBe(4);
    expect(extractSyncStateFromText("ra,dec,z\n10,20,0.5\n")).toBeNull();
  });

  it("parses Sandbox mathematical expressions into AST nodes for WYSIWYG preview", () => {
    const powAst = parseMathAst("sqrt(Om0 * (1 + z)^3 + Ode0)");
    expect(powAst.kind).toBe("call");
    if (powAst.kind === "call") {
      expect(powAst.name).toBe("sqrt");
      expect(powAst.args).toHaveLength(1);
    }

    const letAst = parseMathAst("let cz = c * (1 + beta_c * z); (cz / H0) * ln(1 + z)");
    expect(letAst.kind).toBe("let");
    if (letAst.kind === "let") {
      expect(letAst.name).toBe("cz");
      expect(letAst.body.kind).toBe("binary");
    }

    expect(() => parseMathAst("(1 + z)^")).toThrow();

    expect(formatErrorMessage({ key: "error.sandbox.eval", params: { detail: "div0" } })).not.toContain("{detail}");
    expect(formatErrorMessage({ key: "error.sandbox.eval", params: { detail: "div0" } })).toContain("div0");
    expect(t("ui.wasm.status.busy", { version: "0.1.3" })).toContain("0.1.3");
  });

  it("extracts unique transferable ArrayBuffers and serializes Worker errors cleanly", () => {
    const pos = new Float32Array([1, 2, 3]);
    const mask = new Uint8Array([1, 0, 1]);
    const payload = { meta: { selected_count: 2 }, pos, dup: pos, mask };
    const transfers = collectTransferables(payload);
    expect(transfers).toHaveLength(2);
    expect(transfers).toContain(pos.buffer);
    expect(transfers).toContain(mask.buffer);
    expect(collectTransferables(null)).toEqual([]);

    expect(serializeWorkerError("error.wasm.no_catalog")).toEqual({
      message: "error.wasm.no_catalog",
      key: "error.wasm.no_catalog",
    });
    const structured = serializeWorkerError({
      message: "error.catalog.invalid_format",
      key: "error.catalog.invalid_format",
      params: { detail: "fits" },
    });
    expect(structured).toEqual({
      message: "error.catalog.invalid_format",
      key: "error.catalog.invalid_format",
      params: { detail: "fits" },
    });
  });

  it("persists tiles with per-source TTL, expiration eviction, and version invalidation", async () => {
    const cache = new PersistentTileCache();
    await cache.clearAll();

    expect(getSourceFreshnessPolicy("sdss_galaxy").isFrozenRelease).toBe(true);
    expect(getSourceFreshnessPolicy("simbad_extragal").ttlMs).toBeLessThan(
      getSourceFreshnessPolicy("sdss_galaxy").ttlMs,
    );

    const t0 = 1_700_000_000_000;
    await cache.putTile("sdss_galaxy:f1:o1_p0:z0:l0", "sdss_galaxy", "f1", "id,ra,dec,z\n1,10,5,0.2\n", t0);
    await cache.putTile("simbad_extragal:f1:o1_p0:z0:l0", "simbad_extragal", "f1", "id,ra,dec,z\n2,10,5,0.2\n", t0);

    const hitSdss = await cache.getFreshTile("sdss_galaxy:f1:o1_p0:z0:l0", "sdss_galaxy", t0 + 1_000);
    expect(hitSdss?.csvText).toContain("1,10,5,0.2");

    // 7 hours later: SIMBAD expired (6h TTL) while SDSS DR17 remains fresh (30d TTL).
    const t7h = t0 + 7 * 3_600_000;
    expect(await cache.getFreshTile("simbad_extragal:f1:o1_p0:z0:l0", "simbad_extragal", t7h)).toBeNull();
    expect(await cache.getFreshTile("sdss_galaxy:f1:o1_p0:z0:l0", "sdss_galaxy", t7h)).not.toBeNull();

    // Upstream version change on SDSS invalidates only SDSS tiles.
    const origFetch = globalThis.fetch;
    let probeCount = 1000;
    globalThis.fetch = (async () =>
      new Response(`n\n${probeCount}\n`, { status: 200 })) as unknown as typeof fetch;
    try {
      const check1 = await cache.verifySourceVersionIfDue("sdss_galaxy", t7h);
      expect(check1?.changed).toBe(false);

      probeCount = 1005;
      const later = t7h + getSourceFreshnessPolicy("sdss_galaxy").versionCheckIntervalMs + 1000;
      const check2 = await cache.verifySourceVersionIfDue("sdss_galaxy", later);
      expect(check2?.changed).toBe(true);
      expect(check2?.invalidatedTiles).toBeGreaterThanOrEqual(1);
      expect(await cache.getFreshTile("sdss_galaxy:f1:o1_p0:z0:l0", "sdss_galaxy", later)).toBeNull();
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it("plans, fetches, caches, and aborts camera tiles cleanly via CameraTileScheduler", async () => {
    const hashA = computeOnlineFiltersHash({ ...DEFAULT_ONLINE_QUERY_PARAMS, zMax: 2.0 });
    const hashB = computeOnlineFiltersHash({ ...DEFAULT_ONLINE_QUERY_PARAMS, zMax: 4.0 });
    expect(hashA).not.toBe(hashB);

    const tileSpec = buildTileQuerySpec(DEFAULT_ONLINE_QUERY_PARAMS, {
      ra_deg: 45,
      dec_deg: -15,
      cone_radius_deg: 8,
      z_lo: 0.25,
      z_hi: 0.5,
    });
    expect(tileSpec.sql).toContain("fDistanceArcMinEq(45.00000, -15.00000, ra, dec) <= 480.000");
    expect(tileSpec.sql).toContain("z >= 0.25000 AND z < 0.50000");

    const tileCache = new PersistentTileCache();
    await tileCache.clearAll();
    const resident = new Map<string, string>();
    const mockKey = {
      source_id: "sdss_qso",
      filters_hash: hashA,
      healpix_order: 1,
      pix_id: 2,
      z_shell_idx: 1,
      lod_tier: 0,
    };
    const cid = tileKeyCanonicalId(mockKey);

    let tilesUpdatedCount = 0;
    const fakeSession = {
      getCachedTileStats: () => ({
        tiled_mode: resident.size > 0,
        tile_count: resident.size,
        resident_objects: resident.size * 2,
        estimated_bytes: resident.size * 256,
        max_resident_objects: 2_000_000,
        max_gpu_points: 2_000_000,
        evictions_total: 0,
        tile_ids: Array.from(resident.keys()),
      }),
      planCameraTiles: async () => ({
        active_order: 1,
        load_center_ra_deg: 45,
        load_center_dec_deg: -15,
        load_radius_deg: 20,
        keep_radius_deg: 30,
        load_z_min: 0.2,
        load_z_max: 0.5,
        keep_z_min: 0.1,
        keep_z_max: 0.7,
        load_tiles: [
          {
            key: mockKey,
            query_cone: { ra_deg: 45, dec_deg: -15, cone_radius_deg: 10, z_lo: 0.25, z_hi: 0.5 },
            angular_offset_deg: 0,
            priority_score: 0,
          },
        ],
        keep_tile_ids: [cid],
      }),
      touchTiles: async () => fakeSession.getCachedTileStats(),
      evictTilesLru: async () => fakeSession.getCachedTileStats(),
      hasTile: async (id: string) => resident.has(id),
      upsertCatalogTile: async (key: typeof mockKey, raw: string) => {
        resident.set(tileKeyCanonicalId(key), raw);
        return fakeSession.getCachedTileStats();
      },
      appendCatalogTileChunk: async (key: typeof mockKey, raw: string) => {
        const cidKey = tileKeyCanonicalId(key);
        resident.set(cidKey, `${resident.get(cidKey) ?? ""}\n${raw}`);
        return fakeSession.getCachedTileStats();
      },
    };

    const origFetch = globalThis.fetch;
    globalThis.fetch = (async () =>
      new Response("objid,ra,dec,z\nQ1,45,-15,0.3\nQ2,45.1,-14.9,0.4\n", {
        status: 200,
      })) as unknown as typeof fetch;
    try {
      const scheduler = new CameraTileScheduler(
        {
          session: fakeSession as unknown as import("../../src/wasmClient.js").WasmSessionClient,
          tileCache,
          getCameraFrustum: () => ({
            target: [0, 0, 0],
            eye: [0, 0, 1000],
            distance: 1000,
            fovYRad: Math.PI / 3,
            aspect: 1.5,
          }),
          isSixViews: () => false,
          getActiveSlot: () => "A",
          onTilesUpdated: () => {
            tilesUpdatedCount += 1;
          },
          onStatusChange: () => {},
        },
        { debounceMs: 5, maxConcurrent: 2 },
      );

      scheduler.start({ ...DEFAULT_ONLINE_QUERY_PARAMS, delayMs: 0, zMax: 2.0 });
      await new Promise((r) => setTimeout(r, 80));
      expect(tilesUpdatedCount).toBeGreaterThanOrEqual(1);
      expect(resident.has(cid)).toBe(true);

      // Dropping WASM residency without clearing tileCache must serve the second start from cache.
      resident.clear();
      scheduler.start({ ...DEFAULT_ONLINE_QUERY_PARAMS, delayMs: 0, zMax: 2.0 });
      await new Promise((r) => setTimeout(r, 80));
      expect(scheduler.getStatus().cacheHits).toBeGreaterThanOrEqual(1);
      scheduler.stop();

      // Saturated tile response (>= sliceSize) must bisect [0.25, 0.5) and merge sub-slices without eggshell truncation.
      await tileCache.clearAll();
      resident.clear();
      const queriesSeen: string[] = [];
      globalThis.fetch = (async (input: RequestInfo | URL) => {
        const u = new URL(typeof input === "string" ? input : input.toString());
        const sql = u.searchParams.get("cmd") ?? "";
        queriesSeen.push(sql);
        if (sql.includes("COUNT(*)")) {
          return new Response("n\n500\n", { status: 200 });
        }
        if (sql.includes("z >= 0.25000 AND z < 0.50000")) {
          const saturatedRows = Array.from({ length: 50 }, (_, idx) => `SAT${idx},45,-15,0.26`).join("\n");
          return new Response(`objid,ra,dec,z\n${saturatedRows}\n`, { status: 200 });
        }
        return new Response("objid,ra,dec,z\nCLEAN1,45,-15,0.38\n", { status: 200 });
      }) as unknown as typeof fetch;

      scheduler.start({ ...DEFAULT_ONLINE_QUERY_PARAMS, sliceSize: 50, delayMs: 0, zMax: 2.0 });
      await new Promise((r) => setTimeout(r, 120));
      expect(queriesSeen.some((s) => s.includes("z >= 0.25000 AND z < 0.37500"))).toBe(true);
      expect(queriesSeen.some((s) => s.includes("z >= 0.37500 AND z < 0.50000"))).toBe(true);
      expect(resident.get(cid)).not.toContain("SAT0");
      expect(resident.get(cid)).toContain("CLEAN1");
      scheduler.stop();

      // HTTP Byte-Range helper sends exact Range header for partial static columnar reads.
      let rangeHdr = "";
      globalThis.fetch = (async (_input: RequestInfo | URL, init?: RequestInit) => {
        rangeHdr = new Headers(init?.headers).get("Range") ?? "";
        return new Response(new Uint8Array([85, 86, 67, 49]), { status: 206 });
      }) as unknown as typeof fetch;
      const sliceBytes = await fetchHttpByteRange("https://cdn.example/cat.uvc", 0, 31, 2000);
      expect(rangeHdr).toBe("bytes=0-31");
      expect(Array.from(sliceBytes)).toEqual([85, 86, 67, 49]);
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it("extracts frustum planes, culls off-frustum tile spheres, and computes dynamic GPU LOD strides", () => {
    // Identity MVP maps clip space [-1, 1]^3 directly around the origin.
    const identityMvp = new Float32Array([
      1, 0, 0, 0,
      0, 1, 0, 0,
      0, 0, 1, 0,
      0, 0, 0, 1,
    ]);
    const planes = extractFrustumPlanes(identityMvp);
    expect(planes).toHaveLength(24);
    expect(sphereIntersectsFrustum(planes, 0, 0, 0, 0.25)).toBe(true);
    expect(sphereIntersectsFrustum(planes, 5, 0, 0, 0.5)).toBe(false);
    expect(sphereIntersectsFrustum(planes, 0, -4, 0, 0.5)).toBe(false);

    // Budget under 2M points keeps full detail (stride 1) near camera, subsamples dense distant tiles.
    expect(computeTileLodStride(50_000, 1_000, 2_000, 500_000)).toBe(1);
    const farDenseStride = computeTileLodStride(800_000, 30_000, 2_000, 10_000_000);
    expect(farDenseStride).toBeGreaterThan(1);
  });

  it("rejects non-finite tile query bounds and unsafe URL schemes in onlineCatalogs", async () => {
    expect(() =>
      buildTileQuerySpec(DEFAULT_ONLINE_QUERY_PARAMS, {
        ra_deg: Number.NaN,
        dec_deg: 0,
        cone_radius_deg: 10,
        z_lo: 0.1,
        z_hi: 0.5,
      }),
    ).toThrow("error.online.invalid_params");

    expect(() =>
      buildTileQuerySpec(DEFAULT_ONLINE_QUERY_PARAMS, {
        ra_deg: 180,
        dec_deg: 0,
        cone_radius_deg: 10,
        z_lo: 0.8,
        z_hi: 0.4,
      }),
    ).toThrow("error.online.invalid_params");

    expect(() =>
      buildOnlineQuerySpec({ ...DEFAULT_ONLINE_QUERY_PARAMS, hipsBaseUrl: "javascript:alert(1)" }),
    ).toThrow("error.online.invalid_params");

    await expect(fetchHttpByteRange("file:///etc/passwd", 0, 31)).rejects.toThrow(
      "error.online.invalid_params",
    );

    const rounded = buildTileQuerySpec(
      DEFAULT_ONLINE_QUERY_PARAMS,
      { ra_deg: 180, dec_deg: 0, cone_radius_deg: 10, z_lo: 0.1, z_hi: 0.5 },
      125.9,
    );
    expect(rounded.sql).toContain("SELECT TOP 125 ");
  });

  it("anchors doppler redshift colormap symmetrically around z=0 neutral white", () => {
    const bounds = computeScalarBounds(new Float32Array([0.0, 0.4, 1.2]), "log", "redshift", "doppler");
    expect(bounds.useLog).toBe(false);
    expect(bounds.min).toBeCloseTo(-bounds.max, 6);
    expect(normalizeScalarToT(0, bounds)).toBeCloseTo(0.5, 6);
    const lut = buildColormapLutRgba("doppler", 257);
    expect(sampleLutRgbBytes(lut, 0.5)).toEqual([241, 245, 249]);
  });

  it("supports extended 100x closer and 5x farther zoom with dynamic clip planes", () => {
    expect(MIN_CAMERA_DISTANCE_MPC).toBe(5);
    expect(MAX_CAMERA_DISTANCE_MPC).toBe(1000000);
    expect(DEFAULT_CAMERA_DISTANCE_MPC).toBe(12000);

    const closeClip = computeClipPlanes(MIN_CAMERA_DISTANCE_MPC);
    expect(closeClip.near).toBeCloseTo(0.1, 6);
    expect(closeClip.far).toBeGreaterThanOrEqual(500000);

    const midClip = computeClipPlanes(DEFAULT_CAMERA_DISTANCE_MPC);
    expect(midClip.near).toBe(10);
    expect(midClip.far).toBe(500000);

    const farClip = computeClipPlanes(MAX_CAMERA_DISTANCE_MPC);
    expect(farClip.near).toBe(10);
    expect(farClip.far).toBeGreaterThanOrEqual(MAX_CAMERA_DISTANCE_MPC * 4);

    const mvpClose = buildMvpMatrix(0, 0, 0, MIN_CAMERA_DISTANCE_MPC, 16 / 9);
    const mvpFar = buildMvpMatrix(0, 0, 0, MAX_CAMERA_DISTANCE_MPC, 16 / 9);
    expect(Array.from(mvpClose).every(Number.isFinite)).toBe(true);
    expect(Array.from(mvpFar).every(Number.isFinite)).toBe(true);
    expect(t("ui.camera.hud_zoom", { zoom: "2400", distance: "5.0" })).toContain("2400");

    const mwSpec = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "gaia_dr3_stars",
      zMin: 1,
      zMax: 100000,
    });
    expect(mwSpec.sql).toContain("0.01000");
  });

  it("projects outward-looking points forward in first-person observer mode", () => {
    const yaw = 0.4;
    const pitch = 0.25;
    const mvp = buildObserverMvpMatrix(yaw, pitch, 0, 10, 20, 30, 16 / 9);
    const fx = Math.cos(pitch) * Math.cos(yaw);
    const fy = Math.cos(pitch) * Math.sin(yaw);
    const fz = Math.sin(pitch);

    const project = (x: number, y: number, z: number) => {
      const w = mvp[3] * x + mvp[7] * y + mvp[11] * z + mvp[15];
      const ndcX = (mvp[0] * x + mvp[4] * y + mvp[8] * z + mvp[12]) / w;
      const ndcY = (mvp[1] * x + mvp[5] * y + mvp[9] * z + mvp[13]) / w;
      return { w, ndcX, ndcY };
    };

    const ahead = project(10 + fx * 500, 20 + fy * 500, 30 + fz * 500);
    expect(ahead.w).toBeGreaterThan(0);
    expect(ahead.ndcX).toBeCloseTo(0, 5);
    expect(ahead.ndcY).toBeCloseTo(0, 5);

    const behind = project(10 - fx * 500, 20 - fy * 500, 30 - fz * 500);
    expect(behind.w).toBeLessThan(0);
  });

  it("builds direct-CORS VizieR parallax queries for Hipparcos and Gaia DR3 stars", () => {
    expect(isStellarSource("hipparcos_stars")).toBe(true);
    expect(isStellarSource("gaia_dr3_stars")).toBe(true);
    expect(isStellarSource("sdss_galaxy")).toBe(false);

    const hipSpec = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "hipparcos_stars",
      zMin: 10,
      zMax: 500,
    });
    expect(hipSpec.requiresDevProxy).toBe(false);
    expect(hipSpec.url).toContain("tapvizier.cds.unistra.fr");
    expect(hipSpec.sql).toContain('"I/239/hip_main"');
    expect(hipSpec.sql).toContain("Plx BETWEEN 2.00000 AND 100.00000");

    const gaiaSpec = buildOnlineQuerySpec({
      ...DEFAULT_ONLINE_QUERY_PARAMS,
      source: "gaia_dr3_stars",
      zMin: 100,
      zMax: 5000,
    });
    expect(gaiaSpec.requiresDevProxy).toBe(false);
    expect(gaiaSpec.sql).toContain('"I/355/gaiadr3"');
    expect(gaiaSpec.sql).toContain("Plx BETWEEN 0.20000 AND 10.00000");
    expect(gaiaSpec.sql).toContain("(BPmag - RPmag) AS color_index");
  });

  it("accepts saturated stellar slices immediately without stalling at 0 loaded objects", async () => {
    const makeStars = (n: number): string =>
      [
        "id,ra,dec,plx,mag,color_index",
        ...Array.from({ length: n }, (_, i) => `${i},${(i * 0.1).toFixed(2)},0,10,8,0.5`),
      ].join("\n");

    let calls = 0;
    const origFetch = globalThis.fetch;
    globalThis.fetch = (async () => {
      calls += 1;
      return new Response(makeStars(50), { status: 200 });
    }) as unknown as typeof fetch;

    try {
      let total = 0;
      const result = await fetchOnlineCatalogChunked(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          source: "gaia_dr3_stars",
          mirror: "esa-gaia",
          zMin: 1,
          zMax: 5000,
          limit: 100,
          sliceSize: 50,
          delayMs: 0,
        },
        {
          onSliceCsv: (csv) => {
            const rows = csv.trim().split("\n").length - 1;
            total += rows;
            return total;
          },
        },
      );
      expect(calls).toBe(2);
      expect(result.loadedObjects).toBe(100);
      expect(result.slicesCompleted).toBe(2);
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it("falls back safely from HTTPS TAPVizieR to dev proxy or HTTP without mixed content on HTTPS", async () => {
    const primary = "https://tapvizier.cds.unistra.fr/TAPVizieR/tap/sync?REQUEST=doQuery";
    expect(resolveVizierFallbackUrl(primary, { isDev: true, pageProtocol: "http:" })).toBe(
      "/api/tap-proxy/vizier?REQUEST=doQuery",
    );
    expect(resolveVizierFallbackUrl(primary, { isDev: false, pageProtocol: "http:" })).toBe(
      "http://tapvizier.cds.unistra.fr/TAPVizieR/tap/sync?REQUEST=doQuery",
    );
    expect(resolveVizierFallbackUrl(primary, { isDev: false, pageProtocol: "https:" })).toBeNull();
    expect(resolveVizierFallbackUrl("https://skyserver.sdss.org/dr17", { isDev: true })).toBeNull();

    resetVizierFallbackState();
    const seenUrls: string[] = [];
    const origFetch = globalThis.fetch;
    globalThis.fetch = (async (input: RequestInfo | URL) => {
      const url = String(input);
      seenUrls.push(url);
      if (url.startsWith("/api/tap-proxy/vizier-cfa")) {
        throw new TypeError("Failed to fetch");
      }
      if (url.startsWith("/api/tap-proxy/vizier-idia")) {
        return new Response(
          "#INFO\tError=The database is not currently reachable.\n#INFO\tQUERY_STATUS=ERROR\n",
          { status: 200 },
        );
      }
      if (url.startsWith("/api/tap-proxy/vizier-naoj")) {
        return new Response(
          "# comment\nHIP\tRAICRS\tDEICRS\tPlx\tVmag\tB-V\n\tdeg\tdeg\tmas\tmag\tmag\n---\t---\t---\t---\t---\t---\n1\t10\t10\t20\t5\t0.2\n",
          { status: 200 },
        );
      }
      throw new TypeError("Failed to fetch");
    }) as unknown as typeof fetch;

    try {
      let total = 0;
      const res = await fetchOnlineCatalogChunked(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          source: "hipparcos_stars",
          zMin: 10,
          zMax: 500,
          limit: 50,
          sliceSize: 50,
          delayMs: 0,
        },
        {
          onSliceCsv: (csv) => {
            expect(csv).not.toContain("deg\tdeg");
            expect(csv).not.toContain("---");
            total += 1;
            return total;
          },
        },
      );
      expect(res.loadedObjects).toBe(1);
      expect(seenUrls[0]).toContain("oktail.org/astro/hipparcos/hipparcos_full.csv.gz");
      expect(seenUrls[1]).toContain("/api/tap-proxy/vizier-cfa");
      expect(seenUrls[2]).toContain("/api/tap-proxy/vizier-idia");
      expect(seenUrls.some((u) => u.includes("/api/tap-proxy/vizier-naoj"))).toBe(true);
      expect(normalizeAsuTsv("# c\nA\tB\n\tdeg\n---\t---\n1\t2\n")).toBe("A\tB\n1\t2");

      const ariAll = buildStellarMirrorCandidates(
        { ...DEFAULT_ONLINE_QUERY_PARAMS, source: "gaia_dr3_stars", zMin: 1, zMax: 500, magMax: 10.5 },
        { kind: "z", lo: 1, hi: 500, inclusiveEnd: true },
        500,
        primary,
        true,
      );
      const ariCand = ariAll.find((c) => c.label === "ari-heidelberg");
      expect(ariCand?.url).toContain("phot_bp_mean_mag");
      expect(decodeURIComponent(ariCand?.url ?? "")).toContain("phot_g_mean_mag <= 10.50");
      const cfaCand = ariAll.find((c) => c.label === "vizier-cfa");
      expect(cfaCand?.url).toContain("Gmag=..10.50");
      const filtered = buildStellarMirrorCandidates(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          source: "gaia_dr3_stars",
          zMin: 1,
          zMax: 500,
          mirror: "vizier-naoj",
        },
        { kind: "z", lo: 1, hi: 500, inclusiveEnd: true },
        500,
        primary,
        true,
      );
      expect(filtered).toHaveLength(1);
      expect(filtered[0].label).toBe("vizier-naoj");

      // Ensure Vite dev proxy keys never shadow longer sibling prefixes.
      const fs = await import("node:fs");
      const path = await import("node:path");
      const viteSrc = fs.readFileSync(path.resolve(process.cwd(), "vite.config.ts"), "utf8");
      const keys = Array.from(viteSrc.matchAll(/"(\/api\/tap-proxy\/[^"]+)":/g), (m) => m[1]);
      expect(keys.length).toBeGreaterThanOrEqual(11);
      for (let i = 0; i < keys.length; i += 1) {
        for (let j = i + 1; j < keys.length; j += 1) {
          expect(keys[j].startsWith(keys[i])).toBe(false);
        }
      }
    } finally {
      globalThis.fetch = origFetch;
      resetVizierFallbackState();
    }
  });

  it("sanitizes stellar color_index metric and renders OBAFGKM spectral LUT", () => {
    const app = sanitizeRenderAppearance({ colorBy: "color_index", colormap: "stellar_bv" });
    expect(app.colorBy).toBe("color_index");
    expect(app.colormap).toBe("stellar_bv");
    const lut = buildColormapLutRgba("stellar_bv", 257);
    expect(sampleLutRgbBytes(lut, 0.0)).toEqual([155, 176, 255]);
    expect(sampleLutRgbBytes(lut, 1.0)).toEqual([255, 123, 74]);
  });

  it("retries partially bisected tiles after a failed sub-slice instead of keeping them incomplete", async () => {
    const cacheStore = new Map<string, string>();
    const tileCache = {
      verifySourceVersionIfDue: async () => {},
      getFreshTile: async (id: string) => {
        const csvText = cacheStore.get(id);
        return csvText ? { csvText } : null;
      },
      putTile: async (id: string, _src: string, _hash: string, raw: string) => {
        cacheStore.set(id, raw);
      },
    } as unknown as PersistentTileCache;

    const mockKey = {
      source_id: "sdss_qso",
      filters_hash: "f1",
      healpix_order: 2,
      pix_id: 7,
      z_shell_idx: 0,
      lod_tier: 0,
    };
    const cid = tileKeyCanonicalId(mockKey);
    const resident = new Map<string, string>();
    let upsertCalls = 0;
    const fakeSession = {
      getCachedTileStats: () => ({
        tiled_mode: true,
        tile_count: resident.size,
        resident_objects: resident.size,
        ram_bytes_estimate: 0,
        max_resident_objects: 100000,
        gpu_display_cap: 100000,
        evictions_total: 0,
        tile_ids: Array.from(resident.keys()),
      }),
      planCameraTiles: async () => ({
        active_order: 2,
        load_tiles: [
          {
            key: mockKey,
            query_cone: { ra_deg: 45, dec_deg: -15, cone_radius_deg: 5, z_lo: 0.1, z_hi: 1.1 },
            priority_score: 0,
          },
        ],
        keep_tile_ids: [cid],
      }),
      touchTiles: async () => fakeSession.getCachedTileStats(),
      evictTilesLru: async () => fakeSession.getCachedTileStats(),
      hasTile: async (id: string) => resident.has(id),
      upsertCatalogTile: async (key: typeof mockKey, raw: string) => {
        upsertCalls += 1;
        resident.set(tileKeyCanonicalId(key), raw);
        return fakeSession.getCachedTileStats();
      },
      appendCatalogTileChunk: async (key: typeof mockKey, raw: string) => {
        const k = tileKeyCanonicalId(key);
        resident.set(k, `${resident.get(k) ?? ""}\n${raw}`);
        return fakeSession.getCachedTileStats();
      },
    };

    const makeCsvRows = (n: number, z: number): string =>
      ["objid,ra,dec,z", ...Array.from({ length: n }, (_, i) => `Q${i},45,-15,${z}`)].join("\n");

    let callNum = 0;
    let failThird = true;
    const origFetch = globalThis.fetch;
    globalThis.fetch = (async () => {
      callNum += 1;
      if (callNum === 1) return new Response(makeCsvRows(50, 0.5), { status: 200 });
      if (callNum === 2) return new Response(makeCsvRows(10, 0.3), { status: 200 });
      if (failThird && callNum === 3) {
        return new Response("boom", { status: 500 });
      }
      return new Response(makeCsvRows(10, 0.8), { status: 200 });
    }) as unknown as typeof fetch;

    const errors: unknown[] = [];
    try {
      const scheduler = new CameraTileScheduler(
        {
          session: fakeSession as unknown as import("../../src/wasmClient.js").WasmSessionClient,
          tileCache,
          getCameraFrustum: () => ({
            target: [0, 0, 0],
            eye: [0, 0, 1000],
            distance: 1000,
            fovYRad: Math.PI / 3,
            aspect: 1.5,
          }),
          isSixViews: () => false,
          getActiveSlot: () => "A",
          onTilesUpdated: () => {},
          onStatusChange: () => {},
          onError: (err) => errors.push(err),
        },
        { debounceMs: 5, maxConcurrent: 1 },
      );

      scheduler.start({
        ...DEFAULT_ONLINE_QUERY_PARAMS,
        sliceSize: 50,
        delayMs: 0,
        zMin: 0.1,
        zMax: 1.1,
      });
      await new Promise((r) => setTimeout(r, 120));
      // Lower half was upserted, upper half failed -> must NOT be cached yet.
      expect(resident.has(cid)).toBe(true);
      expect(cacheStore.has(cid)).toBe(false);
      expect(errors.length).toBeGreaterThanOrEqual(1);

      // Re-plan after failure: scheduler must retry the partial tile and replace it cleanly.
      failThird = false;
      callNum = 0;
      scheduler.notifyCameraMoved();
      await new Promise((r) => setTimeout(r, 120));
      expect(upsertCalls).toBe(2);
      expect(cacheStore.has(cid)).toBe(true);
      scheduler.stop();
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it("preserves standard-catalog scalar bounds when setAppearance updates opacity or point size", () => {
    const renderer = new WebGl2CosmographyRenderer();
    renderer.setPositionsA(new Float32Array([0, 0, 0, 500, 0, 0, -500, 0, 0]));
    // Apparent magnitudes well outside [0, 1] would collapse to one extreme color if reset.
    renderer.setScalarsA(new Float32Array([2.0, 6.0, 10.0]));
    renderer.setAppearance({
      colorBy: "magnitude",
      colormap: "spectrum",
      scale: "linear",
      pointSizePx: 3.0,
      opacity: 0.9,
      additive: false,
    });
    const meta = {
      title: "Test",
      modelSummary: "A",
      paramsSummary: "H0=70",
      frameSummary: "0",
      objectCountSummary: "3",
    };
    const svgBefore = renderer.captureSvgDocument(meta);
    renderer.setAppearance({
      colorBy: "magnitude",
      colormap: "spectrum",
      scale: "linear",
      pointSizePx: 5.2,
      opacity: 0.4,
      additive: false,
    });
    const svgAfter = renderer.captureSvgDocument(meta);
    expect(svgBefore).not.toBeNull();
    expect(svgAfter).not.toBeNull();
    const extractFills = (svg: string): string[] =>
      Array.from(svg.matchAll(/<circle[^>]*fill="(#[0-9a-f]{6})"/gi), (m) => m[1].toLowerCase());
    const fillsBefore = new Set(extractFills(svgBefore!));
    const fillsAfter = new Set(extractFills(svgAfter!));
    expect(fillsBefore.size).toBeGreaterThanOrEqual(3);
    expect(fillsAfter).toEqual(fillsBefore);
  });

  it("resolves common Hipparcos/Messier names and estimates spectral class from color index", async () => {
    expect(resolveCommonObjectName("80763")).toContain("Antares");
    expect(resolveCommonObjectName("HIP 30438")).toContain("Canopus");
    expect(resolveCommonObjectName("HIP 113963")).toContain("Markab");
    expect(resolveCommonObjectName("M51")).toBe("Whirlpool Galaxy");
    expect(resolveCommonObjectName("64486")).toBeNull();
    expect(resolveCommonObjectName("")).toBeNull();

    const sun = estimateSpectralInfo(0.65);
    expect(sun?.spectralClass).toBe("G");
    expect(sun?.teffK).toBeGreaterThanOrEqual(5500);
    expect(sun?.teffK).toBeLessThanOrEqual(6000);
    expect(estimateSpectralInfo(-0.2)?.spectralClass).toBe("B");
    expect(estimateSpectralInfo(1.6)?.spectralClass).toBe("M");
    expect(estimateSpectralInfo(Number.NaN)).toBeNull();

    const hydrated = await hydrateRemoteObjectNames("https://oktail.org/astro/object_names.json", {
      force: true,
      fetchFn: (async () =>
        new Response(
          JSON.stringify({ version: 1, source: "IAU-CSN-test", hip: { "64486": "TestStar" } }),
          { status: 200 },
        )) as unknown as typeof fetch,
    });
    expect(hydrated).toBe(true);
    expect(resolveCommonObjectName("64486")).toBe("TestStar");
  });

  it("scales point sizes by apparent magnitude (brighter stars larger than faint ones)", () => {
    const renderer = new WebGl2CosmographyRenderer();
    renderer.setPositionsA(new Float32Array([-300, 0, 0, 300, 0, 0]));
    renderer.setMagnitudesA(new Float32Array([0.0, 12.0]));
    const bounds = computeScalarBounds(new Float32Array([0.0, 12.0]), "linear", "magnitude");
    expect(computeMagnitudeSizeMultiplier(0.0, bounds)).toBeGreaterThan(
      computeMagnitudeSizeMultiplier(12.0, bounds),
    );
    renderer.setAppearance({
      colorBy: "solid",
      colormap: "spectrum",
      scale: "linear",
      pointSizePx: 3.0,
      opacity: 0.9,
      additive: false,
      sizeByMagnitude: true,
    });
    const svg = renderer.captureSvgDocument({
      title: "Mag",
      modelSummary: "A",
      paramsSummary: "H0=70",
      frameSummary: "0",
      objectCountSummary: "2",
    });
    expect(svg).not.toBeNull();
    const radii = Array.from(svg!.matchAll(/<circle[^>]*r="([0-9.]+)"/g), (m) => Number(m[1]));
    expect(radii.length).toBe(2);
    expect(radii[0]).toBeGreaterThan(radii[1] * 2);
  });

  it("builds safe SIMBAD TAP queries, parses NAME aliases, caches hits, and cools down on errors", async () => {
    resetSimbadCache();
    const hip = buildSimbadQueryUrl({ id: "64486" }, true);
    expect(hip?.key).toBe("id:HIP 64486");
    expect(hip?.url).toContain("/api/tap-proxy/simbad?");
    expect(decodeURIComponent(hip!.url)).toContain("id = 'HIP 64486'");

    const gaia = buildSimbadQueryUrl({ id: "4057042608561795840" }, false);
    expect(gaia?.key).toBe("id:Gaia DR3 4057042608561795840");
    expect(gaia?.url).toContain("https://simbad.cds.unistra.fr/simbad/sim-tap/sync?");

    const bad = buildSimbadQueryUrl({ id: "foo' OR 1=1 --" }, true);
    expect(bad).toBeNull();

    const cone = buildSimbadQueryUrl({ id: "unknown_x", raDeg: 180.5, decDeg: -12.25 }, true);
    expect(cone?.key).toBe("pos:180.500,-12.250");
    expect(decodeURIComponent(cone!.url)).toContain("CIRCLE('ICRS', 180.50000, -12.25000");

    const parsed = parseSimbadCsvResponse(
      [
        "main_id,sp_type,otype,alias",
        '"* alf Cep","A8Vn","*","HIP 105199"',
        '"* alf Cep","A8Vn","*","NAME Alderamin"',
        '"OTHER OBJ","M1","*","NAME Ignored"',
      ].join("\n"),
    );
    expect(parsed).toEqual({
      commonName: "Alderamin",
      mainId: "* alf Cep",
      spectralType: "A8Vn",
      objectType: "*",
      source: "simbad",
    });

    let calls = 0;
    const mockFetch = (async () => {
      calls += 1;
      return new Response(
        'main_id,sp_type,otype,alias\n"* alf Sco","M1.5Iab","*","NAME Antares"\n',
        { status: 200 },
      );
    }) as unknown as typeof fetch;
    const first = await lookupSimbadObject({ id: "80763" }, { fetchFn: mockFetch, isDev: true });
    const second = await lookupSimbadObject({ id: "HIP 80763" }, { fetchFn: mockFetch, isDev: true });
    expect(first?.commonName).toBe("Antares");
    expect(second?.commonName).toBe("Antares");
    expect(calls).toBe(1);

    resetSimbadCache();
    let errCalls = 0;
    const failFetch = (async () => {
      errCalls += 1;
      throw new Error("offline");
    }) as unknown as typeof fetch;
    expect(await lookupSimbadObject({ id: "11767" }, { fetchFn: failFetch, isDev: true })).toBeNull();
    // Circuit breaker must skip immediate retries while offline.
    expect(await lookupSimbadObject({ id: "32349" }, { fetchFn: failFetch, isDev: true })).toBeNull();
    expect(errCalls).toBe(1);
    resetSimbadCache();
  });

  it("fails over when a mirror returns HTTP 200 XML or plain-text error lacking an RA header", async () => {
    resetVizierFallbackState();
    const origFetch = globalThis.fetch;
    let callIdx = 0;
    globalThis.fetch = (async () => {
      callIdx += 1;
      if (callIdx === 1) {
        return new Response(
          '<?xml version="1.0"?><VOTABLE><INFO name="QUERY_STATUS" value="ERROR">busy</INFO></VOTABLE>',
          { status: 200 },
        );
      }
      if (callIdx === 2) {
        return new Response("Maximum execution time exceeded\nPlease retry later\n", {
          status: 200,
        });
      }
      return new Response(
        "id,ra,dec,plx,mag,color_index\n1,100.0,10.0,5.0,8.0,0.6\n",
        { status: 200 },
      );
    }) as unknown as typeof fetch;
    try {
      let loaded = 0;
      const res = await fetchOnlineCatalogChunked(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          source: "gaia_dr3_stars",
          zMin: 1,
          zMax: 500,
          limit: 50,
          sliceSize: 50,
          delayMs: 0,
        },
        {
          onSliceCsv: (csv) => {
            loaded = csv.trim().split("\n").length - 1;
            return loaded;
          },
        },
      );
      expect(callIdx).toBe(3);
      expect(res.loadedObjects).toBe(1);
    } finally {
      globalThis.fetch = origFetch;
      resetVizierFallbackState();
    }
  });

  it("filters static oktail.org stellar CSV shards by distance, magnitude, cone, and limit", async () => {
    const sampleCsv = [
      "id,ra,dec,plx,mag,color_index",
      "1,10.0,0.0,10.0,8.0,0.5", // d=100 pc, inside
      "2,10.5,0.0,1.0,9.0,0.8", // d=1000 pc, outside zMax=500
      "3,10.5,0.0,20.0,12.5,1.2", // mag > 10.5
      "4,90.0,0.0,20.0,7.0,0.3", // outside cone
      "5,11.0,0.5,20.0,6.5,0.1", // d=50 pc, inside
    ].join("\n");
    const out = filterStellarCsv(
      sampleCsv,
      {
        ...DEFAULT_ONLINE_QUERY_PARAMS,
        source: "hipparcos_stars",
        raDeg: 10,
        decDeg: 0,
        radiusDeg: 5,
        zMin: 10,
        zMax: 500,
        magMax: 10.5,
      },
      10,
    );
    expect(out.count).toBe(2);
    expect(out.csv).toContain("1,10.0,0.0,10.0,8.0,0.5");
    expect(out.csv).toContain("5,11.0,0.5,20.0,6.5,0.1");

    const origFetch = globalThis.fetch;
    globalThis.fetch = (async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === "https://oktail.org/astro/manifest.json") {
        return new Response(
          JSON.stringify({
            datasets: {
              gaia_dr3: {
                profile: "gaia-bright|mag<=12.0|snr>=5.0|buckets=64",
                partitionsDone: 5,
                partitionsTotal: 3386,
              },
            },
          }),
          { status: 200 },
        );
      }
      if (url.includes("/gaia_dr3/gaia_ra_001")) {
        throw new TypeError("Failed to fetch");
      }
      if (url.includes("/gaia_dr3/gaia_ra_")) {
        return new Response(sampleCsv, { status: 200 });
      }
      return new Response("not found", { status: 404 });
    }) as unknown as typeof fetch;
    try {
      const res = await fetchOnlineCatalogChunked(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          source: "gaia_dr3_stars",
          mirror: "oktail-mirror",
          raDeg: 10,
          decDeg: 0,
          radiusDeg: 5,
          zMin: 10,
          zMax: 500,
          magMax: 10.5,
          limit: 50,
          delayMs: 0,
        },
        { onSliceCsv: (csv) => csv.trim().split("\n").length - 1 },
      );
      expect(res.loadedObjects).toBe(2);
    } finally {
      globalThis.fetch = origFetch;
    }

    // Verify concatenated multi-member gzip decoding (as produced by Python gzip.open(..., "ab")).
    const zlib = await import("node:zlib");
    const m1 = zlib.gzipSync(Buffer.from("id,ra,dec,plx,mag,color_index\n1,10,0,5,8,0.5\n"));
    const m2 = zlib.gzipSync(Buffer.from("2,11,0,5,8,0.5\n"));
    const m3 = zlib.gzipSync(Buffer.from("3,12,0,5,8,0.5\n"));
    const combined = new Uint8Array(Buffer.concat([m1, m2, m3]));
    const inflated = await decodeMaybeGzipBytes(combined);
    expect(inflated.trim().split("\n")).toHaveLength(4);
    expect(inflated).toContain("3,12,0,5,8,0.5");
  });

  it("evaluates multi-criteria catalog filter masks across mag, distance, color, spectral class, and epoch", () => {
    const buffers = {
      magnitude: new Float32Array([1.0, 5.5, 9.0, Number.NaN]),
      distance: new Float32Array([50, 200, 800, 100]),
      colorIndex: new Float32Array([0.0, 0.65, 1.6, 0.2]),
      lookbackGyr: new Float32Array([1.0, 5.0, 10.0, 2.0]),
    };
    const epochOff = { enabled: false, minGyr: 0, maxGyr: 14, isolate: false };

    const naked = evaluateCatalogFilterMask(
      4,
      { ...DEFAULT_FILTER_STATE, magMax: 6.5, hideMissing: true },
      epochOff,
      buffers,
    );
    expect(naked.matched).toBe(2);
    expect(Array.from(naked.mask!)).toEqual([1, 1, 0, 0]);

    const keepMissing = evaluateCatalogFilterMask(
      4,
      { ...DEFAULT_FILTER_STATE, magMax: 6.5, hideMissing: false },
      epochOff,
      buffers,
    );
    expect(keepMissing.matched).toBe(3);

    const spectralG = evaluateCatalogFilterMask(
      4,
      { ...DEFAULT_FILTER_STATE, spectralClasses: ["G"] },
      epochOff,
      buffers,
    );
    expect(spectralG.matched).toBe(1);
    expect(Array.from(spectralG.mask!)).toEqual([0, 1, 0, 0]);

    const withEpoch = evaluateCatalogFilterMask(
      4,
      { ...DEFAULT_FILTER_STATE, distMax: 300 },
      { enabled: true, minGyr: 3.0, maxGyr: 8.0, isolate: true },
      buffers,
    );
    expect(withEpoch.matched).toBe(1);
    expect(Array.from(withEpoch.mask!)).toEqual([0, 1, 0, 0]);
  });

  it("preserves true min/max magnitude sizing bounds for rare bright stars", () => {
    const mags = new Float32Array(201);
    mags[0] = -1.44; // Sirius-like outlier must not be clipped by p2.
    mags[1] = Number.NaN;
    for (let i = 2; i < 201; i += 1) {
      mags[i] = 5.0 + ((i - 2) / 198) * 1.5;
    }
    const exact = computeMagnitudeSizingBounds(mags);
    expect(exact.min).toBeCloseTo(-1.44, 5);
    expect(exact.max).toBeCloseTo(6.5, 5);
    expect(exact.validCount).toBe(200);
    expect(computeMagnitudeSizeMultiplier(-1.44, exact)).toBeGreaterThan(
      computeMagnitudeSizeMultiplier(5.0, exact),
    );
  });

  it("reports SIMBAD status transitions across errors, QUERY_STATUS=ERROR, and success", async () => {
    resetSimbadCache();
    expect(getSimbadStatus()).toBe("idle");

    const errRes = await lookupSimbadObject(
      { id: "HIP 32349" },
      {
        isDev: true,
        fetchFn: async () => new Response("#INFO\tQUERY_STATUS=ERROR\n", { status: 200 }),
      },
    );
    expect(errRes).toBeNull();
    expect(getSimbadStatus()).toBe("offline");

    resetSimbadCache();
    expect(getSimbadStatus()).toBe("idle");

    const okRes = await lookupSimbadObject(
      { id: "HIP 32349" },
      {
        isDev: true,
        fetchFn: async () =>
          new Response(
            "main_id,sp_type,otype,alias\n* alf CMa,A1V,**,NAME Sirius\n",
            { status: 200 },
          ),
      },
    );
    expect(okRes?.commonName).toBe("Sirius");
    expect(getSimbadStatus()).toBe("ok");
  });

  it("preserves the first fatal WASM trap behind subsequent recursive-use aliasing errors", () => {
    const first = serializeWorkerTrapError(
      new WebAssembly.RuntimeError("unreachable"),
      "append_catalog_dedup",
      null,
    );
    expect(first.nextTrap).toBe("append_catalog_dedup: unreachable");
    expect(first.serialized.message).toContain("append_catalog_dedup");

    const followUp = serializeWorkerTrapError(
      new Error("recursive use of an object detected which would lead to unsafe aliasing in rust"),
      "compute_positions_projected_f32",
      first.nextTrap,
    );
    expect(followUp.nextTrap).toBe("append_catalog_dedup: unreachable");
    expect(followUp.serialized.message).toContain("recursive use of an object detected");
    expect(followUp.serialized.message).toContain("initial trap: append_catalog_dedup: unreachable");

    const nonTrap = serializeWorkerTrapError(
      { key: "error.catalog.invalid_format", message: "error.catalog.invalid_format" },
      "load_catalog",
      null,
    );
    expect(nonTrap.nextTrap).toBeNull();
    expect(nonTrap.serialized.key).toBe("error.catalog.invalid_format");
  });

  it("filters extragalactic oktail.org CSV shards including quoted comma IDs and fetches manifest-backed sources", async () => {
    const zlib = await import("node:zlib");
    const csv = [
      "id,ra,dec,z,mag",
      '"NGC,1",180.0,0.0,0.05,12.1',
      "g2,180.5,0.2,0.50,18.2",
      "g3,10.0,0.0,0.20,16.0",
      "g4,180.1,0.1,2.50,20.0",
    ].join("\n");
    const filtered = filterExtragalacticCsv(
      csv,
      {
        ...DEFAULT_ONLINE_QUERY_PARAMS,
        source: "sdss_galaxy",
        raDeg: 180,
        decDeg: 0,
        radiusDeg: 10,
        zMin: 0.01,
        zMax: 1.0,
        magMax: 19,
      },
      10,
    );
    expect(filtered.count).toBe(2);
    expect(filtered.csv).toContain('"NGC,1"');
    expect(filtered.csv).toContain("g2");
    expect(hasOktailMirrorSource("desi_dr1_galaxy")).toBe(true);
    expect(hasOktailMirrorSource("simbad_extragal")).toBe(false);

    const origFetch = globalThis.fetch;
    try {
      const gzPayload = zlib.gzipSync(Buffer.from(csv, "utf-8"));
      globalThis.fetch = (async (input: RequestInfo | URL) => {
        const u = String(input);
        if (u.endsWith("/manifest.json")) {
          return new Response(
            JSON.stringify({
              datasets: {
                twomrs: { path: "twomrs/twomrs_full.csv.gz", complete: true, rows: 4 },
              },
            }),
            { status: 200 },
          );
        }
        if (u.endsWith("/twomrs/twomrs_full.csv.gz")) {
          return new Response(gzPayload, { status: 200 });
        }
        return new Response("not found", { status: 404 });
      }) as typeof fetch;

      const slices: string[] = [];
      const res = await fetchOnlineCatalogChunked(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          source: "twomrs_galaxy",
          mirror: "oktail-mirror",
          raDeg: 180,
          decDeg: 0,
          radiusDeg: 180,
          zMin: 0,
          zMax: 1.0,
          limit: 10,
        },
        {
          onSliceCsv: (s) => {
            slices.push(s);
            return s.split("\n").length - 1;
          },
        },
      );
      expect(res.loadedObjects).toBe(3);
      expect(slices).toHaveLength(1);
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it("distributes full-sky quotas across RA buckets for 1024-shard Gaia archives", async () => {
    const zlib = await import("node:zlib");
    const origFetch = globalThis.fetch;
    const requestedShards: number[] = [];
    try {
      globalThis.fetch = (async (input: RequestInfo | URL) => {
        const u = String(input);
        if (u.endsWith("/manifest.json")) {
          return new Response(
            JSON.stringify({
              datasets: {
                gaia_dr3: {
                  path: "gaia_dr3/",
                  profile: "gaia-all|mag<=99.0|snr>=0.0|buckets=1024",
                  partitionsDone: 3386,
                  partitionsTotal: 3386,
                },
              },
            }),
            { status: 200 },
          );
        }
        const m = u.match(/gaia_ra_(\d+)\.csv\.gz$/);
        if (m) {
          const bId = Number(m[1]);
          requestedShards.push(bId);
          const ra = ((bId + 0.5) / 1024) * 360;
          const rows = ["id,ra,dec,plx,mag,color_index"];
          for (let k = 0; k < 20; k += 1) {
            rows.push(`${bId * 100 + k},${ra.toFixed(4)},${(-60 + k * 6).toFixed(2)},5.0,8.0,0.5`);
          }
          return new Response(zlib.gzipSync(Buffer.from(rows.join("\n"))), { status: 200 });
        }
        return new Response("not found", { status: 404 });
      }) as typeof fetch;

      let loaded = 0;
      const res = await fetchOnlineCatalogChunked(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          source: "gaia_dr3_stars",
          mirror: "oktail-mirror",
          raDeg: 180,
          decDeg: 0,
          radiusDeg: 180,
          zMin: 0,
          zMax: 10000,
          limit: 64,
        },
        {
          onSliceCsv: (csv) => {
            loaded += csv.split("\n").length - 1;
            return loaded;
          },
        },
      );
      expect(requestedShards.length).toBe(64);
      expect(requestedShards[0]).toBe(0);
      expect(requestedShards[requestedShards.length - 1]).toBeGreaterThan(900);
      expect(res.loadedObjects).toBe(64);
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it("hydrates OpenNGC names and types for NGC/IC/Messier identifiers", async () => {
    const ok = await hydrateRemoteOpenNgc("https://oktail.org/astro/reference/openngc.json", {
      force: true,
      fetchFn: async () =>
        new Response(
          JSON.stringify({
            messier: { M42: "Great Orion Nebula" },
            objects: [
              { id: "NGC0224", type: "G", m: "M31", name: "Andromeda Galaxy, Great Nebula" },
              { id: "IC1101", type: "G" },
            ],
          }),
          { status: 200 },
        ),
    });
    expect(ok).toBe(true);
    expect(resolveCommonObjectName("NGC 224")).toBe("Andromeda Galaxy · M31");
    expect(resolveCommonObjectName("M42")).toBe("Great Orion Nebula");
    expect(resolveObjectTypeHint("NGC224")).toBe("G");
    expect(resolveObjectTypeHint("IC 1101")).toBe("G");
  });

  it("fetches Harris globular clusters from oktail.org mirror as a parallax stellar source", async () => {
    const zlib = await import("node:zlib");
    const origFetch = globalThis.fetch;
    try {
      const sample = [
        "id,ra,dec,plx,mag,color_index",
        "NGC 5139,201.6970,-47.4795,0.1923,3.68,0.78",
        "NGC 6205,250.4235,36.4613,0.1408,5.78,0.68",
      ].join("\n");
      globalThis.fetch = (async (input: RequestInfo | URL) => {
        if (String(input).endsWith("/reference/globular_clusters.csv.gz")) {
          return new Response(zlib.gzipSync(Buffer.from(sample)), { status: 200 });
        }
        return new Response("not found", { status: 404 });
      }) as typeof fetch;

      expect(isStellarSource("globular_clusters")).toBe(true);
      let loaded = 0;
      const res = await fetchOnlineCatalogChunked(
        {
          ...DEFAULT_ONLINE_QUERY_PARAMS,
          source: "globular_clusters",
          mirror: "oktail-mirror",
          raDeg: 180,
          decDeg: 0,
          radiusDeg: 180,
          zMin: 0,
          zMax: 100000,
          limit: 500,
        },
        {
          onSliceCsv: (csv) => {
            loaded += csv.split("\n").length - 1;
            return loaded;
          },
        },
      );
      expect(res.loadedObjects).toBe(2);
    } finally {
      globalThis.fetch = origFetch;
    }
  });

  it("projects IAU constellation GeoJSON lines onto the Galactic sphere matching Sgr A* and NGP", () => {
    const verts = buildConstellationVerticesPc(
      {
        lines: {
          features: [
            {
              id: "TEST",
              geometry: {
                type: "MultiLineString",
                coordinates: [
                  [
                    [266.4051, -28.93617], // Sgr A* -> +X
                    [192.85948, 27.12825], // North Galactic Pole -> +Z
                  ],
                ],
              },
            },
          ],
        },
      },
      1000,
    );
    expect(verts.length).toBe(6);
    expect(verts[0]).toBeGreaterThan(990);
    expect(Math.abs(verts[1])).toBeLessThan(20);
    expect(Math.abs(verts[2])).toBeLessThan(20);
    expect(Math.abs(verts[3])).toBeLessThan(20);
    expect(Math.abs(verts[4])).toBeLessThan(20);
    expect(verts[5]).toBeGreaterThan(990);
  });

  it("inverts horizontal yaw drag and scales sensitivity by FOV in first-person observer mode", () => {
    const orbit = computeCameraDragDeltas(10, 5, false);
    const obsWide = computeCameraDragDeltas(10, 5, true, Math.PI / 3);
    const obsZoom = computeCameraDragDeltas(10, 5, true, Math.PI / 12);
    expect(orbit.dYawRad).toBeLessThan(0);
    expect(obsWide.dYawRad).toBeGreaterThan(0);
    expect(obsWide.dPitchRad).toBeCloseTo(orbit.dPitchRad, 6);
    expect(Math.abs(obsZoom.dYawRad)).toBeLessThan(Math.abs(obsWide.dYawRad));
  });

  it("anchors wheel zoom toward the pointed cursor in both orbit and observer modes", () => {
    // Center cursor yields zero target shift / unchanged gaze.
    const centerOrbit = computeOrbitCursorZoomShift(0, 0, 0, 1000, 500, 0, 0, 1.5);
    expect(centerOrbit).toEqual([0, 0, 0]);
    const centerObs = computeObserverCursorZoomAngles(0.2, 0.1, 0, Math.PI / 3, Math.PI / 6, 0, 0, 1.5);
    expect(centerObs.yaw).toBeCloseTo(0.2, 5);
    expect(centerObs.pitch).toBeCloseTo(0.1, 5);

    // Right-hand cursor (ndcX > 0) while zooming in shifts orbit target along +right (+Y when yaw=0).
    const rightOrbit = computeOrbitCursorZoomShift(0, 0, 0, 1000, 500, 0.5, 0, 1.5);
    expect(rightOrbit[1]).toBeGreaterThan(0);

    // Upper cursor (ndcY > 0) while zooming in raises observer pitch toward the pointed star.
    const upObs = computeObserverCursorZoomAngles(0, 0, 0, Math.PI / 3, Math.PI / 6, 0, 0.5, 1.5);
    expect(upObs.pitch).toBeGreaterThan(0);

    // Clamped FOV (oldFov === newFov) must produce literally zero rotation drift even off-center.
    const clampedObs = computeObserverCursorZoomAngles(0.7, 0.3, 0, Math.PI / 18, Math.PI / 18, 0.85, -0.7, 1.6);
    expect(clampedObs.yaw).toBe(0.7);
    expect(clampedObs.pitch).toBe(0.3);

    // Exact Rodrigues spherical anchor: pointed ray stays at the exact target angle thetaNew.
    const oldFov = Math.PI / 3;
    const newFov = Math.PI / 9;
    const aspect = 1.6;
    const ndcX = 0.6;
    const ndcY = 0.4;
    const b0 = computeObserverBasis(1.1, 0.35, 0);
    const ax = ndcX * aspect * Math.tan(oldFov / 2);
    const ay = ndcY * Math.tan(oldFov / 2);
    const r0x = b0.fx + ax * b0.rx + ay * b0.ux;
    const r0y = b0.fy + ax * b0.ry + ay * b0.uy;
    const r0z = b0.fz + ax * b0.rz + ay * b0.uz;
    const r0Len = Math.hypot(r0x, r0y, r0z);
    const nextObs = computeObserverCursorZoomAngles(1.1, 0.35, 0, oldFov, newFov, ndcX, ndcY, aspect);
    const b1 = computeObserverBasis(nextObs.yaw, nextObs.pitch, 0);
    const dot = (r0x * b1.fx + r0y * b1.fy + r0z * b1.fz) / r0Len;
    const expectedCos = Math.cos(Math.atan(Math.hypot(ndcX * aspect * Math.tan(newFov / 2), ndcY * Math.tan(newFov / 2))));
    expect(dot).toBeCloseTo(expectedCos, 6);

    // Roll-aware screen drag & pole cos(pitch) scaling.
    const rolled = computeCameraDragDeltas(10, 0, false, Math.PI / 3, 0, Math.PI / 2);
    expect(Math.abs(rolled.dYawRad)).toBeLessThan(1e-9);
    expect(rolled.dPitchRad).toBeLessThan(0);
    const highLat = computeCameraDragDeltas(10, 0, true, Math.PI / 3, Math.PI / 3, 0);
    const eqLat = computeCameraDragDeltas(10, 0, true, Math.PI / 3, 0, 0);
    expect(highLat.dYawRad).toBeCloseTo(eqLat.dYawRad * 2, 5);

    // Smooth wheel normalization for mouse notch, trackpad micro-scroll, and line mode.
    expect(normalizeWheelZoomFactor(0, 0, 1.12)).toBe(1);
    expect(normalizeWheelZoomFactor(100, 0, 1.12)).toBeCloseTo(1.12, 6);
    expect(normalizeWheelZoomFactor(-100, 0, 1.12)).toBeCloseTo(1 / 1.12, 6);
    expect(normalizeWheelZoomFactor(10, 0, 1.12)).toBeLessThan(1.02);
    expect(normalizeWheelZoomFactor(3, 1, 1.12)).toBeCloseTo(Math.pow(1.12, 0.48), 5);
  });

  it("ignores filtered-out, out-of-domain, and unselected objects when picking", () => {
    const sel = new Uint8Array([1, 1, 0, 1]);
    const epoch = new Uint8Array([1, 0, 1, 1]);
    const oob = new Uint8Array([0, 0, 0, 1]);

    // Visible and kept everywhere.
    expect(isPickableObjectIndex(0, true, sel, true, epoch, oob)).toBe(true);
    // Excluded by active filter/epoch mask when isolated (hidden).
    expect(isPickableObjectIndex(1, false, null, true, epoch, oob)).toBe(false);
    // Still pickable when dimmed rather than hidden.
    expect(isPickableObjectIndex(1, false, null, false, epoch, oob)).toBe(true);
    // Excluded by isolated selection mask.
    expect(isPickableObjectIndex(2, true, sel, true, epoch, oob)).toBe(false);
    // Excluded as out-of-domain regardless of isolate flags.
    expect(isPickableObjectIndex(3, false, null, false, null, oob)).toBe(false);
  });

  it("computes look-at angles and resolves catalog object world positions", () => {
    expect(computeLookAtAngles([10, 20, 30], [10, 20, 30])).toBeNull();
    const north = computeLookAtAngles([0, 0, 0], [0, 10, 0]);
    expect(north).not.toBeNull();
    expect(north!.yaw).toBeCloseTo(Math.PI / 2, 5);
    expect(north!.pitch).toBeCloseTo(0, 5);

    const up = computeLookAtAngles([0, 0, 0], [10, 0, 10]);
    expect(up).not.toBeNull();
    expect(up!.yaw).toBeCloseTo(0, 5);
    expect(up!.pitch).toBeCloseTo(Math.PI / 4, 5);

    const renderer = new WebGl2CosmographyRenderer();
    renderer.setPositionsA(new Float32Array([1, 2, 3, 40, -50, 60]));
    expect(renderer.getObjectWorldPosition({ kind: "catalog", index: 1 })).toEqual([40, -50, 60]);
    expect(renderer.getObjectWorldPosition({ kind: "catalog", index: 9 })).toBeNull();
  });

  it("ranks named object autocomplete suggestions for common names and HIP prefixes", () => {
    expect(searchNamedObjects("")).toEqual([]);
    const canopus = searchNamedObjects("canop", 5);
    expect(canopus.length).toBeGreaterThan(0);
    expect(canopus[0].name.toLowerCase()).toContain("canopus");
    expect(canopus[0].source).toBe("iau");

    const hipHits = searchNamedObjects("HIP 30438", 5);
    expect(hipHits.length).toBeGreaterThan(0);
    expect(hipHits[0].id).toBe("30438");

    const m31 = searchNamedObjects("M31", 5);
    expect(m31.some((e) => e.id === "M31")).toBe(true);
  });

  it("builds Sgr A* marker and solar circle passing through Sun at origin", () => {
    const geom = buildGalacticReferenceGeometry(GALACTIC_CENTER_DISTANCE_PC, 64);
    expect(Array.from(geom.marker)).toEqual([8178, 0, 0]);
    // 64 circle segments + 1 radial Sun->Sgr A* segment + 3 crosshair segments = 68 * 2 vertices * 3 floats.
    expect(geom.lines.length).toBe(68 * 2 * 3);
    // All circle vertices lie in Z = 0 at exact radius R0 from Sgr A* (+R0, 0, 0).
    for (let i = 0; i < 64 * 2; i += 1) {
      const x = geom.lines[i * 3];
      const y = geom.lines[i * 3 + 1];
      const z = geom.lines[i * 3 + 2];
      expect(z).toBe(0);
      expect(Math.hypot(x - 8178, y)).toBeCloseTo(8178, 3);
    }
  });
});
