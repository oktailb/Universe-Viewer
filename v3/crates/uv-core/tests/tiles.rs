//! Tests for pure-Rust HEALPix RING indexing, CatalogTileKey invariance, and camera frustum planning.

use std::collections::HashSet;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use uv_core::config::NumericsConfig;
use uv_core::models::flrw::FlrwModel;
use uv_core::models::tired_light::TiredLightModel;
use uv_core::tiles::{
    CameraFrustumRequest, CatalogTileKey, TileConfig, ang2pix_ring, npix_for_order,
    nside_for_order, pix2ang_ring, plan_camera_tiles, query_disc_ring, radec_to_unit_vec3,
};

#[test]
fn healpix_ring_roundtrip_is_exact_bijection_across_orders() {
    for order in 0..=4u8 {
        let nside = nside_for_order(order).unwrap();
        let npix = npix_for_order(order).unwrap();
        assert_eq!(npix, 12 * nside * nside);

        let mut seen = HashSet::with_capacity(npix as usize);
        for pix_id in 0..npix {
            let (ra, dec) = pix2ang_ring(nside, pix_id).unwrap();
            assert!((0.0..TAU).contains(&ra), "ra out of [0, 2pi): {ra}");
            assert!(
                (-FRAC_PI_2..=FRAC_PI_2).contains(&dec),
                "dec out of [-pi/2, pi/2]: {dec}"
            );
            let roundtrip = ang2pix_ring(nside, ra, dec).unwrap();
            assert_eq!(
                roundtrip, pix_id,
                "order={order}, nside={nside}, pix={pix_id}, ra={ra}, dec={dec}"
            );
            assert!(seen.insert(roundtrip));
        }
        assert_eq!(seen.len(), npix as usize);
    }
}

#[test]
fn query_disc_covers_center_and_matches_full_sky_at_pi() {
    let nside = nside_for_order(3).unwrap();
    let npix = npix_for_order(3).unwrap();

    let all_sky = query_disc_ring(nside, 0.3, -0.4, PI).unwrap();
    assert_eq!(all_sky.len(), npix as usize);

    // Every sample point inside a 12-degree cone must land inside one of the returned pixels.
    let center_ra = 1.9;
    let center_dec = 0.65;
    let radius = 12.0_f64.to_radians();
    let cone_pixels: HashSet<u64> = query_disc_ring(nside, center_ra, center_dec, radius)
        .unwrap()
        .into_iter()
        .collect();
    let center_pix = ang2pix_ring(nside, center_ra, center_dec).unwrap();
    assert!(cone_pixels.contains(&center_pix));

    let cvec = radec_to_unit_vec3(center_ra, center_dec);
    for i in 0..1000 {
        let ra = (i as f64 * 0.61803398875).fract() * TAU;
        let sin_dec = -1.0 + 2.0 * ((i as f64 + 0.5) / 1000.0);
        let dec = sin_dec.asin();
        let pvec = radec_to_unit_vec3(ra, dec);
        let sep = (cvec[0] * pvec[0] + cvec[1] * pvec[1] + cvec[2] * pvec[2])
            .clamp(-1.0, 1.0)
            .acos();
        if sep <= radius {
            let pix = ang2pix_ring(nside, ra, dec).unwrap();
            assert!(
                cone_pixels.contains(&pix),
                "sample point at sep={} rad landed in pix={pix} missing from disc query",
                sep
            );
        }
    }
}

#[test]
fn camera_tile_plan_separates_load_and_hysteresis_keep_envelopes() {
    let cfg = NumericsConfig::default_preset().unwrap().tiling;
    let model = FlrwModel::new_planck18();
    // Zoomed off-center target at ~3000 Mpc looking toward RA ~ 60 deg, Dec ~ 15 deg.
    let target_r = 3000.0_f64;
    let ra = 60.0_f64.to_radians();
    let dec = 15.0_f64.to_radians();
    let req = CameraFrustumRequest {
        target_xyz: [
            target_r * dec.cos() * ra.cos(),
            target_r * dec.cos() * ra.sin(),
            target_r * dec.sin(),
        ],
        eye_xyz: [
            (target_r + 800.0) * dec.cos() * ra.cos(),
            (target_r + 800.0) * dec.cos() * ra.sin(),
            (target_r + 800.0) * dec.sin(),
        ],
        camera_distance_mpc: 800.0,
        fov_y_rad: PI / 3.0,
        aspect: 16.0 / 9.0,
        filter_z_min: 0.0,
        filter_z_max: 4.0,
        six_views: false,
    };

    let plan = plan_camera_tiles(&model, &cfg, "sdss_galaxy", "z0_4", &req).unwrap();
    assert!(plan.active_order > cfg.base_healpix_order);
    assert!(plan.keep_radius_deg >= plan.load_radius_deg);
    assert!(plan.keep_z_min <= plan.load_z_min);
    assert!(plan.keep_z_max >= plan.load_z_max);
    assert!(!plan.load_tiles.is_empty());

    // Coarse LOD 0 tiles must be scheduled before refined LOD 1 tiles.
    let first_lod1 = plan.load_tiles.iter().position(|t| t.key.lod_tier == 1);
    let last_lod0 = plan.load_tiles.iter().rposition(|t| t.key.lod_tier == 0);
    assert!(first_lod1.is_some() && last_lod0.is_some());
    assert!(last_lod0.unwrap() < first_lod1.unwrap());

    // Every loaded tile must also be protected inside the keep hysteresis set.
    let keep_set: HashSet<&str> = plan.keep_tile_ids.iter().map(String::as_str).collect();
    for tile in &plan.load_tiles {
        assert!(keep_set.contains(tile.key.canonical_id().as_str()));
    }
    assert!(plan.keep_tile_ids.len() >= plan.load_tiles.len());
}

#[test]
fn tile_keys_remain_cosmology_invariant_when_switching_models() {
    let cfg = TileConfig::default();
    let flrw = FlrwModel::new_planck18();
    let tl = TiredLightModel::new();

    let key = CatalogTileKey {
        source_id: "sdss_qso".to_string(),
        filters_hash: "f01".to_string(),
        healpix_order: 2,
        pix_id: 17,
        z_shell_idx: 3,
        lod_tier: 0,
    };
    key.validate(cfg.max_healpix_order).unwrap();
    let (z_lo, z_hi) = key.z_bounds(cfg.z_shell_width);
    assert!((z_lo - 0.75).abs() < 1e-12);
    assert!((z_hi - 1.00).abs() < 1e-12);

    // Same camera frustum coordinates can still plan overlapping observed-space keys across models
    // without renaming any CatalogTileKey canonical identifier.
    let req = CameraFrustumRequest {
        target_xyz: [0.0, 0.0, 0.0],
        eye_xyz: [6000.0, 0.0, 0.0],
        camera_distance_mpc: 6000.0,
        fov_y_rad: PI / 3.0,
        aspect: 1.5,
        filter_z_min: 0.0,
        filter_z_max: 2.0,
        six_views: false,
    };
    let p_flrw = plan_camera_tiles(&flrw, &cfg, "sdss_qso", "f01", &req).unwrap();
    let p_tl = plan_camera_tiles(&tl, &cfg, "sdss_qso", "f01", &req).unwrap();
    assert!(!p_flrw.load_tiles.is_empty());
    assert!(!p_tl.load_tiles.is_empty());
    assert!(
        p_flrw.load_tiles[0]
            .key
            .canonical_id()
            .starts_with("sdss_qso:f01:")
    );
}
