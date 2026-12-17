//! Tests TDD pour `uv_core::numerics` (quadrature et générateur isotrope).
//!
//! Retirez `#[ignore = ...]` au fur et à mesure de votre implémentation.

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
#[ignore = "TDD: implémenter uv_core::numerics::integrate"]
fn integrate_polynomial_exact() {
    let res = integrate(|x| Ok(x * x), 0.0, 1.0, default_quad_config()).unwrap();
    assert!((res - 1.0 / 3.0).abs() < 1e-10, "attendu 1/3, obtenu {res}");
}

#[test]
#[ignore = "TDD: implémenter uv_core::numerics::integrate"]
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
#[ignore = "TDD: implémenter uv_core::numerics::generate_isotropic_catalog"]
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
