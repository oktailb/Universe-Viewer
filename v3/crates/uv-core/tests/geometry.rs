//! Tests TDD pour `uv_core::geometry` (métriques S³/H³/R³, base 4D, projections, hypercube).
//!
//! Retirez `#[ignore = ...]` au fur et à mesure de votre implémentation.

use uv_core::geometry::{
    CompactTopologyConfig, Hypercube4D, MetricSignature, ObserverFrame, Projection3D,
    ProjectionBasis, Vec4, ViewKind, binary_icosahedral_group, poincare_adjacent_holonomies,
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
    let r0 = 5000.0_f64;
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

#[test]
fn flat_torus_topology_folds_points_computes_minimal_geodesics_and_replicas() {
    let torus = CompactTopologyConfig::FlatTorus3 {
        lx_mpc: 1000.0,
        ly_mpc: 800.0,
        lz_mpc: 600.0,
    };
    torus.validate().unwrap();

    assert!(
        CompactTopologyConfig::FlatTorus3 {
            lx_mpc: 0.0,
            ly_mpc: 800.0,
            lz_mpc: 600.0,
        }
        .validate()
        .is_err()
    );

    let p = Vec4 {
        x: 620.0,
        y: -450.0,
        z: 300.0,
        t: 0.0,
    };
    let wrapped = torus.fold_point(p, MetricSignature::Flat3D, None).unwrap();
    assert!((wrapped.x - (-380.0)).abs() < GEOMETRY_EPS);
    assert!((wrapped.y - 350.0).abs() < GEOMETRY_EPS);
    assert!((wrapped.z - (-300.0)).abs() < GEOMETRY_EPS);

    // Points near opposite periodic faces (-490 vs +490 on Lx=1000) are only 20 Mpc apart on T^3.
    let a = Vec4 {
        x: -490.0,
        y: 0.0,
        z: 0.0,
        t: 0.0,
    };
    let b = Vec4 {
        x: 490.0,
        y: 0.0,
        z: 0.0,
        t: 0.0,
    };
    let d_torus = torus
        .minimal_geodesic_distance(a, b, MetricSignature::Flat3D, None)
        .unwrap();
    assert!((d_torus - 20.0).abs() < GEOMETRY_EPS);

    let reps = torus
        .adjacent_replicas(&[wrapped], MetricSignature::Flat3D, None, 1)
        .unwrap();
    assert_eq!(reps.len(), 26);

    let wireframe = torus
        .wireframe_segments(MetricSignature::Flat3D, None)
        .unwrap();
    assert_eq!(wireframe.len(), 12);
}

#[test]
fn poincare_dodecahedron_i_star_group_and_dirichlet_domain_are_exact() {
    let group = binary_icosahedral_group();
    assert_eq!(group.len(), 120);

    for &q in &group {
        let norm2 = q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z;
        assert!((norm2 - 1.0).abs() < 1e-12);
    }

    // Group closure: every product g1 * g2 matches an element in the 120-element set.
    for &g1 in &group {
        for &g2 in &group {
            let prod = g1.compose(g2);
            let found = group.iter().any(|cand| {
                (cand.w - prod.w).abs()
                    + (cand.x - prod.x).abs()
                    + (cand.y - prod.y).abs()
                    + (cand.z - prod.z).abs()
                    < 1e-9
            });
            assert!(
                found,
                "I* group must be closed under quaternion multiplication"
            );
        }
    }

    let neighbors = poincare_adjacent_holonomies();
    assert_eq!(neighbors.len(), 12);

    let r0 = 5000.0_f64;
    let topo = CompactTopologyConfig::PoincareDodecahedron;
    assert!(
        topo.fold_point(Vec4::default(), MetricSignature::Flat3D, None)
            .is_err()
    );

    // Shift an interior point via a face-pairing holonomy and verify folding brings it back into the cell.
    let origin_near = Vec4 {
        x: 300.0,
        y: -150.0,
        z: 200.0,
        t: (r0 * r0 - 300.0 * 300.0 - 150.0 * 150.0 - 200.0 * 200.0).sqrt(),
    };
    let shifted = topo
        .adjacent_replicas(&[origin_near], MetricSignature::Euclidean4D, Some(r0), 1)
        .unwrap();
    assert_eq!(shifted.len(), 12);

    let refolded = topo
        .fold_point(shifted[0], MetricSignature::Euclidean4D, Some(r0))
        .unwrap();
    assert!(refolded.t >= shifted[0].t);
    let d_zero = topo
        .minimal_geodesic_distance(
            origin_near,
            shifted[0],
            MetricSignature::Euclidean4D,
            Some(r0),
        )
        .unwrap();
    assert!(d_zero < 1e-6);

    // 30 spherical dodecahedron edges subdivided by 4 chords = 120 segments; vertex equidistant to neighbors.
    let wire = topo
        .wireframe_segments(MetricSignature::Euclidean4D, Some(r0))
        .unwrap();
    assert_eq!(wire.len(), 120);
    let v0 = wire[0].0;
    let d_origin = v0.t / r0;
    let eq_neighbors = neighbors
        .iter()
        .filter(|g| {
            let dot_g = (v0.t * g.w + v0.x * g.x + v0.y * g.y + v0.z * g.z) / r0;
            (dot_g - d_origin).abs() < 1e-11
        })
        .count();
    assert_eq!(
        eq_neighbors, 3,
        "every Poincaré dodecahedron vertex touches 3 adjacent cells"
    );
}
