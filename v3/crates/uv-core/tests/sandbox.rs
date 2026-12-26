//! Unit and analytical-identity tests for the Sandbox equation engine and custom models.

use std::collections::BTreeMap;

use serde::Deserialize;
use uv_core::catalog::CatalogObject;
use uv_core::config::{CustomModelConfig, PhysicalConstants};
use uv_core::geometry::{MetricSignature, Vec4};
use uv_core::model::{CosmologyModel, ParameterSpec};
use uv_core::models::custom::{
    CustomEquationModel, DEFAULT_EDS_JSON, DEFAULT_MILNE_JSON, DEFAULT_RH_CT_JSON, SANDBOX_MODEL_ID,
};
use uv_core::models::tired_light::TiredLightModel;
use uv_core::sandbox::{EquationProgram, EquationSource, SandboxError};

const I18N_FR_JSON: &str = include_str!("../../../config/i18n/fr.json");

const ANALYTICAL_REL_TOL: f64 = 1e-10;
const NEAR_FLAT_VOLUME_REL_TOL: f64 = 1e-6;
const EXPR_ABS_TOL: f64 = 1e-12;
const TEST_H0: f64 = 67.66;
const ALT_H0: f64 = 73.2;
const TEST_Z: f64 = 1.5;
const TEST_Z_SMALL: f64 = 0.05;
const TEST_RA_RAD: f64 = 0.4;
const TEST_DEC_RAD: f64 = -0.25;
const SPEED_OF_LIGHT_SCALE: f64 = 2.0;
const SMALL_CURVATURE_OK0_OPEN: f64 = 1e-6;
const SMALL_CURVATURE_OK0_CLOSED: f64 = -1e-6;
const CLOSED_TEST_OK0: f64 = -0.5;
const MAX_DEPTH_NESTING: usize = 70;
const FLAT_VOLUME_FACTOR: f64 = 4.0 / 3.0;
const CURVED_VOLUME_FACTOR: f64 = 2.0 * std::f64::consts::PI;

#[derive(Deserialize)]
struct I18nCatalog {
    messages: BTreeMap<String, String>,
}

fn eval_expr(expr: &str, vars: &[(&str, f64)]) -> f64 {
    let program = EquationProgram::compile(EquationSource {
        hubble_expr: Some(expr.to_string()),
        distance_expr: None,
        ..EquationSource::default()
    })
    .unwrap_or_else(|e| panic!("failed to compile `{expr}`: {:?}", e));
    assert_eq!(program.source().hubble_expr.as_deref(), Some(expr));
    let map: BTreeMap<String, f64> = vars.iter().map(|(k, v)| ((*k).to_string(), *v)).collect();
    program.eval_hubble(&map).unwrap().unwrap()
}

fn h0_spec() -> ParameterSpec {
    ParameterSpec {
        id: "H0".to_string(),
        label: "param.h0.label".to_string(),
        symbol: "H₀".to_string(),
        unit: Some("unit.km_s_mpc".to_string()),
        default_value: TEST_H0,
        min: 10.0,
        max: 200.0,
        step: 0.1,
    }
}

fn assert_rel_close(actual: f64, expected: f64, tol: f64, label: &str) {
    let denom = expected.abs().max(1.0);
    let rel = (actual - expected).abs() / denom;
    assert!(
        rel < tol,
        "{label}: expected {expected:.12e}, got {actual:.12e}, rel={rel:.3e}"
    );
}

#[test]
fn parser_precedence_associativity_and_constants() {
    assert!((eval_expr("2 + 3 * 4", &[]) - 14.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("(2 + 3) * 4", &[]) - 20.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("10 - 3 - 2", &[]) - 5.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("20 / 4 / 2", &[]) - 2.5).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("2^3^2", &[]) - 512.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("-2^2", &[]) - (-4.0)).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("(-2)^2", &[]) - 4.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("2^-3", &[]) - 0.125).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("+3.5", &[]) - 3.5).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("--3.5", &[]) - 3.5).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("1.5e2 + 2E-1", &[]) - 150.2).abs() < EXPR_ABS_TOL);
    assert!((eval_expr(".5 * 4", &[]) - 2.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("pi", &[]) - std::f64::consts::PI).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("e", &[]) - std::f64::consts::E).abs() < EXPR_ABS_TOL);
    assert!((eval_expr(" 2 * z + H0 ", &[("z", 1.5), ("H0", 70.0)]) - 73.0).abs() < EXPR_ABS_TOL);
}

#[test]
fn parser_supports_all_builtin_functions() {
    let x = 0.4_f64;
    let cases: [(&str, f64); 13] = [
        ("sin(x)", x.sin()),
        ("cos(x)", x.cos()),
        ("tan(x)", x.tan()),
        ("asin(x)", x.asin()),
        ("acos(x)", x.acos()),
        ("atan(x)", x.atan()),
        ("sinh(x)", x.sinh()),
        ("cosh(x)", x.cosh()),
        ("tanh(x)", x.tanh()),
        ("exp(x)", x.exp()),
        ("ln(x)", x.ln()),
        ("sqrt(x)", x.sqrt()),
        ("abs(-x)", x.abs()),
    ];
    for (expr, expected) in cases {
        let actual = eval_expr(expr, &[("x", x)]);
        assert!(
            (actual - expected).abs() < EXPR_ABS_TOL,
            "mismatch for {expr}"
        );
    }
}

#[test]
fn parser_and_evaluator_reject_invalid_expressions_with_i18n_keys() {
    let empty = EquationProgram::compile(EquationSource::default()).unwrap_err();
    assert_eq!(empty.i18n_key(), "error.sandbox.syntax");
    assert!(!empty.i18n_params().is_empty());

    let ws_only = EquationProgram::compile(EquationSource {
        hubble_expr: Some("   ".to_string()),
        distance_expr: Some("\t".to_string()),
        ..EquationSource::default()
    })
    .unwrap_err();
    assert_eq!(ws_only.i18n_key(), "error.sandbox.syntax");

    for bad in ["(1 + 2", "1 + 2)", "1 +", "sin(1", "1e", "1.2.3", "foo(1)"] {
        let err = EquationProgram::compile(EquationSource {
            hubble_expr: Some(bad.to_string()),
            distance_expr: None,
            ..EquationSource::default()
        })
        .unwrap_err();
        let expected = if bad == "foo(1)" {
            "error.sandbox.unknown_symbol"
        } else {
            "error.sandbox.syntax"
        };
        assert_eq!(err.i18n_key(), expected, "unexpected key for `{bad}`");
    }

    let deep = format!(
        "{}1{}",
        "(".repeat(MAX_DEPTH_NESTING),
        ")".repeat(MAX_DEPTH_NESTING)
    );
    let err = EquationProgram::compile(EquationSource {
        hubble_expr: Some(deep),
        distance_expr: None,
        ..EquationSource::default()
    })
    .unwrap_err();
    assert_eq!(err.i18n_key(), "error.sandbox.syntax");

    let prog_var = EquationProgram::compile(EquationSource {
        hubble_expr: Some("unknown_var + 1".to_string()),
        distance_expr: None,
        ..EquationSource::default()
    })
    .unwrap();
    let err = prog_var.eval_hubble(&BTreeMap::new()).unwrap_err();
    assert_eq!(err.i18n_key(), "error.sandbox.unknown_symbol");
    assert_eq!(err.i18n_params()[0].1, "unknown_var");
    assert!(prog_var.eval_distance(&BTreeMap::new()).unwrap().is_none());

    for non_finite in ["1 / 0", "ln(-1)", "sqrt(-1)", "exp(1000)"] {
        let prog = EquationProgram::compile(EquationSource {
            hubble_expr: None,
            distance_expr: Some(non_finite.to_string()),
            ..EquationSource::default()
        })
        .unwrap();
        let err = prog.eval_distance(&BTreeMap::new()).unwrap_err();
        assert_eq!(
            err.i18n_key(),
            "error.sandbox.eval",
            "expected eval err for {non_finite}"
        );
        assert!(prog.eval_hubble(&BTreeMap::new()).unwrap().is_none());
    }

    let overflow_lit = EquationProgram::compile(EquationSource {
        hubble_expr: Some("1e400".to_string()),
        distance_expr: None,
        ..EquationSource::default()
    })
    .unwrap_err();
    assert_eq!(overflow_lit.i18n_key(), "error.sandbox.eval");
    assert!(matches!(overflow_lit, SandboxError::Eval(_)));
}

#[test]
fn milne_preset_matches_exact_analytical_hyperbolic_formulas() {
    let model = CustomEquationModel::milne();
    assert_eq!(model.id(), "milne");
    assert_eq!(model.name(), "model.milne.name");
    assert_eq!(model.metric_signature(), MetricSignature::Minkowski31);

    let d_h = model.constants().speed_of_light_km_s / model.get_parameter("H0").unwrap();
    let obs = model.observables_at(TEST_Z).unwrap();
    let d_c_expected = d_h * TEST_Z.ln_1p();
    let d_m_expected = d_h * (TEST_Z * (2.0 + TEST_Z)) / (2.0 * (1.0 + TEST_Z));
    let d_l_expected = (1.0 + TEST_Z) * d_m_expected;
    let d_a_expected = d_m_expected / (1.0 + TEST_Z);
    let t_h_gyr = (model.constants().megaparsec_in_km / model.get_parameter("H0").unwrap())
        / model.constants().julian_gyr_in_seconds();
    let t_l_expected = t_h_gyr * (1.0 - 1.0 / (1.0 + TEST_Z));
    let chi = d_c_expected / d_h;
    let v_expected = CURVED_VOLUME_FACTOR * d_h.powi(3) * (chi.sinh() * chi.cosh() - chi);

    assert_rel_close(
        obs.comoving_distance_mpc.unwrap(),
        d_c_expected,
        ANALYTICAL_REL_TOL,
        "Milne D_C",
    );
    assert_rel_close(
        obs.luminosity_distance_mpc.unwrap(),
        d_l_expected,
        ANALYTICAL_REL_TOL,
        "Milne D_L",
    );
    assert_rel_close(
        obs.angular_diameter_distance_mpc.unwrap(),
        d_a_expected,
        ANALYTICAL_REL_TOL,
        "Milne D_A",
    );
    assert_rel_close(
        obs.lookback_time_gyr.unwrap(),
        t_l_expected,
        ANALYTICAL_REL_TOL,
        "Milne t_L",
    );
    assert_rel_close(
        obs.comoving_volume_mpc3.unwrap(),
        v_expected,
        ANALYTICAL_REL_TOL,
        "Milne V_C",
    );

    // Check H^3 manifold norm and geodesic distance from origin.
    let obj = CatalogObject {
        id: None,
        ra_rad: TEST_RA_RAD,
        dec_rad: TEST_DEC_RAD,
        redshift: TEST_Z,
        magnitude: None,
        parallax_mas: None,
        color_index: None,
    };
    let origin = CatalogObject {
        id: None,
        ra_rad: 0.0,
        dec_rad: 0.0,
        redshift: 0.0,
        magnitude: None,
        parallax_mas: None,
        color_index: None,
    };
    let p = model.embed_object(&obj).unwrap();
    let o = model.embed_object(&origin).unwrap();
    let norm = p.dot(p, MetricSignature::Minkowski31);
    assert_rel_close(norm, -(d_h * d_h), ANALYTICAL_REL_TOL, "Milne H^3 norm");
    assert_rel_close(
        model.geodesic_distance(o, p).unwrap(),
        d_c_expected,
        ANALYTICAL_REL_TOL,
        "Milne geodesic",
    );
}

#[test]
fn rh_ct_and_eds_presets_match_exact_analytical_formulas() {
    let rh_ct = CustomEquationModel::rh_ct();
    assert_eq!(rh_ct.id(), "rh_ct");
    assert_eq!(rh_ct.metric_signature(), MetricSignature::Flat3D);
    let d_h = rh_ct.constants().speed_of_light_km_s / rh_ct.get_parameter("H0").unwrap();
    let obs_rh = rh_ct.observables_at(TEST_Z).unwrap();
    let d_c_rh = d_h * TEST_Z.ln_1p();
    assert_rel_close(
        obs_rh.comoving_distance_mpc.unwrap(),
        d_c_rh,
        ANALYTICAL_REL_TOL,
        "Rh=ct D_C",
    );
    assert_rel_close(
        obs_rh.luminosity_distance_mpc.unwrap(),
        (1.0 + TEST_Z) * d_c_rh,
        ANALYTICAL_REL_TOL,
        "Rh=ct D_L",
    );
    assert_rel_close(
        obs_rh.angular_diameter_distance_mpc.unwrap(),
        d_c_rh / (1.0 + TEST_Z),
        ANALYTICAL_REL_TOL,
        "Rh=ct D_A",
    );
    assert_rel_close(
        obs_rh.comoving_volume_mpc3.unwrap(),
        FLAT_VOLUME_FACTOR * std::f64::consts::PI * d_c_rh.powi(3),
        ANALYTICAL_REL_TOL,
        "Rh=ct V_C",
    );

    let eds = CustomEquationModel::einstein_de_sitter();
    assert_eq!(eds.id(), "einstein_de_sitter");
    assert_eq!(eds.metric_signature(), MetricSignature::Flat3D);
    let obs_eds = eds.observables_at(TEST_Z).unwrap();
    let d_c_eds = 2.0 * d_h * (1.0 - 1.0 / (1.0 + TEST_Z).sqrt());
    let t_h_gyr = (eds.constants().megaparsec_in_km / eds.get_parameter("H0").unwrap())
        / eds.constants().julian_gyr_in_seconds();
    let t_l_eds = (2.0 / 3.0) * t_h_gyr * (1.0 - (1.0 + TEST_Z).powf(-1.5));
    assert_rel_close(
        obs_eds.comoving_distance_mpc.unwrap(),
        d_c_eds,
        ANALYTICAL_REL_TOL,
        "EdS D_C",
    );
    assert_rel_close(
        obs_eds.lookback_time_gyr.unwrap(),
        t_l_eds,
        ANALYTICAL_REL_TOL,
        "EdS t_L",
    );

    // Flat z=0 boundary checks.
    let zero = eds.observables_at(0.0).unwrap();
    assert_eq!(zero.comoving_distance_mpc, Some(0.0));
    assert_eq!(zero.lookback_time_gyr, Some(0.0));

    // Flat embedding and Euclidean geodesic distance.
    let obj = CatalogObject {
        id: None,
        ra_rad: TEST_RA_RAD,
        dec_rad: TEST_DEC_RAD,
        redshift: TEST_Z,
        magnitude: None,
        parallax_mas: None,
        color_index: None,
    };
    let origin = CatalogObject {
        id: None,
        ra_rad: 0.0,
        dec_rad: 0.0,
        redshift: 0.0,
        magnitude: None,
        parallax_mas: None,
        color_index: None,
    };
    let p = eds.embed_object(&obj).unwrap();
    let o = eds.embed_object(&origin).unwrap();
    assert_eq!(p.t, 0.0);
    assert_rel_close(
        eds.geodesic_distance(o, p).unwrap(),
        d_c_eds,
        ANALYTICAL_REL_TOL,
        "EdS geodesic",
    );
}

#[test]
fn direct_distance_expression_matches_tired_light_and_supports_runtime_updates() {
    let program = EquationProgram::compile(EquationSource {
        hubble_expr: None,
        distance_expr: Some("(c / H0) * ln(1 + z)".to_string()),
        ..EquationSource::default()
    })
    .unwrap();
    let mut custom = CustomEquationModel::from_program(
        "model.sandbox.name".to_string(),
        MetricSignature::Flat3D,
        vec![h0_spec()],
        program,
    );
    assert_eq!(custom.id(), SANDBOX_MODEL_ID);
    assert_eq!(custom.description(), "model.sandbox.description");
    assert_eq!(custom.parameters().len(), 1);
    assert!(custom.program().source().distance_expr.is_some());

    let mut tl = TiredLightModel::new();
    tl.set_parameter("H0", TEST_H0).unwrap();

    let obs_c = custom.observables_at(TEST_Z).unwrap();
    let obs_tl = tl.observables_at(TEST_Z).unwrap();
    assert_rel_close(
        obs_c.comoving_distance_mpc.unwrap(),
        obs_tl.comoving_distance_mpc.unwrap(),
        ANALYTICAL_REL_TOL,
        "direct d(z) matches tired light",
    );
    assert!(obs_c.lookback_time_gyr.is_none());

    // Parameter mutation & validation.
    custom.set_parameter("H0", ALT_H0).unwrap();
    assert_eq!(custom.get_parameter("H0").unwrap(), ALT_H0);
    assert_eq!(
        custom.get_parameter("missing").unwrap_err().i18n_key(),
        "error.model.unknown_parameter"
    );
    assert_eq!(
        custom.set_parameter("H0", 0.0).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        custom.set_parameter("H0", f64::NAN).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        custom.observables_at(-0.1).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );

    // Physical constants scaling.
    let d_before = custom
        .observables_at(TEST_Z)
        .unwrap()
        .comoving_distance_mpc
        .unwrap();
    let mut constants = *custom.constants();
    constants.speed_of_light_km_s *= SPEED_OF_LIGHT_SCALE;
    custom.set_constants(constants).unwrap();
    let d_after = custom
        .observables_at(TEST_Z)
        .unwrap()
        .comoving_distance_mpc
        .unwrap();
    assert_rel_close(
        d_after / d_before,
        SPEED_OF_LIGHT_SCALE,
        ANALYTICAL_REL_TOL,
        "c scaling",
    );
}

#[test]
fn closed_and_near_flat_custom_models_preserve_geometry_and_taylor_accuracy() {
    let mut cfg = CustomModelConfig::from_json(DEFAULT_MILNE_JSON).unwrap();
    cfg.signature = "closed".to_string();
    cfg.curvature_ok0 = Some(CLOSED_TEST_OK0);
    let closed = CustomEquationModel::from_config(cfg).unwrap();
    assert_eq!(closed.metric_signature(), MetricSignature::Euclidean4D);

    let d_h = closed.constants().speed_of_light_km_s / closed.get_parameter("H0").unwrap();
    let r0 = d_h / (-CLOSED_TEST_OK0).sqrt();
    let d_c = d_h * TEST_Z.ln_1p();
    let chi = d_c / r0;
    let obs = closed.observables_at(TEST_Z).unwrap();
    assert_rel_close(
        obs.luminosity_distance_mpc.unwrap(),
        (1.0 + TEST_Z) * r0 * chi.sin(),
        ANALYTICAL_REL_TOL,
        "closed D_L",
    );
    assert_rel_close(
        obs.angular_diameter_distance_mpc.unwrap(),
        r0 * chi.sin() / (1.0 + TEST_Z),
        ANALYTICAL_REL_TOL,
        "closed D_A",
    );
    assert_rel_close(
        obs.comoving_volume_mpc3.unwrap(),
        CURVED_VOLUME_FACTOR * r0.powi(3) * (chi - chi.sin() * chi.cos()),
        ANALYTICAL_REL_TOL,
        "closed V_C",
    );

    let obj = CatalogObject {
        id: None,
        ra_rad: TEST_RA_RAD,
        dec_rad: TEST_DEC_RAD,
        redshift: TEST_Z,
        magnitude: None,
        parallax_mas: None,
        color_index: None,
    };
    let origin = CatalogObject {
        id: None,
        ra_rad: 0.0,
        dec_rad: 0.0,
        redshift: 0.0,
        magnitude: None,
        parallax_mas: None,
        color_index: None,
    };
    let p = closed.embed_object(&obj).unwrap();
    let o = closed.embed_object(&origin).unwrap();
    assert_rel_close(
        p.dot(p, MetricSignature::Euclidean4D),
        r0 * r0,
        ANALYTICAL_REL_TOL,
        "closed S^3 norm",
    );
    assert_rel_close(
        closed.geodesic_distance(o, p).unwrap(),
        d_c,
        ANALYTICAL_REL_TOL,
        "closed geodesic",
    );

    // Near-flat Taylor branches (both open and closed) agree with flat sphere to leading curvature order.
    let rh_ct = CustomEquationModel::rh_ct();
    let v_flat = rh_ct
        .observables_at(TEST_Z_SMALL)
        .unwrap()
        .comoving_volume_mpc3
        .unwrap();
    for (sig, ok0) in [
        ("open", SMALL_CURVATURE_OK0_OPEN),
        ("closed", SMALL_CURVATURE_OK0_CLOSED),
    ] {
        let mut c = CustomModelConfig::from_json(DEFAULT_RH_CT_JSON).unwrap();
        c.signature = sig.to_string();
        c.curvature_ok0 = Some(ok0);
        let m = CustomEquationModel::from_config(c).unwrap();
        let v_c = m
            .observables_at(TEST_Z_SMALL)
            .unwrap()
            .comoving_volume_mpc3
            .unwrap();
        assert_rel_close(
            v_c,
            v_flat,
            NEAR_FLAT_VOLUME_REL_TOL,
            "near-flat Taylor V_C",
        );
    }
}

#[test]
fn custom_config_validation_and_i18n_keys() {
    let mut bad_sig = CustomModelConfig::from_json(DEFAULT_EDS_JSON).unwrap();
    bad_sig.signature = "hyperbolic".to_string();
    assert_eq!(
        bad_sig.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );

    let mut bad_flat_k = CustomModelConfig::from_json(DEFAULT_EDS_JSON).unwrap();
    bad_flat_k.curvature_ok0 = Some(0.1);
    assert_eq!(
        bad_flat_k.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );

    let mut bad_closed_k = CustomModelConfig::from_json(DEFAULT_EDS_JSON).unwrap();
    bad_closed_k.signature = "closed".to_string();
    bad_closed_k.curvature_ok0 = Some(0.1);
    assert_eq!(
        bad_closed_k.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );

    let mut bad_open_k = CustomModelConfig::from_json(DEFAULT_EDS_JSON).unwrap();
    bad_open_k.signature = "open".to_string();
    bad_open_k.curvature_ok0 = Some(-0.1);
    assert_eq!(
        bad_open_k.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );

    let mut no_expr = CustomModelConfig::from_json(DEFAULT_EDS_JSON).unwrap();
    no_expr.hubble_expr = Some("  ".to_string());
    no_expr.distance_expr = None;
    assert_eq!(
        no_expr.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );

    let mut bad_const = CustomModelConfig::from_json(DEFAULT_EDS_JSON).unwrap();
    let mut c = PhysicalConstants::default_preset().unwrap();
    c.speed_of_light_km_s = -1.0;
    bad_const.constants = Some(c);
    assert_eq!(
        bad_const.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );

    // Verify preset & UI Sandbox keys exist in fr.json.
    let i18n: I18nCatalog = serde_json::from_str(I18N_FR_JSON).unwrap();
    for model in [
        CustomEquationModel::milne(),
        CustomEquationModel::rh_ct(),
        CustomEquationModel::einstein_de_sitter(),
    ] {
        assert!(
            i18n.messages.contains_key(model.name()),
            "missing {}",
            model.name()
        );
        assert!(
            i18n.messages.contains_key(model.description()),
            "missing {}",
            model.description()
        );
    }
    for key in [
        "ui.sandbox.toggle",
        "ui.sandbox.title",
        "ui.sandbox.mode.hubble",
        "ui.sandbox.mode.distance",
        "ui.sandbox.expr.label",
        "ui.sandbox.apply",
        "ui.sandbox.hint",
    ] {
        assert!(i18n.messages.contains_key(key), "missing {key}");
    }
}

#[test]
fn sandbox_mutation_hardening_parser_and_custom_model_edges() {
    // 1. Sequential sibling calls must decrement parser depth in `Parser::leave`.
    let many_calls = vec!["sin(0.5)"; 40].join(" + ");
    let expected_sum = 40.0 * 0.5_f64.sin();
    assert!((eval_expr(&many_calls, &[]) - expected_sum).abs() < EXPR_ABS_TOL);

    // 2. Empty/whitespace side is ignored when the other expression is populated.
    let only_dist = EquationProgram::compile(EquationSource {
        hubble_expr: Some("   ".to_string()),
        distance_expr: Some("10 * z".to_string()),
        ..EquationSource::default()
    })
    .unwrap();
    let mut vars = BTreeMap::new();
    vars.insert("z".to_string(), 2.0);
    assert!(only_dist.eval_hubble(&vars).unwrap().is_none());
    assert!((only_dist.eval_distance(&vars).unwrap().unwrap() - 20.0).abs() < EXPR_ABS_TOL);

    let only_hubble = EquationProgram::compile(EquationSource {
        hubble_expr: Some("1 + z".to_string()),
        distance_expr: Some("  ".to_string()),
        ..EquationSource::default()
    })
    .unwrap();
    assert!(only_hubble.eval_distance(&vars).unwrap().is_none());
    assert!((only_hubble.eval_hubble(&vars).unwrap().unwrap() - 3.0).abs() < EXPR_ABS_TOL);

    // 3. Flat geodesic distance must use (a - b), verified on a non-origin 3-4-12 triangle.
    let eds = CustomEquationModel::einstein_de_sitter();
    let dist = eds
        .geodesic_distance(
            Vec4 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
                t: 0.0,
            },
            Vec4 {
                x: 4.0,
                y: 6.0,
                z: 15.0,
                t: 0.0,
            },
        )
        .unwrap();
    assert!((dist - 13.0).abs() < EXPR_ABS_TOL);

    // 4. Default closed curvature (-1.0) in both `from_program` and `from_config`.
    let closed_prog = CustomEquationModel::from_program(
        "model.sandbox.name".to_string(),
        MetricSignature::Euclidean4D,
        vec![h0_spec()],
        EquationProgram::compile(EquationSource {
            hubble_expr: Some("1 + z".to_string()),
            distance_expr: None,
            ..EquationSource::default()
        })
        .unwrap(),
    );
    let d_h = closed_prog.constants().speed_of_light_km_s / TEST_H0;
    let d_c = d_h * TEST_Z.ln_1p();
    assert_rel_close(
        closed_prog
            .observables_at(TEST_Z)
            .unwrap()
            .luminosity_distance_mpc
            .unwrap(),
        (1.0 + TEST_Z) * d_h * (d_c / d_h).sin(),
        ANALYTICAL_REL_TOL,
        "from_program closed default ok0=-1",
    );

    let mut cfg_no_ok = CustomModelConfig::from_json(DEFAULT_RH_CT_JSON).unwrap();
    cfg_no_ok.signature = "closed".to_string();
    cfg_no_ok.curvature_ok0 = None;
    let closed_cfg = CustomEquationModel::from_config(cfg_no_ok).unwrap();
    assert_rel_close(
        closed_cfg
            .observables_at(TEST_Z)
            .unwrap()
            .luminosity_distance_mpc
            .unwrap(),
        (1.0 + TEST_Z) * d_h * (d_c / d_h).sin(),
        ANALYTICAL_REL_TOL,
        "from_config closed default ok0=-1",
    );

    // 5. Exercise 9th-order Taylor volume series vs exact hyperbolic/trig formulas at chi = 0.2.
    let chi_test = 0.2_f64;
    let z_for_chi = chi_test.exp_m1(); // For E(z) = 1 + z and |ok0| = 1, chi = ln(1 + z) = 0.2.
    for (sig, ok0) in [("open", 1.0_f64), ("closed", -1.0_f64)] {
        let mut taylor_cfg = CustomModelConfig::from_json(DEFAULT_RH_CT_JSON).unwrap();
        taylor_cfg.signature = sig.to_string();
        taylor_cfg.curvature_ok0 = Some(ok0);
        taylor_cfg.small_chi_taylor_threshold = Some(0.5);
        let taylor_model = CustomEquationModel::from_config(taylor_cfg).unwrap();

        let mut exact_cfg = CustomModelConfig::from_json(DEFAULT_RH_CT_JSON).unwrap();
        exact_cfg.signature = sig.to_string();
        exact_cfg.curvature_ok0 = Some(ok0);
        exact_cfg.small_chi_taylor_threshold = Some(1e-9);
        let exact_model = CustomEquationModel::from_config(exact_cfg).unwrap();

        let v_taylor = taylor_model
            .observables_at(z_for_chi)
            .unwrap()
            .comoving_volume_mpc3
            .unwrap();
        let v_exact = exact_model
            .observables_at(z_for_chi)
            .unwrap()
            .comoving_volume_mpc3
            .unwrap();
        assert_rel_close(
            v_taylor,
            v_exact,
            1e-8,
            "Taylor volume matches exact at chi=0.2",
        );

        // Boundary check: exact threshold hits non-Taylor branch cleanly too.
        let mut edge_cfg = CustomModelConfig::from_json(DEFAULT_RH_CT_JSON).unwrap();
        edge_cfg.signature = sig.to_string();
        edge_cfg.curvature_ok0 = Some(ok0);
        edge_cfg.small_chi_taylor_threshold = Some(chi_test);
        let edge_model = CustomEquationModel::from_config(edge_cfg).unwrap();
        assert_rel_close(
            edge_model
                .observables_at(z_for_chi)
                .unwrap()
                .comoving_volume_mpc3
                .unwrap(),
            v_exact,
            ANALYTICAL_REL_TOL,
            "volume at exact threshold",
        );
    }

    // 6. Exact parameter bounds and invalid domain / negative redshift checks.
    let mut m = CustomEquationModel::einstein_de_sitter();
    let spec = m.parameters()[0].clone();
    assert!(m.set_parameter("H0", spec.min).is_ok());
    assert!(m.set_parameter("H0", spec.max).is_ok());
    assert_eq!(
        m.set_parameter("H0", spec.max + 1.0)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        m.embed_object(&CatalogObject {
            id: None,
            ra_rad: 0.0,
            dec_rad: 0.0,
            redshift: -0.1,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        })
        .unwrap_err()
        .i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        m.embed_object(&CatalogObject {
            id: None,
            ra_rad: 0.0,
            dec_rad: 0.0,
            redshift: f64::NAN,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        })
        .unwrap_err()
        .i18n_key(),
        "error.model.out_of_range"
    );

    let zero_hubble = CustomEquationModel::from_program(
        "model.sandbox.name".to_string(),
        MetricSignature::Flat3D,
        vec![h0_spec()],
        EquationProgram::compile(EquationSource {
            hubble_expr: Some("0".to_string()),
            distance_expr: None,
            ..EquationSource::default()
        })
        .unwrap(),
    );
    assert_eq!(
        zero_hubble.observables_at(1.0).unwrap_err().i18n_key(),
        "error.model.invalid_domain"
    );

    let neg_dist = CustomEquationModel::from_program(
        "model.sandbox.name".to_string(),
        MetricSignature::Flat3D,
        vec![h0_spec()],
        EquationProgram::compile(EquationSource {
            hubble_expr: None,
            distance_expr: Some("-5".to_string()),
            ..EquationSource::default()
        })
        .unwrap(),
    );
    assert_eq!(
        neg_dist.observables_at(1.0).unwrap_err().i18n_key(),
        "error.model.invalid_domain"
    );

    let zero_dist = CustomEquationModel::from_program(
        "model.sandbox.name".to_string(),
        MetricSignature::Flat3D,
        vec![h0_spec()],
        EquationProgram::compile(EquationSource {
            hubble_expr: None,
            distance_expr: Some("0".to_string()),
            ..EquationSource::default()
        })
        .unwrap(),
    );
    assert_eq!(
        zero_dist.observables_at(0.0).unwrap().comoving_distance_mpc,
        Some(0.0)
    );
}

#[test]
fn extended_grammar_supports_let_comparisons_conditionals_and_multiarg_builtins() {
    // Unary extensions.
    assert!((eval_expr("log10(1000)", &[]) - 3.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("floor(2.9)", &[]) - 2.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("ceil(2.1)", &[]) - 3.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("sign(4.2)", &[]) - 1.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("sign(-4.2)", &[]) - (-1.0)).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("sign(0)", &[]) - 0.0).abs() < EXPR_ABS_TOL);

    // Comparisons.
    assert_eq!(eval_expr("1 < 2", &[]), 1.0);
    assert_eq!(eval_expr("2 < 2", &[]), 0.0);
    assert_eq!(eval_expr("2 <= 2", &[]), 1.0);
    assert_eq!(eval_expr("3 <= 2", &[]), 0.0);
    assert_eq!(eval_expr("3 > 2", &[]), 1.0);
    assert_eq!(eval_expr("2 > 2", &[]), 0.0);
    assert_eq!(eval_expr("2 >= 2", &[]), 1.0);
    assert_eq!(eval_expr("1 >= 2", &[]), 0.0);
    assert_eq!(eval_expr("2 == 2", &[]), 1.0);
    assert_eq!(eval_expr("2 == 3", &[]), 0.0);
    assert_eq!(eval_expr("2 != 3", &[]), 1.0);
    assert_eq!(eval_expr("2 != 2", &[]), 0.0);

    // Multi-arg builtins.
    assert!((eval_expr("min(3, -1)", &[]) - (-1.0)).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("max(3, -1)", &[]) - 3.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("clamp(10, 0, 5)", &[]) - 5.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("clamp(-2, 0, 5)", &[]) - 0.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("clamp(3, 0, 5)", &[]) - 3.0).abs() < EXPR_ABS_TOL);

    // Short-circuiting `if` must not evaluate the untaken branch (ln(0) would fail).
    assert!((eval_expr("if(z > 0, ln(z), 0)", &[("z", 0.0)]) - 0.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("if(z > 0, ln(z), 0)", &[("z", 2.0)]) - 2.0_f64.ln()).abs() < EXPR_ABS_TOL);

    // Sequential `let` bindings, scoping, and identifier starting with `let`.
    assert!(
        (eval_expr("let a = z + 1; let b = a * a; b + 2", &[("z", 2.0)]) - 11.0).abs()
            < EXPR_ABS_TOL
    );
    assert!((eval_expr("letter + 1", &[("letter", 4.0)]) - 5.0).abs() < EXPR_ABS_TOL);
    assert!((eval_expr("sin(let t = 0.5; t * 2)", &[]) - 1.0_f64.sin()).abs() < EXPR_ABS_TOL);

    // Invalid clamp bounds and syntax/arity errors.
    let bad_clamp = EquationProgram::compile(EquationSource {
        hubble_expr: Some("clamp(1, 5, 2)".to_string()),
        ..EquationSource::default()
    })
    .unwrap();
    assert_eq!(
        bad_clamp
            .eval_hubble(&BTreeMap::new())
            .unwrap_err()
            .i18n_key(),
        "error.sandbox.eval"
    );

    for bad in [
        "min(1)",
        "max(1, 2, 3)",
        "clamp(1, 2)",
        "if(1, 2)",
        "sin()",
        "sin(1, 2)",
        "let 1 = 2; 3",
        "let a 2; 3",
        "let a = 2 3",
        "min(1 2)",
    ] {
        let err = EquationProgram::compile(EquationSource {
            hubble_expr: Some(bad.to_string()),
            ..EquationSource::default()
        })
        .unwrap_err();
        assert_eq!(
            err.i18n_key(),
            "error.sandbox.syntax",
            "expected syntax err for `{bad}`"
        );
    }
}

#[test]
fn observable_overrides_reproduce_exact_non_etherington_tired_light_and_custom_vc_tl() {
    let custom_cfg = CustomModelConfig {
        id: "sandbox_custom".to_string(),
        name_key: "model.sandbox.name".to_string(),
        description_key: "model.sandbox.description".to_string(),
        signature: "flat".to_string(),
        curvature_ok0: None,
        curvature_radius_mpc: None,
        hubble_expr: None,
        distance_expr: Some("(c / H0) * ln(1 + z)".to_string()),
        luminosity_distance_expr: Some("sqrt(1 + z) * d".to_string()),
        angular_diameter_distance_expr: Some("d".to_string()),
        lookback_time_expr: Some("2.5 * z".to_string()),
        comoving_volume_expr: Some("(4 / 3) * pi * d^3".to_string()),
        speed_of_light_expr: None,
        etherington_eta_expr: None,
        embed_x_expr: None,
        embed_y_expr: None,
        embed_z_expr: None,
        embed_t_expr: None,
        quadrature: None,
        small_chi_taylor_threshold: None,
        constants: None,
        parameters: vec![h0_spec()],
    };
    let model = CustomEquationModel::from_config(custom_cfg).unwrap();
    let mut tl = TiredLightModel::new();
    tl.set_parameter("H0", TEST_H0).unwrap();

    let obs_c = model.observables_at(TEST_Z).unwrap();
    let obs_tl = tl.observables_at(TEST_Z).unwrap();
    assert_rel_close(
        obs_c.comoving_distance_mpc.unwrap(),
        obs_tl.comoving_distance_mpc.unwrap(),
        ANALYTICAL_REL_TOL,
        "exact TL d_C",
    );
    assert_rel_close(
        obs_c.luminosity_distance_mpc.unwrap(),
        obs_tl.luminosity_distance_mpc.unwrap(),
        ANALYTICAL_REL_TOL,
        "exact TL d_L (breaks Etherington)",
    );
    assert_rel_close(
        obs_c.angular_diameter_distance_mpc.unwrap(),
        obs_tl.angular_diameter_distance_mpc.unwrap(),
        ANALYTICAL_REL_TOL,
        "exact TL d_A (breaks Etherington)",
    );
    assert_rel_close(
        obs_c.comoving_volume_mpc3.unwrap(),
        obs_tl.comoving_volume_mpc3.unwrap(),
        ANALYTICAL_REL_TOL,
        "exact TL V_C",
    );
    assert_rel_close(
        obs_c.lookback_time_gyr.unwrap(),
        2.5 * TEST_Z,
        ANALYTICAL_REL_TOL,
        "custom t_L",
    );

    // Negative observable overrides must return InvalidDomain.
    for (dl, da, vc) in [
        (Some("-1"), None, None),
        (None, Some("-1"), None),
        (None, None, Some("-1")),
    ] {
        let bad = CustomEquationModel::from_program(
            "model.sandbox.name".to_string(),
            MetricSignature::Flat3D,
            vec![h0_spec()],
            EquationProgram::compile(EquationSource {
                distance_expr: Some("10 * z".to_string()),
                luminosity_distance_expr: dl.map(str::to_string),
                angular_diameter_distance_expr: da.map(str::to_string),
                comoving_volume_expr: vc.map(str::to_string),
                ..EquationSource::default()
            })
            .unwrap(),
        );
        assert_eq!(
            bad.observables_at(1.0).unwrap_err().i18n_key(),
            "error.model.invalid_domain"
        );
    }
}

#[test]
fn free_4d_embedding_overrides_and_json_roundtrip() {
    let mut cfg = CustomModelConfig {
        id: "sandbox_custom".to_string(),
        name_key: "model.sandbox.name".to_string(),
        description_key: "model.sandbox.description".to_string(),
        signature: "flat".to_string(),
        curvature_ok0: None,
        curvature_radius_mpc: None,
        hubble_expr: Some("(1 + z)^n".to_string()),
        distance_expr: None,
        luminosity_distance_expr: None,
        angular_diameter_distance_expr: None,
        lookback_time_expr: None,
        comoving_volume_expr: None,
        speed_of_light_expr: None,
        etherington_eta_expr: None,
        embed_x_expr: None,
        embed_y_expr: None,
        embed_z_expr: None,
        embed_t_expr: Some("alpha * d * (1 + mag * 0.1)".to_string()),
        quadrature: None,
        small_chi_taylor_threshold: None,
        constants: None,
        parameters: vec![
            h0_spec(),
            ParameterSpec {
                id: "n".to_string(),
                label: "n".to_string(),
                symbol: "n".to_string(),
                unit: None,
                default_value: 1.5,
                min: 0.1,
                max: 4.0,
                step: 0.05,
            },
            ParameterSpec {
                id: "alpha".to_string(),
                label: "alpha".to_string(),
                symbol: "α".to_string(),
                unit: None,
                default_value: 0.5,
                min: -2.0,
                max: 2.0,
                step: 0.05,
            },
        ],
    };
    let mut model = CustomEquationModel::from_config(cfg.clone()).unwrap();
    let obj = CatalogObject {
        id: None,
        ra_rad: TEST_RA_RAD,
        dec_rad: TEST_DEC_RAD,
        redshift: TEST_Z,
        magnitude: Some(2.0),
        parallax_mas: None,
        color_index: None,
    };
    let d_c = model
        .observables_at(TEST_Z)
        .unwrap()
        .comoving_distance_mpc
        .unwrap();
    let p = model.embed_object(&obj).unwrap();
    // x, y, z stay at the base flat embedding while t is overridden.
    assert_rel_close(
        p.x,
        d_c * TEST_DEC_RAD.cos() * TEST_RA_RAD.cos(),
        ANALYTICAL_REL_TOL,
        "base x",
    );
    assert_rel_close(
        p.t,
        0.5 * d_c * 1.2,
        ANALYTICAL_REL_TOL,
        "custom t with mag",
    );

    // Mutate custom parameter and round-trip via to_config() / JSON.
    model.set_parameter("alpha", 1.25).unwrap();
    let json = model.to_config().to_json_pretty().unwrap();
    let reloaded = CustomEquationModel::from_json(&json).unwrap();
    assert_eq!(reloaded.get_parameter("alpha").unwrap(), 1.25);

    // Embed-only model (no hubble_expr, no distance_expr).
    cfg.hubble_expr = None;
    cfg.embed_x_expr = Some("ra * 100".to_string());
    cfg.embed_y_expr = Some("dec * 100".to_string());
    cfg.embed_z_expr = Some("z * 1000".to_string());
    cfg.embed_t_expr = Some("mag".to_string());
    let embed_only = CustomEquationModel::from_config(cfg).unwrap();
    let q = embed_only.embed_object(&obj).unwrap();
    assert_rel_close(q.x, TEST_RA_RAD * 100.0, ANALYTICAL_REL_TOL, "embed-only x");
    assert_rel_close(
        q.y,
        TEST_DEC_RAD * 100.0,
        ANALYTICAL_REL_TOL,
        "embed-only y",
    );
    assert_rel_close(q.z, TEST_Z * 1000.0, ANALYTICAL_REL_TOL, "embed-only z");
    assert_rel_close(q.t, 2.0, ANALYTICAL_REL_TOL, "embed-only t");
    assert_eq!(
        embed_only
            .observables_at(TEST_Z)
            .unwrap()
            .comoving_distance_mpc,
        Some(0.0)
    );
}

#[test]
fn sandbox_extended_mutation_hardening() {
    // 1. Clamp with equal lower and upper bounds is valid.
    assert!((eval_expr("clamp(5, 3, 3)", &[]) - 3.0).abs() < EXPR_ABS_TOL);

    // 2. Multi-char comparisons at pos != 2 (kills `pos += 2` -> `pos *= 2`).
    assert_eq!(eval_expr("10 <= 20", &[]), 1.0);
    assert_eq!(eval_expr("10 >= 20", &[]), 0.0);
    assert_eq!(eval_expr("10 == 10", &[]), 1.0);
    assert_eq!(eval_expr("10 != 20", &[]), 1.0);

    // 3. Single-axis embed-only programs exercise every branch of `has_any_embed` / `has_distance`.
    for (x, y, z, t) in [
        (Some("1"), None, None, None),
        (None, Some("1"), None, None),
        (None, None, Some("1"), None),
        (None, None, None, Some("1")),
    ] {
        let prog = EquationProgram::compile(EquationSource {
            embed_x_expr: x.map(str::to_string),
            embed_y_expr: y.map(str::to_string),
            embed_z_expr: z.map(str::to_string),
            embed_t_expr: t.map(str::to_string),
            ..EquationSource::default()
        })
        .unwrap();
        assert!(prog.has_any_embed());
        assert!(!prog.has_hubble());
        assert!(!prog.has_distance());
    }

    let dist_only = EquationProgram::compile(EquationSource {
        distance_expr: Some("10 * z".to_string()),
        ..EquationSource::default()
    })
    .unwrap();
    assert!(dist_only.has_distance());
    assert!(!dist_only.has_hubble());
    assert!(!dist_only.has_any_embed());

    // 4. Zero values for custom d_L, d_A, V_C overrides are valid (>= 0).
    let zero_obs = CustomEquationModel::from_program(
        "model.sandbox.name".to_string(),
        MetricSignature::Flat3D,
        vec![h0_spec()],
        EquationProgram::compile(EquationSource {
            distance_expr: Some("0".to_string()),
            luminosity_distance_expr: Some("0".to_string()),
            angular_diameter_distance_expr: Some("0".to_string()),
            comoving_volume_expr: Some("0".to_string()),
            ..EquationSource::default()
        })
        .unwrap(),
    );
    let obs = zero_obs.observables_at(0.0).unwrap();
    assert_eq!(obs.luminosity_distance_mpc, Some(0.0));
    assert_eq!(obs.angular_diameter_distance_mpc, Some(0.0));
    assert_eq!(obs.comoving_volume_mpc3, Some(0.0));

    // 5. Curved direct-distance model with explicit R0 (no H0 required) and early config validation.
    let curved_r0_cfg = CustomModelConfig {
        id: "curved_direct_r0".to_string(),
        name_key: "model.sandbox.name".to_string(),
        description_key: "model.sandbox.description".to_string(),
        signature: "closed".to_string(),
        curvature_ok0: Some(-1.0),
        curvature_radius_mpc: Some(5000.0),
        hubble_expr: None,
        distance_expr: Some("1000 * z".to_string()),
        luminosity_distance_expr: None,
        angular_diameter_distance_expr: None,
        lookback_time_expr: None,
        comoving_volume_expr: None,
        speed_of_light_expr: None,
        etherington_eta_expr: None,
        embed_x_expr: None,
        embed_y_expr: None,
        embed_z_expr: None,
        embed_t_expr: None,
        quadrature: None,
        small_chi_taylor_threshold: None,
        constants: None,
        parameters: vec![],
    };
    let curved_r0 = CustomEquationModel::from_config(curved_r0_cfg.clone()).unwrap();
    let obs_r0 = curved_r0.observables_at(1.0).unwrap();
    assert_rel_close(
        obs_r0.luminosity_distance_mpc.unwrap(),
        2.0 * 5000.0 * (1000.0_f64 / 5000.0).sin(),
        ANALYTICAL_REL_TOL,
        "curved direct R0 d_L",
    );
    let roundtrip_r0 = CustomEquationModel::from_config(curved_r0.to_config()).unwrap();
    assert_eq!(roundtrip_r0.to_config().curvature_radius_mpc, Some(5000.0));

    // Missing H0 on curved model without curvature_radius_mpc is rejected at validation time.
    let mut missing_h0 = curved_r0_cfg.clone();
    missing_h0.curvature_radius_mpc = None;
    assert_eq!(
        missing_h0.validate().unwrap_err().i18n_key(),
        "error.config.missing_parameter"
    );

    // Flat model rejects explicit curvature_radius_mpc; curved rejects non-positive R0.
    let mut flat_with_r0 = CustomModelConfig::from_json(DEFAULT_EDS_JSON).unwrap();
    flat_with_r0.curvature_radius_mpc = Some(4000.0);
    assert_eq!(
        flat_with_r0.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );
    let mut bad_r0 = curved_r0_cfg;
    bad_r0.curvature_radius_mpc = Some(0.0);
    assert_eq!(
        bad_r0.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );
}

#[test]
fn extended_builtin_presets_match_analytical_identities_and_export_templates() {
    let constants = PhysicalConstants::default_preset().unwrap();
    let dh = constants.speed_of_light_km_s / TEST_H0;

    // 1. Pure de Sitter: E(z) = 1, D_C(z) = D_H * z, D_L(z) = D_H * z * (1 + z).
    let ds = CustomEquationModel::de_sitter();
    assert_rel_close(
        ds.dimensionless_hubble_at(TEST_Z).unwrap().unwrap(),
        1.0,
        ANALYTICAL_REL_TOL,
        "de Sitter E(z)",
    );
    assert_rel_close(
        ds.observables_at(TEST_Z)
            .unwrap()
            .comoving_distance_mpc
            .unwrap(),
        dh * TEST_Z,
        ANALYTICAL_REL_TOL,
        "de Sitter D_C(z)",
    );

    // 2. Pure radiation: E(z) = (1 + z)^2, D_C(z) = D_H * z / (1 + z).
    let rad = CustomEquationModel::radiation();
    assert_rel_close(
        rad.dimensionless_hubble_at(TEST_Z).unwrap().unwrap(),
        (1.0 + TEST_Z).powi(2),
        ANALYTICAL_REL_TOL,
        "radiation E(z)",
    );
    assert_rel_close(
        rad.observables_at(TEST_Z)
            .unwrap()
            .comoving_distance_mpc
            .unwrap(),
        dh * TEST_Z / (1.0 + TEST_Z),
        ANALYTICAL_REL_TOL,
        "radiation D_C(z)",
    );

    // 3. DGP, Chaplygin, Cardassian, SIV satisfy E(0) = 1 and positive monotone distances.
    for (label, m) in [
        ("dgp", CustomEquationModel::dgp()),
        ("chaplygin", CustomEquationModel::chaplygin()),
        ("cardassian", CustomEquationModel::cardassian()),
        ("siv", CustomEquationModel::siv()),
    ] {
        assert_rel_close(
            m.dimensionless_hubble_at(0.0).unwrap().unwrap(),
            1.0,
            ANALYTICAL_REL_TOL,
            &format!("{label} E(0) == 1"),
        );
        let d_a = m.comoving_distance_at(0.5).unwrap().unwrap();
        let d_b = m.comoving_distance_at(1.5).unwrap().unwrap();
        assert!(d_a > 0.0 && d_b > d_a, "{label} monotone D_C");
    }

    // 4. Cardassian with n = 0 reduces to flat LCDM with Om0 = 0.3, Ode0 = 0.7.
    let mut card = CustomEquationModel::cardassian();
    card.set_parameter("n", 0.0).unwrap();
    card.set_parameter("Om0", 0.3).unwrap();
    let e_card = card.dimensionless_hubble_at(TEST_Z).unwrap().unwrap();
    let e_expected = (0.3 * (1.0 + TEST_Z).powi(3) + 0.7).sqrt();
    assert_rel_close(
        e_card,
        e_expected,
        ANALYTICAL_REL_TOL,
        "Cardassian n=0 == LCDM",
    );

    // 5. Kinematic cosmography: D_C(0) == 0 and Hubble law slope near z -> 0.
    let cosmo = CustomEquationModel::cosmography();
    assert_rel_close(
        cosmo.comoving_distance_at(0.0).unwrap().unwrap(),
        0.0,
        ANALYTICAL_REL_TOL,
        "cosmography D_C(0)",
    );
    assert!(cosmo.comoving_distance_at(1.5).unwrap().unwrap() > 0.0);

    // 6. Janus bimetric model: exact Mattig-like formula on valid domain and domain error past z >= 1/(2|q0|).
    let janus = CustomEquationModel::janus();
    let q0 = janus.get_parameter("q0").unwrap();
    let h0_janus = janus.get_parameter("H0").unwrap();
    let z_ok = 1.5_f64;
    let d_l_janus = janus
        .observables_at(z_ok)
        .unwrap()
        .luminosity_distance_mpc
        .unwrap();
    let expected_dl = (constants.speed_of_light_km_s / h0_janus)
        * (z_ok + (1.0 - q0) * z_ok * z_ok / (1.0 + q0 * z_ok + (1.0 + 2.0 * q0 * z_ok).sqrt()));
    assert_rel_close(d_l_janus, expected_dl, ANALYTICAL_REL_TOL, "Janus d_L(z)");
    assert_eq!(
        janus.comoving_distance_at(6.5).unwrap_err().i18n_key(),
        "error.model.invalid_domain"
    );

    // 7. VSL, Bounce Torsion & Effective MOND presets: E(0) == 1, GR limits & bounce domain boundary.
    let mut vsl = CustomEquationModel::vsl();
    assert_rel_close(
        vsl.dimensionless_hubble_at(0.0).unwrap().unwrap(),
        1.0,
        ANALYTICAL_REL_TOL,
        "VSL E(0) == 1",
    );
    vsl.set_parameter("alpha_vsl", 0.0).unwrap();
    let e_vsl_flat = vsl.dimensionless_hubble_at(TEST_Z).unwrap().unwrap();
    assert_rel_close(
        e_vsl_flat,
        (0.30 * (1.0 + TEST_Z).powi(3) + 0.70).sqrt(),
        ANALYTICAL_REL_TOL,
        "VSL alpha=0 == flat LCDM",
    );

    let bounce = CustomEquationModel::bounce_torsion();
    assert_rel_close(
        bounce.dimensionless_hubble_at(0.0).unwrap().unwrap(),
        1.0,
        ANALYTICAL_REL_TOL,
        "Bounce E(0) == 1",
    );
    assert!(bounce.comoving_distance_at(2.0).unwrap().unwrap() > 0.0);
    // Past z_bounce ~ (0.31 / 0.002)^(1/3) - 1 ~ 4.37, discriminant becomes negative -> InvalidDomain.
    assert_eq!(
        bounce.comoving_distance_at(5.5).unwrap_err().i18n_key(),
        "error.model.invalid_domain"
    );

    let mut mond = CustomEquationModel::mond_effective();
    assert_rel_close(
        mond.dimensionless_hubble_at(0.0).unwrap().unwrap(),
        1.0,
        ANALYTICAL_REL_TOL,
        "MOND E(0) == 1",
    );
    mond.set_parameter("mu_mond", 0.0).unwrap();
    assert_rel_close(
        mond.dimensionless_hubble_at(TEST_Z).unwrap().unwrap(),
        (0.049 * (1.0 + TEST_Z).powi(3) + 0.951).sqrt(),
        ANALYTICAL_REL_TOL,
        "MOND mu=0 == baryon LCDM",
    );

    // 8. Template roundtrip on default registry preserves distances (including FLRW & TiredLight).
    let reg = uv_core::model::ModelRegistry::with_default_models();
    for id in reg.list_ids() {
        let m = reg.get(id).unwrap();
        let tpl = m.export_custom_config().unwrap();
        let rebuilt = CustomEquationModel::from_config(tpl).unwrap();
        let d_orig = m.comoving_distance_at(1.0).unwrap().unwrap();
        let d_rebuilt = rebuilt.comoving_distance_at(1.0).unwrap().unwrap();
        assert_rel_close(d_orig, d_rebuilt, 1e-9, &format!("template roundtrip {id}"));
    }
}

#[test]
fn vsl_coupled_c_of_z_and_etherington_eta_preserve_lookback_and_duality_violation() {
    use uv_core::config::NumericsConfig;

    // 1. VSL preset: c(z) = c * (1+z)^alpha_vsl scales D_C(z) without distorting t_L(z) or E(z).
    let numerics = NumericsConfig::default_preset().unwrap();
    let mut vsl0 = CustomEquationModel::vsl();
    vsl0.set_parameter("alpha_vsl", 0.0).unwrap();
    let mut vsl_pos = CustomEquationModel::vsl();
    vsl_pos.set_parameter("alpha_vsl", 0.5).unwrap();

    let obs0 = vsl0.observables_at(TEST_Z).unwrap();
    let obs_pos = vsl_pos.observables_at(TEST_Z).unwrap();
    assert_rel_close(
        obs_pos.lookback_time_gyr.unwrap(),
        obs0.lookback_time_gyr.unwrap(),
        ANALYTICAL_REL_TOL,
        "VSL t_L(z) invariant under c(z)",
    );
    assert!(
        obs_pos.comoving_distance_mpc.unwrap() > obs0.comoving_distance_mpc.unwrap() * 1.15,
        "VSL c(z) > c0 must expand D_C(z): alpha=0.5 gave {:?} vs alpha=0 {:?}",
        obs_pos.comoving_distance_mpc,
        obs0.comoving_distance_mpc
    );
    let table = vsl_pos
        .tabulate_comoving_distance(0.0, TEST_Z, 16, numerics.quadrature)
        .unwrap();
    assert_rel_close(
        *table.last().unwrap(),
        obs_pos.comoving_distance_mpc.unwrap(),
        1e-7,
        "tabulate_comoving_distance couples c(z)",
    );

    // Non-positive c(z) cleanly returns InvalidDomain.
    let mut vsl_bad = CustomEquationModel::from_config(CustomModelConfig {
        speed_of_light_expr: Some("c * (1 - 2 * z)".to_string()),
        ..vsl0.to_config()
    })
    .unwrap();
    assert_eq!(
        vsl_bad.comoving_distance_at(1.0).unwrap_err().i18n_key(),
        "error.model.invalid_domain"
    );
    vsl_bad.set_parameter("alpha_vsl", 0.1).unwrap();

    // 2. Etherington duality exponent eta(z) gives D_L = (1+z)^(1+eta) * D_M in curved H^3 geometry
    //    while `dm` binding also works cleanly inside explicit d_L(z) overrides.
    let milne_tpl = CustomEquationModel::milne().to_config();
    let eta_val = 0.25_f64;
    let eta_cfg = CustomModelConfig {
        id: "milne_eta".to_string(),
        etherington_eta_expr: Some("0.25".to_string()),
        ..milne_tpl.clone()
    };
    let eta_model = CustomEquationModel::from_config(eta_cfg).unwrap();
    let obs_eta = eta_model.observables_at(TEST_Z).unwrap();
    let d_a = obs_eta.angular_diameter_distance_mpc.unwrap();
    let d_m = d_a * (1.0 + TEST_Z);
    assert_rel_close(
        obs_eta.luminosity_distance_mpc.unwrap(),
        (1.0 + TEST_Z).powf(1.0 + eta_val) * d_m,
        ANALYTICAL_REL_TOL,
        "Etherington violation (1+z)^(1+eta) * D_M",
    );

    let dm_cfg = CustomModelConfig {
        id: "milne_dm".to_string(),
        luminosity_distance_expr: Some("(1 + z)^1.4 * dm".to_string()),
        ..milne_tpl
    };
    let dm_model = CustomEquationModel::from_config(dm_cfg).unwrap();
    let obs_dm = dm_model.observables_at(TEST_Z).unwrap();
    assert_rel_close(
        obs_dm.luminosity_distance_mpc.unwrap(),
        (1.0 + TEST_Z).powf(1.4) * (obs_dm.angular_diameter_distance_mpc.unwrap() * (1.0 + TEST_Z)),
        ANALYTICAL_REL_TOL,
        "Explicit dm binding in d_L override",
    );

    // 3. Config JSON roundtrip preserves both speed_of_light_expr and etherington_eta_expr.
    let rt_json = CustomEquationModel::vsl()
        .to_config()
        .to_json_pretty()
        .unwrap();
    let rt_cfg = CustomModelConfig::from_json(&rt_json).unwrap();
    assert_eq!(
        rt_cfg.speed_of_light_expr.as_deref(),
        Some("c * (1 + z)^alpha_vsl")
    );
    let eta_rt_json = eta_model.to_config().to_json_pretty().unwrap();
    let eta_rt_cfg = CustomModelConfig::from_json(&eta_rt_json).unwrap();
    assert_eq!(eta_rt_cfg.etherington_eta_expr.as_deref(), Some("0.25"));
}
