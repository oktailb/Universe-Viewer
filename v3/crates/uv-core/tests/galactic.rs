//! Unit tests for ICRS -> Galactic transforms, parallax distances, and stellar CSV parsing.

use uv_core::catalog::{CatalogFormat, parse_catalog};
use uv_core::galactic::{
    GALACTIC_CENTER_DISTANCE_PC, R_ICRS_TO_GAL, absolute_magnitude_from_pc, compute_hr_diagram,
    equatorial_to_galactic, parallax_mas_to_pc, star_cartesian_pc,
};

#[test]
fn galactic_rotation_matrix_is_orthonormal() {
    for (i, row_i) in R_ICRS_TO_GAL.iter().enumerate() {
        for (j, row_j) in R_ICRS_TO_GAL.iter().enumerate() {
            let dot: f64 = row_i.iter().zip(row_j.iter()).map(|(a, b)| a * b).sum();
            let expected = if i == j { 1.0 } else { 0.0 };
            assert!(
                (dot - expected).abs() < 1e-12,
                "R*R^T[{i}][{j}] = {dot}, expected {expected}"
            );
        }
    }
}

#[test]
fn equatorial_to_galactic_maps_landmarks_accurately() {
    // Galactic Center (Sgr A*): alpha = 266.4051 deg, delta = -28.93617 deg -> l ≈ 0, b ≈ 0.
    let (l_gc, b_gc) =
        equatorial_to_galactic(266.4051_f64.to_radians(), (-28.93617_f64).to_radians());
    let l_gc_deg = l_gc.to_degrees();
    let dl_gc = l_gc_deg.min(360.0 - l_gc_deg);
    assert!(dl_gc < 0.05, "Sgr A* l = {l_gc_deg} deg");
    assert!(
        b_gc.to_degrees().abs() < 0.05,
        "Sgr A* b = {} deg",
        b_gc.to_degrees()
    );

    // North Galactic Pole: alpha = 192.85948 deg, delta = +27.12825 deg -> b ≈ +90 deg.
    let (_, b_ngp) = equatorial_to_galactic(192.85948_f64.to_radians(), 27.12825_f64.to_radians());
    assert!(
        (b_ngp.to_degrees() - 90.0).abs() < 0.01,
        "NGP b = {} deg",
        b_ngp.to_degrees()
    );

    let gc_xyz = star_cartesian_pc(
        266.4051_f64.to_radians(),
        (-28.93617_f64).to_radians(),
        GALACTIC_CENTER_DISTANCE_PC,
    );
    assert!((gc_xyz[0] - GALACTIC_CENTER_DISTANCE_PC).abs() < 10.0);
    assert!(gc_xyz[1].abs() < 10.0);
    assert!(gc_xyz[2].abs() < 10.0);
}

#[test]
fn parallax_distance_and_absolute_magnitude_formulas() {
    assert_eq!(parallax_mas_to_pc(100.0), Some(10.0));
    assert_eq!(parallax_mas_to_pc(1.0), Some(1000.0));
    assert_eq!(parallax_mas_to_pc(0.0), None);
    assert_eq!(parallax_mas_to_pc(-2.5), None);
    assert_eq!(parallax_mas_to_pc(f64::NAN), None);

    // At d = 10 pc, absolute magnitude equals apparent magnitude.
    assert!((absolute_magnitude_from_pc(4.83, 10.0).unwrap() - 4.83).abs() < 1e-12);
    // At d = 100 pc, distance modulus is 5 mag.
    assert!((absolute_magnitude_from_pc(9.83, 100.0).unwrap() - 4.83).abs() < 1e-12);
    assert_eq!(absolute_magnitude_from_pc(9.0, 0.0), None);
}

#[test]
fn csv_parser_supports_gaia_dr3_and_hipparcos_parallax_exports() {
    let gaia_csv = "\
Source,RA_ICRS,DE_ICRS,Plx,Gmag,BP-RP
1001,266.4051,-28.93617,0.1223,14.2,1.35
1002,192.85948,27.12825,-0.5,16.1,0.8
1003,101.287,-16.716,379.21,-1.44,0.01
";
    let cat = parse_catalog(gaia_csv, CatalogFormat::Csv).expect("gaia csv should parse");
    // Negative parallax row is skipped gracefully.
    assert_eq!(cat.objects.len(), 2);
    assert_eq!(cat.objects[0].id.as_deref(), Some("1001"));
    assert_eq!(cat.objects[0].parallax_mas, Some(0.1223));
    assert_eq!(cat.objects[0].color_index, Some(1.35));
    assert_eq!(cat.objects[0].magnitude, Some(14.2));
    assert_eq!(cat.objects[1].id.as_deref(), Some("1003"));
    assert!((cat.objects[1].parallax_mas.unwrap() - 379.21).abs() < 1e-6);

    let hip_csv = "\
HIP,RAICRS,DEICRS,Plx,Vmag,B-V
32349,101.287,-16.716,379.21,-1.44,0.009
";
    let hip = parse_catalog(hip_csv, CatalogFormat::Csv).expect("hipparcos csv should parse");
    assert_eq!(hip.objects.len(), 1);
    assert_eq!(hip.objects[0].id.as_deref(), Some("32349"));
    assert_eq!(hip.objects[0].color_index, Some(0.009));
}

#[test]
fn compute_hr_diagram_extracts_bounds_and_strides_points() {
    let gaia_csv = "\
Source,RA_ICRS,DE_ICRS,Plx,Gmag,BP-RP
sirius,101.287,-16.716,379.21,-1.44,0.01
vega,279.2347,38.7837,130.23,0.03,0.00
betelgeuse,88.7929,7.4071,5.95,0.50,1.85
missing_ci,10.0,10.0,10.0,12.0,
";
    let cat = parse_catalog(gaia_csv, CatalogFormat::Csv).expect("csv should parse");
    let refs: Vec<_> = cat.objects.iter().collect();
    let full = compute_hr_diagram(&refs, 100);
    assert_eq!(full.total_count, 4);
    assert_eq!(full.valid_count, 3);
    assert_eq!(full.points.len(), 3);
    assert!(full.abs_mag_min < -5.0);
    assert!(full.abs_mag_max > 0.5);
    assert!((full.color_min - 0.0).abs() < 1e-6);
    assert!((full.color_max - 1.85).abs() < 1e-6);

    let strided = compute_hr_diagram(&refs, 2);
    assert_eq!(strided.valid_count, 3);
    assert_eq!(strided.points.len(), 2);
}
