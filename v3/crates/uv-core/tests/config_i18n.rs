//! Tests verifying external runtime configuration, i18n key coverage, and FLRW invariants.

use std::collections::BTreeMap;

use serde::Deserialize;
use uv_core::catalog::{CatalogError, CatalogObject};
use uv_core::config::{
    CustomModelConfig, FlrwConfig, NumericsConfig, PhysicalConstants, TiredLightConfig,
    validate_parameter_specs,
};
use uv_core::geometry::MetricSignature;
use uv_core::model::{CosmologyModel, ModelError, ModelRegistry, ParameterSpec};
use uv_core::models::flrw::{DEFAULT_FLRW_PLANCK18_JSON, FlrwModel};
use uv_core::models::tired_light::{DEFAULT_TIRED_LIGHT_JSON, TiredLightModel};
use uv_core::sandbox::SandboxError;

const I18N_FR_JSON: &str = include_str!("../../../config/i18n/fr.json");
const I18N_EN_JSON: &str = include_str!("../../../config/i18n/en.json");
const I18N_ES_JSON: &str = include_str!("../../../config/i18n/es.json");
const I18N_DE_JSON: &str = include_str!("../../../config/i18n/de.json");
const GEOM_REL_TOL: f64 = 1e-10;
const NEAR_FLAT_VOLUME_REL_TOL: f64 = 1e-4;
const REDSHIFT_MONOTONICITY_STEP: f64 = 1e-6;
const SPEED_OF_LIGHT_SCALE_FACTOR: f64 = 2.0;
const SMALL_CURVATURE_OK0_OPEN: f64 = 1e-6;
const SMALL_CURVATURE_OK0_CLOSED: f64 = -1e-6;
const OPEN_TEST_OM0: f64 = 0.25;
const OPEN_TEST_ODE0: f64 = 0.50;
const CLOSED_TEST_OM0: f64 = 0.40;
const CLOSED_TEST_ODE0: f64 = 0.90;
const TEST_REDSHIFT: f64 = 1.5;
const TEST_RA_RAD: f64 = 0.7;
const TEST_DEC_RAD: f64 = -0.3;
const CUSTOM_H0_VALUE: f64 = 73.2;

#[derive(Deserialize)]
struct I18nCatalog {
    locale: String,
    messages: BTreeMap<String, String>,
}

fn load_fr_catalog() -> I18nCatalog {
    serde_json::from_str(I18N_FR_JSON).expect("v3/config/i18n/fr.json must be valid JSON")
}

#[test]
fn embedded_configs_parse_and_validate() {
    let numerics = NumericsConfig::default_preset().expect("default numerics config must be valid");
    assert!(numerics.volume_table_steps >= 1);
    assert!(numerics.distance_table_steps >= 1);

    let constants =
        PhysicalConstants::default_preset().expect("default physical constants must be valid");
    assert!(constants.speed_of_light_km_s > 0.0);

    let flrw = FlrwConfig::from_json(DEFAULT_FLRW_PLANCK18_JSON)
        .expect("default FLRW Planck18 config must be valid");
    assert_eq!(flrw.id, "flrw_lcdm");

    let tired = TiredLightConfig::from_json(DEFAULT_TIRED_LIGHT_JSON)
        .expect("default tired-light config must be valid");
    assert_eq!(tired.id, "tired_light");
}

#[test]
fn model_registry_registers_replaces_and_retrieves_models() {
    let mut registry = ModelRegistry::with_default_models();
    assert_eq!(
        registry.list_ids(),
        vec![
            "flrw_lcdm",
            "tired_light",
            "milne",
            "rh_ct",
            "einstein_de_sitter",
            "de_sitter",
            "radiation",
            "dgp",
            "chaplygin",
            "cardassian",
            "siv",
            "cosmography",
            "janus",
            "vsl",
            "bounce_torsion",
            "mond_effective",
        ]
    );
    for id in registry.list_ids() {
        let m = registry.get(id).unwrap();
        assert!(
            m.export_custom_config().is_some(),
            "model '{id}' should export a Sandbox template config"
        );
    }
    assert!(registry.get("flrw_lcdm").is_some());
    assert!(registry.get("tired_light").is_some());
    assert!(registry.get("milne").is_some());
    assert!(registry.get("rh_ct").is_some());
    assert!(registry.get("einstein_de_sitter").is_some());
    assert!(registry.get("unknown").is_none());

    // Replacing an existing model ID should not create duplicates.
    let mut custom_tl = TiredLightModel::new();
    custom_tl.set_parameter("H0", CUSTOM_H0_VALUE).unwrap();
    registry.register(Box::new(custom_tl));
    assert_eq!(
        registry.list_ids(),
        vec![
            "flrw_lcdm",
            "tired_light",
            "milne",
            "rh_ct",
            "einstein_de_sitter",
            "de_sitter",
            "radiation",
            "dgp",
            "chaplygin",
            "cardassian",
            "siv",
            "cosmography",
            "janus",
            "vsl",
            "bounce_torsion",
            "mond_effective",
        ]
    );
    for id in registry.list_ids() {
        let m = registry.get(id).unwrap();
        assert!(
            m.export_custom_config().is_some(),
            "model '{id}' should export a Sandbox template config"
        );
    }
    assert_eq!(
        registry
            .get("tired_light")
            .unwrap()
            .get_parameter("H0")
            .unwrap(),
        CUSTOM_H0_VALUE
    );
}

#[test]
fn invalid_configs_return_i18n_keys() {
    let bad_json = NumericsConfig::from_json("{invalid").unwrap_err();
    assert_eq!(bad_json.i18n_key(), "error.config.parse");

    let mut cfg = NumericsConfig::default_preset().unwrap();
    cfg.volume_table_steps = 0;
    let err = cfg.validate().unwrap_err();
    assert_eq!(err.i18n_key(), "error.config.invalid_value");

    let mut cfg = NumericsConfig::default_preset().unwrap();
    cfg.distance_table_steps = 0;
    let err = cfg.validate().unwrap_err();
    assert_eq!(err.i18n_key(), "error.config.invalid_value");

    let bad_constants = PhysicalConstants::from_json("{invalid").unwrap_err();
    assert_eq!(bad_constants.i18n_key(), "error.config.parse");

    let mut constants = PhysicalConstants::default_preset().unwrap();
    constants.speed_of_light_km_s = 0.0;
    let err = constants.validate().unwrap_err();
    assert_eq!(err.i18n_key(), "error.config.invalid_value");

    let mut flrw_cfg = FlrwConfig::from_json(DEFAULT_FLRW_PLANCK18_JSON).unwrap();
    flrw_cfg.parameters[0].default_value = flrw_cfg.parameters[0].max + 1.0;
    let err = flrw_cfg.validate().unwrap_err();
    assert_eq!(err.i18n_key(), "error.config.invalid_value");

    flrw_cfg.parameters[0].min = flrw_cfg.parameters[0].max + 10.0;
    let err = flrw_cfg.validate().unwrap_err();
    assert_eq!(err.i18n_key(), "error.config.invalid_bounds");

    // Equal min == max is valid when default matches; default strictly below min is rejected.
    let mut eq_cfg = FlrwConfig::from_json(DEFAULT_FLRW_PLANCK18_JSON).unwrap();
    eq_cfg.parameters[0].min = eq_cfg.parameters[0].default_value;
    eq_cfg.parameters[0].max = eq_cfg.parameters[0].default_value;
    assert!(eq_cfg.validate().is_ok());

    eq_cfg.parameters[0].default_value = eq_cfg.parameters[0].min - 1.0;
    assert_eq!(
        eq_cfg.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );

    // Invalid step and non-finite bounds are rejected.
    let mut step_cfg = FlrwConfig::from_json(DEFAULT_FLRW_PLANCK18_JSON).unwrap();
    step_cfg.parameters[0].step = 0.0;
    assert_eq!(
        step_cfg.validate().unwrap_err().i18n_key(),
        "error.config.invalid_bounds"
    );

    // Invalid quadrature settings are rejected.
    let mut q_cfg = NumericsConfig::default_preset().unwrap();
    q_cfg.quadrature.abs_tol = 0.0;
    assert_eq!(
        q_cfg.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );
    let mut q_cfg = NumericsConfig::default_preset().unwrap();
    q_cfg.quadrature.max_depth = 0;
    assert_eq!(
        q_cfg.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );

    // TiredLightConfig validates both parameters and optional physical constants.
    let mut tl_cfg = TiredLightConfig::from_json(DEFAULT_TIRED_LIGHT_JSON).unwrap();
    tl_cfg.parameters[0].default_value = tl_cfg.parameters[0].max + 1.0;
    assert_eq!(
        tl_cfg.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );
    let mut tl_cfg = TiredLightConfig::from_json(DEFAULT_TIRED_LIGHT_JSON).unwrap();
    let mut bad_c = PhysicalConstants::default_preset().unwrap();
    bad_c.speed_of_light_km_s = -1.0;
    tl_cfg.constants = Some(bad_c);
    assert_eq!(
        tl_cfg.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );
}

#[test]
fn all_emitted_i18n_keys_exist_in_fr_catalog() {
    let catalog = load_fr_catalog();
    assert_eq!(catalog.locale, "fr");

    let model = FlrwModel::new_planck18();
    let mut keys = vec![model.name().to_string(), model.description().to_string()];
    for spec in model.parameters() {
        keys.push(spec.label.clone());
        if let Some(unit) = &spec.unit {
            keys.push(unit.clone());
        }
    }

    keys.extend(
        [
            ModelError::UnknownParameter("H0".to_string()).i18n_key(),
            ModelError::OutOfRange {
                name: "z".to_string(),
                value: -1.0,
            }
            .i18n_key(),
            ModelError::InvalidDomain.i18n_key(),
            ModelError::numerical("error.numerical.non_finite").i18n_key(),
            ModelError::numerical("error.numerical.max_depth_reached").i18n_key(),
            ModelError::numerical("error.numerical.invalid_table_steps").i18n_key(),
            ModelError::numerical("error.numerical.missing_comoving_volume").i18n_key(),
            ModelError::numerical("error.numerical.non_finite_volume").i18n_key(),
            ModelError::numerical("error.numerical.non_monotone_volume").i18n_key(),
            ModelError::numerical("error.numerical.non_finite_geodesic_distance").i18n_key(),
            ModelError::numerical("error.model.missing_curvature_radius").i18n_key(),
            ModelError::invalid_config("error.config.parse", vec![]).i18n_key(),
            ModelError::invalid_config("error.config.invalid_value", vec![]).i18n_key(),
            ModelError::invalid_config("error.config.missing_parameter", vec![]).i18n_key(),
            ModelError::invalid_config("error.config.invalid_bounds", vec![]).i18n_key(),
            CatalogError::InvalidFormat("bad".to_string()).i18n_key(),
            CatalogError::MissingColumn("RA".to_string()).i18n_key(),
            CatalogError::ParseLine {
                line: 1,
                message: "err".to_string(),
            }
            .i18n_key(),
            SandboxError::Syntax("err".to_string()).i18n_key(),
            SandboxError::UnknownSymbol("x".to_string()).i18n_key(),
            SandboxError::Eval("err".to_string()).i18n_key(),
            "model.tired_light.name",
            "model.tired_light.description",
            "model.sandbox.name",
            "model.sandbox.description",
            "error.tile.invalid_key",
            "error.tile.invalid_order",
            "error.tile.invalid_pixel",
        ]
        .into_iter()
        .map(String::from),
    );

    for (source_name, source) in [
        ("uv-ffi/src/lib.rs", include_str!("../../uv-ffi/src/lib.rs")),
        ("uv-py/src/lib.rs", include_str!("../../uv-py/src/lib.rs")),
    ] {
        let mut rest = source;
        while let Some(pos) = rest.find("\"error.") {
            let after_quote = &rest[pos + 1..];
            let Some(end_quote) = after_quote.find('"') else {
                break;
            };
            let key = &after_quote[..end_quote];
            if key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
            {
                assert!(
                    catalog.messages.contains_key(key),
                    "missing i18n key in v3/config/i18n/fr.json (emitted by {source_name}): {key}"
                );
            }
            rest = &after_quote[end_quote + 1..];
        }
    }

    for key in keys {
        assert!(
            catalog.messages.contains_key(&key),
            "missing i18n key in v3/config/i18n/fr.json: {key}"
        );
    }
}

#[test]
fn all_locale_catalogs_match_fr_keys_and_placeholders() {
    use std::collections::BTreeSet;

    fn extract_placeholders(template: &str) -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        let bytes = template.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{'
                && let Some(rel_end) = template[i + 1..].find('}')
            {
                let token = &template[i + 1..i + 1 + rel_end];
                if !token.is_empty() && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    set.insert(token.to_string());
                }
                i += 2 + rel_end;
                continue;
            }
            i += 1;
        }
        set
    }

    let fr = load_fr_catalog();
    let fr_keys: BTreeSet<&String> = fr.messages.keys().collect();

    for (expected_locale, raw) in [
        ("en", I18N_EN_JSON),
        ("es", I18N_ES_JSON),
        ("de", I18N_DE_JSON),
    ] {
        let other: I18nCatalog = serde_json::from_str(raw)
            .unwrap_or_else(|e| panic!("invalid i18n JSON for {expected_locale}: {e}"));
        assert_eq!(other.locale, expected_locale);
        let other_keys: BTreeSet<&String> = other.messages.keys().collect();
        let missing: Vec<&&String> = fr_keys.difference(&other_keys).collect();
        let extra: Vec<&&String> = other_keys.difference(&fr_keys).collect();
        assert!(
            missing.is_empty(),
            "{expected_locale} missing keys: {missing:?}"
        );
        assert!(extra.is_empty(), "{expected_locale} extra keys: {extra:?}");

        for (key, fr_val) in &fr.messages {
            let other_val = &other.messages[key];
            assert!(
                !other_val.trim().is_empty(),
                "empty translation for {expected_locale}.{key}"
            );
            assert_eq!(
                extract_placeholders(fr_val),
                extract_placeholders(other_val),
                "placeholder mismatch in {expected_locale}.{key}"
            );
        }
    }
}

#[test]
fn flrw_can_be_configured_from_json_at_runtime() {
    let mut cfg = FlrwConfig::from_json(DEFAULT_FLRW_PLANCK18_JSON).unwrap();
    cfg.parameters
        .iter_mut()
        .find(|p| p.id == "H0")
        .unwrap()
        .default_value = CUSTOM_H0_VALUE;
    let json = serde_json::to_string(&cfg).unwrap();

    let model = FlrwModel::from_json(&json).unwrap();
    assert_eq!(model.get_parameter("H0").unwrap(), CUSTOM_H0_VALUE);
}

#[test]
fn flrw_physical_constants_scale_distances_at_runtime() {
    let base = FlrwModel::new_planck18();
    let d_base = base
        .observables_at(TEST_REDSHIFT)
        .unwrap()
        .comoving_distance_mpc
        .unwrap();

    let mut doubled = base.clone();
    let mut constants = *doubled.constants();
    constants.speed_of_light_km_s *= SPEED_OF_LIGHT_SCALE_FACTOR;
    doubled.set_constants(constants).unwrap();
    let d_scaled = doubled
        .observables_at(TEST_REDSHIFT)
        .unwrap()
        .comoving_distance_mpc
        .unwrap();

    let rel_err = (d_scaled / d_base - SPEED_OF_LIGHT_SCALE_FACTOR).abs();
    assert!(rel_err < GEOM_REL_TOL, "relative scaling error: {rel_err}");
}

#[test]
fn flrw_curved_embedding_preserves_manifold_norm_and_geodesic_origin() {
    let obj = CatalogObject {
        id: None,
        ra_rad: TEST_RA_RAD,
        dec_rad: TEST_DEC_RAD,
        redshift: TEST_REDSHIFT,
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

    // Open universe (k < 0, Ω_k > 0, H³ ⊂ R^{3,1})
    let mut open = FlrwModel::new_planck18();
    open.set_parameter("Or0", 0.0).unwrap();
    open.set_parameter("Om0", OPEN_TEST_OM0).unwrap();
    open.set_parameter("Ode0", OPEN_TEST_ODE0).unwrap();
    assert_eq!(open.metric_signature(), MetricSignature::Minkowski31);
    let p_open = open.embed_object(&obj).unwrap();
    let o_open = open.embed_object(&origin).unwrap();
    let d_c_open = open
        .observables_at(TEST_REDSHIFT)
        .unwrap()
        .comoving_distance_mpc
        .unwrap();
    let r0_open = (open.constants().speed_of_light_km_s / open.get_parameter("H0").unwrap())
        / open.get_parameter("Ok0").unwrap().sqrt();
    let norm_open = p_open.dot(p_open, MetricSignature::Minkowski31);
    assert!(((norm_open + r0_open * r0_open) / (r0_open * r0_open)).abs() < GEOM_REL_TOL);
    let geo_open = open.geodesic_distance(o_open, p_open).unwrap();
    assert!(((geo_open - d_c_open) / d_c_open).abs() < GEOM_REL_TOL);

    // Closed universe (k > 0, Ω_k < 0, S³ ⊂ R⁴)
    let mut closed = FlrwModel::new_planck18();
    closed.set_parameter("Or0", 0.0).unwrap();
    closed.set_parameter("Om0", CLOSED_TEST_OM0).unwrap();
    closed.set_parameter("Ode0", CLOSED_TEST_ODE0).unwrap();
    assert_eq!(closed.metric_signature(), MetricSignature::Euclidean4D);
    let p_closed = closed.embed_object(&obj).unwrap();
    let o_closed = closed.embed_object(&origin).unwrap();
    let d_c_closed = closed
        .observables_at(TEST_REDSHIFT)
        .unwrap()
        .comoving_distance_mpc
        .unwrap();
    let r0_closed = (closed.constants().speed_of_light_km_s / closed.get_parameter("H0").unwrap())
        / (-closed.get_parameter("Ok0").unwrap()).sqrt();
    let norm_closed = p_closed.dot(p_closed, MetricSignature::Euclidean4D);
    assert!(((norm_closed - r0_closed * r0_closed) / (r0_closed * r0_closed)).abs() < GEOM_REL_TOL);
    let geo_closed = closed.geodesic_distance(o_closed, p_closed).unwrap();
    assert!(((geo_closed - d_c_closed) / d_c_closed).abs() < GEOM_REL_TOL);
}

#[test]
fn flrw_near_flat_volume_matches_flat_limit_without_cancellation() {
    let mut flat = FlrwModel::new_planck18();
    flat.set_parameter("Or0", 0.0).unwrap();
    flat.set_parameter("Ok0", 0.0).unwrap();
    let v_flat = flat
        .observables_at(TEST_REDSHIFT)
        .unwrap()
        .comoving_volume_mpc3
        .unwrap();

    for ok0 in [SMALL_CURVATURE_OK0_OPEN, SMALL_CURVATURE_OK0_CLOSED] {
        let mut model = flat.clone();
        model.set_parameter("Ok0", ok0).unwrap();
        let v_curved = model
            .observables_at(TEST_REDSHIFT)
            .unwrap()
            .comoving_volume_mpc3
            .unwrap();
        let rel_diff = (v_curved - v_flat).abs() / v_flat;
        assert!(
            rel_diff < NEAR_FLAT_VOLUME_REL_TOL && rel_diff > 0.0,
            "unexpected near-flat volume diff for Ok0={ok0}: {rel_diff:.3e}"
        );
        // Also ensure monotonicity near flat limit:
        let v_higher = model
            .observables_at(TEST_REDSHIFT + REDSHIFT_MONOTONICITY_STEP)
            .unwrap()
            .comoving_volume_mpc3
            .unwrap();
        assert!(v_higher > v_curved);
    }
}

#[test]
fn config_validation_mutation_hardening() {
    let base_spec = ParameterSpec {
        id: "alpha".to_string(),
        label: "ui.param.alpha".to_string(),
        symbol: "α".to_string(),
        unit: None,
        min: 0.0,
        max: 10.0,
        default_value: 2.0,
        step: 0.1,
    };
    assert!(validate_parameter_specs(std::slice::from_ref(&base_spec)).is_ok());

    for mut bad in [
        base_spec.clone(),
        base_spec.clone(),
        base_spec.clone(),
        base_spec.clone(),
    ]
    .into_iter()
    .enumerate()
    {
        match bad.0 {
            0 => bad.1.min = f64::NAN,
            1 => bad.1.max = f64::INFINITY,
            2 => bad.1.default_value = f64::NEG_INFINITY,
            _ => bad.1.step = f64::NAN,
        }
        assert_eq!(
            validate_parameter_specs(&[bad.1]).unwrap_err().i18n_key(),
            "error.config.invalid_bounds"
        );
    }

    let make_custom = || CustomModelConfig {
        id: "custom_test".to_string(),
        name_key: "model.sandbox.name".to_string(),
        description_key: "model.sandbox.description".to_string(),
        signature: "flat".to_string(),
        curvature_ok0: Some(0.0),
        curvature_radius_mpc: None,
        hubble_expr: None,
        distance_expr: Some("c / H0 * z".to_string()),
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
        constants: None,
        quadrature: None,
        small_chi_taylor_threshold: None,
        parameters: vec![ParameterSpec {
            id: "H0".to_string(),
            label: "H0".to_string(),
            symbol: "H₀".to_string(),
            unit: None,
            min: 20.0,
            max: 120.0,
            default_value: 70.0,
            step: 0.5,
        }],
    };

    // Flat model accepts exact Some(0.0) ok0 and rejects NaN ok0.
    let ok_flat = make_custom();
    assert!(ok_flat.validate().is_ok());
    assert_eq!(ok_flat.required_default("H0").unwrap(), 70.0);
    assert_eq!(
        ok_flat.required_default("missing").unwrap_err().i18n_key(),
        "error.config.missing_parameter"
    );

    let mut nan_flat = make_custom();
    nan_flat.curvature_ok0 = Some(f64::NAN);
    assert_eq!(
        nan_flat.validate().unwrap_err().i18n_key(),
        "error.config.invalid_value"
    );

    let constants = PhysicalConstants::default_preset().unwrap();
    assert_eq!(
        constants.julian_gyr_in_seconds(),
        constants.julian_year_in_seconds * constants.years_per_gyr
    );
    let tl_cfg = TiredLightConfig::from_json(DEFAULT_TIRED_LIGHT_JSON).unwrap();
    assert!(tl_cfg.required_default("H0").unwrap() > 1.0);
    assert_eq!(
        tl_cfg.required_default("missing").unwrap_err().i18n_key(),
        "error.config.missing_parameter"
    );

    // Each standalone embed_{y,z,t}_expr satisfies has_any_primary independently.
    for slot in 0..3 {
        let mut cfg = make_custom();
        cfg.distance_expr = None;
        match slot {
            0 => cfg.embed_y_expr = Some("d".to_string()),
            1 => cfg.embed_z_expr = Some("d".to_string()),
            _ => cfg.embed_t_expr = Some("0".to_string()),
        }
        assert!(
            cfg.validate().is_ok(),
            "standalone embed slot {slot} should be valid"
        );
    }
}

#[test]
fn flrw_closure_target_radio_and_flat_universe_lock() {
    let mut model = FlrwModel::new_planck18();
    assert_eq!(model.closure_parameters(), &["Om0", "Ode0", "Or0", "Ok0"]);
    assert_eq!(model.closure_target(), Some("Ok0"));
    assert!(!model.is_flat_locked());

    // Switch absorbing parameter to Om0 while keeping Ok0 fixed.
    model.set_parameter("Or0", 0.0).unwrap();
    model.set_parameter("Ok0", 0.0).unwrap();
    model.set_closure_target("Om0").unwrap();
    model.set_parameter("Ode0", 0.75).unwrap();
    assert!((model.get_parameter("Om0").unwrap() - 0.25).abs() < GEOM_REL_TOL);
    assert!(model.get_parameter("Ok0").unwrap().abs() < GEOM_REL_TOL);

    // Flat lock forces Ok0 = 0 and rejects non-zero Ok0 or selecting Ok0 as absorber.
    model.set_closure_target("Ok0").unwrap();
    model.set_parameter("Om0", 0.4).unwrap();
    assert!((model.get_parameter("Ok0").unwrap() - (-0.15)).abs() < GEOM_REL_TOL);
    model.set_flat_universe(true).unwrap();
    assert!(model.is_flat_locked());
    assert!(model.get_parameter("Ok0").unwrap().abs() < GEOM_REL_TOL);
    assert!((model.get_parameter("Ode0").unwrap() - 0.6).abs() < GEOM_REL_TOL);
    assert_eq!(model.closure_target(), Some("Ode0"));
    assert!(model.set_closure_target("Ok0").is_err());
    assert!(model.set_parameter("Ok0", 0.2).is_err());

    // Sliding Om0 in flat mode keeps Ok0 = 0 and updates Ode0.
    model.set_parameter("Om0", 0.3).unwrap();
    assert!((model.get_parameter("Ode0").unwrap() - 0.7).abs() < GEOM_REL_TOL);
    assert!(model.get_parameter("Ok0").unwrap().abs() < GEOM_REL_TOL);

    // Unlocking restores free Ok0 editing.
    model.set_flat_universe(false).unwrap();
    assert!(!model.is_flat_locked());
    model.set_closure_target("Ok0").unwrap();
    model.set_parameter("Om0", 0.5).unwrap();
    assert!((model.get_parameter("Ok0").unwrap() - (-0.2)).abs() < GEOM_REL_TOL);
}
