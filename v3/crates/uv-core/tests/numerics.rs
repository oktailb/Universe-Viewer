//! Tests TDD pour `uv_core::numerics` (quadrature et générateur isotrope).
//!
//! Retirez `#[ignore = ...]` au fur et à mesure de votre implémentation.

use uv_core::catalog::CatalogObject;
use uv_core::geometry::{MetricSignature, Vec4};
use uv_core::model::{CosmologyModel, ModelError, Observables, ParameterSpec};
use uv_core::models::flrw::FlrwModel;
use uv_core::numerics::{
    IsotropicConeConfig, QuadratureConfig, generate_isotropic_catalog, integrate,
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

#[test]
#[ignore = "TDD: implémenter generate_isotropic_catalog"]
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
#[ignore = "TDD: implémenter FlrwModel et generate_isotropic_catalog"]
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
