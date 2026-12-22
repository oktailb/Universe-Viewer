//! TDD integration tests for `uv_core::diagnostics`.

use std::collections::BTreeMap;

use serde::Deserialize;
use uv_core::catalog::{Catalog, CatalogObject};
use uv_core::config::NumericsConfig;
use uv_core::diagnostics::{
    compare_models_ab, compute_causal_cells, compute_correlation_xi, compute_distance_curve,
    compute_integrand_curve, compute_iso_age_curve, compute_iso_causal_cells_curve,
    compute_lookback_curve, compute_omega_plane_curves, compute_present_age_gyr,
    compute_redshift_histogram, compute_scale_factor_curve, compute_spacetime_curve,
    omega_lambda_bounce, omega_lambda_recollapse,
};
use uv_core::geometry::{MetricSignature, Vec4};
use uv_core::model::{CosmologyModel, ModelError, Observables, ParameterSpec};
use uv_core::models::flrw::FlrwModel;
use uv_core::models::tired_light::TiredLightModel;
use uv_core::numerics::{IsotropicConeConfig, generate_isotropic_catalog};

const I18N_FR_JSON: &str = include_str!("../../../config/i18n/fr.json");
const REL_TOL: f64 = 1e-12;
const Z_MAX: f64 = 2.0;
const CURVE_SAMPLES: usize = 5;
const INVALID_SAMPLES: usize = 1;
const INVALID_NEG_Z: f64 = -0.5;
const MOCK_A_SCALE: f64 = 100.0;
const MOCK_B_SCALE: f64 = 200.0;
const MOCK_B_Z2_FACTOR: f64 = 4.0;
const TEST_Z_1: f64 = 1.0;
const TEST_Z_2: f64 = 2.0;

#[derive(Deserialize)]
struct I18nCatalog {
    messages: BTreeMap<String, String>,
}

/// Simple mock with linear distance `d(z) = scale * z` for exact analytical A/B checks.
struct LinearModel {
    id: &'static str,
    scale: f64,
    z2_boost: f64,
}

impl CosmologyModel for LinearModel {
    fn id(&self) -> &str {
        self.id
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
        let d = if z >= TEST_Z_2 {
            self.scale * z * self.z2_boost
        } else {
            self.scale * z
        };
        Ok(Observables {
            comoving_distance_mpc: Some(d),
            ..Default::default()
        })
    }
}

fn rel_close(actual: f64, expected: f64) {
    let denom = expected.abs().max(REL_TOL);
    let err = (actual - expected).abs() / denom;
    assert!(
        err <= REL_TOL,
        "expected {expected}, got {actual} (err {err:.3e})"
    );
}

#[test]
fn distance_curve_samples_uniformly_and_matches_observables() {
    let model = TiredLightModel::new();
    let curve = compute_distance_curve(&model, Z_MAX, CURVE_SAMPLES).unwrap();
    assert_eq!(curve.label, "diagnostic.curve.distance");
    assert_eq!(curve.points.len(), CURVE_SAMPLES);

    for (i, pt) in curve.points.iter().enumerate() {
        let expected_z = Z_MAX * (i as f64 / (CURVE_SAMPLES - 1) as f64);
        let expected_d = model
            .observables_at(expected_z)
            .unwrap()
            .comoving_distance_mpc
            .unwrap();
        rel_close(pt.x, expected_z);
        rel_close(pt.y, expected_d);
    }

    assert_eq!(
        compute_distance_curve(&model, INVALID_NEG_Z, CURVE_SAMPLES)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        compute_distance_curve(&model, f64::NAN, CURVE_SAMPLES)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        compute_distance_curve(&model, Z_MAX, INVALID_SAMPLES)
            .unwrap_err()
            .i18n_key(),
        "error.diagnostics.invalid_samples"
    );
    // Exact inclusive lower bounds: z_max = 0.0 and samples = 2.
    let min_curve = compute_distance_curve(&model, 0.0, 2).unwrap();
    assert_eq!(min_curve.points.len(), 2);
    assert_eq!(min_curve.points[0].y, 0.0);
    assert_eq!(min_curve.points[1].y, 0.0);
}

#[test]
fn lookback_curve_works_for_flrw_and_rejects_static_model() {
    let flrw = FlrwModel::new_planck18();
    let curve = compute_lookback_curve(&flrw, Z_MAX, CURVE_SAMPLES).unwrap();
    assert_eq!(curve.label, "diagnostic.curve.lookback_time");
    assert_eq!(curve.points.len(), CURVE_SAMPLES);
    assert_eq!(curve.points[0].x, 0.0);
    assert_eq!(curve.points[0].y, 0.0);
    assert!(curve.points.last().unwrap().y > curve.points[1].y);

    let static_model = TiredLightModel::new();
    let err = compute_lookback_curve(&static_model, Z_MAX, CURVE_SAMPLES).unwrap_err();
    assert_eq!(err.i18n_key(), "error.diagnostics.missing_lookback_time");
}

#[test]
fn compare_models_ab_is_symmetric_exact_and_handles_empty_or_zero_z() {
    let empty = Catalog::default();
    let flrw = FlrwModel::new_planck18();
    let tl = TiredLightModel::new();
    let report = compare_models_ab(&empty, &flrw, &tl).unwrap();
    assert_eq!(report.model_a_id, "flrw_lcdm");
    assert_eq!(report.model_b_id, "tired_light");
    assert_eq!(report.object_count, 0);
    assert!(report.mean_relative_distance_diff.is_none());
    assert!(report.max_relative_distance_diff.is_none());

    // Self-comparison yields exact zeros.
    let catalog = Catalog {
        name: "test".to_string(),
        objects: vec![
            CatalogObject {
                id: None,
                ra_rad: 0.0,
                dec_rad: 0.0,
                redshift: 0.0,
                magnitude: None,
            },
            CatalogObject {
                id: None,
                ra_rad: 0.1,
                dec_rad: 0.1,
                redshift: TEST_Z_1,
                magnitude: None,
            },
            CatalogObject {
                id: None,
                ra_rad: 0.2,
                dec_rad: 0.2,
                redshift: TEST_Z_2,
                magnitude: None,
            },
        ],
    };
    let same = compare_models_ab(&catalog, &flrw, &flrw).unwrap();
    assert_eq!(same.object_count, 3);
    assert_eq!(same.mean_relative_distance_diff, Some(0.0));
    assert_eq!(same.max_relative_distance_diff, Some(0.0));

    // Exact analytic check with mocks:
    // z=0 skipped (denom == 0)
    // z=1: d_a = 100, d_b = 200 => |d_a - d_b| / max(d_a, d_b) = 0.5
    // z=2: d_a = 200, d_b = 1600 => |d_a - d_b| / max(d_a, d_b) = 1400/1600 = 0.875
    let m_a = LinearModel {
        id: "a",
        scale: MOCK_A_SCALE,
        z2_boost: 1.0,
    };
    let m_b = LinearModel {
        id: "b",
        scale: MOCK_B_SCALE,
        z2_boost: MOCK_B_Z2_FACTOR,
    };
    let expected_max = 0.875;
    let expected_mean = (0.5 + expected_max) / 2.0;
    let ab = compare_models_ab(&catalog, &m_a, &m_b).unwrap();
    let ba = compare_models_ab(&catalog, &m_b, &m_a).unwrap();
    rel_close(ab.mean_relative_distance_diff.unwrap(), expected_mean);
    rel_close(ab.max_relative_distance_diff.unwrap(), expected_max);
    rel_close(ba.mean_relative_distance_diff.unwrap(), expected_mean);
    rel_close(ba.max_relative_distance_diff.unwrap(), expected_max);
}

#[test]
fn omega_plane_curves_satisfy_exact_friedmann_double_root_conditions() {
    const PLANE_OM_MAX: f64 = 2.5;
    const PLANE_SAMPLES: usize = 26;
    const DOUBLE_ROOT_TOL: f64 = 1e-11;

    // Exact anchor values from the depressed cubic.
    rel_close(omega_lambda_bounce(0.0), 1.0);
    rel_close(omega_lambda_bounce(0.5), 2.0);
    rel_close(omega_lambda_bounce(1.0), 1.5 * 3.0_f64.sqrt());
    rel_close(omega_lambda_recollapse(0.5), 0.0);
    rel_close(omega_lambda_recollapse(1.0), 0.0);

    // Verify Friedmann double root f(a*) = 0 and f'(a*) = 0 for both branches.
    for om in [0.1, 0.3, 0.5, 0.7, 1.0, 1.5, 2.0] {
        let ol = omega_lambda_bounce(om);
        let ok = 1.0 - om - ol;
        let a_star = (om / (2.0 * ol)).cbrt();
        let f_val = ol * a_star.powi(3) + ok * a_star + om;
        let fp_val = 3.0 * ol * a_star.powi(2) + ok;
        assert!(f_val.abs() < DOUBLE_ROOT_TOL, "om={om}, f={f_val}");
        assert!(fp_val.abs() < DOUBLE_ROOT_TOL, "om={om}, f'={fp_val}");
    }

    // Recollapse branch satisfies the lower double root for om > 1 (a* > 1, 0 < ol < 1).
    for om in [1.2, 1.8, 2.5] {
        let ol = omega_lambda_recollapse(om);
        assert!(ol > 0.0 && ol < 1.0, "recollapse ol out of range: {ol}");
        let ok = 1.0 - om - ol;
        let a_star = (om / (2.0 * ol)).cbrt();
        assert!(
            a_star > 1.0,
            "recollapse must occur at a* > 1, got {a_star}"
        );
        let f_val = ol * a_star.powi(3) + ok * a_star + om;
        let fp_val = 3.0 * ol * a_star.powi(2) + ok;
        assert!(
            f_val.abs() < DOUBLE_ROOT_TOL,
            "recollapse om={om}, f={f_val}"
        );
        assert!(
            fp_val.abs() < DOUBLE_ROOT_TOL,
            "recollapse om={om}, f'={fp_val}"
        );
    }

    let curves = compute_omega_plane_curves(PLANE_OM_MAX, PLANE_SAMPLES).unwrap();
    assert_eq!(curves.flatness.points.len(), PLANE_SAMPLES);
    assert_eq!(curves.coasting.points.len(), PLANE_SAMPLES);
    assert_eq!(curves.bounce.points.len(), PLANE_SAMPLES);
    assert_eq!(curves.recollapse.points.len(), PLANE_SAMPLES);
    assert_eq!(curves.flatness.label, "diagnostic.plane.flatness");
    rel_close(curves.flatness.points[0].x, 0.0);
    rel_close(curves.flatness.points[1].x, 0.1);
    rel_close(curves.flatness.points.last().unwrap().x, PLANE_OM_MAX);
    rel_close(curves.flatness.points.last().unwrap().y, 1.0 - PLANE_OM_MAX);
    rel_close(curves.coasting.points.last().unwrap().y, 0.5 * PLANE_OM_MAX);

    let min_plane = compute_omega_plane_curves(0.0, 2).unwrap();
    assert_eq!(min_plane.flatness.points.len(), 2);
    assert_eq!(min_plane.flatness.points[0].x, 0.0);

    assert_eq!(
        compute_omega_plane_curves(-1.0, PLANE_SAMPLES)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        compute_omega_plane_curves(PLANE_OM_MAX, 1)
            .unwrap_err()
            .i18n_key(),
        "error.diagnostics.invalid_samples"
    );
}

#[test]
fn diagnostics_i18n_keys_exist_in_fr_catalog() {
    let i18n: I18nCatalog = serde_json::from_str(I18N_FR_JSON).unwrap();
    for key in [
        "diagnostic.curve.distance",
        "diagnostic.curve.lookback_time",
        "diagnostic.curve.integrand",
        "diagnostic.curve.scale_factor",
        "diagnostic.plane.flatness",
        "diagnostic.plane.coasting",
        "diagnostic.plane.bounce",
        "diagnostic.plane.recollapse",
        "diagnostic.plane.iso_age",
        "diagnostic.plane.iso_causal_cells",
        "error.diagnostics.invalid_samples",
        "error.diagnostics.missing_distance",
        "error.diagnostics.missing_lookback_time",
        "error.diagnostics.missing_expansion",
    ] {
        assert!(i18n.messages.contains_key(key), "missing key: {key}");
    }
}

#[test]
fn integrand_scale_factor_and_iso_age_curves_match_analytical_identities() {
    let flrw = FlrwModel::new_planck18();
    let integrand = compute_integrand_curve(&flrw, 0.2, 1.0, 9).unwrap();
    assert_eq!(integrand.label, "diagnostic.curve.integrand");
    assert_eq!(integrand.points.len(), 9);
    // At a = 1 (z = 0), E(0) = 1 => 1/sqrt(P(1)) = 1.
    rel_close(integrand.points.last().unwrap().x, 1.0);
    rel_close(integrand.points.last().unwrap().y, 1.0);

    let scale_factor = compute_scale_factor_curve(&flrw, 1.0, 11).unwrap();
    assert_eq!(scale_factor.label, "diagnostic.curve.scale_factor");
    assert_eq!(scale_factor.points.len(), 11);
    assert_eq!(scale_factor.points[0].x, 0.0);
    assert_eq!(scale_factor.points[0].y, 0.0);
    let age_gyr = scale_factor.points.last().unwrap().x;
    assert!(
        (age_gyr - 13.8).abs() < 0.2,
        "Planck18 age ~13.8 Gyr, got {age_gyr}"
    );

    // Static model rejects integrand and scale_factor with missing_expansion.
    let tl = TiredLightModel::new();
    assert_eq!(
        compute_integrand_curve(&tl, 0.2, 1.0, 5)
            .unwrap_err()
            .i18n_key(),
        "error.diagnostics.missing_expansion"
    );
    assert_eq!(
        compute_scale_factor_curve(&tl, 1.0, 5)
            .unwrap_err()
            .i18n_key(),
        "error.diagnostics.missing_expansion"
    );

    // Iso-age curve for 13.8 Gyr at H0 = 67.66 should pass very close to Planck18 (Om0=0.31, Ode0=0.69).
    let iso = compute_iso_age_curve(1.5, 13.8, 67.66, 16).unwrap();
    assert_eq!(iso.label, "diagnostic.plane.iso_age");
    assert!(!iso.points.is_empty());
    let near_om03 = iso
        .points
        .iter()
        .min_by(|a, b| (a.x - 0.3).abs().partial_cmp(&(b.x - 0.3).abs()).unwrap())
        .unwrap();
    assert!(
        (near_om03.y - 0.69).abs() < 0.05,
        "at Om~0.3, expected Ode~0.69 for 13.8 Gyr, got {}",
        near_om03.y
    );
}

#[test]
fn redshift_histogram_bins_objects_and_matches_isotropic_volume_conservation() {
    let flrw = FlrwModel::new_planck18();
    let tl = TiredLightModel::new();
    let zs = [0.2, 0.4, 0.7, 1.1, 1.4, 1.9, 2.2];

    let hist = compute_redshift_histogram(&flrw, Some(&tl), &zs, 5).unwrap();
    assert_eq!(hist.total_count, zs.len());
    assert_eq!(hist.bins.len(), 5);
    assert!((hist.z_min - 0.2).abs() < 1e-12);
    assert!((hist.z_max - 2.2).abs() < 1e-12);

    let obs_sum: usize = hist.bins.iter().map(|b| b.observed_count).sum();
    assert_eq!(obs_sum, zs.len());

    let exp_a_sum: f64 = hist.bins.iter().map(|b| b.expected_a.unwrap()).sum();
    let exp_b_sum: f64 = hist.bins.iter().map(|b| b.expected_b.unwrap()).sum();
    rel_close(exp_a_sum, zs.len() as f64);
    rel_close(exp_b_sum, zs.len() as f64);

    // Flat/curved models differ in expected redshift distribution shapes.
    assert!((hist.bins[0].expected_a.unwrap() - hist.bins[0].expected_b.unwrap()).abs() > 1e-3);

    // Empty input & invalid bin counts.
    let empty = compute_redshift_histogram(&flrw, None, &[], 5).unwrap();
    assert_eq!(empty.total_count, 0);
    assert!(empty.bins.is_empty());

    assert_eq!(
        compute_redshift_histogram(&flrw, None, &zs, 1)
            .unwrap_err()
            .i18n_key(),
        "error.diagnostics.invalid_samples"
    );
}

#[test]
fn correlation_xi_distinguishes_clustered_group_from_isotropic_cone() {
    let flrw = FlrwModel::new_planck18();
    let tl = TiredLightModel::new();
    let numerics = NumericsConfig::default_preset().unwrap();

    // 1) Pure isotropic cone -> Landy-Szalay xi(r) stays centered near 0.
    let iso = generate_isotropic_catalog(
        &flrw,
        IsotropicConeConfig {
            count: 180,
            z_min: 0.4,
            z_max: 1.8,
            center_ra_rad: 0.5,
            center_dec_rad: 0.1,
            half_angle_rad: 0.4,
            seed: 99,
        },
    )
    .unwrap();
    let iso_refs: Vec<&CatalogObject> = iso.iter().collect();
    let iso_corr =
        compute_correlation_xi(&flrw, Some(&tl), &iso_refs, 12, None, Some(7), &numerics).unwrap();
    assert_eq!(iso_corr.total_count, 180);
    assert_eq!(iso_corr.bins.len(), 12);
    let mean_iso = iso_corr.mean_xi_a.unwrap();
    assert!(
        mean_iso.abs() < 0.2,
        "expected isotropic catalog mean xi near 0, got {mean_iso}"
    );
    assert!(iso_corr.bins.iter().any(|b| b.xi_b.is_some()));

    // 2) Wide cone containing a tight 3D quasar clump -> strong small-scale clustering excess.
    let mut clustered = iso.clone();
    for k in 0..35 {
        let eps = (k as f64 - 17.0) * 1e-4;
        clustered.push(CatalogObject {
            id: None,
            ra_rad: 0.5 + eps,
            dec_rad: 0.1 + eps,
            redshift: 1.0 + eps * 0.5,
            magnitude: None,
        });
    }
    let clust_refs: Vec<&CatalogObject> = clustered.iter().collect();
    let clust_corr = compute_correlation_xi(
        &flrw,
        None,
        &clust_refs,
        12,
        Some(1500.0),
        Some(7),
        &numerics,
    )
    .unwrap();
    let small_scale_xi = clust_corr.bins[0].xi_a.unwrap();
    assert!(
        small_scale_xi > 1.5,
        "expected positive small-scale excess xi > 1.5 for tight clump, got {small_scale_xi}"
    );
    assert!(
        clust_corr.peak_significance.unwrap() > 3.0,
        "expected > 3 sigma detection, got {:?}",
        clust_corr.peak_significance
    );

    // 3) Curved geometry support (closed S^3 and open H^3) and degenerate / error inputs.
    let mut closed = FlrwModel::new_planck18();
    closed.set_parameter("Ok0", -0.35).unwrap();
    let mut open = FlrwModel::new_planck18();
    open.set_parameter("Ok0", 0.35).unwrap();
    let curved_corr =
        compute_correlation_xi(&closed, Some(&open), &iso_refs, 6, None, None, &numerics).unwrap();
    assert_eq!(curved_corr.bins.len(), 6);

    let single =
        compute_correlation_xi(&flrw, None, &iso_refs[..1], 6, None, None, &numerics).unwrap();
    assert!(single.bins.is_empty());
    assert_eq!(
        compute_correlation_xi(&flrw, None, &iso_refs, 1, None, None, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.diagnostics.invalid_samples"
    );
}

#[test]
fn causal_cells_match_eds_analytical_horizon_and_trace_contour() {
    // Einstein-de Sitter (Om0 = 1, Ol0 = 0): Q(u) = 1 => chi_c = 2*u_dec, chi_r = 2*(1 - u_dec).
    let z_dec: f64 = 1100.0;
    let u_dec = (1.0 + z_dec).sqrt().recip();
    let theta_expected = (u_dec / (1.0 - u_dec)).asin();
    let expected_eds = 1.0 / (0.5 * theta_expected).sin().powi(2);
    let actual_eds = compute_causal_cells(1.0, 0.0, z_dec).unwrap();
    rel_close(actual_eds, expected_eds);

    // Planck-like flat LCDM has larger causal horizon at decoupling than EdS -> fewer patches than EdS.
    let lcdm_cells = compute_causal_cells(0.31, 0.69, z_dec).unwrap();
    assert!(lcdm_cells > 100.0 && lcdm_cells < expected_eds);

    // Closed model near bounce has large horizon wrapping toward 1..few cells, and iso-causal contour hits target_cells.
    let contour = compute_iso_causal_cells_curve(2.5, 100.0, z_dec, 16).unwrap();
    assert_eq!(contour.label, "diagnostic.plane.iso_causal_cells");
    assert!(!contour.points.is_empty());
    for pt in &contour.points {
        let cells_at_pt = compute_causal_cells(pt.x, pt.y, z_dec).unwrap();
        let rel_err = (cells_at_pt - 100.0).abs() / 100.0;
        assert!(
            rel_err < 1e-4,
            "expected 100 cells at ({}, {}), got {cells_at_pt}",
            pt.x,
            pt.y
        );
    }

    assert_eq!(
        compute_causal_cells(0.0, 0.7, z_dec)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        compute_iso_causal_cells_curve(2.5, 0.5, z_dec, 16)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );
}

#[test]
fn distance_curve_and_ab_comparison_handle_partial_redshift_domains_cleanly() {
    use uv_core::diagnostics::summarize_distance_comparison;
    use uv_core::models::custom::CustomEquationModel;

    let janus = CustomEquationModel::janus();
    let curve = compute_distance_curve(&janus, 10.0, 21).unwrap();
    assert!(curve.points.len() >= 2);
    let last_z = curve.points.last().unwrap().x;
    assert!(
        last_z > 5.7 && last_z <= 5.75,
        "expected curve to clip cleanly at Janus horizon (~5.747), got {last_z}"
    );
    assert!(
        curve
            .points
            .iter()
            .all(|pt| pt.y.is_finite() && pt.y >= 0.0)
    );

    let report = summarize_distance_comparison(
        "janus",
        "flrw_lcdm",
        3,
        [(100.0, 200.0), (f64::NAN, 8000.0), (200.0, 400.0)],
    );
    assert_eq!(report.object_count, 3);
    assert!((report.mean_relative_distance_diff.unwrap() - 0.5).abs() < 1e-12);
    assert!((report.max_relative_distance_diff.unwrap() - 0.5).abs() < 1e-12);
}

#[test]
fn correlation_2d_resolves_transverse_vs_line_of_sight_rsd_anisotropy() {
    use uv_core::diagnostics::compute_correlation_2d;

    let flrw = FlrwModel::new_planck18();
    let numerics = NumericsConfig::default_preset().unwrap();

    // Create a Finger-of-God radial filament (narrow in sky angles, stretched in redshift)
    // alongside a broader background so DD spikes strictly along rp_bin == 0 over multiple pi_bins.
    let mut objs = Vec::new();
    for i in 0..36 {
        objs.push(CatalogObject {
            id: None,
            ra_rad: 0.5 + (i as f64) * 0.0001,
            dec_rad: 0.2 + ((i % 3) as f64) * 0.0001,
            redshift: 0.90 + (i as f64) * 0.004,
            magnitude: None,
        });
    }
    for i in 0..36 {
        objs.push(CatalogObject {
            id: None,
            ra_rad: 0.4 + ((i % 6) as f64) * 0.04,
            dec_rad: 0.1 + ((i / 6) as f64) * 0.04,
            redshift: 0.85 + ((i * 7 % 36) as f64) * 0.008,
            magnitude: None,
        });
    }
    let refs: Vec<&CatalogObject> = objs.iter().collect();
    let report = compute_correlation_2d(
        &flrw,
        Some(&flrw),
        &refs,
        6,
        6,
        Some(300.0),
        Some(19),
        &numerics,
    )
    .unwrap();
    assert_eq!(report.bins_perp, 6);
    assert_eq!(report.bins_para, 6);
    assert_eq!(report.cells.len(), 36);
    assert!(report.max_abs_xi_a.unwrap() > 0.5);

    // Along r_perp ~ 0 (rp_bin == 0), line-of-sight clustering (pi_bin 0..2) exceeds outer transverse bin (rp_bin == 5).
    let fog_ridge: f64 = report
        .cells
        .iter()
        .filter(|c| c.rp_bin == 0 && c.pi_bin <= 2)
        .filter_map(|c| c.xi_a)
        .sum();
    let trans_outer: f64 = report
        .cells
        .iter()
        .filter(|c| c.rp_bin == 5 && c.pi_bin <= 2)
        .filter_map(|c| c.xi_a)
        .sum();
    assert!(
        fog_ridge > trans_outer,
        "expected FoG ridge ({fog_ridge}) > transverse ({trans_outer})"
    );

    assert_eq!(
        compute_correlation_2d(&flrw, None, &refs, 1, 6, None, None, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.diagnostics.invalid_samples"
    );
}

#[test]
fn volume_distortion_and_radial_v_vmax_match_analytical_expectations() {
    use uv_core::diagnostics::{compute_radial_homogeneity, compute_volume_distortion_curve};

    let mut flrw_a = FlrwModel::new_planck18();
    flrw_a.set_parameter("H0", 70.0).unwrap();
    let mut flrw_b = FlrwModel::new_planck18();
    flrw_b.set_parameter("H0", 35.0).unwrap();

    // Since V(z) ∝ H0^-3 with identical (Om0, Ode0, Or0, Ok0), dV_B/dz / dV_A/dz == (70/35)^3 == 8 identically.
    let distortion = compute_volume_distortion_curve(&flrw_a, &flrw_b, 3.0, 11).unwrap();
    assert_eq!(distortion.label, "diagnostic.curve.volume_distortion");
    assert_eq!(distortion.points.len(), 11);
    for pt in &distortion.points {
        assert!(
            (pt.y - 8.0).abs() < 1e-3,
            "expected ratio 8.0, got {}",
            pt.y
        );
    }

    // Homogeneous isotropic sample drawn from flrw_a gives <V/Vmax> ≈ 0.5, low KS D, low reduced chi2.
    let numerics = NumericsConfig::default_preset().unwrap();
    let iso = generate_isotropic_catalog(
        &flrw_a,
        IsotropicConeConfig {
            count: 2000,
            z_min: 0.05,
            z_max: 2.5,
            center_ra_rad: 0.0,
            center_dec_rad: 0.0,
            half_angle_rad: 0.8,
            seed: 314,
        },
    )
    .unwrap();
    let redshifts: Vec<f64> = iso.iter().map(|o| o.redshift).collect();
    // Compare against de Sitter (d_C = D_H * z -> V(z) ∝ z^3), whose high-z volume growth strongly departs from FLRW.
    use uv_core::models::custom::CustomEquationModel;
    let ds = CustomEquationModel::de_sitter();
    let hom = compute_radial_homogeneity(&flrw_a, Some(&ds), &redshifts, 10, &numerics).unwrap();
    assert_eq!(hom.total_count, 2000);
    assert_eq!(hom.valid_count_a, 2000);
    let mean_a = hom.v_vmax_mean_a.unwrap();
    let sig_a = hom.v_vmax_sigma_a.unwrap();
    assert!(
        (mean_a - 0.5).abs() < 4.0 * sig_a,
        "expected uniform <V/Vmax> near 0.5 ± {sig_a}, got {mean_a}"
    );
    assert!(hom.ks_stat_a.unwrap() < 0.05);
    assert!(hom.chi2_reduced_a.unwrap() < 3.0);
    assert!(
        (hom.v_vmax_mean_b.unwrap() - 0.5).abs() > 0.05,
        "expected de Sitter <V/Vmax> to depart from 0.5 on FLRW sample, got {:?}",
        hom.v_vmax_mean_b
    );
    let sum_frac: f64 = hom.bins.iter().filter_map(|b| b.observed_fraction_a).sum();
    assert!((sum_frac - 1.0).abs() < 1e-12);
}

#[test]
fn spacetime_curve_present_age_and_fast_angular_diameter_match_observables() {
    let flrw = FlrwModel::new_planck18();
    let tl = TiredLightModel::new();

    // Fast O(1) d_A from d_C agrees with full observables_at across closed/flat/open FLRW.
    let dc = flrw.comoving_distance_at(1.8).unwrap().unwrap();
    let da_fast = flrw
        .angular_diameter_distance_from_comoving(1.8, dc)
        .unwrap()
        .unwrap();
    let da_ref = flrw
        .observables_at(1.8)
        .unwrap()
        .angular_diameter_distance_mpc
        .unwrap();
    assert!((da_fast - da_ref).abs() < 1e-9);

    let t0_flrw = compute_present_age_gyr(&flrw).unwrap().unwrap();
    assert!(t0_flrw > 13.5 && t0_flrw < 14.1);
    assert!(compute_present_age_gyr(&tl).unwrap().is_none());

    let curve = compute_spacetime_curve(&flrw, 3.0, 10).unwrap();
    assert_eq!(curve.label, "diagnostic.curve.spacetime");
    assert_eq!(curve.points.len(), 10);
    assert!((curve.points[0].x).abs() < 1e-12);
    assert!((curve.points[0].y).abs() < 1e-12);
    assert!(curve.points[9].x > 5000.0 && curve.points[9].y > 10.0 && curve.points[9].y < t0_flrw);

    let err_tl = compute_spacetime_curve(&tl, 2.0, 5).unwrap_err();
    assert_eq!(err_tl.i18n_key(), "error.diagnostics.missing_lookback_time");
}
