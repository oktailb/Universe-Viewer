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
        x: 2620.0,
        y: -450.0,
        z: -1500.0,
        t: 0.0,
    };
    let wrapped = torus.fold_point(p, MetricSignature::Flat3D, None).unwrap();
    assert!((wrapped.x - (-380.0)).abs() < GEOMETRY_EPS);
    assert!((wrapped.y - 350.0).abs() < GEOMETRY_EPS);
    assert!((wrapped.z - (-300.0)).abs() < GEOMETRY_EPS);

    // Points near opposite periodic faces across asymmetric axes (Lx=1000, Ly=800, Lz=600) wrap in all 3 dimensions.
    let a = Vec4 {
        x: -490.0,
        y: -385.0,
        z: -280.0,
        t: 0.0,
    };
    let b = Vec4 {
        x: 490.0,
        y: 385.0,
        z: 280.0,
        t: 0.0,
    };
    let d_torus = torus
        .minimal_geodesic_distance(a, b, MetricSignature::Flat3D, None)
        .unwrap();
    let expected_diag = (20.0_f64 * 20.0 + 30.0 * 30.0 + 40.0 * 40.0).sqrt();
    assert!((d_torus - expected_diag).abs() < GEOMETRY_EPS);

    // Adjacent replicas preserve shifted box lattice coordinates and respect stride.
    let reps = torus
        .adjacent_replicas(&[wrapped], MetricSignature::Flat3D, None, 1)
        .unwrap();
    assert_eq!(reps.len(), 26);
    assert!(
        reps.iter()
            .any(|q| (q.x - (wrapped.x + 1000.0)).abs() < GEOMETRY_EPS
                && (q.y - (wrapped.y + 800.0)).abs() < GEOMETRY_EPS
                && (q.z - (wrapped.z + 600.0)).abs() < GEOMETRY_EPS)
    );
    assert!(
        reps.iter()
            .any(|q| (q.x - (wrapped.x - 1000.0)).abs() < GEOMETRY_EPS
                && (q.y - (wrapped.y - 800.0)).abs() < GEOMETRY_EPS
                && (q.z - (wrapped.z - 600.0)).abs() < GEOMETRY_EPS)
    );
    assert!(
        reps.iter()
            .all(|q| ((q.x - wrapped.x).abs() - 1000.0).abs() < GEOMETRY_EPS
                || (q.x - wrapped.x).abs() < GEOMETRY_EPS)
    );
    assert!(
        reps.iter()
            .all(|q| ((q.z - wrapped.z).abs() - 600.0).abs() < GEOMETRY_EPS
                || (q.z - wrapped.z).abs() < GEOMETRY_EPS)
    );
    let strided_reps = torus
        .adjacent_replicas(&[wrapped, a, b], MetricSignature::Flat3D, None, 2)
        .unwrap();
    assert_eq!(strided_reps.len(), 52);

    let wireframe = torus
        .wireframe_segments(MetricSignature::Flat3D, None)
        .unwrap();
    assert_eq!(wireframe.len(), 12);
    for (p0, p1) in &wireframe {
        assert!((p0.x.abs() - 500.0).abs() < GEOMETRY_EPS);
        assert!((p0.y.abs() - 400.0).abs() < GEOMETRY_EPS);
        assert!((p0.z.abs() - 300.0).abs() < GEOMETRY_EPS);
        let len = ((p1.x - p0.x).powi(2) + (p1.y - p0.y).powi(2) + (p1.z - p0.z).powi(2)).sqrt();
        assert!((600.0 - GEOMETRY_EPS..=1000.0 + GEOMETRY_EPS).contains(&len));
    }
}

#[test]
fn poincare_dodecahedron_i_star_group_and_dirichlet_domain_are_exact() {
    let group = binary_icosahedral_group();
    assert_eq!(group.len(), 120);

    // Pairwise distinct unit quaternions and exact class spectrum for w = cos(theta/2).
    let phi = 0.5 * (1.0 + 5.0_f64.sqrt());
    let mut w_one_or_neg = 0usize;
    let mut w_zero = 0usize;
    let mut w_half = 0usize;
    let mut w_phi_half = 0usize;
    let mut w_inv_2phi = 0usize;
    for (i, &q) in group.iter().enumerate() {
        let norm2 = q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z;
        assert!((norm2 - 1.0).abs() < 1e-12);
        for &other in &group[(i + 1)..] {
            let d = (q.w - other.w).abs()
                + (q.x - other.x).abs()
                + (q.y - other.y).abs()
                + (q.z - other.z).abs();
            assert!(d > 0.1, "duplicate quaternion in I* group");
        }
        let aw = q.w.abs();
        if (aw - 1.0).abs() < 1e-9 {
            w_one_or_neg += 1;
        } else if aw < 1e-9 {
            w_zero += 1;
        } else if (aw - 0.5).abs() < 1e-9 {
            w_half += 1;
        } else if (aw - 0.5 * phi).abs() < 1e-9 {
            w_phi_half += 1;
        } else if (aw - 0.5 / phi).abs() < 1e-9 {
            w_inv_2phi += 1;
        }
    }
    assert_eq!(w_one_or_neg, 2);
    assert_eq!(w_zero, 30);
    assert_eq!(w_half, 40);
    assert_eq!(w_phi_half, 24);
    assert_eq!(w_inv_2phi, 24);
    // Even A4 chirality: canonical generator (phi/2, 1/2, 1/(2*phi), 0) belongs to I*.
    assert!(group.iter().any(|q| {
        (q.w - 0.5 * phi).abs() < 1e-12
            && (q.x - 0.5).abs() < 1e-12
            && (q.y - 0.5 / phi).abs() < 1e-12
            && q.z.abs() < 1e-12
    }));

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
    assert!(neighbors.iter().all(|g| (g.w - 0.5 * phi).abs() < 1e-12));

    let r0 = 5000.0_f64;
    let topo = CompactTopologyConfig::PoincareDodecahedron;
    assert!(
        topo.fold_point(Vec4::default(), MetricSignature::Flat3D, None)
            .is_err()
    );

    // Shift an interior point via a face-pairing holonomy and verify folding brings it back into the cell.
    let north_pole = Vec4 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        t: r0,
    };
    let origin_near = Vec4 {
        x: 300.0,
        y: -150.0,
        z: 200.0,
        t: (r0 * r0 - 300.0 * 300.0 - 150.0 * 150.0 - 200.0 * 200.0).sqrt(),
    };
    let d_pole = topo
        .minimal_geodesic_distance(
            north_pole,
            origin_near,
            MetricSignature::Euclidean4D,
            Some(r0),
        )
        .unwrap();
    let expected_pole_arc = r0 * (origin_near.t / r0).acos();
    assert!((d_pole - expected_pole_arc).abs() < 1e-7);

    let shifted = topo
        .adjacent_replicas(&[origin_near], MetricSignature::Euclidean4D, Some(r0), 1)
        .unwrap();
    assert_eq!(shifted.len(), 12);

    let refolded = topo
        .fold_point(shifted[0], MetricSignature::Euclidean4D, Some(r0))
        .unwrap();
    assert!((refolded.t - origin_near.t).abs() < 1e-8);
    assert!((refolded.x - origin_near.x).abs() < 1e-8);
    assert!((refolded.y - origin_near.y).abs() < 1e-8);
    assert!((refolded.z - origin_near.z).abs() < 1e-8);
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
    for (edge_idx, edge_chunk) in wire.as_chunks::<4>().0.iter().enumerate() {
        let mut chord_arcs = [0.0; 4];
        for (k, &(pa, pb)) in edge_chunk.iter().enumerate() {
            let n_a = (pa.x * pa.x + pa.y * pa.y + pa.z * pa.z + pa.t * pa.t).sqrt();
            let n_b = (pb.x * pb.x + pb.y * pb.y + pb.z * pb.z + pb.t * pb.t).sqrt();
            assert!(
                (n_a - r0).abs() < 1e-7,
                "segment {edge_idx}:{k} start not on S^3"
            );
            assert!(
                (n_b - r0).abs() < 1e-7,
                "segment {edge_idx}:{k} end not on S^3"
            );
            let dot = (pa.x * pb.x + pa.y * pb.y + pa.z * pb.z + pa.t * pb.t) / (r0 * r0);
            chord_arcs[k] = dot.clamp(-1.0, 1.0).acos();
        }
        // SLERP subdivides every spherical dodecahedron edge into 4 strictly equal geodesic arcs.
        for c in &chord_arcs[1..] {
            assert!((c - chord_arcs[0]).abs() < 1e-9);
        }
        let cos_in = (1.0 + phi) / (3.0 * (1.0 + phi * phi)).sqrt();
        let chi_v = ((std::f64::consts::PI / 10.0).tan() / cos_in).atan();
        let (sv, cv) = chi_v.sin_cos();
        let expected_chord = (cv * cv + sv * sv * (5.0_f64.sqrt() / 3.0)).acos() / 4.0;
        assert!((chord_arcs[0] - expected_chord).abs() < 1e-11);
    }

    // Collect distinct outer endpoints (vertices) and confirm all 20 regular dodecahedron corners exist.
    let mut distinct_verts: Vec<Vec4> = Vec::new();
    for seg in wire.as_chunks::<4>().0 {
        for cand in [seg[0].0, seg[3].1] {
            if !distinct_verts
                .iter()
                .any(|v| (v.x - cand.x).abs() + (v.y - cand.y).abs() + (v.z - cand.z).abs() < 1.0)
            {
                distinct_verts.push(cand);
            }
        }
    }
    assert_eq!(distinct_verts.len(), 20);
    // Dodecahedron vertices come in both cubic (±1,±1,±1) and golden-ratio (0, ±φ, ±1/φ) families.
    assert!(
        distinct_verts
            .iter()
            .any(|v| v.x.abs() < 1e-6 && v.y.abs() > v.z.abs() * 2.0)
    );
    assert!(
        distinct_verts
            .iter()
            .any(|v| v.y.abs() < 1e-6 && v.z.abs() > v.x.abs() * 2.0)
    );
    assert!(
        distinct_verts
            .iter()
            .any(|v| v.z.abs() < 1e-6 && v.x.abs() > v.y.abs() * 2.0)
    );
    assert!(
        distinct_verts
            .iter()
            .any(|v| (v.x.abs() - v.y.abs()).abs() < 1e-6 && (v.y.abs() - v.z.abs()).abs() < 1e-6)
    );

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

    // closest_image_pair agrees with minimal_geodesic_distance and returns precomputed holonomy image.
    let p1 = Vec4 {
        x: r0 * 0.2,
        y: r0 * 0.1,
        z: 0.0,
        t: r0 * (1.0 - 0.05_f64).sqrt(),
    };
    let g_adj = neighbors[0];
    let p2_far = Vec4 {
        x: (g_adj.w * p1.x + g_adj.x * p1.t + g_adj.y * p1.z - g_adj.z * p1.y) / r0 * r0,
        y: (g_adj.w * p1.y - g_adj.x * p1.z + g_adj.y * p1.t + g_adj.z * p1.x) / r0 * r0,
        z: (g_adj.w * p1.z + g_adj.x * p1.y - g_adj.y * p1.x + g_adj.z * p1.t) / r0 * r0,
        t: (g_adj.w * p1.t - g_adj.x * p1.x - g_adj.y * p1.y - g_adj.z * p1.z) / r0 * r0,
    };
    let all_i_star = binary_icosahedral_group();
    let (rep_a, rep_b, d_pair) = topo
        .closest_image_pair(
            p1,
            p2_far,
            MetricSignature::Euclidean4D,
            Some(r0),
            Some(&all_i_star),
        )
        .unwrap();
    assert!((rep_a.x - p1.x).abs() < 1e-12);
    assert!(d_pair < 1e-9);
    assert!((rep_b.x - p1.x).abs() < 1e-8 && (rep_b.t - p1.t).abs() < 1e-8);

    // Non-zero separation pair matches minimal_geodesic_distance exactly.
    let p_offset = Vec4 {
        x: r0 * 0.25,
        y: r0 * 0.12,
        z: r0 * 0.04,
        t: r0 * (1.0 - 0.0785_f64).sqrt(),
    };
    let d_min_ref = topo
        .minimal_geodesic_distance(p_offset, p2_far, MetricSignature::Euclidean4D, Some(r0))
        .unwrap();
    let (_, _, d_pair_nz) = topo
        .closest_image_pair(
            p_offset,
            p2_far,
            MetricSignature::Euclidean4D,
            Some(r0),
            Some(&all_i_star),
        )
        .unwrap();
    assert!((d_pair_nz - d_min_ref).abs() < 1e-11);

    let torus = CompactTopologyConfig::FlatTorus3 {
        lx_mpc: 1000.0,
        ly_mpc: 1000.0,
        lz_mpc: 1000.0,
    };
    let ta = Vec4 {
        x: 490.0,
        y: 0.0,
        z: 0.0,
        t: 0.0,
    };
    let tb = Vec4 {
        x: -490.0,
        y: 10.0,
        z: 0.0,
        t: 0.0,
    };
    let (_, tb_near, d_torus) = torus
        .closest_image_pair(ta, tb, MetricSignature::Flat3D, None, None)
        .unwrap();
    assert!((tb_near.x - 510.0).abs() < 1e-12);
    assert!((d_torus - (20.0_f64.hypot(10.0))).abs() < 1e-12);
}
