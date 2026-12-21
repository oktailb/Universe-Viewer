//! Tests TDD pour `uv_core::geometry` (métriques S³/H³/R³, base 4D, projections, hypercube).
//!
//! Retirez `#[ignore = ...]` au fur et à mesure de votre implémentation.

use uv_core::geometry::{
    Hypercube4D, MetricSignature, ObserverFrame, Projection3D, ProjectionBasis, Vec4, ViewKind,
    project_4d_to_3d,
};

const GEOMETRY_EPS: f64 = 1e-12;

#[test]
fn metric_dot_product_respects_signatures() {
    let a = Vec4 {
        x: 1.0,
        y: 2.0,
        z: 3.0,
        t: 4.0,
    };
    let b = Vec4 {
        x: 2.0,
        y: -1.0,
        z: 0.5,
        t: 3.0,
    };

    // Spatial part = 1*2 + 2*(-1) + 3*0.5 = 1.5 ; time part = 4*3 = 12.0
    assert!((a.dot(b, MetricSignature::Euclidean4D) - 13.5).abs() < GEOMETRY_EPS);
    assert!((a.dot(b, MetricSignature::Minkowski31) - (-10.5)).abs() < GEOMETRY_EPS);
    assert!((a.dot(b, MetricSignature::Flat3D) - 1.5).abs() < GEOMETRY_EPS);
}

#[test]
fn projection_basis_spatial_axes_are_orthonormal() {
    let frame = ObserverFrame {
        ra_rad: 1.1,
        dec_rad: -0.4,
        beta_rad: 0.7,
    };
    let basis = ProjectionBasis::from_observer(frame, MetricSignature::Euclidean4D);

    let axes = [basis.p, basis.q, basis.r];
    for (i, &u) in axes.iter().enumerate() {
        assert!((u.dot(u, MetricSignature::Euclidean4D) - 1.0).abs() < GEOMETRY_EPS);
        for (j, &v) in axes.iter().enumerate() {
            if i != j {
                assert!(u.dot(v, MetricSignature::Euclidean4D).abs() < GEOMETRY_EPS);
            }
        }
    }
}

#[test]
fn projection_of_basis_vectors_maps_to_unit_axes() {
    let frame = ObserverFrame {
        ra_rad: 0.0,
        dec_rad: 0.0,
        beta_rad: 0.0,
    };
    let basis = ProjectionBasis::from_observer(frame, MetricSignature::Euclidean4D);
    let p_edge1 = basis.project(basis.p, ViewKind::Edge1, MetricSignature::Euclidean4D);
    assert!((p_edge1.x - 1.0).abs() < GEOMETRY_EPS);
    assert!(p_edge1.y.abs() < GEOMETRY_EPS);

    let t_edge1 = basis.project(basis.t, ViewKind::Edge1, MetricSignature::Euclidean4D);
    assert!(t_edge1.x.abs() < GEOMETRY_EPS);
    assert!((t_edge1.y - 1.0).abs() < GEOMETRY_EPS);

    // Minkowski signature (+++-) flips the sign of the projected time component on edge views.
    let t_edge1_mink = basis.project(basis.t, ViewKind::Edge1, MetricSignature::Minkowski31);
    assert!(t_edge1_mink.x.abs() < GEOMETRY_EPS);
    assert!((t_edge1_mink.y - (-1.0)).abs() < GEOMETRY_EPS);
}

#[test]
fn hypercube_contains_interior_and_rejects_exterior() {
    let cube = Hypercube4D {
        min: Vec4 {
            x: -1.0,
            y: -1.0,
            z: -1.0,
            t: 0.0,
        },
        max: Vec4 {
            x: 1.0,
            y: 1.0,
            z: 1.0,
            t: 1.0,
        },
    };
    let inside = Vec4 {
        x: 0.0,
        y: 0.5,
        z: -0.2,
        t: 0.8,
    };
    let outside = Vec4 {
        x: 1.2,
        y: 0.0,
        z: 0.0,
        t: 0.5,
    };
    assert!(cube.contains(inside));
    assert!(!cube.contains(outside));
}

#[test]
fn hypercube_is_componentwise_not_lexicographic() {
    let cube = Hypercube4D {
        min: Vec4 {
            x: -1.0,
            y: -1.0,
            z: -1.0,
            t: 0.0,
        },
        max: Vec4 {
            x: 1.0,
            y: 1.0,
            z: 1.0,
            t: 1.0,
        },
    };
    // x est dans les bornes mais y non : un ordre lexicographique accepterait ce point.
    let outside_y = Vec4 {
        x: 0.0,
        y: 5.0,
        z: 0.0,
        t: 0.5,
    };
    let outside_t = Vec4 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        t: -0.1,
    };
    assert!(!cube.contains(outside_y));
    assert!(!cube.contains(outside_t));
}

#[test]
fn project_4d_to_3d_matches_stereographic_and_gnomonic_formulas() {
    let r0 = 5000.0;
    let chi = 0.6_f64;

    // Closed S³ point along +X.
    let s3_pt = Vec4 {
        x: r0 * chi.sin(),
        y: 0.0,
        z: 0.0,
        t: r0 * chi.cos(),
    };
    let orth = project_4d_to_3d(
        s3_pt,
        MetricSignature::Euclidean4D,
        Some(r0),
        Projection3D::Orthogonal,
    )
    .unwrap();
    assert!((orth[0] - r0 * chi.sin()).abs() < GEOMETRY_EPS);

    let stereo = project_4d_to_3d(
        s3_pt,
        MetricSignature::Euclidean4D,
        Some(r0),
        Projection3D::Stereographic,
    )
    .unwrap();
    assert!((stereo[0] - 2.0 * r0 * (0.5 * chi).tan()).abs() < 1e-9);

    let gnom = project_4d_to_3d(
        s3_pt,
        MetricSignature::Euclidean4D,
        Some(r0),
        Projection3D::Gnomonic,
    )
    .unwrap();
    assert!((gnom[0] - r0 * chi.tan()).abs() < 1e-9);

    // Open H³ point along +Z.
    let h3_pt = Vec4 {
        x: 0.0,
        y: 0.0,
        z: r0 * chi.sinh(),
        t: r0 * chi.cosh(),
    };
    let h3_stereo = project_4d_to_3d(
        h3_pt,
        MetricSignature::Minkowski31,
        Some(r0),
        Projection3D::Stereographic,
    )
    .unwrap();
    assert!((h3_stereo[2] - 2.0 * r0 * (0.5 * chi).tanh()).abs() < 1e-9);

    let h3_gnom = project_4d_to_3d(
        h3_pt,
        MetricSignature::Minkowski31,
        Some(r0),
        Projection3D::Gnomonic,
    )
    .unwrap();
    assert!((h3_gnom[2] - r0 * chi.tanh()).abs() < 1e-9);
}
