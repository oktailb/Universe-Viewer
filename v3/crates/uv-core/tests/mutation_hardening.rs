//! Targeted mutation-hardening tests for `uv-core::numerics`, `uv-core::models::flrw`,
//! and `uv-core::models::tired_light`.
//!
//! Every test asserts exact quantitative values, signs, error i18n keys, or analytical
//! moments to eliminate surviving mutants discovered by `cargo-mutants`.

use uv_core::catalog::CatalogObject;
use uv_core::config::{NumericsConfig, PhysicalConstants};
use uv_core::geometry::{MetricSignature, Vec4};
use uv_core::model::{CosmologyModel, ModelError, Observables, ParameterSpec};
use uv_core::models::flrw::FlrwModel;
use uv_core::models::tired_light::TiredLightModel;
use uv_core::numerics::{
    IsotropicConeConfig, QuadratureConfig, generate_isotropic_catalog_with_config, integrate,
};

const TIGHT_REL_TOL: f64 = 1e-11;
const ABS_EPS: f64 = 1e-12;
const RUNGE_PARAM: f64 = 25.0;
const RUNGE_ABS_TOL: f64 = 1e-10;
const RUNGE_REL_TOL: f64 = 1e-10;
const RUNGE_MAX_DEPTH: usize = 20;
const SHALLOW_MAX_DEPTH: usize = 1;
const CONE_SAMPLE_COUNT: usize = 2000;
const CONE_Z_MIN: f64 = 0.2;
const CONE_Z_MAX: f64 = 2.0;
const CONE_CENTER_RA: f64 = 1.1;
const CONE_CENTER_DEC: f64 = 0.4;
const CONE_HALF_ANGLE: f64 = 0.3;
const CONE_SEED: u64 = 1337;
const CONE_MEAN_Z_TOL: f64 = 0.03;
const CONE_MEAN_COS_TOL: f64 = 0.005;

const FLAT_TEST_Z: f64 = 1.2;
const SMALL_Z_TAYLOR: f64 = 0.01;
const TINY_OPEN_OK0: f64 = 1e-4;
const TINY_CLOSED_OK0: f64 = -1e-4;
const TAYLOR_REL_TOL: f64 = 1e-10;
const TEST_RA_RAD: f64 = 0.8;
const TEST_DEC_RAD: f64 = -0.35;
const TEST_H0_CUSTOM: f64 = 72.5;
const TEST_OM0: f64 = 0.28;
const TEST_ODE0: f64 = 0.65;
const TEST_OR0: f64 = 0.001;
const TEST_W0: f64 = -0.9;
const TEST_WA: f64 = 0.2;
const INVALID_NEG_Z: f64 = -0.1;
const INVALID_HIGH_DEC: f64 = 2.0;
const INVALID_HALF_ANGLE: f64 = 4.0;
const BOUNCE_OM0: f64 = 0.1;
const BOUNCE_ODE0: f64 = 2.0;
const BOUNCE_Z: f64 = 0.5;
const SCALE_DOUBLE: f64 = 2.0;
const EUCLIDEAN_SPHERE_FACTOR: f64 = 4.0 / 3.0;

/// Mock cubic-volume model $V(z) \propto z^3$ with known analytical $\mathbb{E}[z]$.
struct CubicVolumeModel;

impl CosmologyModel for CubicVolumeModel {
    fn id(&self) -> &str {
        "mock_cubic"
    }
    fn name(&self) -> &str {
        "mock.name"
    }
    fn description(&self) -> &str {
        "mock.desc"
    }
    fn metric_signature(&self) -> MetricSignature {
        MetricSignature::Flat3D
    }
    fn parameters(&self) -> &[ParameterSpec] {
        &[]
    }
    fn get_parameter(&self, id: &str) -> Result<f64, ModelError> {
        Err(ModelError::UnknownParameter(id.to_string()))
    }
    fn set_parameter(&mut self, id: &str, _value: f64) -> Result<(), ModelError> {
        Err(ModelError::UnknownParameter(id.to_string()))
    }
    fn embed_object(&self, _obj: &CatalogObject) -> Result<Vec4, ModelError> {
        Ok(Vec4::default())
    }
    fn geodesic_distance(&self, _a: Vec4, _b: Vec4) -> Result<f64, ModelError> {
        Ok(0.0)
    }
    fn observables_at(&self, z: f64) -> Result<Observables, ModelError> {
        Ok(Observables {
            comoving_distance_mpc: Some(z),
            luminosity_distance_mpc: Some(z),
            angular_diameter_distance_mpc: Some(z),
            lookback_time_gyr: None,
            comoving_volume_mpc3: Some(z.powi(3)),
        })
    }
}

/// Mock constant-volume model used to verify degenerate-interval rejection.
struct ConstantVolumeModel;

impl CosmologyModel for ConstantVolumeModel {
    fn id(&self) -> &str {
        "mock_constant"
    }
    fn name(&self) -> &str {
        "mock.name"
    }
    fn description(&self) -> &str {
        "mock.desc"
    }
    fn metric_signature(&self) -> MetricSignature {
        MetricSignature::Flat3D
    }
    fn parameters(&self) -> &[ParameterSpec] {
        &[]
    }
    fn get_parameter(&self, id: &str) -> Result<f64, ModelError> {
        Err(ModelError::UnknownParameter(id.to_string()))
    }
    fn set_parameter(&mut self, id: &str, _value: f64) -> Result<(), ModelError> {
        Err(ModelError::UnknownParameter(id.to_string()))
    }
    fn embed_object(&self, _obj: &CatalogObject) -> Result<Vec4, ModelError> {
        Ok(Vec4::default())
    }
    fn geodesic_distance(&self, _a: Vec4, _b: Vec4) -> Result<f64, ModelError> {
        Ok(0.0)
    }
    fn observables_at(&self, _z: f64) -> Result<Observables, ModelError> {
        Ok(Observables {
            comoving_volume_mpc3: Some(1.0),
            ..Default::default()
        })
    }
}

fn rel_close(actual: f64, expected: f64, tol: f64, label: &str) {
    let denom = expected.abs().max(ABS_EPS);
    let err = (actual - expected).abs() / denom;
    assert!(
        err <= tol,
        "{label}: expected {expected:.12}, got {actual:.12} (rel err {err:.3e} > {tol:.1e})"
    );
}

#[test]
fn adaptive_simpson_handles_runge_peak_and_depth_limit() {
    let cfg = QuadratureConfig {
        abs_tol: RUNGE_ABS_TOL,
        rel_tol: RUNGE_REL_TOL,
        max_depth: RUNGE_MAX_DEPTH,
    };
    let sqrt_a = RUNGE_PARAM.sqrt();
    let expected = sqrt_a.atan() / sqrt_a;
    let actual = integrate(|x| Ok(1.0 / (1.0 + RUNGE_PARAM * x * x)), 0.0, 1.0, cfg).unwrap();
    rel_close(actual, expected, RUNGE_REL_TOL * 10.0, "runge integral");

    // Equal bounds return exact 0.0.
    assert_eq!(integrate(|x| Ok(x * x), 1.0, 1.0, cfg).unwrap(), 0.0);

    // Peaked Runge integral with shallow depth triggers max_depth error.
    let shallow = QuadratureConfig {
        abs_tol: RUNGE_ABS_TOL,
        rel_tol: RUNGE_REL_TOL,
        max_depth: SHALLOW_MAX_DEPTH,
    };
    let err = integrate(|x| Ok(1.0 / (1.0 + RUNGE_PARAM * x * x)), 0.0, 1.0, shallow).unwrap_err();
    assert_eq!(err.i18n_key(), "error.numerical.max_depth_reached");
}

#[test]
fn isotropic_cone_matches_exact_volume_and_solid_angle_moments() {
    let model = CubicVolumeModel;
    let cfg = IsotropicConeConfig {
        count: CONE_SAMPLE_COUNT,
        z_min: CONE_Z_MIN,
        z_max: CONE_Z_MAX,
        center_ra_rad: CONE_CENTER_RA,
        center_dec_rad: CONE_CENTER_DEC,
        half_angle_rad: CONE_HALF_ANGLE,
        seed: CONE_SEED,
    };
    let numerics = NumericsConfig::default_preset().unwrap();
    let samples = generate_isotropic_catalog_with_config(&model, cfg, &numerics).unwrap();
    assert_eq!(samples.len(), CONE_SAMPLE_COUNT);

    // Exact E[z] for V(z) ∝ z³ on [a, b]: (3/4) * (b^4 - a^4) / (b^3 - a^3).
    let expected_mean_z = (3.0 / 4.0) * (CONE_Z_MAX.powi(4) - CONE_Z_MIN.powi(4))
        / (CONE_Z_MAX.powi(3) - CONE_Z_MIN.powi(3));
    let actual_mean_z = samples.iter().map(|o| o.redshift).sum::<f64>() / samples.len() as f64;
    assert!(
        (actual_mean_z - expected_mean_z).abs() < CONE_MEAN_Z_TOL,
        "mean_z={actual_mean_z}, expected={expected_mean_z}"
    );

    // Exact E[cos(gamma)] for uniform solid angle in spherical cap: (1 + cos(half_angle)) / 2.
    let axis = [
        CONE_CENTER_DEC.cos() * CONE_CENTER_RA.cos(),
        CONE_CENTER_DEC.cos() * CONE_CENTER_RA.sin(),
        CONE_CENTER_DEC.sin(),
    ];
    let expected_mean_cos = 0.5 * (1.0 + CONE_HALF_ANGLE.cos());
    let actual_mean_cos = samples
        .iter()
        .map(|o| {
            let dir = [
                o.dec_rad.cos() * o.ra_rad.cos(),
                o.dec_rad.cos() * o.ra_rad.sin(),
                o.dec_rad.sin(),
            ];
            axis[0] * dir[0] + axis[1] * dir[1] + axis[2] * dir[2]
        })
        .sum::<f64>()
        / samples.len() as f64;
    assert!(
        (actual_mean_cos - expected_mean_cos).abs() < CONE_MEAN_COS_TOL,
        "mean_cos={actual_mean_cos}, expected={expected_mean_cos}"
    );

    // Count == 0 short-circuits cleanly.
    let mut empty_cfg = cfg;
    empty_cfg.count = 0;
    assert!(
        generate_isotropic_catalog_with_config(&model, empty_cfg, &numerics)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn isotropic_cone_rejects_invalid_configs_and_constant_volume() {
    let model = CubicVolumeModel;
    let numerics = NumericsConfig::default_preset().unwrap();
    let base = IsotropicConeConfig {
        count: 10,
        z_min: CONE_Z_MIN,
        z_max: CONE_Z_MAX,
        center_ra_rad: CONE_CENTER_RA,
        center_dec_rad: CONE_CENTER_DEC,
        half_angle_rad: CONE_HALF_ANGLE,
        seed: CONE_SEED,
    };

    let mut bad = base;
    bad.z_min = INVALID_NEG_Z;
    assert_eq!(
        generate_isotropic_catalog_with_config(&model, bad, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );

    let mut bad = base;
    bad.z_max = INVALID_NEG_Z;
    assert_eq!(
        generate_isotropic_catalog_with_config(&model, bad, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );

    let mut bad = base;
    bad.z_max = CONE_Z_MIN - 0.1;
    assert_eq!(
        generate_isotropic_catalog_with_config(&model, bad, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.model.invalid_domain"
    );

    let mut bad = base;
    bad.center_dec_rad = INVALID_HIGH_DEC;
    assert_eq!(
        generate_isotropic_catalog_with_config(&model, bad, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );

    let mut bad = base;
    bad.half_angle_rad = INVALID_HALF_ANGLE;
    assert_eq!(
        generate_isotropic_catalog_with_config(&model, bad, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );

    assert_eq!(
        generate_isotropic_catalog_with_config(&ConstantVolumeModel, base, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.model.invalid_domain"
    );
}

#[test]
fn flrw_parameters_closure_flat_embedding_and_error_paths() {
    let mut model = FlrwModel::new_planck18();
    assert_eq!(model.metric_signature(), MetricSignature::Flat3D);
    assert!(model.get_parameter("Ok0").unwrap().abs() < ABS_EPS);
    assert!(!model.parameters().is_empty());

    // Zero redshift exact identity.
    let zero = model.observables_at(0.0).unwrap();
    assert_eq!(zero.comoving_distance_mpc, Some(0.0));
    assert_eq!(zero.luminosity_distance_mpc, Some(0.0));
    assert_eq!(zero.angular_diameter_distance_mpc, Some(0.0));
    assert_eq!(zero.lookback_time_gyr, Some(0.0));
    assert_eq!(zero.comoving_volume_mpc3, Some(0.0));

    // Flat embedding + Euclidean geodesic distance.
    let obj = CatalogObject {
        id: None,
        ra_rad: TEST_RA_RAD,
        dec_rad: TEST_DEC_RAD,
        redshift: FLAT_TEST_Z,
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
    let d_c = model
        .observables_at(FLAT_TEST_Z)
        .unwrap()
        .comoving_distance_mpc
        .unwrap();
    rel_close(
        p.x,
        d_c * TEST_DEC_RAD.cos() * TEST_RA_RAD.cos(),
        TIGHT_REL_TOL,
        "flat x",
    );
    rel_close(
        p.y,
        d_c * TEST_DEC_RAD.cos() * TEST_RA_RAD.sin(),
        TIGHT_REL_TOL,
        "flat y",
    );
    rel_close(p.z, d_c * TEST_DEC_RAD.sin(), TIGHT_REL_TOL, "flat z");
    assert_eq!(p.t, 0.0);
    rel_close(
        model.geodesic_distance(o, p).unwrap(),
        d_c,
        TIGHT_REL_TOL,
        "flat geodesic",
    );

    // Non-origin Euclidean geodesic distance (kills `a - b` -> `a + b` sign mutants on all axes).
    let a = Vec4 {
        x: 1.0,
        y: 2.0,
        z: 3.0,
        t: 0.0,
    };
    let b = Vec4 {
        x: 4.0,
        y: 6.0,
        z: 15.0,
        t: 0.0,
    };
    // Δ = (3, 4, 12) => ||Δ|| = 13.
    rel_close(
        model.geodesic_distance(a, b).unwrap(),
        13.0,
        TIGHT_REL_TOL,
        "flat 3-4-12 geodesic",
    );

    // Parameter getters/setters and individual closure constraint updates.
    model.set_parameter("H0", TEST_H0_CUSTOM).unwrap();
    model.set_parameter("Om0", TEST_OM0).unwrap();
    rel_close(
        model.get_parameter("Ok0").unwrap(),
        1.0 - TEST_OM0 - model.get_parameter("Ode0").unwrap() - model.get_parameter("Or0").unwrap(),
        TIGHT_REL_TOL,
        "closure after Om0",
    );
    model.set_parameter("Ode0", TEST_ODE0).unwrap();
    rel_close(
        model.get_parameter("Ok0").unwrap(),
        1.0 - TEST_OM0 - TEST_ODE0 - model.get_parameter("Or0").unwrap(),
        TIGHT_REL_TOL,
        "closure after Ode0",
    );
    model.set_parameter("Or0", TEST_OR0).unwrap();
    let expected_ok0 = 1.0 - TEST_OM0 - TEST_ODE0 - TEST_OR0;
    rel_close(
        model.get_parameter("Ok0").unwrap(),
        expected_ok0,
        TIGHT_REL_TOL,
        "closure after Or0",
    );
    model.set_parameter("Ok0", TINY_OPEN_OK0).unwrap();
    rel_close(
        model.get_parameter("Ode0").unwrap(),
        1.0 - TEST_OM0 - TEST_OR0 - TINY_OPEN_OK0,
        TIGHT_REL_TOL,
        "closure after Ok0",
    );
    model.set_parameter("w0", TEST_W0).unwrap();
    model.set_parameter("wa", TEST_WA).unwrap();
    assert_eq!(model.get_parameter("H0").unwrap(), TEST_H0_CUSTOM);
    assert_eq!(model.get_parameter("Om0").unwrap(), TEST_OM0);
    assert_eq!(model.get_parameter("Or0").unwrap(), TEST_OR0);
    assert_eq!(model.get_parameter("w0").unwrap(), TEST_W0);
    assert_eq!(model.get_parameter("wa").unwrap(), TEST_WA);
    // Inclusive upper bound check (kills `>` -> `>=`).
    let h0_spec = model
        .parameters()
        .iter()
        .find(|s| s.id == "H0")
        .unwrap()
        .clone();
    assert!(model.set_parameter("H0", h0_spec.max).is_ok());

    // Out-of-range and invalid domain errors.
    assert_eq!(
        model.set_parameter("H0", f64::NAN).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        model.set_parameter("Om0", -1.0).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        model.observables_at(INVALID_NEG_Z).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    let mut bad_obj = obj;
    bad_obj.redshift = INVALID_NEG_Z;
    assert_eq!(
        model.embed_object(&bad_obj).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );

    // Bounce / E²(z) <= 0 domain rejection.
    let mut bounce = FlrwModel::new_planck18();
    bounce.set_parameter("Or0", 0.0).unwrap();
    bounce.set_parameter("Om0", BOUNCE_OM0).unwrap();
    bounce.set_parameter("Ode0", BOUNCE_ODE0).unwrap();
    assert_eq!(
        bounce.observables_at(BOUNCE_Z).unwrap_err().i18n_key(),
        "error.model.invalid_domain"
    );

    // Closure constraint rejects updates that push derived Ok0 or Ode0 out of bounds atomically.
    let mut closure = FlrwModel::new_planck18();
    closure.set_parameter("Or0", 0.0).unwrap();
    closure.set_parameter("Om0", 2.0).unwrap();
    closure.set_parameter("Ode0", 2.0).unwrap();
    let prev_om = closure.get_parameter("Om0").unwrap();
    let prev_ok = closure.get_parameter("Ok0").unwrap();
    assert_eq!(
        closure.set_parameter("Om0", 4.5).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(closure.get_parameter("Om0").unwrap(), prev_om);
    assert_eq!(closure.get_parameter("Ok0").unwrap(), prev_ok);
    assert_eq!(
        closure.set_parameter("Ok0", 2.0).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(closure.get_parameter("Ok0").unwrap(), prev_ok);
}

#[test]
fn flrw_taylor_volume_matches_exact_formula_for_small_chi() {
    for ok0 in [TINY_OPEN_OK0, TINY_CLOSED_OK0] {
        let mut model = FlrwModel::new_planck18();
        model.set_parameter("Or0", 0.0).unwrap();
        model.set_parameter("Ok0", ok0).unwrap();
        let obs = model.observables_at(SMALL_Z_TAYLOR).unwrap();
        let d_c = obs.comoving_distance_mpc.unwrap();
        let v_actual = obs.comoving_volume_mpc3.unwrap();
        let d_h = model.constants().speed_of_light_km_s / model.get_parameter("H0").unwrap();
        let r0 = d_h / ok0.abs().sqrt();
        let chi = d_c / r0;
        let c2 = chi * chi;
        // Independent cancellation-free leading correction:
        // V_C / V_flat = 1 ± (1/5) χ² + (2/105) χ⁴ (open: +, closed: -).
        let sign = if ok0 > 0.0 { 1.0 } else { -1.0 };
        let v_flat = EUCLIDEAN_SPHERE_FACTOR * std::f64::consts::PI * d_c.powi(3);
        let v_ref = v_flat * (1.0 + sign * (1.0 / 5.0) * c2 + (2.0 / 105.0) * c2 * c2);
        rel_close(v_actual, v_ref, TAYLOR_REL_TOL, "small-chi volume");
        // Verify exact sign relative to flat Euclidean volume (kills + <-> - mutants).
        if ok0 > 0.0 {
            assert!(v_actual > v_flat);
        } else {
            assert!(v_actual < v_flat);
        }
    }
}

#[test]
fn tired_light_embedding_geodesic_volume_constants_and_errors() {
    let mut model = TiredLightModel::new();
    assert_eq!(model.name(), "model.tired_light.name");
    assert_eq!(model.description(), "model.tired_light.description");
    assert_eq!(model.parameters().len(), 1);
    assert_eq!(model.metric_signature(), MetricSignature::Flat3D);

    let obj = CatalogObject {
        id: None,
        ra_rad: TEST_RA_RAD,
        dec_rad: TEST_DEC_RAD,
        redshift: FLAT_TEST_Z,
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
    let obs = model.observables_at(FLAT_TEST_Z).unwrap();
    let d = obs.comoving_distance_mpc.unwrap();
    let v = obs.comoving_volume_mpc3.unwrap();
    rel_close(
        v,
        EUCLIDEAN_SPHERE_FACTOR * std::f64::consts::PI * d.powi(3),
        TIGHT_REL_TOL,
        "tired_light V(z)",
    );

    let p = model.embed_object(&obj).unwrap();
    let o = model.embed_object(&origin).unwrap();
    rel_close(
        p.x,
        d * TEST_DEC_RAD.cos() * TEST_RA_RAD.cos(),
        TIGHT_REL_TOL,
        "tl x",
    );
    rel_close(
        p.y,
        d * TEST_DEC_RAD.cos() * TEST_RA_RAD.sin(),
        TIGHT_REL_TOL,
        "tl y",
    );
    rel_close(p.z, d * TEST_DEC_RAD.sin(), TIGHT_REL_TOL, "tl z");
    assert_eq!(p.t, 0.0);
    rel_close(
        model.geodesic_distance(o, p).unwrap(),
        d,
        TIGHT_REL_TOL,
        "tl geodesic",
    );
    // Non-origin 3-4-12 triangle kills `a - b` -> `a + b` mutants on all three axes.
    let a = Vec4 {
        x: 1.0,
        y: 2.0,
        z: 3.0,
        t: 0.0,
    };
    let b = Vec4 {
        x: 4.0,
        y: 6.0,
        z: 15.0,
        t: 0.0,
    };
    rel_close(
        model.geodesic_distance(a, b).unwrap(),
        13.0,
        TIGHT_REL_TOL,
        "tl 3-4-12 geodesic",
    );
    // Exact z = 0 inclusive boundary and parameter min/max inclusive bounds.
    assert_eq!(
        model.observables_at(0.0).unwrap().comoving_distance_mpc,
        Some(0.0)
    );
    let h0_spec = model.parameters()[0].clone();
    assert!(model.set_parameter("H0", h0_spec.min).is_ok());
    assert!(model.set_parameter("H0", h0_spec.max).is_ok());
    model.set_parameter("H0", h0_spec.default_value).unwrap();

    // Validation and error paths.
    assert_eq!(
        model.set_parameter("H0", 1.0).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        model.set_parameter("H0", 1000.0).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        model.observables_at(INVALID_NEG_Z).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    let mut bad_obj = obj;
    bad_obj.redshift = INVALID_NEG_Z;
    assert_eq!(
        model.embed_object(&bad_obj).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );

    // Runtime physical constant override scales distance proportionally.
    let mut constants: PhysicalConstants = *model.constants();
    constants.speed_of_light_km_s *= SCALE_DOUBLE;
    model.set_constants(constants).unwrap();
    let d_scaled = model
        .observables_at(FLAT_TEST_Z)
        .unwrap()
        .comoving_distance_mpc
        .unwrap();
    rel_close(d_scaled, d * SCALE_DOUBLE, TIGHT_REL_TOL, "tl scaled c");
}
