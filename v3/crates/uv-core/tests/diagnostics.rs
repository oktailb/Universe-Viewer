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
                parallax_mas: None,
                color_index: None,
            },
            CatalogObject {
                id: None,
                ra_rad: 0.1,
                dec_rad: 0.1,
                redshift: TEST_Z_1,
                magnitude: None,
                parallax_mas: None,
                color_index: None,
            },
            CatalogObject {
                id: None,
                ra_rad: 0.2,
                dec_rad: 0.2,
                redshift: TEST_Z_2,
                magnitude: None,
                parallax_mas: None,
                color_index: None,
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
        "error.diagnostics.invalid_external_randoms",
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
            parallax_mas: None,
            color_index: None,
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
    // Localized single-wedge clump exhibits much larger Jackknife sample variance than Poisson error.
    let jk_clump = clust_corr.bins[0].jackknife_sigma_a.unwrap();
    let pois_clump = clust_corr.bins[0].sigma_a.unwrap();
    assert!(
        jk_clump.is_finite() && jk_clump > pois_clump,
        "expected jackknife_sigma_a ({jk_clump}) > poisson sigma_a ({pois_clump}) for localized clump"
    );
    assert!(iso_corr.bins.iter().filter(|b| b.xi_a.is_some()).all(|b| {
        b.jackknife_sigma_a
            .is_some_and(|s| s.is_finite() && s >= 0.0)
    }));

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
    assert_eq!(single.total_count, 1);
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
            parallax_mas: None,
            color_index: None,
        });
    }
    for i in 0..36 {
        objs.push(CatalogObject {
            id: None,
            ra_rad: 0.4 + ((i % 6) as f64) * 0.04,
            dec_rad: 0.1 + ((i / 6) as f64) * 0.04,
            redshift: 0.85 + ((i * 7 % 36) as f64) * 0.008,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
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
    assert_eq!(
        compute_correlation_2d(&flrw, None, &refs, 6, 1, None, None, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.diagnostics.invalid_samples"
    );
    assert_eq!(
        compute_correlation_2d(&flrw, None, &refs, 6, 6, Some(0.0), None, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );
    let single_2d =
        compute_correlation_2d(&flrw, None, &refs[..1], 4, 5, None, None, &numerics).unwrap();
    assert_eq!(single_2d.total_count, 1);
    assert!(single_2d.cells.is_empty());

    // Asymmetric 2D grid + antipodal midpoint fallback + curved S^3 / H^3 geodesic scaling.
    let mut asym = objs[..12].to_vec();
    asym.push(CatalogObject {
        id: None,
        ra_rad: 0.5 + std::f64::consts::PI,
        dec_rad: -0.2,
        redshift: 0.90,
        magnitude: None,
        parallax_mas: None,
        color_index: None,
    });
    let asym_refs: Vec<&CatalogObject> = asym.iter().collect();
    let mut closed = FlrwModel::new_planck18();
    closed.set_parameter("Ok0", -0.35).unwrap();
    let rect = compute_correlation_2d(
        &closed,
        Some(&flrw),
        &asym_refs,
        4,
        7,
        None,
        Some(5),
        &numerics,
    )
    .unwrap();
    assert_eq!(rect.bins_perp, 4);
    assert_eq!(rect.bins_para, 7);
    assert_eq!(rect.cells.len(), 28);
    assert_eq!(rect.total_count, asym_refs.len());
    assert!(rect.r_perp_max_mpc > 0.0 && rect.r_para_max_mpc > 0.0);
    assert!(
        rect.cells
            .iter()
            .any(|c| c.dd_count > 0 && c.dr_count > 0 && c.rr_count > 0)
    );
    assert_eq!(rect.cells[4].rp_bin, 0);
    assert_eq!(rect.cells[4].pi_bin, 1);

    // Exact Landy-Szalay 2D verification & (r_perp, r_para) cutoff checks on a 5-object sample.
    let cluster5 = [
        CatalogObject {
            id: None,
            ra_rad: 0.2,
            dec_rad: 0.1,
            redshift: 0.50,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
        CatalogObject {
            id: None,
            ra_rad: 0.205,
            dec_rad: 0.1,
            redshift: 0.515,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
        CatalogObject {
            id: None,
            ra_rad: 0.21,
            dec_rad: 0.105,
            redshift: 0.53,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
        // Off-axis pair landing strictly in (rp_bin = 1, pi_bin = 2) on (3 x 5) grid with r_max=300.
        CatalogObject {
            id: None,
            ra_rad: 0.2,
            dec_rad: 0.1,
            redshift: 0.68,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
        CatalogObject {
            id: None,
            ra_rad: 0.26,
            dec_rad: 0.1,
            redshift: 0.73,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
    ];
    let c5_refs: Vec<&CatalogObject> = cluster5.iter().collect();
    let c5_rep = compute_correlation_2d(
        &flrw,
        None,
        &c5_refs,
        3,
        5,
        Some(300.0),
        Some(42),
        &numerics,
    )
    .unwrap();
    let dd_sum: usize = c5_rep.cells.iter().map(|c| c.dd_count).sum();
    assert_eq!(
        dd_sum, 4,
        "only the 3 local pairs in cluster5[0..3] plus (cluster5[3], cluster5[4]) lie inside 300 Mpc"
    );
    use uv_core::diagnostics::pair_perp_para;
    use uv_core::geometry::geodesic_distance_4d;
    let p3 = flrw.embed_object(&cluster5[3]).unwrap();
    let p4 = flrw.embed_object(&cluster5[4]).unwrap();
    let (rp34, pi34) = pair_perp_para(p3, p4, MetricSignature::Flat3D, None).unwrap();
    let exp_rp34 = ((rp34 / 300.0) * 3.0).floor() as usize;
    let exp_pi34 = ((pi34 / 300.0) * 5.0).floor() as usize;
    assert!(exp_rp34 >= 1 && exp_pi34 >= 1 && exp_rp34 != exp_pi34);
    assert_eq!(
        c5_rep.cells[exp_pi34 * 3 + exp_rp34].dd_count,
        1,
        "expected off-axis pair (cluster5[3], cluster5[4]) in cell ({exp_rp34}, {exp_pi34})"
    );
    assert!(
        c5_rep
            .cells
            .iter()
            .any(|c| c.dd_count > 0 && c.dr_count > 0 && c.rr_count > 0)
    );

    // Pure transverse pair exceeding r_perp_max while pi < r_para_max must yield dd_sum == 0.
    let trans_pair = [
        CatalogObject {
            id: None,
            ra_rad: 0.0,
            dec_rad: 0.0,
            redshift: 0.50,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
        CatalogObject {
            id: None,
            ra_rad: 0.25,
            dec_rad: 0.0,
            redshift: 0.50,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
    ];
    let tp_refs: Vec<&CatalogObject> = trans_pair.iter().collect();
    let tp_rep = compute_correlation_2d(
        &flrw,
        None,
        &tp_refs,
        3,
        5,
        Some(300.0),
        Some(42),
        &numerics,
    )
    .unwrap();
    assert_eq!(tp_rep.cells.iter().map(|c| c.dd_count).sum::<usize>(), 0);
    // Verify exact index mapping pi_bin * bins_perp + rp_bin and Landy-Szalay normalization factors.
    let nd = c5_rep.sampled_count as f64;
    let nr = c5_rep.random_count as f64;
    let norm_dd = 0.5 * nd * (nd - 1.0);
    let norm_dr = nd * nr;
    let norm_rr = 0.5 * nr * (nr - 1.0);
    for (idx, cell) in c5_rep.cells.iter().enumerate() {
        assert_eq!(idx, cell.pi_bin * 3 + cell.rp_bin);
        if cell.rr_count > 0 {
            let expected_xi = (cell.dd_count as f64 / norm_dd
                - 2.0 * cell.dr_count as f64 / norm_dr
                + cell.rr_count as f64 / norm_rr)
                / (cell.rr_count as f64 / norm_rr);
            assert!(
                (cell.xi_a.unwrap() - expected_xi).abs() < 1e-11,
                "Landy-Szalay mismatch at cell ({}, {})",
                cell.rp_bin,
                cell.pi_bin
            );
        } else {
            assert!(cell.xi_a.is_none());
        }
    }

    // Direct 3D analytical verification of pair_perp_para (flat, 3D diagonal, antipodal midpoint, curved).
    let a0 = Vec4 {
        x: 100.0,
        y: 0.0,
        z: 0.0,
        t: 0.0,
    };
    assert_eq!(
        pair_perp_para(a0, a0, MetricSignature::Flat3D, None).unwrap(),
        (0.0, 0.0)
    );
    let b_radial = Vec4 {
        x: 200.0,
        y: 0.0,
        z: 0.0,
        t: 0.0,
    };
    let (rp_r, pi_r) = pair_perp_para(a0, b_radial, MetricSignature::Flat3D, None).unwrap();
    assert!(rp_r.abs() < 1e-12 && (pi_r - 100.0).abs() < 1e-12);

    let a_d = Vec4 {
        x: 100.0,
        y: 20.0,
        z: 40.0,
        t: 0.0,
    };
    let b_d = Vec4 {
        x: 200.0,
        y: 100.0,
        z: 110.0,
        t: 0.0,
    };
    let m_norm = (150.0_f64 * 150.0 + 60.0 * 60.0 + 75.0 * 75.0).sqrt();
    let exp_pi_d = ((100.0 * 150.0 + 80.0 * 60.0 + 70.0 * 75.0) / m_norm).abs();
    let exp_rp_d = (100.0 * 100.0 + 80.0 * 80.0 + 70.0 * 70.0 - exp_pi_d * exp_pi_d).sqrt();
    let (rp_d, pi_d) = pair_perp_para(a_d, b_d, MetricSignature::Flat3D, None).unwrap();
    assert!((rp_d - exp_rp_d).abs() < 1e-11 && (pi_d - exp_pi_d).abs() < 1e-11);

    // Antipodal midpoint m = 0 (x, y, z) falls back to direction along `a`.
    let anti_a = Vec4 {
        x: 100.0,
        y: 50.0,
        z: 30.0,
        t: 0.0,
    };
    let anti_b = Vec4 {
        x: -100.0,
        y: -50.0,
        z: -30.0,
        t: 0.0,
    };
    let (rp_anti, pi_anti) = pair_perp_para(anti_a, anti_b, MetricSignature::Flat3D, None).unwrap();
    assert!(rp_anti.abs() < 1e-11);
    assert!((pi_anti - 2.0 * (10_000.0_f64 + 2_500.0 + 900.0).sqrt()).abs() < 1e-11);

    // Curved S^3 geodesic scaling factor d_geod / |s_3|.
    let r0_s3 = 4000.0;
    let c_a = Vec4 {
        x: 300.0,
        y: 100.0,
        z: 50.0,
        t: (r0_s3 * r0_s3 - 102_500.0_f64).sqrt(),
    };
    let c_b = Vec4 {
        x: 500.0,
        y: -200.0,
        z: 150.0,
        t: (r0_s3 * r0_s3 - 312_500.0_f64).sqrt(),
    };
    let d_s3 = geodesic_distance_4d(c_a, c_b, MetricSignature::Euclidean4D, Some(r0_s3)).unwrap();
    let (rp_c, pi_c) = pair_perp_para(c_a, c_b, MetricSignature::Euclidean4D, Some(r0_s3)).unwrap();
    assert!(((rp_c * rp_c + pi_c * pi_c).sqrt() - d_s3).abs() < 1e-10);

    // S^3 radial pair straddling the equator (chi_a + chi_b = pi => identical 3D x,y,z!):
    // exact tangent decomposition recovers pure line-of-sight separation (rp = 0, pi = d_geod).
    let chi_eq = 1.2_f64;
    let eq_a = Vec4 {
        x: r0_s3 * chi_eq.sin(),
        y: 0.0,
        z: 0.0,
        t: r0_s3 * chi_eq.cos(),
    };
    let eq_b = Vec4 {
        x: r0_s3 * (std::f64::consts::PI - chi_eq).sin(),
        y: 0.0,
        z: 0.0,
        t: r0_s3 * (std::f64::consts::PI - chi_eq).cos(),
    };
    let d_eq = geodesic_distance_4d(eq_a, eq_b, MetricSignature::Euclidean4D, Some(r0_s3)).unwrap();
    let (rp_eq, pi_eq) =
        pair_perp_para(eq_a, eq_b, MetricSignature::Euclidean4D, Some(r0_s3)).unwrap();
    assert!(
        rp_eq.abs() < 1e-9,
        "expected rp=0 across S^3 equator, got {rp_eq}"
    );
    assert!(
        (pi_eq - d_eq).abs() < 1e-9,
        "expected pi={d_eq}, got {pi_eq}"
    );

    // S^3 transverse geodesic pair orthogonal to radial LOS at midpoint M(chi_m = 0.8):
    // moving +/- delta along unit transverse direction +Y gives pi = 0, rp = 2 * r0 * delta.
    let chi_m = 0.8_f64;
    let delta = 0.35_f64;
    let m_pt = Vec4 {
        x: r0_s3 * chi_m.sin(),
        y: 0.0,
        z: 0.0,
        t: r0_s3 * chi_m.cos(),
    };
    let ortho_a = Vec4 {
        x: m_pt.x * delta.cos(),
        y: -r0_s3 * delta.sin(),
        z: 0.0,
        t: m_pt.t * delta.cos(),
    };
    let ortho_b = Vec4 {
        x: m_pt.x * delta.cos(),
        y: r0_s3 * delta.sin(),
        z: 0.0,
        t: m_pt.t * delta.cos(),
    };
    let (rp_ort, pi_ort) =
        pair_perp_para(ortho_a, ortho_b, MetricSignature::Euclidean4D, Some(r0_s3)).unwrap();
    assert!(
        pi_ort.abs() < 1e-10,
        "expected pi=0 for geodesic orthogonal to LOS, got {pi_ort}"
    );
    assert!((rp_ort - 2.0 * r0_s3 * delta).abs() < 1e-9);

    // S^3 antipodal (a + b = 0) and observer-symmetric (m_spatial = 0) pairs stay purely radial.
    let anti_s3 = Vec4 {
        x: -eq_a.x,
        y: 0.0,
        z: 0.0,
        t: -eq_a.t,
    };
    let d_as3 =
        geodesic_distance_4d(eq_a, anti_s3, MetricSignature::Euclidean4D, Some(r0_s3)).unwrap();
    let (rp_as3, pi_as3) =
        pair_perp_para(eq_a, anti_s3, MetricSignature::Euclidean4D, Some(r0_s3)).unwrap();
    assert!(rp_as3.abs() < 1e-9);
    assert!((pi_as3 - d_as3).abs() < 1e-12);
    assert!((pi_as3 - std::f64::consts::PI * r0_s3).abs() < 1e-3);

    let sym_s3_b = Vec4 {
        x: -eq_a.x,
        y: 0.0,
        z: 0.0,
        t: eq_a.t,
    };
    let (rp_ss3, pi_ss3) =
        pair_perp_para(eq_a, sym_s3_b, MetricSignature::Euclidean4D, Some(r0_s3)).unwrap();
    assert!(rp_ss3.abs() < 1e-9);
    assert!((pi_ss3 - 2.0 * r0_s3 * chi_eq).abs() < 1e-9);

    // H^3 (Minkowski31): purely radial, purely transverse, and general pair decomposition.
    let r0_h3 = 4500.0;
    let h_rad_a = Vec4 {
        x: r0_h3 * 0.6_f64.sinh(),
        y: 0.0,
        z: 0.0,
        t: r0_h3 * 0.6_f64.cosh(),
    };
    let h_rad_b = Vec4 {
        x: r0_h3 * 1.4_f64.sinh(),
        y: 0.0,
        z: 0.0,
        t: r0_h3 * 1.4_f64.cosh(),
    };
    let (rp_hr, pi_hr) =
        pair_perp_para(h_rad_a, h_rad_b, MetricSignature::Minkowski31, Some(r0_h3)).unwrap();
    assert!(rp_hr.abs() < 1e-9);
    assert!((pi_hr - r0_h3 * 0.8).abs() < 1e-9);

    let h_tr_a = Vec4 {
        x: r0_h3 * 1.2_f64.sinh(),
        y: 0.0,
        z: 0.0,
        t: r0_h3 * 1.2_f64.cosh(),
    };
    let h_tr_b = Vec4 {
        x: r0_h3 * 1.2_f64.sinh() * 0.4_f64.cos(),
        y: r0_h3 * 1.2_f64.sinh() * 0.4_f64.sin(),
        z: 0.0,
        t: r0_h3 * 1.2_f64.cosh(),
    };
    let d_htr =
        geodesic_distance_4d(h_tr_a, h_tr_b, MetricSignature::Minkowski31, Some(r0_h3)).unwrap();
    let (rp_htr, pi_htr) =
        pair_perp_para(h_tr_a, h_tr_b, MetricSignature::Minkowski31, Some(r0_h3)).unwrap();
    assert!(pi_htr.abs() < 1e-9);
    assert!((rp_htr - d_htr).abs() < 1e-9);

    let d_hgen =
        geodesic_distance_4d(h_rad_a, h_tr_b, MetricSignature::Minkowski31, Some(r0_h3)).unwrap();
    let (rp_hg, pi_hg) =
        pair_perp_para(h_rad_a, h_tr_b, MetricSignature::Minkowski31, Some(r0_h3)).unwrap();
    assert!(((rp_hg * rp_hg + pi_hg * pi_hg).sqrt() - d_hgen).abs() < 1e-9);
    assert!(rp_hg > 0.0 && pi_hg > 0.0);

    // Exact 3D+t off-axis non-Euclidean law-of-cosines checks on S^3 and H^3 (non-zero x, y, z, t).
    let u_a = [
        1.0 / 3.0_f64.sqrt(),
        1.0 / 3.0_f64.sqrt(),
        1.0 / 3.0_f64.sqrt(),
    ];
    let u_b = [
        2.0 / 14.0_f64.sqrt(),
        -1.0 / 14.0_f64.sqrt(),
        3.0 / 14.0_f64.sqrt(),
    ];
    let cos_psi = u_a[0] * u_b[0] + u_a[1] * u_b[1] + u_a[2] * u_b[2];

    let chi_a_s3 = 0.55_f64;
    let chi_b_s3 = 1.25_f64;
    let s3_p1 = Vec4 {
        x: r0_s3 * chi_a_s3.sin() * u_a[0],
        y: r0_s3 * chi_a_s3.sin() * u_a[1],
        z: r0_s3 * chi_a_s3.sin() * u_a[2],
        t: r0_s3 * chi_a_s3.cos(),
    };
    let s3_p2 = Vec4 {
        x: r0_s3 * chi_b_s3.sin() * u_b[0],
        y: r0_s3 * chi_b_s3.sin() * u_b[1],
        z: r0_s3 * chi_b_s3.sin() * u_b[2],
        t: r0_s3 * chi_b_s3.cos(),
    };
    let theta_s3 =
        (chi_a_s3.cos() * chi_b_s3.cos() + chi_a_s3.sin() * chi_b_s3.sin() * cos_psi).acos();
    let cos_chi_m_s3 = (chi_a_s3.cos() + chi_b_s3.cos()) / (2.0 * (0.5 * theta_s3).cos());
    let sin_chi_m_s3 = (1.0 - cos_chi_m_s3 * cos_chi_m_s3).sqrt();
    let cos_los_s3 =
        ((chi_b_s3.cos() - chi_a_s3.cos()) / (2.0 * sin_chi_m_s3 * (0.5 * theta_s3).sin())).abs();
    let d_s3_exact = r0_s3 * theta_s3;
    let exp_pi_s3 = d_s3_exact * cos_los_s3;
    let exp_rp_s3 = d_s3_exact * (1.0 - cos_los_s3 * cos_los_s3).sqrt();
    let (rp_s3_3d, pi_s3_3d) =
        pair_perp_para(s3_p1, s3_p2, MetricSignature::Euclidean4D, Some(r0_s3)).unwrap();
    assert!((rp_s3_3d - exp_rp_s3).abs() < 1e-9);
    assert!((pi_s3_3d - exp_pi_s3).abs() < 1e-9);

    let chi_a_h3 = 0.45_f64;
    let chi_b_h3 = 1.15_f64;
    let h3_p1 = Vec4 {
        x: r0_h3 * chi_a_h3.sinh() * u_a[0],
        y: r0_h3 * chi_a_h3.sinh() * u_a[1],
        z: r0_h3 * chi_a_h3.sinh() * u_a[2],
        t: r0_h3 * chi_a_h3.cosh(),
    };
    let h3_p2 = Vec4 {
        x: r0_h3 * chi_b_h3.sinh() * u_b[0],
        y: r0_h3 * chi_b_h3.sinh() * u_b[1],
        z: r0_h3 * chi_b_h3.sinh() * u_b[2],
        t: r0_h3 * chi_b_h3.cosh(),
    };
    let theta_h3 =
        (chi_a_h3.cosh() * chi_b_h3.cosh() - chi_a_h3.sinh() * chi_b_h3.sinh() * cos_psi).acosh();
    let cosh_chi_m_h3 = (chi_a_h3.cosh() + chi_b_h3.cosh()) / (2.0 * (0.5 * theta_h3).cosh());
    let sinh_chi_m_h3 = (cosh_chi_m_h3 * cosh_chi_m_h3 - 1.0).sqrt();
    let cos_los_h3 = ((chi_b_h3.cosh() - chi_a_h3.cosh())
        / (2.0 * sinh_chi_m_h3 * (0.5 * theta_h3).sinh()))
    .abs();
    let d_h3_exact = r0_h3 * theta_h3;
    let exp_pi_h3 = d_h3_exact * cos_los_h3;
    let exp_rp_h3 = d_h3_exact * (1.0 - cos_los_h3 * cos_los_h3).sqrt();
    let (rp_h3_3d, pi_h3_3d) =
        pair_perp_para(h3_p1, h3_p2, MetricSignature::Minkowski31, Some(r0_h3)).unwrap();
    assert!((rp_h3_3d - exp_rp_h3).abs() < 1e-9);
    assert!((pi_h3_3d - exp_pi_h3).abs() < 1e-9);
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
    assert!((hom.v_vmax_sigma_a.unwrap() - 1.0 / (12.0 * 2000.0_f64).sqrt()).abs() < 1e-12);

    // Direct small-sample path (len <= steps), uniform quantiles exact analytical match & edge checks.
    let small_z = [0.2, 0.4, 0.6, 0.8, 1.0, 1.2, 1.4, 1.6, 1.8, 2.0];
    let small_hom = compute_radial_homogeneity(&ds, None, &small_z, 5, &numerics).unwrap();
    assert_eq!(small_hom.valid_count_a, 10);
    assert_eq!(small_hom.bins.len(), 5);
    assert!(small_hom.chi2_reduced_a.unwrap() >= 0.0);
    assert!(small_hom.ks_stat_a.unwrap() > 0.0);

    // Exact uniform volume quantiles (u_k = k/9 for k=0..9) yield known <V/Vmax> = 0.5 and KS D = 0.1.
    let direct_vols: Vec<f64> = (0..10)
        .map(|k| flrw_a.comoving_volume_at(small_z[k]).unwrap().unwrap())
        .collect();
    let (v_min_d, v_max_d) = (direct_vols[0], direct_vols[9]);
    let exp_u: Vec<f64> = direct_vols
        .iter()
        .map(|&v| (v - v_min_d) / (v_max_d - v_min_d))
        .collect();
    let exp_mean = exp_u.iter().sum::<f64>() / 10.0;
    let direct_hom = compute_radial_homogeneity(&flrw_a, None, &small_z, 4, &numerics).unwrap();
    assert!((direct_hom.v_vmax_mean_a.unwrap() - exp_mean).abs() < 1e-12);
    // Exact KS D and reduced chi^2 checks against sorted analytical u_k.
    let mut exp_counts = [0usize; 4];
    for &u in &exp_u {
        let idx = ((u * 4.0).floor() as usize).min(3);
        exp_counts[idx] += 1;
    }
    let exp_ks = exp_u.iter().enumerate().fold(0.0_f64, |acc, (k, &u)| {
        acc.max(((k + 1) as f64 / 10.0 - u).abs())
            .max((u - (k as f64 / 10.0)).abs())
    });
    let exp_chi2 = exp_counts
        .iter()
        .map(|&c| (c as f64 - 2.5).powi(2) / 2.5)
        .sum::<f64>()
        / 3.0;
    assert!((direct_hom.ks_stat_a.unwrap() - exp_ks).abs() < 1e-12);
    assert!((direct_hom.chi2_reduced_a.unwrap() - exp_chi2).abs() < 1e-12);

    // Partial domain (Janus horizon z ~ 5.747) on both direct and tabulated (> 512 pts) paths,
    // plus degenerate (< 2 valid objects / zero volume span) checks.
    let mixed_z = [0.5, 1.5, 3.5, 8.0, 9.0];
    let janus = CustomEquationModel::janus();
    let partial_hom = compute_radial_homogeneity(&janus, None, &mixed_z, 4, &numerics).unwrap();
    assert_eq!(partial_hom.valid_count_a, 3);
    assert_eq!(partial_hom.total_count, 5);

    let tabulated_mixed: Vec<f64> = (0..600).map(|i| 0.2 + (i as f64) * 0.012).collect();
    let partial_tab =
        compute_radial_homogeneity(&janus, None, &tabulated_mixed, 5, &numerics).unwrap();
    assert_eq!(partial_tab.total_count, 600);
    assert!(partial_tab.valid_count_a > 400 && partial_tab.valid_count_a < 500);
    // Tabulated FLRW mean agrees with direct evaluation within 1e-3.
    let flrw_tab =
        compute_radial_homogeneity(&flrw_a, None, &tabulated_mixed, 5, &numerics).unwrap();
    let direct_600: Vec<f64> = tabulated_mixed
        .iter()
        .map(|&z| flrw_a.comoving_volume_at(z).unwrap().unwrap())
        .collect();
    let (v0_f, v1_f) = (direct_600[0], direct_600[599]);
    let exp_600_mean = direct_600
        .iter()
        .map(|&v| (v - v0_f) / (v1_f - v0_f))
        .sum::<f64>()
        / 600.0;
    assert!((flrw_tab.v_vmax_mean_a.unwrap() - exp_600_mean).abs() < 1e-3);

    let single_hom = compute_radial_homogeneity(&flrw_a, None, &[0.5], 4, &numerics).unwrap();
    assert_eq!(single_hom.total_count, 1);
    assert!(single_hom.v_vmax_mean_a.is_none());
    let flat_same = compute_radial_homogeneity(&flrw_a, None, &[0.5, 0.5], 4, &numerics).unwrap();
    assert!(flat_same.v_vmax_mean_a.is_none());
    assert!(compute_volume_distortion_curve(&flrw_a, &flrw_b, 3.0, 1).is_err());
    assert!(compute_volume_distortion_curve(&flrw_a, &flrw_b, -0.5, 11).is_err());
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

#[test]
fn correlation_respects_compact_torus_and_poincare_quotient_geodesics() {
    use uv_core::diagnostics::{
        compute_correlation_2d_with_topology, compute_correlation_xi_with_topology,
    };
    use uv_core::geometry::{CompactTopologyConfig, binary_icosahedral_group};

    let numerics = NumericsConfig::default_preset().unwrap();
    let flrw = FlrwModel::new_planck18();

    // Two antipodal objects along +X/-X separated by 2 * d_C ≈ 980 Mpc in R^3,
    // which wrap to just 20 Mpc across the periodic boundary of a 1000 Mpc flat 3-torus.
    // Find redshift whose comoving distance is ≈ 490 Mpc.
    let mut z_490 = 0.11_f64;
    for _ in 0..30 {
        let d = flrw.comoving_distance_at(z_490).unwrap().unwrap();
        z_490 *= 490.0 / d;
    }
    let torus_pair = [
        CatalogObject {
            id: Some("p_pos".into()),
            ra_rad: 0.0,
            dec_rad: 0.0,
            redshift: z_490,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
        CatalogObject {
            id: Some("p_neg".into()),
            ra_rad: std::f64::consts::PI,
            dec_rad: 0.0,
            redshift: z_490,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
    ];
    let refs: Vec<&CatalogObject> = torus_pair.iter().collect();
    let torus = CompactTopologyConfig::FlatTorus3 {
        lx_mpc: 1000.0,
        ly_mpc: 1000.0,
        lz_mpc: 1000.0,
    };

    let xi_none = compute_correlation_xi_with_topology(
        &flrw,
        None,
        &refs,
        5,
        Some(100.0),
        Some(11),
        &numerics,
        CompactTopologyConfig::None,
        CompactTopologyConfig::None,
    )
    .unwrap();
    assert_eq!(xi_none.bins.iter().map(|b| b.dd_count).sum::<usize>(), 0);

    let xi_torus = compute_correlation_xi_with_topology(
        &flrw,
        None,
        &refs,
        5,
        Some(100.0),
        Some(11),
        &numerics,
        torus,
        torus,
    )
    .unwrap();
    assert_eq!(
        xi_torus.bins.iter().map(|b| b.dd_count).sum::<usize>(),
        1,
        "wrapped boundary pair at 20 Mpc must be counted inside [0, 100] Mpc under T^3"
    );
    assert_eq!(xi_torus.bins[1].dd_count, 1);

    let c2d_torus = compute_correlation_2d_with_topology(
        &flrw,
        None,
        &refs,
        5,
        5,
        Some(100.0),
        Some(11),
        &numerics,
        torus,
        torus,
    )
    .unwrap();
    assert_eq!(c2d_torus.cells.iter().map(|c| c.dd_count).sum::<usize>(), 1);

    // Poincaré dodecahedron on closed S^3 FLRW: two objects related by an I* holonomy
    // lie > 2000 Mpc apart in S^3 universal cover, yet at ~0 Mpc in S^3/I*.
    let mut closed = FlrwModel::new_planck18();
    closed.set_parameter("H0", 70.0).unwrap();
    closed.set_parameter("Om0", 1.5).unwrap();
    closed.set_parameter("Ode0", 0.5).unwrap();
    assert_eq!(closed.metric_signature(), MetricSignature::Euclidean4D);
    let r0 = closed.curvature_radius().unwrap();

    // Poincare requires closed S^3; flat model must reject it.
    let err = compute_correlation_xi_with_topology(
        &flrw,
        None,
        &refs,
        4,
        Some(100.0),
        Some(1),
        &numerics,
        CompactTopologyConfig::PoincareDodecahedron,
        CompactTopologyConfig::None,
    )
    .unwrap_err();
    assert_eq!(err.i18n_key(), "error.geometry.poincare_requires_closed");

    // Pick a point near an adjacent cell face by composing a small offset with an adjacent I* holonomy.
    let g_adj = binary_icosahedral_group()
        .into_iter()
        .find(|q| q.w > 0.8 && q.w < 0.999)
        .unwrap();
    // Convert (g_adj) back into (ra, dec, chi) so we find an observed object at that S^3 image.
    let chi_ghost = (g_adj.w.clamp(-1.0, 1.0)).acos();
    let v_norm = (g_adj.x * g_adj.x + g_adj.y * g_adj.y + g_adj.z * g_adj.z).sqrt();
    let dec_g = (g_adj.z / v_norm).clamp(-1.0, 1.0).asin();
    let ra_g = g_adj.y.atan2(g_adj.x).rem_euclid(std::f64::consts::TAU);
    let target_dc = r0 * chi_ghost;
    let mut z_g = 0.7_f64;
    for _ in 0..35 {
        let d = closed.comoving_distance_at(z_g).unwrap().unwrap();
        z_g *= target_dc / d;
    }

    let poincare_pair = [
        CatalogObject {
            id: Some("origin_neighbor".into()),
            ra_rad: ra_g,
            dec_rad: dec_g,
            redshift: 0.001,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
        CatalogObject {
            id: Some("ghost_face".into()),
            ra_rad: ra_g,
            dec_rad: dec_g,
            redshift: z_g,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
    ];
    let p_refs: Vec<&CatalogObject> = poincare_pair.iter().collect();
    let xi_s3_none = compute_correlation_xi_with_topology(
        &closed,
        None,
        &p_refs,
        4,
        Some(100.0),
        Some(5),
        &numerics,
        CompactTopologyConfig::None,
        CompactTopologyConfig::None,
    )
    .unwrap();
    assert_eq!(xi_s3_none.bins.iter().map(|b| b.dd_count).sum::<usize>(), 0);

    let xi_s3_poincare = compute_correlation_xi_with_topology(
        &closed,
        None,
        &p_refs,
        4,
        Some(100.0),
        Some(5),
        &numerics,
        CompactTopologyConfig::PoincareDodecahedron,
        CompactTopologyConfig::None,
    )
    .unwrap();
    assert_eq!(
        xi_s3_poincare
            .bins
            .iter()
            .map(|b| b.dd_count)
            .sum::<usize>(),
        1,
        "I* holonomy ghost image must fold within [0, 100] Mpc in S^3/I*"
    );
}

#[test]
fn correlation_radial_pruning_scales_beyond_600_and_matches_unpruned_exact_counts() {
    use uv_core::diagnostics::compute_correlation_2d;

    let numerics = NumericsConfig::default_preset().unwrap();
    let flrw = FlrwModel::new_planck18();
    let large_iso = generate_isotropic_catalog(
        &flrw,
        IsotropicConeConfig {
            count: 1000,
            z_min: 0.1,
            z_max: 2.5,
            center_ra_rad: 0.3,
            center_dec_rad: -0.2,
            half_angle_rad: 0.5,
            seed: 99,
        },
    )
    .unwrap();
    let refs: Vec<&CatalogObject> = large_iso.iter().collect();

    let rep_1d =
        compute_correlation_xi(&flrw, None, &refs, 4, Some(2500.0), Some(99), &numerics).unwrap();
    assert_eq!(rep_1d.total_count, 1000);
    assert_eq!(rep_1d.sampled_count, 1000);
    assert_eq!(rep_1d.random_count, 1200);
    let mean_xi = rep_1d.mean_xi_a.unwrap();
    assert!(
        mean_xi.abs() < 0.15,
        "expected isotropic 1000-obj cone mean xi near 0, got {mean_xi}"
    );

    let rep_2d =
        compute_correlation_2d(&flrw, None, &refs, 6, 6, Some(2500.0), Some(99), &numerics)
            .unwrap();
    assert_eq!(rep_2d.sampled_count, 1000);
    assert!(
        rep_2d
            .cells
            .iter()
            .any(|c| c.dd_count > 0 && c.xi_a.is_some())
    );

    // Exact parity between radial-shell pruning and brute-force geodesic pair counting in R^3, S^3, H^3.
    let sub_refs = &refs[..220];
    let mut closed = FlrwModel::new_planck18();
    closed.set_parameter("Ok0", -0.35).unwrap();
    let mut open = FlrwModel::new_planck18();
    open.set_parameter("Ok0", 0.35).unwrap();
    let models: [&dyn CosmologyModel; 3] = [&flrw, &closed, &open];
    let r_max_check = 2200.0_f64;
    let bins_check = 8usize;
    for model in models {
        let rep = compute_correlation_xi(
            model,
            None,
            sub_refs,
            bins_check,
            Some(r_max_check),
            Some(7),
            &numerics,
        )
        .unwrap();
        let pts: Vec<Vec4> = sub_refs
            .iter()
            .map(|o| model.embed_object(o).unwrap())
            .collect();
        let mut expected_dd = vec![0usize; bins_check];
        for i in 0..pts.len() {
            for j in (i + 1)..pts.len() {
                let d = model.geodesic_distance(pts[i], pts[j]).unwrap();
                if d <= r_max_check {
                    let idx = ((d / r_max_check) * bins_check as f64)
                        .floor()
                        .clamp(0.0, (bins_check - 1) as f64) as usize;
                    expected_dd[idx] += 1;
                }
            }
        }
        let actual_dd: Vec<usize> = rep.bins.iter().map(|b| b.dd_count).collect();
        assert_eq!(
            actual_dd,
            expected_dd,
            "pruned DD must match brute-force for {}",
            model.id()
        );
    }
}

#[test]
fn schmidt_v_vmax_flux_limit_recovers_uniform_mean_and_filters_faint_objects() {
    use uv_core::diagnostics::{SchmidtFluxConfig, compute_schmidt_v_vmax};
    use uv_core::models::custom::CustomEquationModel;

    let numerics = NumericsConfig::default_preset().unwrap();
    let flrw = FlrwModel::new_planck18();
    let ds = CustomEquationModel::de_sitter();

    // Generate uniform comoving volume sample in [0.05, 1.5] and assign standard-candle magnitudes
    // M_ref such that objects up to z = 1.0 are brighter than m_lim = 20.0.
    let z_lim_ref = 1.0_f64;
    let dl_ref = flrw
        .observables_at(z_lim_ref)
        .unwrap()
        .luminosity_distance_mpc
        .unwrap();
    let m_lim = 20.0_f64;
    let alpha = -0.5_f64;
    let k_corr = |z: f64| -2.5 * (1.0 + alpha) * (1.0 + z).log10();
    let m_zero = m_lim - 5.0 * dl_ref.log10() - k_corr(z_lim_ref);

    let cone = generate_isotropic_catalog(
        &flrw,
        IsotropicConeConfig {
            count: 900,
            z_min: 0.05,
            z_max: 1.5,
            center_ra_rad: 0.0,
            center_dec_rad: 0.0,
            half_angle_rad: 0.6,
            seed: 2026,
        },
    )
    .unwrap();

    let objects: Vec<CatalogObject> = cone
        .into_iter()
        .map(|mut o| {
            let dl = flrw
                .observables_at(o.redshift)
                .unwrap()
                .luminosity_distance_mpc
                .unwrap();
            o.magnitude = Some(m_zero + 5.0 * dl.log10() + k_corr(o.redshift));
            o
        })
        .collect();
    let refs: Vec<&CatalogObject> = objects.iter().collect();

    // Flux = None delegates cleanly to geometric volume-complete mode.
    let geom = compute_schmidt_v_vmax(&flrw, None, &refs, 10, None, &numerics).unwrap();
    assert!(!geom.flux_limited);
    assert_eq!(geom.valid_count_a, 900);

    // Flux = Some(cfg) excludes z > 1.0 (m > m_lim) and recovers <V/Vmax> ≈ 0.50 on surviving objects.
    let cfg = SchmidtFluxConfig {
        apparent_mag_limit: m_lim,
        k_corr_alpha: alpha,
    };
    let schmidt =
        compute_schmidt_v_vmax(&flrw, Some(&ds), &refs, 10, Some(cfg), &numerics).unwrap();
    assert!(schmidt.flux_limited);
    assert_eq!(schmidt.total_count, 900);
    assert!(schmidt.valid_count_a > 200 && schmidt.valid_count_a < 700);
    let mean_a = schmidt.v_vmax_mean_a.unwrap();
    let sig_a = schmidt.v_vmax_sigma_a.unwrap();
    assert!(
        (mean_a - 0.5).abs() < 4.0 * sig_a,
        "expected Schmidt <V/Vmax> ≈ 0.5 ± {sig_a}, got {mean_a}"
    );
    assert!(schmidt.v_vmax_mean_b.is_some());

    // Invalid Schmidt config is rejected with i18n key.
    let bad_cfg = SchmidtFluxConfig {
        apparent_mag_limit: f64::NAN,
        k_corr_alpha: -0.5,
    };
    assert_eq!(
        compute_schmidt_v_vmax(&flrw, None, &refs, 5, Some(bad_cfg), &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );
}

#[test]
fn empirical_smoothed_nz_cancels_selection_shell_bias_in_1d_and_2d() {
    use uv_core::diagnostics::{
        CorrelationOptions, RadialSelectionMode, compute_correlation_2d_with_options,
        compute_correlation_xi_with_options,
    };
    use uv_core::models::custom::CustomEquationModel;
    use uv_core::numerics::SeededRng;

    let flrw = FlrwModel::new_planck18();
    let ds = CustomEquationModel::de_sitter();
    let numerics = NumericsConfig::default_preset().unwrap();

    // Synthesize an unclustered catalog concentrated inside a strong redshift selection shell
    // around z ≈ 0.32 (simulating a flux-limited/colour-selected survey n(z) envelope),
    // inside a wide sky cone where dV_C/dz rises monotonically up to z = 1.0.
    let mut rng = SeededRng::new(918273);
    let count = 480usize;
    let mut objects = Vec::with_capacity(count);
    for _ in 0..count {
        // Sum of 6 uniforms -> smooth bell distribution centered at z = 0.32, width ~0.08.
        let s: f64 = (0..6).map(|_| rng.next_unit_f64()).sum::<f64>() - 3.0;
        let z = (0.32 + 0.09 * s).clamp(0.05, 0.95);
        // Uniform inside a spherical cap of half-angle 0.5 rad around (RA=0, Dec=0).
        let cos_min = 0.5_f64.cos();
        let cos_th = cos_min + rng.next_unit_f64() * (1.0 - cos_min);
        let th = cos_th.clamp(-1.0, 1.0).acos();
        let phi = 2.0 * std::f64::consts::PI * rng.next_unit_f64();
        let dec_rad = (th.sin() * phi.cos()).asin();
        let ra_rad = (th.sin() * phi.sin()).atan2(cos_th);
        objects.push(CatalogObject {
            id: None,
            ra_rad,
            dec_rad,
            redshift: z,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        });
    }
    let refs: Vec<&CatalogObject> = objects.iter().collect();

    let vol_1d = compute_correlation_xi_with_options(
        &flrw,
        Some(&ds),
        &refs,
        12,
        Some(1400.0),
        Some(42),
        &numerics,
        CorrelationOptions::default(),
    )
    .unwrap();
    let nz_1d = compute_correlation_xi_with_options(
        &flrw,
        Some(&ds),
        &refs,
        12,
        Some(1400.0),
        Some(42),
        &numerics,
        CorrelationOptions {
            radial_selection: RadialSelectionMode::EmpiricalSmoothedNz,
            ..CorrelationOptions::default()
        },
    )
    .unwrap();

    assert_eq!(
        vol_1d.radial_selection,
        RadialSelectionMode::IsotropicVolume
    );
    assert_eq!(
        nz_1d.radial_selection,
        RadialSelectionMode::EmpiricalSmoothedNz
    );

    let max_abs_vol = vol_1d
        .bins
        .iter()
        .filter_map(|b| b.xi_a.map(f64::abs))
        .fold(0.0_f64, f64::max);
    let mean_abs_nz = nz_1d
        .bins
        .iter()
        .filter_map(|b| b.xi_a.map(f64::abs))
        .sum::<f64>()
        / nz_1d
            .bins
            .iter()
            .filter(|b| b.xi_a.is_some())
            .count()
            .max(1) as f64;

    assert!(
        max_abs_vol > 0.35,
        "expected strong spurious excess when comparing shell n(z) to dV_C, got max|xi|={max_abs_vol}"
    );
    assert!(
        mean_abs_nz < 0.08 && nz_1d.mean_xi_a.unwrap().abs() < 0.05,
        "expected EmpiricalSmoothedNz to recover near-zero mean xi on unclustered shell, got mean={:?}, mean|xi|={mean_abs_nz}",
        nz_1d.mean_xi_a
    );
    assert!(nz_1d.bins.iter().any(|b| b.xi_b.is_some()));

    let nz_2d = compute_correlation_2d_with_options(
        &flrw,
        Some(&ds),
        &refs,
        8,
        8,
        Some(1000.0),
        Some(42),
        &numerics,
        CorrelationOptions {
            radial_selection: RadialSelectionMode::EmpiricalSmoothedNz,
            ..CorrelationOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        nz_2d.radial_selection,
        RadialSelectionMode::EmpiricalSmoothedNz
    );
    let populated_2d: Vec<f64> = nz_2d.cells.iter().filter_map(|c| c.xi_a).collect();
    assert!(!populated_2d.is_empty());
    let mean_2d = populated_2d.iter().sum::<f64>() / populated_2d.len() as f64;
    assert!(
        mean_2d.abs() < 0.12,
        "expected near-zero 2D mean xi under EmpiricalSmoothedNz, got {mean_2d}"
    );
    assert!(nz_2d.cells.iter().any(|c| c.xi_b.is_some()));
}

#[test]
fn external_random_catalog_removes_angular_mask_bias_and_validates_inputs() {
    use uv_core::diagnostics::{
        CorrelationOptions, RadialSelectionMode, compute_correlation_2d_with_options,
        compute_correlation_xi_with_options,
    };
    use uv_core::numerics::SeededRng;

    let flrw = FlrwModel::new_planck18();
    let numerics = NumericsConfig::default_preset().unwrap();

    // Synthesize an unclustered catalog on two separated declination stripes (mask with wide empty gap):
    // Dec ∈ [-0.32, -0.22] ∪ [0.22, 0.32], RA ∈ [-0.35, 0.35].
    let sample_stripe_mask = |n: usize, seed: u64| -> Vec<CatalogObject> {
        let mut rng = SeededRng::new(seed);
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let stripe_min = if i % 2 == 0 { -0.32_f64 } else { 0.22_f64 };
            let stripe_max = stripe_min + 0.10;
            let s_min = stripe_min.sin();
            let s_max = stripe_max.sin();
            let dec_rad = (s_min + rng.next_unit_f64() * (s_max - s_min)).asin();
            let ra_rad = -0.35 + rng.next_unit_f64() * 0.70;
            // Uniform in V_C ∝ D_C^3 over z ∈ [0.1, 0.45] (approximately z^3 volume weighting).
            let u = rng.next_unit_f64();
            let z = (0.1_f64.powi(3) + u * (0.45_f64.powi(3) - 0.1_f64.powi(3))).cbrt();
            out.push(CatalogObject {
                id: None,
                ra_rad,
                dec_rad,
                redshift: z,
                magnitude: None,
                parallax_mas: None,
                color_index: None,
            });
        }
        out
    };

    let data = sample_stripe_mask(420, 1001);
    let ext_randoms = sample_stripe_mask(720, 2002);
    let data_refs: Vec<&CatalogObject> = data.iter().collect();

    let cone_only = compute_correlation_xi_with_options(
        &flrw,
        None,
        &data_refs,
        8,
        Some(400.0),
        Some(55),
        &numerics,
        CorrelationOptions::default(),
    )
    .unwrap();

    let with_mask = compute_correlation_xi_with_options(
        &flrw,
        None,
        &data_refs,
        8,
        Some(400.0),
        Some(55),
        &numerics,
        CorrelationOptions {
            external_randoms: Some(&ext_randoms),
            ..CorrelationOptions::default()
        },
    )
    .unwrap();

    assert_eq!(
        with_mask.radial_selection,
        RadialSelectionMode::ExternalCatalog
    );
    assert_eq!(with_mask.random_count, ext_randoms.len());

    let bias_cone = cone_only.mean_xi_a.unwrap().abs();
    let bias_mask = with_mask.mean_xi_a.unwrap().abs();
    assert!(
        bias_cone > 0.45,
        "expected strong spurious excess on unmasked bounding cone over stripe mask, got {bias_cone}"
    );
    assert!(
        bias_mask < 0.08 && bias_mask < bias_cone * 0.25,
        "expected external masked R to cancel stripe mask bias: cone={bias_cone}, ext={bias_mask}"
    );

    let with_mask_2d = compute_correlation_2d_with_options(
        &flrw,
        None,
        &data_refs,
        6,
        6,
        Some(400.0),
        Some(55),
        &numerics,
        CorrelationOptions {
            external_randoms: Some(&ext_randoms),
            ..CorrelationOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        with_mask_2d.radial_selection,
        RadialSelectionMode::ExternalCatalog
    );
    assert_eq!(with_mask_2d.random_count, ext_randoms.len());

    // Invalid or too-small external random catalogs return a clear i18n error key.
    let err_empty = compute_correlation_xi_with_options(
        &flrw,
        None,
        &data_refs,
        6,
        Some(400.0),
        None,
        &numerics,
        CorrelationOptions {
            external_randoms: Some(&data[..1]),
            ..CorrelationOptions::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        err_empty.i18n_key(),
        "error.diagnostics.invalid_external_randoms"
    );

    let err_missing = compute_correlation_2d_with_options(
        &flrw,
        None,
        &data_refs,
        4,
        4,
        Some(400.0),
        None,
        &numerics,
        CorrelationOptions {
            radial_selection: RadialSelectionMode::ExternalCatalog,
            ..CorrelationOptions::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        err_missing.i18n_key(),
        "error.diagnostics.invalid_external_randoms"
    );
}
