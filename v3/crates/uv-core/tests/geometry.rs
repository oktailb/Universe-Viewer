//! Tests TDD pour `uv_core::geometry` (métriques S³/H³/R³, base 4D, projections, hypercube).
//!
//! Retirez `#[ignore = ...]` au fur et à mesure de votre implémentation.

use uv_core::geometry::{
    Hypercube4D, MetricSignature, ObserverFrame, ProjectionBasis, Vec4, ViewKind,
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
