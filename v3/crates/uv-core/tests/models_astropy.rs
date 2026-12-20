//! Validation numérique TDD des modèles cosmologiques contre `astropy.cosmology`.
//!
//! Les valeurs de référence sont générées par `v3/validation/validate_astropy.py`
//! dans `tests/fixtures/astropy_reference.json`.
//! Retirez `#[ignore = ...]` au fur et à mesure de votre implémentation.

use std::path::PathBuf;

use serde::Deserialize;
use uv_core::model::CosmologyModel;
use uv_core::models::flrw::FlrwModel;
use uv_core::models::tired_light::TiredLightModel;

const ASTROPY_REL_TOL: f64 = 1e-8;
const ANALYTIC_REL_TOL: f64 = 1e-12;
const REL_ERR_DENOM_FLOOR: f64 = 1e-12;
const TIRED_LIGHT_Z_LOW: f64 = 0.5;
const TIRED_LIGHT_Z_HIGH: f64 = 2.0;

#[derive(Debug, Deserialize)]
struct AstropyFixtureFile {
    astropy_version: String,
    cases: Vec<CosmologyCase>,
}

#[derive(Debug, Deserialize)]
struct CosmologyCase {
    name: String,
    #[serde(rename = "H0")]
    h0: f64,
    #[serde(rename = "Om0")]
    om0: f64,
    #[serde(rename = "Ode0")]
    ode0: f64,
    #[serde(rename = "Or0")]
    or0: f64,
    w0: f64,
    wa: f64,
    points: Vec<ReferencePoint>,
}

#[derive(Debug, Deserialize)]
struct ReferencePoint {
    z: f64,
    comoving_distance_mpc: f64,
    luminosity_distance_mpc: f64,
    angular_diameter_distance_mpc: f64,
    lookback_time_gyr: f64,
    comoving_volume_mpc3: f64,
}

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/astropy_reference.json")
}

fn assert_rel_close(label: &str, actual: f64, expected: f64, rel_tol: f64) {
    let denom = expected.abs().max(REL_ERR_DENOM_FLOOR);
    let rel_err = (actual - expected).abs() / denom;
    assert!(
        rel_err <= rel_tol,
        "{label}: attendu {expected:.12}, obtenu {actual:.12} (erreur relative {rel_err:.3e} > {rel_tol:.1e})"
    );
}

#[test]
fn flrw_matches_astropy_reference_within_1e_8() {
    let raw = std::fs::read_to_string(fixture_path()).expect(
        "Fixture Astropy absente : lancez `v3/validation/validate_astropy.py` (ou `./scripts/uv.ps1 astropy`).",
    );
    let fixture: AstropyFixtureFile = serde_json::from_str(&raw).unwrap();
    assert!(!fixture.astropy_version.is_empty());

    for case in &fixture.cases {
        let mut model = FlrwModel::new_planck18();
        model.set_parameter("H0", case.h0).unwrap();
        model.set_parameter("Om0", case.om0).unwrap();
        model.set_parameter("Ode0", case.ode0).unwrap();
        model.set_parameter("Or0", case.or0).unwrap();
        model.set_parameter("w0", case.w0).unwrap();
        model.set_parameter("wa", case.wa).unwrap();

        for pt in &case.points {
            let obs = model.observables_at(pt.z).unwrap();
            assert_rel_close(
                &format!("{} d_C(z={})", case.name, pt.z),
                obs.comoving_distance_mpc.unwrap(),
                pt.comoving_distance_mpc,
                ASTROPY_REL_TOL,
            );
            assert_rel_close(
                &format!("{} d_L(z={})", case.name, pt.z),
                obs.luminosity_distance_mpc.unwrap(),
                pt.luminosity_distance_mpc,
                ASTROPY_REL_TOL,
            );
            assert_rel_close(
                &format!("{} d_A(z={})", case.name, pt.z),
                obs.angular_diameter_distance_mpc.unwrap(),
                pt.angular_diameter_distance_mpc,
                ASTROPY_REL_TOL,
            );
            assert_rel_close(
                &format!("{} t_L(z={})", case.name, pt.z),
                obs.lookback_time_gyr.unwrap(),
                pt.lookback_time_gyr,
                ASTROPY_REL_TOL,
            );
            assert_rel_close(
                &format!("{} V_C(z={})", case.name, pt.z),
                obs.comoving_volume_mpc3.unwrap(),
                pt.comoving_volume_mpc3,
                ASTROPY_REL_TOL,
            );
        }
    }
}

#[test]
fn tired_light_is_static_and_monotone() {
    let model = TiredLightModel::new();
    let o1 = model.observables_at(TIRED_LIGHT_Z_LOW).unwrap();
    let o2 = model.observables_at(TIRED_LIGHT_Z_HIGH).unwrap();

    assert!(o1.lookback_time_gyr.is_none());
    assert!(o2.lookback_time_gyr.is_none());

    let d1 = o1.comoving_distance_mpc.unwrap();
    let d2 = o2.comoving_distance_mpc.unwrap();
    assert!(d2 > d1);

    // Exact analytic check: d(z) = (c / H0) * ln(1 + z), d_L = sqrt(1+z) * d, d_A = d.
    let d_h = model.constants().speed_of_light_km_s / model.get_parameter("H0").unwrap();
    let expected_d2 = d_h * (1.0 + TIRED_LIGHT_Z_HIGH).ln();
    assert_rel_close("tired_light d(z=2)", d2, expected_d2, ANALYTIC_REL_TOL);
    assert_rel_close(
        "tired_light d_L(z=2)",
        o2.luminosity_distance_mpc.unwrap(),
        (1.0 + TIRED_LIGHT_Z_HIGH).sqrt() * expected_d2,
        ANALYTIC_REL_TOL,
    );
    assert_rel_close(
        "tired_light d_A(z=2)",
        o2.angular_diameter_distance_mpc.unwrap(),
        expected_d2,
        ANALYTIC_REL_TOL,
    );
    // Etherington duality d_L / d_A = (1+z)^2 is intentionally broken.
    let ratio = o2.luminosity_distance_mpc.unwrap() / o2.angular_diameter_distance_mpc.unwrap();
    assert!(ratio < (1.0 + TIRED_LIGHT_Z_HIGH).powi(2));
}
