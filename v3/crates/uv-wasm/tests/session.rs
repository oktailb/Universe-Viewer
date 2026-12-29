//! Native integration tests for `uv_wasm::UniverseSession` core logic.

use std::collections::BTreeMap;

use serde::Deserialize;
use uv_core::numerics::IsotropicConeConfig;
use uv_wasm::UniverseSession;

const I18N_FR_JSON: &str = include_str!("../../../config/i18n/fr.json");
const SAMPLE_ASCII_FIXTURE: &str =
    include_str!("../../uv-core/tests/fixtures/burbridge_dot_sample.txt");
const SAMPLE_COUNT: usize = 10;
const STRIDE_XYZ: usize = 3;
const STRIDE_XYZT: usize = 4;
const CUSTOM_H0: f64 = 75.0;
const CURVE_Z_MAX: f64 = 3.0;
const CURVE_SAMPLES: usize = 6;
const CONE_COUNT: usize = 12;
const CONE_Z_MIN: f64 = 0.2;
const CONE_Z_MAX: f64 = 1.5;
const CONE_HALF_ANGLE: f64 = 0.25;
const CONE_SEED: u64 = 7;
const PROJECTION_EPS: f32 = 1e-4;
const SIX_VIEWS_COUNT: usize = 6;
const STRIDE_XY: usize = 2;

#[derive(Deserialize)]
struct I18nCatalog {
    messages: BTreeMap<String, String>,
}

#[test]
fn session_loads_catalog_and_computes_ab_positions_and_report() {
    let mut session = UniverseSession::new();
    assert_eq!(
        session.list_model_ids(),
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
    let models_info = session.list_models_info();
    assert_eq!(
        models_info
            .iter()
            .map(|m| (m.id.as_str(), m.name_key.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("flrw_lcdm", "model.flrw.name"),
            ("tired_light", "model.tired_light.name"),
            ("milne", "model.milne.name"),
            ("rh_ct", "model.rh_ct.name"),
            ("einstein_de_sitter", "model.eds.name"),
            ("de_sitter", "model.de_sitter.name"),
            ("radiation", "model.radiation.name"),
            ("dgp", "model.dgp.name"),
            ("chaplygin", "model.chaplygin.name"),
            ("cardassian", "model.cardassian.name"),
            ("siv", "model.siv.name"),
            ("cosmography", "model.cosmography.name"),
            ("janus", "model.janus.name"),
            ("vsl", "model.vsl.name"),
            ("bounce_torsion", "model.bounce_torsion.name"),
            ("mond_effective", "model.mond_effective.name"),
        ]
    );
    assert_eq!(session.slot_model_id("A").unwrap(), "flrw_lcdm");
    assert_eq!(session.slot_model_id("B").unwrap(), "tired_light");
    assert_eq!(session.object_count(), 0);
    assert_eq!(
        session.compute_positions_xyz_key("A").unwrap_err(),
        "error.wasm.no_catalog"
    );

    let loaded = session
        .load_catalog_key(SAMPLE_ASCII_FIXTURE, "ascii_legacy")
        .unwrap();
    assert_eq!(loaded, SAMPLE_COUNT);
    assert_eq!(session.object_count(), SAMPLE_COUNT);

    let pos_a = session.compute_positions_xyz_key("A").unwrap();
    let pos_b = session.compute_positions_xyz_key("B").unwrap();
    let pos_a_4d = session.compute_positions_xyzt_key("A").unwrap();
    assert_eq!(pos_a.len(), SAMPLE_COUNT * STRIDE_XYZ);
    assert_eq!(pos_b.len(), SAMPLE_COUNT * STRIDE_XYZ);
    assert_eq!(pos_a_4d.len(), SAMPLE_COUNT * STRIDE_XYZT);
    assert!(pos_a.iter().all(|v| v.is_finite()));
    assert!(pos_b.iter().all(|v| v.is_finite()));

    let report = session.compare_ab_key().unwrap();
    assert_eq!(report.model_a_id, "flrw_lcdm");
    assert_eq!(report.model_b_id, "tired_light");
    assert_eq!(report.object_count, SAMPLE_COUNT);
    assert!(report.mean_relative_distance_diff.unwrap() > 0.0);

    // Switching slot B to FLRW yields zero discrepancy in self-comparison.
    session.set_slot_model_key("B", "flrw_lcdm").unwrap();
    let same = session.compare_ab_key().unwrap();
    assert_eq!(same.mean_relative_distance_diff, Some(0.0));
    assert_eq!(same.max_relative_distance_diff, Some(0.0));
}

#[test]
fn session_updates_parameters_curves_and_isotropic_cone() {
    let mut session = UniverseSession::new();
    session
        .load_catalog_key("0.0 0.0 1.5\n", "ascii_legacy")
        .unwrap();
    let before = session.compute_positions_xyz_key("A").unwrap();

    assert!(!session.model_parameters_for("A").unwrap().is_empty());
    assert_eq!(session.slot_geometry_key("A").unwrap(), "flat");
    assert_eq!(session.slot_geometry_key("B").unwrap(), "flat");
    session
        .set_model_parameter_key("A", "H0", CUSTOM_H0)
        .unwrap();
    assert_eq!(
        session.get_model_parameter_key("A", "H0").unwrap(),
        CUSTOM_H0
    );
    session.set_model_parameter_key("A", "Ok0", -0.3).unwrap();
    assert_eq!(session.slot_geometry_key("A").unwrap(), "closed");
    session.set_model_parameter_key("A", "Ok0", 0.0).unwrap();
    assert_eq!(session.slot_geometry_key("A").unwrap(), "flat");
    let after = session.compute_positions_xyz_key("A").unwrap();
    assert!(after[0] < before[0]);

    let curve = session
        .distance_curve_key("A", CURVE_Z_MAX, CURVE_SAMPLES)
        .unwrap();
    assert_eq!(curve.label, "diagnostic.curve.distance");
    assert_eq!(curve.points.len(), CURVE_SAMPLES);

    let cone = session
        .generate_isotropic_xyz_key(
            "B",
            IsotropicConeConfig {
                count: CONE_COUNT,
                z_min: CONE_Z_MIN,
                z_max: CONE_Z_MAX,
                center_ra_rad: 0.5,
                center_dec_rad: 0.2,
                half_angle_rad: CONE_HALF_ANGLE,
                seed: CONE_SEED,
            },
        )
        .unwrap();
    assert_eq!(cone.len(), CONE_COUNT * STRIDE_XYZ);
    assert!(cone.iter().all(|v| v.is_finite()));

    // Six orthogonal projections: 6 blocks * 1 object * 2 floats = 12 floats.
    // Object is along +X (ra=0, dec=0, z=1.5); with observer (0, 0, 0),
    // Edge1 = (P, T) => (d, 0) and Front1 = (P, R) => (d, 0).
    let six = session
        .compute_six_projections_xy_key("A", 0.0, 0.0, 0.0)
        .unwrap();
    assert_eq!(six.len(), SIX_VIEWS_COUNT * STRIDE_XY);
    assert!((six[0] - after[0]).abs() < PROJECTION_EPS);
    assert!(six[1].abs() < PROJECTION_EPS);
    // Front1 is view index 3 => offset 6.
    assert!((six[3 * STRIDE_XY] - after[0]).abs() < PROJECTION_EPS);
    assert!(six[3 * STRIDE_XY + 1].abs() < PROJECTION_EPS);

    // Hypercube selection in observer basis isolates the single object on +X.
    let hit = session
        .select_hypercube_key(
            "A",
            0.0,
            0.0,
            0.0,
            0.0,
            -10.0,
            -10.0,
            -10.0,
            after[0] as f64 + 10.0,
            10.0,
            10.0,
            10.0,
        )
        .unwrap();
    assert_eq!(hit.selected_count, 1);
    assert_eq!(hit.total_count, 1);
    assert_eq!(hit.mask, vec![1]);
    assert!((hit.z_mean.unwrap() - 1.5).abs() < PROJECTION_EPS as f64);

    let miss = session
        .select_hypercube_key(
            "A", 0.0, 0.0, 0.0, -10.0, -10.0, -10.0, -10.0, -1.0, 10.0, 10.0, 10.0,
        )
        .unwrap();
    assert_eq!(miss.selected_count, 0);
    assert_eq!(miss.mask, vec![0]);
    assert!(miss.z_mean.is_none());
}

#[test]
fn session_emits_valid_i18n_error_keys() {
    let mut session = UniverseSession::new();
    assert_eq!(
        session.slot_model_id("C").unwrap_err(),
        "error.wasm.invalid_slot"
    );
    assert_eq!(
        session.set_slot_model_key("A", "missing").unwrap_err(),
        "error.wasm.unknown_model"
    );
    assert_eq!(
        session.set_slot_model_key("C", "flrw_lcdm").unwrap_err(),
        "error.wasm.invalid_slot"
    );
    assert_eq!(
        session.load_catalog_key("", "fits").unwrap_err(),
        "error.wasm.unknown_format"
    );

    let i18n: I18nCatalog = serde_json::from_str(I18N_FR_JSON).unwrap();
    for key in [
        "error.wasm.invalid_slot",
        "error.wasm.unknown_model",
        "error.wasm.unknown_format",
        "error.wasm.invalid_projection",
        "error.wasm.no_catalog",
        "error.wasm.serialize",
    ] {
        assert!(i18n.messages.contains_key(key), "missing i18n key: {key}");
    }
}

#[test]
fn session_compiles_and_binds_sandbox_model() {
    let mut session = UniverseSession::new();
    session
        .load_catalog_key("0.0 0.0 1.0\n", "ascii_legacy")
        .unwrap();

    assert_eq!(
        session
            .set_sandbox_model_key("C", Some("1 + z"), None, CUSTOM_H0)
            .unwrap_err(),
        "error.wasm.invalid_slot"
    );
    assert_eq!(
        session
            .set_sandbox_model_key("A", Some("1 + z"), None, 0.0)
            .unwrap_err(),
        "error.model.out_of_range"
    );
    assert_eq!(
        session
            .set_sandbox_model_key("A", Some("(1 + z"), None, CUSTOM_H0)
            .unwrap_err(),
        "error.sandbox.syntax"
    );

    session
        .set_sandbox_model_key("A", Some("(1 + z)^1.5"), None, CUSTOM_H0)
        .unwrap();
    assert_eq!(session.slot_model_id("A").unwrap(), "sandbox_custom");
    assert!(
        session
            .list_model_ids()
            .contains(&"sandbox_custom".to_string())
    );
    let pos_eds = session.compute_positions_xyz_key("A").unwrap();

    session
        .set_slot_model_key("B", "einstein_de_sitter")
        .unwrap();
    session
        .set_model_parameter_key("B", "H0", CUSTOM_H0)
        .unwrap();
    let pos_preset = session.compute_positions_xyz_key("B").unwrap();
    assert!((pos_eds[0] - pos_preset[0]).abs() < PROJECTION_EPS);

    session
        .set_sandbox_model_key("A", None, Some("(c / H0) * ln(1 + z)"), CUSTOM_H0)
        .unwrap();
    let pos_tl = session.compute_positions_xyz_key("A").unwrap();
    assert!(pos_tl[0] > pos_eds[0]);

    // Full JSON config with custom curvature, custom parameter, observable override, and export sync.
    let json_cfg = r#"{
      "id": "sandbox_custom",
      "name_key": "model.sandbox.name",
      "description_key": "model.sandbox.description",
      "signature": "open",
      "curvature_ok0": 1.0,
      "hubble_expr": "(1 + z)^n",
      "embed_t_expr": "0.1 * d",
      "parameters": [
        {"id": "H0", "label": "param.h0.label", "symbol": "H₀", "unit": "unit.km_s_mpc", "default_value": 70.0, "min": 10.0, "max": 200.0, "step": 0.1},
        {"id": "n", "label": "n", "symbol": "n", "unit": null, "default_value": 1.0, "min": 0.1, "max": 4.0, "step": 0.1}
      ]
    }"#;
    assert_eq!(
        session
            .set_sandbox_config_json_key("C", json_cfg)
            .unwrap_err(),
        "error.wasm.invalid_slot"
    );
    session.set_sandbox_config_json_key("A", json_cfg).unwrap();
    assert_eq!(session.slot_geometry_key("A").unwrap(), "open");
    session.set_model_parameter_key("A", "n", 2.0).unwrap();
    let exported = session.export_sandbox_config_json_key().unwrap().unwrap();
    assert!(exported.contains("\"default_value\": 2.0"));
}

#[test]
fn session_caches_4d_embeddings_and_invalidates_correctly() {
    let mut session = UniverseSession::new();
    session
        .load_catalog_key("0.4 -0.2 1.2\n1.5 0.3 2.4\n", "ascii_legacy")
        .unwrap();

    assert_eq!(session.slot_recompute_counts("A").unwrap(), (0, 0));
    assert_eq!(session.slot_recompute_counts("B").unwrap(), (0, 0));

    // First XYZ query computes distances + 4D embeddings once.
    let xyz_1 = session.compute_positions_xyz_key("A").unwrap();
    assert_eq!(session.slot_recompute_counts("A").unwrap(), (1, 1));

    // Subsequent XYZT, 6-views rotations, and hypercube selections reuse the cached Vec4 buffer.
    let xyzt = session.compute_positions_xyzt_key("A").unwrap();
    assert_eq!(xyzt.len(), 8);
    let _six_1 = session
        .compute_six_projections_xy_key("A", 0.2, -0.1, 0.3)
        .unwrap();
    let _six_2 = session
        .compute_six_projections_xy_key("A", 1.1, 0.4, 0.9)
        .unwrap();
    let _sel = session
        .select_hypercube_key(
            "A", 0.2, -0.1, 0.3, -1e6, -1e6, -1e6, -1e6, 1e6, 1e6, 1e6, 1e6,
        )
        .unwrap();
    assert_eq!(session.slot_recompute_counts("A").unwrap(), (1, 1));

    // compare_ab_key reuses cached slot A distances and computes slot B distances once.
    let _report_1 = session.compare_ab_key().unwrap();
    assert_eq!(session.slot_recompute_counts("A").unwrap(), (1, 1));
    assert_eq!(session.slot_recompute_counts("B").unwrap(), (1, 0));
    let _report_2 = session.compare_ab_key().unwrap();
    assert_eq!(session.slot_recompute_counts("A").unwrap(), (1, 1));
    assert_eq!(session.slot_recompute_counts("B").unwrap(), (1, 0));

    // Modifying a parameter invalidates the slot's cache and changes coordinates.
    session.set_model_parameter_key("A", "H0", 80.0).unwrap();
    let xyz_2 = session.compute_positions_xyz_key("A").unwrap();
    assert_ne!(xyz_1, xyz_2);
    assert_eq!(session.slot_recompute_counts("A").unwrap(), (2, 2));

    // When both slots share the same model_id, mutating slot A invalidates slot B too.
    session.set_slot_model_key("B", "flrw_lcdm").unwrap();
    let _ = session.compute_positions_xyz_key("B").unwrap();
    assert_eq!(session.slot_recompute_counts("B").unwrap(), (2, 1));
    session.set_model_parameter_key("A", "Om0", 0.4).unwrap();
    let _ = session.compute_positions_xyz_key("B").unwrap();
    assert_eq!(session.slot_recompute_counts("B").unwrap(), (3, 2));

    // Reloading a catalog invalidates all caches.
    session
        .load_catalog_key("0.4 -0.2 1.2\n", "ascii_legacy")
        .unwrap();
    let pos_after_reload = session.compute_positions_xyz_key("A").unwrap();
    assert_eq!(pos_after_reload.len(), 3);
    assert_eq!(session.slot_recompute_counts("A").unwrap(), (3, 3));
}

#[test]
fn session_large_catalog_uses_distance_table_accurately() {
    use std::fmt::Write;
    use uv_core::catalog::CatalogObject;
    use uv_core::model::CosmologyModel;
    use uv_core::models::flrw::FlrwModel;

    // 700 > distance_table_steps (512) triggers the DistanceTable batch path.
    let count = 700usize;
    let mut raw = String::new();
    for i in 0..count {
        let ra = 0.01 * (i % 100) as f64;
        let dec = -0.5 + 0.01 * (i % 100) as f64;
        let z = 0.05 + 3.45 * (i as f64 / (count - 1) as f64);
        writeln!(&mut raw, "{ra:.6} {dec:.6} {z:.6}").unwrap();
    }

    let mut session = UniverseSession::new();
    assert_eq!(
        session.load_catalog_key(&raw, "ascii_legacy").unwrap(),
        count
    );
    session.set_model_parameter_key("A", "Ok0", -0.2).unwrap();

    let pos_wasm = session.compute_positions_xyzt_key("A").unwrap();
    assert_eq!(pos_wasm.len(), count * STRIDE_XYZT);

    let mut ref_flrw = FlrwModel::new_planck18();
    ref_flrw.set_parameter("Ok0", -0.2).unwrap();
    for i in [0usize, 17, 250, 511, 699] {
        let ra = 0.01 * (i % 100) as f64;
        let dec = -0.5 + 0.01 * (i % 100) as f64;
        let z = 0.05 + 3.45 * (i as f64 / (count - 1) as f64);
        let exact = ref_flrw
            .embed_object(&CatalogObject {
                id: None,
                ra_rad: ra,
                dec_rad: dec,
                redshift: z,
                magnitude: None,
                parallax_mas: None,
                color_index: None,
            })
            .unwrap();
        let base = i * STRIDE_XYZT;
        let scale = exact.x.abs().max(exact.t.abs()).max(1.0) as f32;
        assert!((pos_wasm[base] - exact.x as f32).abs() / scale < 1e-5);
        assert!((pos_wasm[base + 1] - exact.y as f32).abs() / scale < 1e-5);
        assert!((pos_wasm[base + 2] - exact.z as f32).abs() / scale < 1e-5);
        assert!((pos_wasm[base + 3] - exact.t as f32).abs() / scale < 1e-5);
    }

    let report = session.compare_ab_key().unwrap();
    assert_eq!(report.object_count, count);
    assert!(report.mean_relative_distance_diff.unwrap() > 0.0);
}

#[test]
fn session_supports_projected_3d_diagnostic_curves_iso_six_views_and_sandbox_b() {
    let mut session = UniverseSession::new();
    session
        .load_catalog_key("0.0 0.0 1.5\n", "ascii_legacy")
        .unwrap();
    session.set_model_parameter_key("A", "Ok0", -0.4).unwrap();

    let orth = session
        .compute_positions_projected_xyz_key("A", "orthogonal")
        .unwrap();
    let stereo = session
        .compute_positions_projected_xyz_key("A", "stereographic")
        .unwrap();
    let gnom = session
        .compute_positions_projected_xyz_key("A", "gnomonic")
        .unwrap();
    assert_ne!(orth, stereo);
    assert_ne!(stereo, gnom);
    assert_eq!(
        session
            .compute_positions_projected_xyz_key("A", "mercator")
            .unwrap_err(),
        "error.wasm.invalid_projection"
    );

    // Diagnostic curves & iso-age contour.
    let lb = session.lookback_curve_key("A", 3.0, 8).unwrap();
    assert_eq!(lb.points.len(), 8);
    let sf = session.scale_factor_curve_key("A", 1.0, 8).unwrap();
    assert_eq!(sf.points.len(), 8);
    let integ = session.integrand_curve_key("A", 0.2, 1.0, 8).unwrap();
    assert_eq!(integ.points.len(), 8);
    let iso_age = session.iso_age_curve_key(1.5, 13.8, 67.66, 12).unwrap();
    assert!(!iso_age.points.is_empty());

    // Isotropic 6 projections & projected 3D share consistent counts.
    let iso_cfg = IsotropicConeConfig {
        count: 10,
        z_min: 0.2,
        z_max: 2.0,
        center_ra_rad: 0.0,
        center_dec_rad: 0.0,
        half_angle_rad: 0.4,
        seed: 42,
    };
    let iso_3d = session
        .generate_isotropic_projected_xyz_key("A", iso_cfg, "stereographic")
        .unwrap();
    assert_eq!(iso_3d.len(), 10 * STRIDE_XYZ);
    let iso_six = session
        .generate_isotropic_six_projections_xy_key("A", iso_cfg, 0.0, 0.0, 0.0)
        .unwrap();
    assert_eq!(iso_six.len(), 10 * SIX_VIEWS_COUNT * STRIDE_XY);

    // Sandbox applied to slot B keeps slot A independent.
    let json_b = r#"{
      "id": "sandbox_custom",
      "name_key": "model.sandbox.name",
      "description_key": "model.sandbox.description",
      "signature": "flat",
      "distance_expr": "500 * z",
      "parameters": [
        {"id": "H0", "label": "param.h0.label", "symbol": "H₀", "unit": "unit.km_s_mpc", "default_value": 70.0, "min": 10.0, "max": 200.0, "step": 0.1}
      ]
    }"#;
    session.set_sandbox_config_json_key("B", json_b).unwrap();
    assert_eq!(session.slot_model_id("A").unwrap(), "flrw_lcdm");
    assert_eq!(session.slot_model_id("B").unwrap(), "sandbox_custom_b");
    assert!(
        session
            .export_sandbox_config_json_for_key("B")
            .unwrap()
            .is_some()
    );
}

#[test]
fn session_measures_geodesic_distance_and_object_info() {
    let mut session = UniverseSession::new();
    session
        .load_catalog_key("ra_deg,dec_deg,z\n0.0,0.0,1.0\n90.0,0.0,1.0\n", "csv")
        .unwrap();

    let info0 = session.object_info_key(0).unwrap();
    assert_eq!(info0.index, 0);
    assert!((info0.redshift - 1.0).abs() < 1e-12);
    assert_eq!(
        session.object_info_key(2).unwrap_err(),
        "error.wasm.invalid_object_index"
    );

    let flat_ab = session.measure_geodesic_key(0, 1, true).unwrap();
    assert!((flat_ab.angular_separation_deg - 90.0).abs() < 1e-9);
    // Perpendicular points at equal comoving distance d satisfy d_geodesic = sqrt(2) * d in flat space.
    let pos_a = session.compute_positions_xyz_key("A").unwrap();
    let d_a = f64::from(pos_a[0]);
    assert!((flat_ab.distance_a_mpc - std::f64::consts::SQRT_2 * d_a).abs() < 1e-2);
    assert!(flat_ab.distance_b_mpc.is_some());

    // In closed geometry (S³), chord/geodesic arcs differ from Euclidean distance.
    session.set_model_parameter_key("A", "Ok0", -0.4).unwrap();
    let closed_a = session.measure_geodesic_key(0, 1, false).unwrap();
    assert!(closed_a.distance_b_mpc.is_none());
    assert!(closed_a.distance_a_mpc > 0.0);
}

#[test]
fn session_computes_redshift_histogram_for_catalog_and_mask() {
    let mut session = UniverseSession::new();
    session
        .load_catalog_key(
            "ra_deg,dec_deg,z\n0,0,0.3\n10,0,0.6\n20,0,1.2\n30,0,1.8\n",
            "csv",
        )
        .unwrap();

    let full = session
        .compute_redshift_histogram_key(&[], 4, true)
        .unwrap();
    assert_eq!(full.total_count, 4);
    assert_eq!(full.bins.len(), 4);
    assert!(full.bins[0].expected_a.is_some());
    assert!(full.bins[0].expected_b.is_some());

    let masked = session
        .compute_redshift_histogram_key(&[0, 1, 1, 0], 2, false)
        .unwrap();
    assert_eq!(masked.total_count, 2);
    assert!((masked.z_min - 0.6).abs() < 1e-12);
    assert!((masked.z_max - 1.2).abs() < 1e-12);
    assert!(masked.bins[0].expected_b.is_none());
}

#[test]
fn session_loads_tsv_and_json_catalogs() {
    let mut session = UniverseSession::new();
    let count_tsv = session
        .load_catalog_key("targetid\tra\tdec\tzbest\nD1\t10.0\t-5.0\t0.9\n", "tsv")
        .unwrap();
    assert_eq!(count_tsv, 1);

    let count_json = session
        .load_catalog_key(
            r#"[{"id":"J1","ra":20.0,"dec":10.0,"z":1.1},{"id":"J2","ra":30.0,"dec":15.0,"z":1.7}]"#,
            "json",
        )
        .unwrap();
    assert_eq!(count_json, 2);
    assert!((session.object_info_key(1).unwrap().redshift - 1.7).abs() < 1e-12);

    // Binary FITS TABLE HDU loaded through load_catalog_bytes_key.
    let mut fits = Vec::new();
    let pad_hdr = |buf: &mut Vec<u8>, cards: &[&str]| {
        for c in cards {
            let mut raw = [b' '; 80];
            let n = c.len().min(80);
            raw[..n].copy_from_slice(&c.as_bytes()[..n]);
            buf.extend_from_slice(&raw);
        }
        let mut end = [b' '; 80];
        end[..3].copy_from_slice(b"END");
        buf.extend_from_slice(&end);
        while !buf.len().is_multiple_of(2880) {
            buf.push(b' ');
        }
    };
    pad_hdr(
        &mut fits,
        &[
            "SIMPLE  =                    T",
            "BITPIX  =                    8",
            "NAXIS   =                    0",
        ],
    );
    pad_hdr(
        &mut fits,
        &[
            "XTENSION= 'BINTABLE'",
            "BITPIX  =                    8",
            "NAXIS   =                    2",
            "NAXIS1  =                   16",
            "NAXIS2  =                    1",
            "PCOUNT  =                    0",
            "GCOUNT  =                    1",
            "TFIELDS =                    3",
            "TTYPE1  = 'RA      '",
            "TFORM1  = '1D      '",
            "TTYPE2  = 'DEC     '",
            "TFORM2  = '1E      '",
            "TTYPE3  = 'Z       '",
            "TFORM3  = '1E      '",
        ],
    );
    fits.extend_from_slice(&45.0f64.to_be_bytes());
    fits.extend_from_slice(&(-12.5f32).to_be_bytes());
    fits.extend_from_slice(&0.85f32.to_be_bytes());
    while !fits.len().is_multiple_of(2880) {
        fits.push(0);
    }

    let count_fits = session.load_catalog_bytes_key(&fits, "fits").unwrap();
    assert_eq!(count_fits, 1);
    assert!((session.object_info_key(0).unwrap().ra_deg - 45.0).abs() < 1e-9);

    // Regression: legacy VOTable XML containing raw ISO-8859-1 flag bytes (like Burbridge.xml line 59).
    let mut latin1_votable = Vec::new();
    latin1_votable.extend_from_slice(
        br#"<VOTABLE><RESOURCE><TABLE><FIELD name="_RAJ2000" ucd="POS_EQ_RA_MAIN" datatype="float"/><FIELD name="_DEJ2000" ucd="POS_EQ_DEC_MAIN" datatype="float"/><FIELD name="z" ucd="REDSHIFT_HC" datatype="float"/><DATA><TABLEDATA><TR><TD>000,0041"#,
    );
    latin1_votable.extend_from_slice(&[0xF0, 0xDE]);
    latin1_votable.extend_from_slice(br#"</TD><TD>-0,7444</TD><TD>2,110</TD></TR></TABLEDATA></DATA></TABLE></RESOURCE></VOTABLE>"#);
    assert_eq!(
        session
            .load_catalog_bytes_key(&latin1_votable, "votable_xml")
            .unwrap(),
        1
    );
    assert!((session.object_info_key(0).unwrap().redshift - 2.11).abs() < 1e-9);

    let html_tbl = "<table><tr><th>id</th><th>ra</th><th>dec</th><th>z</th></tr><tr><td>H1</td><td>15.0</td><td>-2.0</td><td>0.95</td></tr></table>";
    assert_eq!(session.load_catalog_key(html_tbl, "html").unwrap(), 1);
    assert_eq!(
        session
            .append_catalog_key("ra,dec,z\n30.0,5.0,1.45\n", "csv")
            .unwrap(),
        2
    );
    assert!((session.object_info_key(0).unwrap().redshift - 0.95).abs() < 1e-9);
    assert!((session.object_info_key(1).unwrap().redshift - 1.45).abs() < 1e-9);

    // Observer basis parity vs full compute_six_projections_xy_key across closed/open geometries.
    for ok0 in [0.0, -0.35, 0.35] {
        session.set_model_parameter_key("A", "Ok0", ok0).unwrap();
        let xyzt = session.compute_positions_xyzt_key("A").unwrap();
        let basis = session
            .compute_observer_basis_key("A", 0.7, -0.3, 0.4)
            .unwrap();
        let six = session
            .compute_six_projections_xy_key("A", 0.7, -0.3, 0.4)
            .unwrap();
        let px = xyzt[0] * basis[0] + xyzt[1] * basis[1] + xyzt[2] * basis[2];
        let py = xyzt[0] * basis[3] + xyzt[1] * basis[4] + xyzt[2] * basis[5];
        let pz = xyzt[0] * basis[6] + xyzt[1] * basis[7] + xyzt[2] * basis[8];
        let pt = xyzt[3] * basis[9];
        // Edge1 = (px, pt), Front3 = (py, pz).
        assert!((six[0] - px).abs() < 1e-2);
        assert!((six[1] - pt).abs() < 1e-2);
        assert!((six[5 * 2 * 2] - py).abs() < 1e-2);
        assert!((six[5 * 2 * 2 + 1] - pz).abs() < 1e-2);
    }

    // Export CSV roundtrip (full and masked) with special characters in ID.
    session
        .append_catalog_key(
            "id,ra,dec,z,mag\n\"Q, \"\"X\"\"\",45.0,12.5,2.25,18.5\n",
            "csv",
        )
        .unwrap();
    let exported_all = session.export_catalog_csv_key(&[]).unwrap();
    let exported_last = session.export_catalog_csv_key(&[0, 0, 1]).unwrap();
    let mut reload = UniverseSession::new();
    assert_eq!(reload.load_catalog_key(&exported_all, "csv").unwrap(), 3);
    assert_eq!(reload.load_catalog_key(&exported_last, "csv").unwrap(), 1);
    let info = reload.object_info_key(0).unwrap();
    assert_eq!(info.id.as_deref(), Some("Q, \"X\""));
    assert!((info.magnitude.unwrap() - 18.5).abs() < 1e-9);

    // Deduplicating append skips matching IDs while keeping new IDs and un-identified rows.
    let dedup_count = reload
        .append_catalog_dedup_key(
            "id,ra,dec,z\n\"Q, \"\"X\"\"\",45.0,12.5,2.25\nNEW-1,88.0,-10.0,1.6\n,12.0,3.0,0.4\n",
            "csv",
        )
        .unwrap();
    assert_eq!(dedup_count, 3);
}

#[test]
fn session_computes_correlation_xi_for_catalog_and_mask() {
    let mut session = UniverseSession::new();
    assert_eq!(
        session
            .compute_correlation_xi_key(&[], 10, 0.0, false)
            .unwrap_err(),
        "error.wasm.no_catalog"
    );

    let mut csv = String::from("ra,dec,z\n");
    for i in 0..12 {
        let offset = i as f64 * 0.05;
        csv.push_str(&format!(
            "{:.5},{:.5},{:.4}\n",
            20.0 + offset,
            10.0 + offset,
            1.0 + offset * 0.002
        ));
    }
    session.load_catalog_key(&csv, "csv").unwrap();

    let full = session
        .compute_correlation_xi_key(&[], 6, 0.0, true)
        .unwrap();
    assert_eq!(full.total_count, 12);
    assert_eq!(full.sampled_count, 12);
    assert_eq!(full.bins.len(), 6);
    assert!(full.bins.iter().any(|b| b.xi_b.is_some()));

    let mut mask = vec![0u8; 12];
    mask[0] = 1;
    mask[1] = 1;
    mask[2] = 1;
    mask[3] = 1;
    let masked = session
        .compute_correlation_xi_key(&mask, 4, 200.0, false)
        .unwrap();
    assert_eq!(masked.total_count, 4);
    assert!((masked.r_max_mpc - 200.0).abs() < 1e-12);
}

#[test]
fn session_computes_object_scalars_for_color_mapping() {
    use std::fmt::Write;

    let mut session = UniverseSession::new();
    assert_eq!(
        session
            .compute_object_scalars_key("A", "redshift")
            .unwrap_err(),
        "error.wasm.no_catalog"
    );

    session
        .load_catalog_key("ra,dec,z,mag\n10.0,0.0,0.5,18.2\n20.0,0.0,1.5,\n", "csv")
        .unwrap();

    let z_scalars = session.compute_object_scalars_key("A", "redshift").unwrap();
    assert_eq!(z_scalars.len(), 2);
    assert!((z_scalars[0] - 0.5).abs() < 1e-6);
    assert!((z_scalars[1] - 1.5).abs() < 1e-6);

    let dist_a = session.compute_object_scalars_key("A", "distance").unwrap();
    assert_eq!(dist_a.len(), 2);
    assert!(dist_a[0] > 0.0 && dist_a[1] > dist_a[0]);

    let mag = session
        .compute_object_scalars_key("A", "magnitude")
        .unwrap();
    assert!((mag[0] - 18.2).abs() < 1e-5);
    assert!(mag[1].is_nan());

    let abs_mag = session
        .compute_object_scalars_key("A", "abs_magnitude")
        .unwrap();
    assert!(abs_mag[0].is_finite() && abs_mag[0] < -20.0);
    assert!(abs_mag[1].is_nan());

    let ab_diff = session.compute_object_scalars_key("A", "ab_diff").unwrap();
    assert_eq!(ab_diff.len(), 2);
    assert!(ab_diff[0] >= 0.0 && ab_diff[1] > ab_diff[0]);

    assert_eq!(
        session
            .compute_object_scalars_key("A", "unknown")
            .unwrap_err(),
        "error.wasm.invalid_scalar_metric"
    );

    // Batch abs_magnitude lookup path (> 512 objects) stays accurate against direct formula.
    let mut big_csv = String::from("ra,dec,z,mag\n");
    for i in 0..600 {
        let z = 0.1 + 2.0 * (i as f64 / 599.0);
        writeln!(&mut big_csv, "{:.4},{:.4},{:.5},{:.3}", 15.0, 5.0, z, 19.5).unwrap();
    }
    session.load_catalog_key(&big_csv, "csv").unwrap();
    let big_abs = session
        .compute_object_scalars_key("A", "abs_magnitude")
        .unwrap();
    assert_eq!(big_abs.len(), 600);
    assert!(big_abs.iter().all(|v| v.is_finite()));
    assert!(big_abs[599] < big_abs[0]);

    // Earth marker reflects metric t sign (0 in flat, +R0 in S^3, -R0 in H^3) and hypercube returns 3D/4D centroids.
    let flat_earth = session
        .earth_marker_key("A", 0.0, 0.0, 0.0, "orthogonal")
        .unwrap();
    assert_eq!(flat_earth.xyz, [0.0, 0.0, 0.0]);
    assert_eq!(flat_earth.proj_xyzt, [0.0, 0.0, 0.0, 0.0]);

    session.set_model_parameter_key("A", "Ok0", -0.3).unwrap();
    let closed_earth = session
        .earth_marker_key("A", 0.0, 0.0, 0.0, "stereographic")
        .unwrap();
    assert!(closed_earth.proj_xyzt[3] > 0.0);

    session.set_model_parameter_key("A", "Ok0", 0.3).unwrap();
    let open_earth = session
        .earth_marker_key("A", 0.0, 0.0, 0.0, "stereographic")
        .unwrap();
    assert!(open_earth.proj_xyzt[3] < 0.0);

    let sel = session
        .select_hypercube_key(
            "A", 0.0, 0.0, 0.0, -1e9, -1e9, -1e9, -1e9, 1e9, 1e9, 1e9, 1e9,
        )
        .unwrap();
    assert!(sel.centroid_xyz.is_some());
    assert!(sel.centroid_proj_xyzt.is_some());

    // VOTable XML export supports both full catalog (`&[]`) and hypercube selection mask.
    let xml_full = session.export_catalog_votable_xml_key(&[]).unwrap();
    assert!(xml_full.contains("<VOTABLE version=\"1.3\""));
    let mut partial_mask = vec![0u8; 600];
    partial_mask[0] = 1;
    partial_mask[1] = 1;
    let xml_sel = session
        .export_catalog_votable_xml_key(&partial_mask)
        .unwrap();
    assert_eq!(xml_sel.matches("<TR>").count(), 2);

    let meta = session.report_metadata_key().unwrap();
    assert!(meta.constants.speed_of_light_km_s > 299_000.0);
    assert!(meta.numerics.volume_table_steps >= 1);
    let cat_meta = meta.catalog.unwrap();
    assert_eq!(cat_meta.count, 600);
    assert!((cat_meta.z_min.unwrap() - 0.1).abs() < 1e-6);
    assert!((cat_meta.z_max.unwrap() - 2.1).abs() < 1e-6);
    assert_eq!(meta.crate_version, uv_wasm::crate_version());
    assert!(!meta.crate_version.is_empty());
}

#[test]
fn crate_version_matches_workspace_cargo_toml() {
    let workspace_toml = include_str!("../../../Cargo.toml");
    let mut in_ws_pkg = false;
    let mut expected = None;
    for raw in workspace_toml.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_ws_pkg = line == "[workspace.package]";
            continue;
        }
        if in_ws_pkg && let Some(rhs) = line.strip_prefix("version") {
            let rhs = rhs.trim_start().strip_prefix('=').unwrap().trim();
            expected = Some(rhs.trim_matches('"').to_string());
            break;
        }
    }
    assert_eq!(uv_wasm::crate_version(), expected.unwrap());
}

#[test]
fn session_exports_any_registered_model_as_sandbox_template() {
    let mut session = UniverseSession::new();
    session.set_model_parameter_key("A", "H0", 72.5).unwrap();

    let flrw_json = session.export_slot_equation_config_json_key("A").unwrap();
    let flrw_cfg: uv_core::config::CustomModelConfig = serde_json::from_str(&flrw_json).unwrap();
    assert_eq!(flrw_cfg.id, "flrw_lcdm");
    assert!(flrw_cfg.hubble_expr.is_some());
    assert_eq!(
        flrw_cfg
            .parameters
            .iter()
            .find(|p| p.id == "H0")
            .unwrap()
            .default_value,
        72.5
    );

    let janus_json = session.export_model_template_json_key("janus").unwrap();
    let janus_cfg: uv_core::config::CustomModelConfig = serde_json::from_str(&janus_json).unwrap();
    assert_eq!(janus_cfg.id, "janus");
    assert!(janus_cfg.distance_expr.is_some());

    assert_eq!(
        session.export_model_template_json_key("nonexistent"),
        Err("error.wasm.unknown_model")
    );
}

#[test]
fn session_projects_and_reports_out_of_domain_objects_for_small_and_large_catalogs() {
    use std::fmt::Write;

    let mut session = UniverseSession::new();
    session.set_slot_model_key("A", "janus").unwrap();
    session.set_slot_model_key("B", "flrw_lcdm").unwrap();

    // Small catalog: 2 valid objects (z = 1.0, 3.0) + 1 out-of-domain object (z = 7.0 > 5.747).
    session
        .load_catalog_key(
            "ra,dec,z,mag\n0.0,0.0,1.0,18.0\n45.0,15.0,3.0,19.0\n90.0,-30.0,7.0,20.5\n",
            "csv",
        )
        .unwrap();

    let status_a = session.slot_domain_status_key("A").unwrap();
    assert_eq!(status_a.total_count, 3);
    assert_eq!(status_a.valid_count, 2);
    assert_eq!(status_a.out_of_domain_count, 1);
    assert!((status_a.valid_z_max.unwrap() - 3.0).abs() < 1e-12);
    assert!((status_a.oob_min_z.unwrap() - 7.0).abs() < 1e-12);
    assert!((status_a.oob_max_z.unwrap() - 7.0).abs() < 1e-12);
    assert!(status_a.boundary_radius_mpc > 3000.0);

    let oob_mask_a = session.slot_oob_mask_key("A").unwrap();
    assert_eq!(oob_mask_a, vec![0, 0, 1]);
    assert!(session.slot_oob_mask_key("B").unwrap().is_empty());

    let xyz = session
        .compute_positions_projected_xyz_key("A", "orthogonal")
        .unwrap();
    assert_eq!(xyz.len(), 9);
    assert!(xyz.iter().all(|v| v.is_finite()));
    let oob_r =
        ((xyz[6] as f64).powi(2) + (xyz[7] as f64).powi(2) + (xyz[8] as f64).powi(2)).sqrt();
    assert!((oob_r - status_a.boundary_radius_mpc).abs() < 0.5);

    let scalars_dist = session.compute_object_scalars_key("A", "distance").unwrap();
    assert!(scalars_dist[0].is_finite() && scalars_dist[1].is_finite() && scalars_dist[2].is_nan());
    let scalars_abs = session
        .compute_object_scalars_key("A", "abs_magnitude")
        .unwrap();
    assert!(scalars_abs[0].is_finite() && scalars_abs[1].is_finite() && scalars_abs[2].is_nan());

    let cmp = session.compare_ab_key().unwrap();
    assert!(cmp.mean_relative_distance_diff.unwrap().is_finite());

    let valid_ruler = session.measure_geodesic_key(0, 1, true).unwrap();
    assert!(valid_ruler.distance_a_mpc.is_finite());
    assert!(valid_ruler.distance_b_mpc.unwrap().is_finite());
    let oob_ruler = session.measure_geodesic_key(0, 2, true).unwrap();
    assert!(oob_ruler.distance_a_mpc.is_nan());
    assert!(oob_ruler.distance_b_mpc.unwrap().is_finite());

    let hist = session
        .compute_redshift_histogram_key(&[], 6, true)
        .unwrap();
    assert_eq!(hist.total_count, 3);
    let xi = session
        .compute_correlation_xi_key(&[], 4, 0.0, false)
        .unwrap();
    assert_eq!(xi.total_count, 3);

    // Large mixed catalog (> distance_table_steps = 512) triggers fast bisection + Hermite table.
    let mut big_csv = String::from("ra,dec,z\n");
    for i in 0..600 {
        let z = if i < 550 {
            0.2 + (i as f64 / 550.0) * 4.5
        } else {
            6.2 + ((i - 550) as f64) * 0.05
        };
        let _ = writeln!(big_csv, "{:.2},{:.2},{:.4}", (i % 360) as f64, 12.0, z);
    }
    session.load_catalog_key(&big_csv, "csv").unwrap();
    let big_status = session.slot_domain_status_key("A").unwrap();
    assert_eq!(big_status.total_count, 600);
    assert_eq!(big_status.valid_count, 550);
    assert_eq!(big_status.out_of_domain_count, 50);
    assert_eq!(
        session
            .slot_oob_mask_key("A")
            .unwrap()
            .iter()
            .filter(|&&v| v == 1)
            .count(),
        50
    );
}

#[test]
fn session_computes_correlation_xi_2d_and_caches_rsd_isotropic_cone() {
    let mut session = UniverseSession::new();
    let mut csv = String::from("ra,dec,z\n");
    for i in 0..16 {
        let off = i as f64 * 0.02;
        csv.push_str(&format!(
            "{:.4},{:.4},{:.4}\n",
            30.0 + off,
            12.0 + off * 0.5,
            0.8 + off * 0.1
        ));
    }
    session.load_catalog_key(&csv, "csv").unwrap();

    let c2d = session
        .compute_correlation_xi_2d_key(&[], 6, 6, 0.0, true)
        .unwrap();
    assert_eq!(c2d.bins_perp, 6);
    assert_eq!(c2d.bins_para, 6);
    assert_eq!(c2d.cells.len(), 36);
    assert!(
        c2d.cells
            .iter()
            .any(|c| c.xi_a.is_some() && c.xi_b.is_some())
    );

    let iso_cfg = IsotropicConeConfig {
        count: 64,
        z_min: 0.2,
        z_max: 2.0,
        center_ra_rad: 0.0,
        center_dec_rad: 0.0,
        half_angle_rad: 0.5,
        seed: 7,
    };
    let clean = session
        .generate_isotropic_projected_with_rsd_xyz_key("A", iso_cfg, 0.0, "orthogonal")
        .unwrap();
    let rsd = session
        .generate_isotropic_projected_with_rsd_xyz_key("A", iso_cfg, 1800.0, "orthogonal")
        .unwrap();
    assert_eq!(clean.len(), rsd.len());
    assert_ne!(clean, rsd);
}

#[test]
fn session_computes_volume_distortion_and_radial_homogeneity() {
    let mut session = UniverseSession::new();
    session.set_slot_model_key("A", "flrw_lcdm").unwrap();
    session.set_slot_model_key("B", "tired_light").unwrap();

    let mut csv = String::from("ra,dec,z\n");
    for i in 0..24 {
        csv.push_str(&format!("10.0,10.0,{:.4}\n", 0.2 + (i as f64) * 0.1));
    }
    session.load_catalog_key(&csv, "csv").unwrap();

    let curve = session.volume_distortion_curve_key(3.0, 9).unwrap();
    assert_eq!(curve.label, "diagnostic.curve.volume_distortion");
    assert_eq!(curve.points.len(), 9);
    assert!(curve.points.iter().all(|p| p.y.is_finite() && p.y > 0.0));

    let hom = session
        .compute_radial_homogeneity_key(&[], 6, true)
        .unwrap();
    assert_eq!(hom.total_count, 24);
    assert_eq!(hom.valid_count_a, 24);
    assert!(hom.v_vmax_mean_a.is_some());
    assert!(hom.v_vmax_mean_b.is_some());
    assert_eq!(hom.bins.len(), 6);
}

#[test]
fn session_supports_angular_radial_mode_spacetime_curve_and_lookback_cache() {
    let mut session = UniverseSession::new();
    session.set_slot_model_key("A", "flrw_lcdm").unwrap();
    session.set_slot_model_key("B", "tired_light").unwrap();

    assert_eq!(session.radial_mode_key(), "comoving");
    assert_eq!(
        session.set_radial_mode_key("invalid_mode").unwrap_err(),
        "error.wasm.invalid_radial_mode"
    );

    let mut csv = String::from("id,ra,dec,z,mag\n");
    csv.push_str("highz,10.0,20.0,2.5,21.0\n");
    for i in 0..560 {
        csv.push_str(&format!(
            "o{i},15.0,5.0,{:.4},19.0\n",
            0.1 + (i as f64) * 0.005
        ));
    }
    session.load_catalog_key(&csv, "csv").unwrap();

    let pos_comoving = session.compute_positions_xyz_key("A").unwrap();
    let r_comoving = (pos_comoving[0] as f64)
        .hypot(pos_comoving[1] as f64)
        .hypot(pos_comoving[2] as f64);

    // Switching radial mode preserves distances_mpc cache while updating 3D positions to d_A.
    let (dc_before, emp_before) = session.slot_recompute_counts("A").unwrap();
    session.set_radial_mode_key("angular_diameter").unwrap();
    assert_eq!(session.radial_mode_key(), "angular_diameter");
    let pos_angular = session.compute_positions_xyz_key("A").unwrap();
    let (dc_after, emp_after) = session.slot_recompute_counts("A").unwrap();
    assert_eq!(dc_after, dc_before);
    assert_eq!(emp_after, emp_before + 1);
    let r_angular = (pos_angular[0] as f64)
        .hypot(pos_angular[1] as f64)
        .hypot(pos_angular[2] as f64);
    assert!(
        (r_comoving / r_angular - 3.5).abs() < 1e-3,
        "flat FLRW D_C / D_A = 1 + z = 3.5, got {}/{}",
        r_comoving,
        r_angular
    );

    let status = session.slot_domain_status_key("A").unwrap();
    assert!(status.angular_boundary_radius_mpc < status.boundary_radius_mpc);

    let info = session.object_info_key(0).unwrap();
    assert!(info.comoving_distance_mpc.unwrap() > 1000.0);
    assert!(
        (info.comoving_distance_mpc.unwrap() / info.angular_diameter_distance_mpc.unwrap() - 3.5)
            .abs()
            < 1e-6
    );
    assert!(info.lookback_time_gyr.unwrap() > 10.0);
    assert!(info.cosmic_age_gyr.unwrap() > 1.0 && info.cosmic_age_gyr.unwrap() < 5.0);
    assert!(info.kpc_per_arcsec.unwrap() > 1.0);

    // Fast lookback array is cached on second query.
    let tl_first = session.compute_lookback_times_key("A").unwrap();
    let tl_second = session.compute_lookback_times_key("A").unwrap();
    assert_eq!(tl_first.len(), 561);
    assert_eq!(tl_first[0], tl_second[0]);
    assert!((tl_first[0] as f64 - info.lookback_time_gyr.unwrap()).abs() < 1e-2);

    // Static model B produces NaN lookback times without failing.
    let tl_static = session.compute_lookback_times_key("B").unwrap();
    assert_eq!(tl_static.len(), 561);
    assert!(tl_static.iter().all(|v| v.is_nan()));
    assert!(session.present_age_gyr_key("A").unwrap().unwrap() > 13.0);
    assert!(session.present_age_gyr_key("B").unwrap().is_none());

    let st_curve = session.spacetime_curve_key("A", 3.0, 12).unwrap();
    assert_eq!(st_curve.label, "diagnostic.curve.spacetime");
    assert_eq!(st_curve.points.len(), 12);
    assert!(st_curve.points.last().unwrap().x > 5000.0);
    assert!(st_curve.points.last().unwrap().y > 10.0);
}

#[test]
fn session_supports_compact_flat_torus_and_poincare_s3_topologies() {
    let mut session = UniverseSession::new();
    session.set_slot_model_key("A", "flrw_lcdm").unwrap();
    session
        .load_catalog_key("id,ra,dec,z\nA,0.0,0.0,1.2\nB,180.0,0.0,1.2\n", "csv")
        .unwrap();

    // Poincaré S3 rejects flat FLRW; accepts closed FLRW (Om0=0.45, Ode0=0.80 -> Ok0=-0.25).
    assert_eq!(
        session
            .set_topology_config_key("poincare_s3", 0.0, 0.0, 0.0)
            .unwrap_err(),
        "error.geometry.poincare_requires_closed"
    );

    // Flat torus T^3 folds high-z positions into [-L/2, L/2)^3 and generates 26 replica shells.
    session
        .set_topology_config_key("flat_torus", 1000.0, 1000.0, 1000.0)
        .unwrap();
    let status = session.topology_status_key("A").unwrap();
    assert_eq!(status.mode, "flat_torus");
    assert_eq!(status.replica_shells, 26);
    assert!(status.compatible);

    let wrapped = session.compute_positions_xyz_key("A").unwrap();
    assert!(wrapped.iter().all(|v| v.abs() <= 500.0 + 1e-3));
    let wire = session
        .topology_wireframe_3d_key("A", "orthogonal")
        .unwrap();
    assert_eq!(wire.len(), 12 * 6);
    let reps = session
        .topology_replicas_3d_key("A", "orthogonal", 1000)
        .unwrap();
    assert_eq!(reps.len(), 2 * 26 * 3);

    // Geodesic ruler measures minimal wrapped distance <= sqrt(3)*L/2.
    let meas = session.measure_geodesic_key(0, 1, false).unwrap();
    assert!(meas.distance_a_mpc <= 500.0 * 3.0_f64.sqrt() + 1e-4);

    // Switch A to closed S^3 FLRW and verify Poincaré dodecahedron topology.
    session.set_model_parameter("A", "Om0", 0.45).unwrap();
    session.set_model_parameter("A", "Ode0", 0.80).unwrap();
    session
        .set_topology_config_key("poincare_s3", 0.0, 0.0, 0.0)
        .unwrap();
    let p_status = session.topology_status_key("A").unwrap();
    assert_eq!(p_status.mode, "poincare_s3");
    assert_eq!(p_status.replica_shells, 12);
    assert!(p_status.compatible);
    let p_wire = session.topology_wireframe_4d_key("A").unwrap();
    assert_eq!(p_wire.len(), 120 * 8);
    let p_reps = session.topology_replicas_4d_key("A", 1000).unwrap();
    assert_eq!(p_reps.len(), 2 * 12 * 4);

    // Export JSON with a selection mask preserves model A metadata + filtered object array.
    let json_text = session.export_catalog_json_key(&[0, 1]).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(parsed["selected_count"].as_u64(), Some(1));
    assert_eq!(parsed["total_count"].as_u64(), Some(2));
    assert_eq!(parsed["model"]["id"].as_str(), Some("flrw_lcdm"));
    assert_eq!(parsed["model"]["geometry"].as_str(), Some("closed"));
    assert_eq!(parsed["objects"][0]["id"].as_str(), Some("B"));
}

#[test]
fn session_handles_over_one_million_objects() {
    use std::fmt::Write as _;

    const TARGET: usize = 1_050_000;
    let mut csv = String::with_capacity(TARGET * 24 + 32);
    csv.push_str("ra,dec,z\n");
    for i in 0..TARGET {
        let ra = (i % 360) as f64 + 0.1;
        let dec = ((i % 100) as i32 - 50) as f64 + 0.2;
        let z = 0.05 + (i % 500) as f64 * 0.004;
        let _ = writeln!(csv, "{ra:.1},{dec:.1},{z:.3}");
    }

    let mut session = UniverseSession::new();
    let count = session.load_catalog_key(&csv, "csv").unwrap();
    drop(csv);
    assert_eq!(count, TARGET);

    let pos3d = session
        .compute_positions_projected_xyz_key("A", "orthogonal")
        .unwrap();
    assert_eq!(pos3d.len(), TARGET * 3);
    drop(pos3d);

    let scalars = session.compute_object_scalars_key("A", "distance").unwrap();
    assert_eq!(scalars.len(), TARGET);
    assert!(scalars[0].is_finite() && scalars[0] > 0.0);
    drop(scalars);

    let summary = session
        .select_hypercube_key(
            "A", 0.0, 0.0, 0.0, -5000.0, -5000.0, -5000.0, -5000.0, 5000.0, 5000.0, 5000.0, 5000.0,
        )
        .unwrap();
    assert_eq!(summary.total_count, TARGET);
    assert!(summary.selected_count > TARGET / 2);

    session.release_slot_cache_key("A").unwrap();
}

#[test]
fn session_correlation_uses_active_compact_topology() {
    let mut session = UniverseSession::new();
    session.set_slot_model_key("A", "flrw_lcdm").unwrap();
    let csv = "ra,dec,z\n0.0,0.0,0.11\n180.0,0.0,0.11\n";
    session.load_catalog_key(csv, "csv").unwrap();

    let xi_plain = session
        .compute_correlation_xi_key(&[], 4, 200.0, false)
        .unwrap();
    assert_eq!(xi_plain.bins.iter().map(|b| b.dd_count).sum::<usize>(), 0);

    session
        .set_topology_config_key("flat_torus", 950.0, 950.0, 950.0)
        .unwrap();
    let xi_torus = session
        .compute_correlation_xi_key(&[], 4, 200.0, false)
        .unwrap();
    assert_eq!(xi_torus.bins.iter().map(|b| b.dd_count).sum::<usize>(), 1);

    let c2d_torus = session
        .compute_correlation_xi_2d_key(&[], 4, 4, 200.0, false)
        .unwrap();
    assert_eq!(c2d_torus.cells.iter().map(|c| c.dd_count).sum::<usize>(), 1);
}

#[test]
fn session_computes_schmidt_v_vmax_with_flux_limit() {
    let mut session = UniverseSession::new();
    session.set_slot_model_key("A", "flrw_lcdm").unwrap();
    let csv = "ra,dec,z,mag\n10.0,10.0,0.2,17.0\n12.0,11.0,0.5,18.5\n14.0,12.0,0.8,19.4\n16.0,13.0,1.5,21.2\n";
    session.load_catalog_key(csv, "csv").unwrap();

    let geom = session
        .compute_schmidt_v_vmax_key(&[], 4, false, false, 19.5, -0.5)
        .unwrap();
    assert!(!geom.flux_limited);
    assert_eq!(geom.valid_count_a, 4);

    let flux = session
        .compute_schmidt_v_vmax_key(&[], 4, false, true, 19.5, -0.5)
        .unwrap();
    assert!(flux.flux_limited);
    assert_eq!(flux.total_count, 4);
    assert_eq!(flux.valid_count_a, 3);
    assert!(flux.v_vmax_mean_a.is_some());
}

#[test]
fn session_correlation_opts_sets_empirical_smoothed_nz_mode() {
    use uv_core::diagnostics::RadialSelectionMode;

    let mut session = UniverseSession::new();
    session.set_slot_model_key("A", "flrw_lcdm").unwrap();
    let csv = "ra,dec,z\n0.0,0.0,0.20\n2.0,1.0,0.32\n4.0,-1.0,0.34\n1.0,2.0,0.45\n";
    session.load_catalog_key(csv, "csv").unwrap();

    let rep_1d = session
        .compute_correlation_xi_opts_key(&[], 4, 400.0, false, true, false)
        .unwrap();
    assert_eq!(
        rep_1d.radial_selection,
        RadialSelectionMode::EmpiricalSmoothedNz
    );
    assert_eq!(rep_1d.bins.len(), 4);

    let rep_2d = session
        .compute_correlation_xi_2d_opts_key(&[], 4, 4, 400.0, false, true, false)
        .unwrap();
    assert_eq!(
        rep_2d.radial_selection,
        RadialSelectionMode::EmpiricalSmoothedNz
    );
    assert_eq!(rep_2d.cells.len(), 16);
}

#[test]
fn session_loads_clears_and_uses_external_random_catalog() {
    use uv_core::diagnostics::RadialSelectionMode;

    let mut session = UniverseSession::new();
    session.set_slot_model_key("A", "flrw_lcdm").unwrap();
    let csv = "ra,dec,z\n0.0,0.0,0.20\n2.0,1.0,0.32\n4.0,-1.0,0.34\n1.0,2.0,0.45\n";
    session.load_catalog_key(csv, "csv").unwrap();
    assert_eq!(session.random_catalog_count(), 0);

    let ext_csv =
        "ra,dec,z\n0.5,0.2,0.21\n1.5,-0.5,0.30\n3.5,0.8,0.35\n2.2,-1.1,0.42\n0.9,1.2,0.27\n";
    let r_count = session.load_random_catalog_key(ext_csv, "csv").unwrap();
    assert_eq!(r_count, 5);
    assert_eq!(session.random_catalog_count(), 5);

    let rep_1d = session
        .compute_correlation_xi_opts_key(&[], 4, 400.0, false, false, true)
        .unwrap();
    assert_eq!(
        rep_1d.radial_selection,
        RadialSelectionMode::ExternalCatalog
    );
    assert_eq!(rep_1d.random_count, 5);

    let rep_2d = session
        .compute_correlation_xi_2d_opts_key(&[], 4, 4, 400.0, false, false, true)
        .unwrap();
    assert_eq!(
        rep_2d.radial_selection,
        RadialSelectionMode::ExternalCatalog
    );
    assert_eq!(rep_2d.random_count, 5);

    session.clear_random_catalog_key();
    assert_eq!(session.random_catalog_count(), 0);
    let err = session
        .compute_correlation_xi_opts_key(&[], 4, 400.0, false, false, true)
        .unwrap_err();
    assert_eq!(err, "error.diagnostics.invalid_external_randoms");
}

#[test]
fn session_exports_chunked_csv_identically_to_full_export() {
    let mut session = UniverseSession::new();
    let csv = "id,ra_deg,dec_deg,z,mag\nA,10.0,1.0,0.2,18.1\n\"B,1\",20.0,-2.0,0.4,\nC,30.0,3.0,0.6,19.5\nD,40.0,4.0,0.8,20.2\n";
    session.load_catalog_key(csv, "csv").unwrap();

    let full = session.export_catalog_csv_key(&[]).unwrap();
    let c1 = session
        .export_catalog_csv_range_key(&[], 0, 2, true)
        .unwrap();
    let c2 = session
        .export_catalog_csv_range_key(&[], 2, 2, false)
        .unwrap();
    let c3 = session
        .export_catalog_csv_range_key(&[], 4, 2, false)
        .unwrap();
    assert_eq!(format!("{c1}{c2}{c3}"), full);
}

#[test]
fn session_manages_tiled_registry_clipping_lru_and_slot_reprojection() {
    use uv_core::tiles::{CatalogTileKey, ang2pix_ring, nside_for_order, pix2ang_ring};

    let mut session = UniverseSession::new();
    let order = 1u8;
    let nside = nside_for_order(order).unwrap();
    let (ra0, dec0) = pix2ang_ring(nside, 0).unwrap();
    let (ra1, dec1) = pix2ang_ring(nside, 5).unwrap();
    assert_eq!(ang2pix_ring(nside, ra0, dec0).unwrap(), 0);
    assert_eq!(ang2pix_ring(nside, ra1, dec1).unwrap(), 5);

    let key0 = CatalogTileKey {
        source_id: "sdss_galaxy".to_string(),
        filters_hash: "z0_1".to_string(),
        healpix_order: order,
        pix_id: 0,
        z_shell_idx: 0,
        lod_tier: 0,
    };
    let key1 = CatalogTileKey {
        source_id: "sdss_galaxy".to_string(),
        filters_hash: "z0_1".to_string(),
        healpix_order: order,
        pix_id: 5,
        z_shell_idx: 1,
        lod_tier: 0,
    };
    let key2 = CatalogTileKey {
        source_id: "sdss_galaxy".to_string(),
        filters_hash: "z0_1".to_string(),
        healpix_order: order,
        pix_id: 6,
        z_shell_idx: 0,
        lod_tier: 0,
    };

    // With clip_to_tile = true, overlapping entries from pix 5 or shell 1 must be excluded from tile 0.
    let csv0 = format!(
        "id,ra_deg,dec_deg,z,mag\nA,{},{},0.10,18.0\nB,{},{},0.12,18.5\nOUT_PIX,{},{},0.10,19.0\nOUT_Z,{},{},0.40,19.2\n",
        ra0.to_degrees(),
        dec0.to_degrees(),
        ra0.to_degrees(),
        dec0.to_degrees(),
        ra1.to_degrees(),
        dec1.to_degrees(),
        ra0.to_degrees(),
        dec0.to_degrees(),
    );
    let stats0 = session
        .upsert_catalog_tile_key(key0.clone(), &csv0, "csv", 1, true)
        .unwrap();
    assert!(stats0.tiled_mode);
    assert_eq!(stats0.tile_count, 1);
    assert_eq!(stats0.resident_objects, 2);

    let csv1 = format!(
        "id,ra_deg,dec_deg,z,mag\nC,{},{},0.30,19.1\n",
        ra1.to_degrees(),
        dec1.to_degrees()
    );
    let (ra2, dec2) = pix2ang_ring(nside, 6).unwrap();
    let csv2 = format!(
        "id,ra_deg,dec_deg,z,mag\nD,{},{},0.15,17.8\nE,{},{},0.20,17.9\n",
        ra2.to_degrees(),
        dec2.to_degrees(),
        ra2.to_degrees(),
        dec2.to_degrees()
    );
    session
        .upsert_catalog_tile_key(key1.clone(), &csv1, "csv", 2, true)
        .unwrap();
    let stats_all = session
        .upsert_catalog_tile_key(key2.clone(), &csv2, "csv", 5, true)
        .unwrap();
    assert_eq!(stats_all.tile_count, 3);
    assert_eq!(stats_all.resident_objects, 5);

    // Projection before parameter change.
    let pos_before = session
        .compute_tiled_positions_projected_xyz_key("A", "orthogonal", 100)
        .unwrap();
    assert_eq!(pos_before.len(), 5 * 3);
    let z_scalars = session
        .compute_tiled_scalars_key("A", "redshift", 100)
        .unwrap();
    assert_eq!(z_scalars.len(), 5);

    // Doubling H0 preserves all resident tiles while halving distances in Euclidean coordinates.
    let h0_before = session.get_model_parameter_key("A", "H0").unwrap();
    session
        .set_model_parameter_key("A", "H0", h0_before * 2.0)
        .unwrap();
    let pos_after = session
        .compute_tiled_positions_projected_xyz_key("A", "orthogonal", 100)
        .unwrap();
    assert_eq!(pos_after.len(), 5 * 3);
    assert!((pos_after[0] - pos_before[0] * 0.5).abs() < 0.5);

    // Loading a dedicated stratified diagnostic catalog must preserve all resident camera tiles.
    let diag_csv =
        "id,ra_deg,dec_deg,z,mag\nS1,0,0,0.2,18.0\nS2,120,20,0.5,18.5\nS3,240,-20,0.8,19.0\n";
    let diag_count = session
        .load_diagnostic_catalog_key(diag_csv, "csv")
        .unwrap();
    assert_eq!(diag_count, 3);
    assert_eq!(session.object_count(), 3);
    assert!(session.tile_registry_stats_key().tiled_mode);
    assert_eq!(session.tile_registry_stats_key().tile_count, 3);

    // Incremental append_catalog_tile_chunk_key adds non-duplicate objects from sub-slices.
    let extra0 = format!(
        "id,ra_deg,dec_deg,z,mag\nA,{},{},0.10,18.0\nB_SUB,{},{},0.20,18.4\n",
        ra0.to_degrees(),
        dec0.to_degrees(),
        ra0.to_degrees(),
        dec0.to_degrees(),
    );
    let after_append = session
        .append_catalog_tile_chunk_key(key0.clone(), &extra0, "csv", 9, true)
        .unwrap();
    assert_eq!(after_append.resident_objects, 6);

    // Touch key0 to tick 10 so key1 (tick 2, outside keep) gets evicted first under max_objects=5.
    session.touch_tiles_key(&[key0.canonical_id()], 10);
    let protected = vec![key2.canonical_id()];
    let after_evict = session.evict_tiles_lru_key(&protected, 5);
    assert_eq!(after_evict.evictions_total, 1);
    assert_eq!(after_evict.resident_objects, 5);
    assert!(!after_evict.tile_ids.contains(&key1.canonical_id()));
    assert!(after_evict.tile_ids.contains(&key0.canonical_id()));
    assert!(after_evict.tile_ids.contains(&key2.canonical_id()));

    // Track 2: per-tile GPU descriptors and single-tile payload transfer.
    let descs = session.tile_gpu_descriptors_key();
    assert_eq!(descs.len(), 2);
    let desc0 = descs
        .iter()
        .find(|d| d.canonical_id == key0.canonical_id())
        .expect("key0 descriptor missing");
    assert_eq!(desc0.point_count, 3);
    assert!(desc0.revision > 0);
    let (meta0, pos0, scalars0) = session
        .compute_single_tile_gpu_payload_key("A", &key0.canonical_id(), "orthogonal", "redshift")
        .expect("single-tile payload failed");
    assert_eq!(meta0.canonical_id, key0.canonical_id());
    assert_eq!(meta0.point_count, 3);
    assert_eq!(pos0.len(), 9);
    assert_eq!(scalars0.len(), 3);
    assert!(meta0.bounding_sphere[3] > 0.0);

    let tile_obj = session
        .tile_object_info_key("A", &key0.canonical_id(), 0)
        .expect("tile object info failed");
    assert_eq!(tile_obj.index, 0);
    assert!(tile_obj.comoving_distance_mpc.is_some());
    assert_eq!(
        session
            .tile_object_info_key("A", "missing_tile", 0)
            .unwrap_err(),
        "error.tile.invalid_key"
    );
    assert_eq!(
        session
            .tile_object_info_key("A", &key0.canonical_id(), 99)
            .unwrap_err(),
        "error.wasm.invalid_object_index"
    );

    // Hypercube selection must work on active resident tiles even after diagnostic catalog replacement or clear.
    let tiled_sel = session
        .select_hypercube_key(
            "A", 0.0, 0.0, 0.0, -1e6, -1e6, -1e6, -1e6, 1e6, 1e6, 1e6, 1e6,
        )
        .expect("tiled select_hypercube_key must succeed");
    assert_eq!(tiled_sel.total_count, 5);
    assert_eq!(tiled_sel.selected_count, 5);
    assert_eq!(tiled_sel.mask, vec![1; 5]);

    let cleared = session.clear_tile_registry_key();
    assert!(!cleared.tiled_mode);
    assert_eq!(cleared.resident_objects, 0);
}

#[test]
fn session_auto_switches_to_galactic_pc_mode_for_parallax_catalogs() {
    let mut session = UniverseSession::new();
    let gaia_csv = "\
Source,RA_ICRS,DE_ICRS,Plx,Gmag,BP-RP
sgr_ref,266.4051,-28.93617,0.12228,14.2,1.35
sirius,101.287,-16.716,379.21,-1.44,0.01
";
    let count = session
        .load_catalog_key(gaia_csv, "csv")
        .expect("stellar parallax CSV should load");
    assert_eq!(count, 2);
    assert_eq!(session.spatial_mode_key(), "galactic_pc");

    let pos = session
        .compute_positions_projected_xyz_key("A", "orthogonal")
        .expect("galactic positions should succeed");
    assert_eq!(pos.len(), 6);
    // Sgr A* direction sits along +X at ~8178 pc.
    assert!((pos[0] - 8178.0).abs() < 20.0, "X={}", pos[0]);
    assert!(pos[1].abs() < 20.0, "Y={}", pos[1]);
    assert!(pos[2].abs() < 20.0, "Z={}", pos[2]);

    let colors = session
        .compute_object_scalars_key("A", "color_index")
        .expect("color_index scalars");
    assert!((colors[0] - 1.35).abs() < 1e-5);
    assert!((colors[1] - 0.01).abs() < 1e-5);

    let dists = session
        .compute_object_scalars_key("A", "distance")
        .expect("stellar distance scalars");
    assert!((dists[1] - (1000.0 / 379.21) as f32).abs() < 0.01);

    let abs_mag = session
        .compute_object_scalars_key("A", "abs_magnitude")
        .expect("stellar absolute magnitude");
    // Sirius M_G ≈ -1.44 - 5 * log10(2.637 / 10) ≈ +1.45
    assert!((abs_mag[1] - 1.45).abs() < 0.05, "M_G={}", abs_mag[1]);

    let info = session.object_info_key(0).expect("stellar object info");
    assert_eq!(info.id.as_deref(), Some("sgr_ref"));
    assert!(info.comoving_distance_mpc.is_none());
    assert!((info.distance_pc.unwrap() - 8178.0).abs() < 20.0);
    assert!(info.galactic_l_deg.is_some());
    assert!(info.galactic_b_deg.is_some());

    let earth = session
        .earth_marker_key("A", 0.0, 0.0, 0.0, "orthogonal")
        .expect("earth marker in galactic mode");
    assert_eq!(earth.xyz, [0.0, 0.0, 0.0]);
    assert_eq!(
        session.set_spatial_mode_key("bogus").unwrap_err(),
        "error.wasm.invalid_spatial_mode"
    );
}

#[test]
fn session_merges_galaxies_onto_stars_and_handles_tiled_ab_diff() {
    let mut session = UniverseSession::new();
    let stars_csv = "\
id,ra,dec,plx,mag,color_index
1,101.287,-16.716,379.21,-1.44,0.01
2,279.2347,38.7837,130.23,0.03,0.0
";
    assert_eq!(session.load_catalog_key(stars_csv, "csv").unwrap(), 2);
    assert_eq!(session.spatial_mode_key(), "galactic_pc");
    assert_eq!(
        session
            .compute_positions_projected_xyz_key("A", "orthogonal")
            .unwrap()
            .len(),
        6
    );

    // Append galaxies (including duplicate ID "1" to exercise dedup merge) -> switches to cosmology.
    let galaxies_csv = "\
objid,ra,dec,z
1,101.287,-16.716,0.2
g1,180.0,0.0,0.15
g2,181.0,1.0,0.45
";
    assert_eq!(
        session
            .append_catalog_dedup_key(galaxies_csv, "csv")
            .unwrap(),
        4
    );
    assert_eq!(session.spatial_mode_key(), "cosmology");
    assert_eq!(
        session
            .compute_positions_projected_xyz_key("A", "orthogonal")
            .unwrap()
            .len(),
        12
    );
    assert_eq!(
        session
            .compute_object_scalars_key("A", "ab_diff")
            .unwrap()
            .len(),
        4
    );
    assert!(session.slot_domain_status_key("A").is_ok());
    assert!(session.compute_lookback_times_key("A").is_ok());

    // Exercise tiled ab_diff while slot B cache is initially cold.
    let key = uv_core::tiles::CatalogTileKey {
        source_id: "sdss_dr17".to_string(),
        filters_hash: "h".to_string(),
        healpix_order: 2,
        pix_id: 0,
        z_shell_idx: 0,
        lod_tier: 0,
    };
    let cid = key.canonical_id();
    session
        .upsert_catalog_tile_key(key, galaxies_csv, "csv", 1, false)
        .unwrap();
    let (_meta, pos, scalars) = session
        .compute_single_tile_gpu_payload_key("A", &cid, "orthogonal", "ab_diff")
        .unwrap();
    assert_eq!(pos.len(), 9);
    assert_eq!(scalars.len(), 3);
}

#[test]
fn finds_and_searches_catalog_object_ids_with_normalization() {
    let mut session = UniverseSession::new();
    let csv = "\
id,ra,dec,z
30438,95.9879,-52.6957,0.0
NGC 0224,10.6847,41.2687,0.001
M31,10.6847,41.2687,0.001
SDSS-J123,180.0,0.0,1.2
foo_30438,181.0,1.0,0.5
";
    session.load_catalog_key(csv, "csv").unwrap();

    assert_eq!(session.find_object_index_key("30438"), Some(0));
    assert_eq!(session.find_object_index_key("HIP 30438"), Some(0));
    assert_eq!(session.find_object_index_key("hip030438"), Some(0));
    assert_eq!(session.find_object_index_key("NGC224"), Some(1));
    assert_eq!(session.find_object_index_key("m 31"), Some(2));
    assert_eq!(session.find_object_index_key("sdss-j123"), Some(3));
    assert_eq!(session.find_object_index_key("unknown_id"), None);
    assert_eq!(session.find_object_index_key("   "), None);

    let hits = session.search_object_ids_key("30438", 5);
    assert_eq!(hits, vec!["30438".to_string(), "foo_30438".to_string()]);
    assert_eq!(
        session.search_object_ids_key("ngc2", 5),
        vec!["NGC 0224".to_string()]
    );
    assert_eq!(session.search_object_ids_key(" ", 5), Vec::<String>::new());
}
