//! Tests TDD pour `uv_core::numerics` (quadrature et générateur isotrope).
//!
//! Retirez `#[ignore = ...]` au fur et à mesure de votre implémentation.

use uv_core::catalog::CatalogObject;
use uv_core::config::NumericsConfig;
use uv_core::geometry::{MetricSignature, Vec4};
use uv_core::model::{CosmologyModel, ModelError, Observables, ParameterSpec};
use uv_core::models::custom::CustomEquationModel;
use uv_core::models::flrw::FlrwModel;
use uv_core::models::tired_light::TiredLightModel;
use uv_core::numerics::{
    DistanceTable, IsotropicConeConfig, QuadratureConfig, SeededRng, generate_isotropic_catalog,
    integrate, tabulate_integral,
};

fn default_quad_config() -> QuadratureConfig {
    QuadratureConfig {
        abs_tol: 1e-11,
        rel_tol: 1e-10,
        max_depth: 16,
    }
}

#[test]
fn integrate_polynomial_exact() {
    let res = integrate(|x| Ok(x * x), 0.0, 1.0, default_quad_config()).unwrap();
    assert!((res - 1.0 / 3.0).abs() < 1e-10, "attendu 1/3, obtenu {res}");
}

#[test]
fn integrate_sine_and_exponential() {
    let sin_int = integrate(
        |x| Ok(x.sin()),
        0.0,
        std::f64::consts::PI,
        default_quad_config(),
    )
    .unwrap();
    assert!(
        (sin_int - 2.0).abs() < 1e-10,
        "∫₀^π sin(x)dx attendu 2, obtenu {sin_int}"
    );

    let exp_int = integrate(|x| Ok(x.exp()), 0.0, 1.0, default_quad_config()).unwrap();
    let expected = std::f64::consts::E - 1.0;
    assert!(
        (exp_int - expected).abs() < 1e-10,
        "∫₀¹ e^x dx attendu {expected}, obtenu {exp_int}"
    );
}

#[test]
fn integrate_reversed_bounds_negates_result() {
    let forward = integrate(|x| Ok(x.exp()), 0.0, 2.0, default_quad_config()).unwrap();
    let backward = integrate(|x| Ok(x.exp()), 2.0, 0.0, default_quad_config()).unwrap();
    assert!(
        (forward + backward).abs() < 1e-10,
        "attendu forward == -backward, obtenu {forward} vs {backward}"
    );
}

#[test]
fn integrate_rejects_non_finite_values() {
    let err = integrate(|_| Ok(f64::NAN), 0.0, 1.0, default_quad_config());
    assert!(err.is_err());
}

/// Modèle factice minimal (d(z) = 1000*z, V(z) = 4/3 π d³) pour tester `generate_isotropic_catalog`
/// indépendamment de `FlrwModel`.
struct MockEuclideanModel;

impl CosmologyModel for MockEuclideanModel {
    fn id(&self) -> &str {
        "mock_euclidean"
    }
    fn name(&self) -> &str {
        "Mock Euclidean"
    }
    fn description(&self) -> &str {
        "Modèle factice de test avec V(z) ∝ z³."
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
        let d = 1000.0 * z;
        let v = (4.0 / 3.0) * std::f64::consts::PI * d.powi(3);
        Ok(Observables {
            comoving_distance_mpc: Some(d),
            luminosity_distance_mpc: Some(d),
            angular_diameter_distance_mpc: Some(d),
            lookback_time_gyr: None,
            comoving_volume_mpc3: Some(v),
        })
    }
}

/// Conversion de référence `u64 -> [0, 1)` : 53 bits de poids fort × 2⁻⁵³.
fn reference_unit(raw: u64) -> f64 {
    (raw >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[test]
fn rng_same_seed_gives_same_sequence() {
    let mut a = SeededRng::new(42);
    let mut b = SeededRng::new(42);
    for _ in 0..1000 {
        assert_eq!(a.next_unit_f64(), b.next_unit_f64());
    }
}

#[test]
fn rng_different_seeds_give_different_sequences() {
    let mut a = SeededRng::new(1);
    let mut b = SeededRng::new(2);
    let differs = (0..16).any(|_| a.next_unit_f64() != b.next_unit_f64());
    assert!(differs, "deux graines différentes produisent la même suite");
}

#[test]
fn rng_state_advances_between_calls() {
    let mut rng = SeededRng::new(7);
    let first = rng.next_unit_f64();
    let second = rng.next_unit_f64();
    assert_ne!(
        first, second,
        "l'état ne semble pas avancer entre deux appels"
    );
}

#[test]
fn rng_values_are_in_half_open_unit_interval() {
    let mut rng = SeededRng::new(123);
    for i in 0..1_000_000 {
        let u = rng.next_unit_f64();
        assert!((0.0..1.0).contains(&u), "tirage n°{i} hors de [0, 1) : {u}");
    }
}

#[test]
fn rng_mean_is_close_to_one_half() {
    let mut rng = SeededRng::new(2026);
    let n = 1_000_000;
    let mean = (0..n).map(|_| rng.next_unit_f64()).sum::<f64>() / n as f64;
    // Écart-type de la moyenne ≈ 1/√(12n) ≈ 2.9e-4 : ±1e-3 ≈ 3.5σ.
    assert!((mean - 0.5).abs() < 1e-3, "moyenne = {mean}, attendu ≈ 0.5");
}

#[test]
fn rng_fills_all_deciles() {
    // Uniformité grossière : chaque décile doit recevoir ≈ 10 % des tirages.
    let mut rng = SeededRng::new(99);
    let n = 100_000;
    let mut bins = [0usize; 10];
    for _ in 0..n {
        let u = rng.next_unit_f64();
        bins[((u * 10.0) as usize).min(9)] += 1;
    }
    for (i, &count) in bins.iter().enumerate() {
        let frac = count as f64 / n as f64;
        assert!(
            (frac - 0.1).abs() < 0.01,
            "décile {i} : {frac:.4} (attendu ≈ 0.1000)"
        );
    }
}

#[test]
fn rng_seed_zero_is_not_degenerate() {
    let mut rng = SeededRng::new(0);
    let any_non_zero = (0..16).any(|_| rng.next_unit_f64() != 0.0);
    assert!(any_non_zero, "la graine 0 ne produit que des zéros");
}

#[test]
fn rng_matches_splitmix64_reference_for_seed_zero() {
    // Sorties u64 de référence de SplitMix64 (graine 0), converties en [0, 1).
    let expected = [
        reference_unit(0xE220_A839_7B1D_CDAF),
        reference_unit(0x6E78_9E6A_A1B9_65F4),
        reference_unit(0x06C4_5D18_8009_454F),
    ];
    let mut rng = SeededRng::new(0);
    for (i, &e) in expected.iter().enumerate() {
        let got = rng.next_unit_f64();
        assert_eq!(got, e, "tirage n°{i} : obtenu {got}, attendu {e}");
    }
}

#[test]
fn isotropic_cone_with_mock_model_respects_geometry_and_volume() {
    let model = MockEuclideanModel;
    let cfg = IsotropicConeConfig {
        count: 1000,
        z_min: 0.2,
        z_max: 2.0,
        center_ra_rad: 0.5,
        // Proche du pôle nord céleste pour vérifier l'absence de singularité 1/cos(dec)
        center_dec_rad: 1.5,
        half_angle_rad: 0.2,
        seed: 42,
    };

    let sample_a = generate_isotropic_catalog(&model, cfg).unwrap();
    let sample_b = generate_isotropic_catalog(&model, cfg).unwrap();

    assert_eq!(sample_a.len(), cfg.count);
    assert_eq!(sample_a[0].redshift, sample_b[0].redshift);
    assert_eq!(sample_a[0].ra_rad, sample_b[0].ra_rad);

    // Vecteur unitaire de l'axe du cône pour vérifier l'angle d'ouverture exact
    let axis = [
        cfg.center_dec_rad.cos() * cfg.center_ra_rad.cos(),
        cfg.center_dec_rad.cos() * cfg.center_ra_rad.sin(),
        cfg.center_dec_rad.sin(),
    ];
    let min_cos = cfg.half_angle_rad.cos() - 1e-10;

    let mut mean_z = 0.0;
    for obj in &sample_a {
        assert!(obj.redshift >= cfg.z_min && obj.redshift <= cfg.z_max);
        assert!(obj.ra_rad >= 0.0 && obj.ra_rad < std::f64::consts::TAU);
        assert!(obj.dec_rad.abs() <= std::f64::consts::FRAC_PI_2);

        let dir = [
            obj.dec_rad.cos() * obj.ra_rad.cos(),
            obj.dec_rad.cos() * obj.ra_rad.sin(),
            obj.dec_rad.sin(),
        ];
        let cos_angle = axis[0] * dir[0] + axis[1] * dir[1] + axis[2] * dir[2];
        assert!(
            cos_angle >= min_cos,
            "objet hors du cône : cos(angle)={cos_angle} < {min_cos}"
        );
        mean_z += obj.redshift;
    }
    mean_z /= cfg.count as f64;
    // Avec V(z) ∝ z³, la médiane/moyenne en z est tirée vers z_max (bien au-dessus du milieu 1.1)
    assert!(
        mean_z > 1.35,
        "la distribution ne semble pas pondérée par le volume V(z) ∝ z³ (mean_z={mean_z})"
    );
}

#[test]
fn isotropic_cone_stays_within_bounds_and_is_reproducible() {
    let model = FlrwModel::new_planck18();
    let cfg = IsotropicConeConfig {
        count: 500,
        z_min: 0.2,
        z_max: 2.5,
        center_ra_rad: 0.5,
        // Proche du pôle nord céleste pour vérifier l'absence de singularité 1/cos(dec)
        center_dec_rad: 1.5,
        half_angle_rad: 0.2,
        seed: 42,
    };

    let sample_a = generate_isotropic_catalog(&model, cfg).unwrap();
    let sample_b = generate_isotropic_catalog(&model, cfg).unwrap();

    assert_eq!(sample_a.len(), cfg.count);
    assert_eq!(sample_a[0].redshift, sample_b[0].redshift);
    for obj in &sample_a {
        assert!(obj.redshift >= cfg.z_min && obj.redshift <= cfg.z_max);
        assert!(obj.dec_rad.abs() <= std::f64::consts::FRAC_PI_2);
    }
}

#[test]
fn tabulate_integral_matches_direct_quadrature() {
    let cfg = default_quad_config();
    let samples = tabulate_integral(|x| Ok(1.0 / (1.0 + x)), 2.5, 0.2, 3.4, 32, cfg).unwrap();
    assert_eq!(samples.len(), 33);
    for (i, &actual) in samples.iter().enumerate() {
        let x = 0.2 + (3.4 - 0.2) * (i as f64 / 32.0);
        let expected = 2.5 * (1.0 + x).ln();
        assert!(
            (actual - expected).abs() < 1e-10,
            "step {i}: actual={actual}, expected={expected}"
        );
    }

    let flat_span = tabulate_integral(Ok, 3.0, 1.0, 1.0, 4, cfg).unwrap();
    assert_eq!(flat_span.len(), 5);
    assert!(flat_span.iter().all(|&v| (v - 1.5).abs() < 1e-12));

    assert_eq!(
        tabulate_integral(Ok, 1.0, 0.0, 1.0, 0, cfg)
            .unwrap_err()
            .i18n_key(),
        "error.numerical.invalid_table_steps"
    );
    assert_eq!(
        tabulate_integral(Ok, 1.0, 2.0, 1.0, 4, cfg)
            .unwrap_err()
            .i18n_key(),
        "error.model.invalid_domain"
    );
}

#[test]
fn distance_table_matches_flrw_and_custom_models_to_high_precision() {
    let mut curved_flrw = FlrwModel::new_planck18();
    curved_flrw.set_parameter("Om0", 0.40).unwrap();
    curved_flrw.set_parameter("Ode0", 0.85).unwrap();
    curved_flrw.set_parameter("w0", -0.85).unwrap();
    curved_flrw.set_parameter("wa", -0.4).unwrap();

    let models: Vec<Box<dyn CosmologyModel>> = vec![
        Box::new(FlrwModel::new_planck18()),
        Box::new(curved_flrw),
        Box::new(TiredLightModel::new()),
        Box::new(CustomEquationModel::milne()),
        Box::new(CustomEquationModel::einstein_de_sitter()),
    ];

    for model in &models {
        let table = DistanceTable::build(model.as_ref(), 0.0, 5.0).unwrap();
        assert_eq!(table.z_min(), 0.0);
        assert_eq!(table.z_max(), 5.0);
        assert_eq!(table.eval(0.0).unwrap(), 0.0);

        for &z in &[0.005, 0.05, 0.37, 1.234, 2.75, 4.91, 5.0] {
            let exact = model.comoving_distance_at(z).unwrap().unwrap();
            let interp = table.eval(z).unwrap();
            let rel_err = (interp - exact).abs() / exact.abs().max(1.0);
            assert!(
                rel_err < 1e-7,
                "{} at z={z}: interp={interp}, exact={exact}, rel_err={rel_err:.3e}",
                model.id()
            );
        }

        // embed_with_distance matches embed_object identically when given exact D_C.
        let obj = CatalogObject {
            id: None,
            ra_rad: 1.2,
            dec_rad: -0.4,
            redshift: 1.75,
            magnitude: None,
        };
        let d_exact = model.comoving_distance_at(obj.redshift).unwrap().unwrap();
        let p_direct = model.embed_object(&obj).unwrap();
        let p_with_d = model.embed_with_distance(&obj, d_exact).unwrap();
        assert!((p_direct.x - p_with_d.x).abs() < 1e-10);
        assert!((p_direct.y - p_with_d.y).abs() < 1e-10);
        assert!((p_direct.z - p_with_d.z).abs() < 1e-10);
        assert!((p_direct.t - p_with_d.t).abs() < 1e-10);
    }
}

#[test]
fn distance_table_handles_small_steps_degenerate_span_and_errors() {
    let flrw = FlrwModel::new_planck18();
    let mut numerics = NumericsConfig::default_preset().unwrap();

    // Degenerate single-redshift domain z_min == z_max.
    let single = DistanceTable::build_with_config(&flrw, 1.5, 1.5, &numerics).unwrap();
    let exact_15 = flrw.comoving_distance_at(1.5).unwrap().unwrap();
    assert!((single.eval(1.5).unwrap() - exact_15).abs() < 1e-12);
    assert_eq!(
        single.eval(1.6).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );
    assert_eq!(
        single.eval(f64::NAN).unwrap_err().i18n_key(),
        "error.model.out_of_range"
    );

    // Small step counts (1, 2, 3) exercise all slope stencil branches cleanly.
    for steps in [1usize, 2, 3] {
        numerics.distance_table_steps = steps;
        let tbl = DistanceTable::build_with_config(&flrw, 0.2, 2.0, &numerics).unwrap();
        let mid = tbl.eval(1.1).unwrap();
        assert!(mid.is_finite() && mid > 0.0);
        assert!(
            (tbl.eval(0.2).unwrap() - flrw.comoving_distance_at(0.2).unwrap().unwrap()).abs()
                < 1e-9
        );
        assert!(
            (tbl.eval(2.0).unwrap() - flrw.comoving_distance_at(2.0).unwrap().unwrap()).abs()
                < 1e-9
        );
    }

    assert_eq!(
        DistanceTable::build(&flrw, -0.1, 1.0)
            .unwrap_err()
            .i18n_key(),
        "error.model.invalid_domain"
    );
    assert_eq!(
        DistanceTable::build(&flrw, 2.0, 1.0)
            .unwrap_err()
            .i18n_key(),
        "error.model.invalid_domain"
    );
}

#[test]
fn isotropic_cone_with_rsd_applies_radial_doppler_without_changing_sky_angles() {
    use uv_core::numerics::generate_isotropic_catalog_with_rsd;

    let flrw = FlrwModel::new_planck18();
    let numerics = NumericsConfig::default_preset().unwrap();
    let cfg = IsotropicConeConfig {
        count: 150,
        z_min: 0.4,
        z_max: 2.0,
        center_ra_rad: 1.0,
        center_dec_rad: 0.2,
        half_angle_rad: 0.35,
        seed: 77,
    };
    let clean = generate_isotropic_catalog_with_rsd(&flrw, cfg, 0.0, &numerics).unwrap();
    let rsd = generate_isotropic_catalog_with_rsd(&flrw, cfg, 1500.0, &numerics).unwrap();
    assert_eq!(clean.len(), rsd.len());
    let mut shifted = 0usize;
    for (a, b) in clean.iter().zip(rsd.iter()) {
        assert!((a.ra_rad - b.ra_rad).abs() < 1e-12);
        assert!((a.dec_rad - b.dec_rad).abs() < 1e-12);
        assert!(b.redshift >= 0.0 && b.redshift.is_finite());
        if (a.redshift - b.redshift).abs() > 1e-6 {
            shifted += 1;
        }
    }
    assert!(shifted > 140);
    assert_eq!(
        generate_isotropic_catalog_with_rsd(&flrw, cfg, -10.0, &numerics)
            .unwrap_err()
            .i18n_key(),
        "error.model.out_of_range"
    );
}
