//! Cosmology-invariant spatial indexing (`CatalogTileKey`), pure-Rust HEALPix RING geometry,
//! and camera frustum / hysteresis tile planning for streaming multi-million+ catalogs.
//!
//! Tiles are keyed exclusively in **observed sky + redshift space** $(\alpha, \delta, z)$ via
//! HEALPix RING pixelization (Górski et al. 2005, ApJ 622, 759) crossed with uniform redshift
//! shells $[z_{\mathrm{lo}}, z_{\mathrm{hi}})$ so that changing cosmological parameters
//! ($H_0, \Omega_m, \Omega_\Lambda$, curvature, Sandbox equations, or A/B models) never invalidates
//! cached tile observations.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use serde::{Deserialize, Serialize};

use crate::model::{CosmologyModel, ModelError};

/// Maximum supported HEALPix order ($N_{\mathrm{side}} = 256$, $786\,432$ pixels).
pub const MAX_SUPPORTED_HEALPIX_ORDER: u8 = 8;
/// Equatorial-polar transition latitude $|z| = |\sin\delta| = 2/3$ in HEALPix.
const HEALPIX_Z_TRANSITION: f64 = 2.0 / 3.0;
/// Maximum redshift supported when inverting $D_C(z) \to z$ for frustum shell mapping.
const MAX_SHELL_SEARCH_Z: f64 = 25.0;
/// Bisection steps for inverting monotonic comoving distance $D_C(z)$.
const DISTANCE_TO_Z_BISECTION_STEPS: usize = 36;
/// Safety factor multiplying pixel angular radius during conservative disc queries.
const DISC_PIXEL_RADIUS_SAFETY: f64 = 1.45;
/// Threshold distance ratio below which the camera frustum treats the sky center as full-sky ($4\pi$).
const ORIGIN_PROXIMITY_FRACTION: f64 = 0.08;

/// Runtime tiling, hysteresis, and memory-budget settings loaded from `v3/config/numerics.json`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TileConfig {
    /// Uniform redshift shell thickness $\Delta z > 0$ (dimensionless).
    pub z_shell_width: f64,
    /// Coarse all-sky HEALPix order ($0 \le \mathrm{base} \le \mathrm{max} \le 8$).
    pub base_healpix_order: u8,
    /// Finer detail HEALPix order unlocked as the camera zooms in.
    pub max_healpix_order: u8,
    /// Hysteresis retention multiplier $R_{\mathrm{keep}} / R_{\mathrm{load}} \ge 1$.
    pub hysteresis_keep_scale: f64,
    /// Fractional radial margin added around visible comoving distance bounds ($\ge 0$).
    pub radial_guard_fraction: f64,
    /// Maximum resident objects kept in the WASM tile cache ($\ge 1000$).
    pub max_resident_objects: usize,
    /// Maximum vertices streamed per slot to WebGL2 buffers ($\ge 1000$).
    pub max_gpu_points: usize,
    /// Maximum concurrent tile HTTP fetches ($1 \dots 8$).
    pub max_concurrent_requests: usize,
    /// Debounce delay in milliseconds after camera motion before replanning fetches.
    pub camera_debounce_ms: u32,
}

impl Default for TileConfig {
    fn default() -> Self {
        Self {
            z_shell_width: 0.25,
            base_healpix_order: 2,
            max_healpix_order: 4,
            hysteresis_keep_scale: 1.45,
            radial_guard_fraction: 0.25,
            max_resident_objects: 2_000_000,
            max_gpu_points: 2_000_000,
            max_concurrent_requests: 3,
            camera_debounce_ms: 150,
        }
    }
}

impl TileConfig {
    /// Validates tiling bounds and invariants using stable `error.config.*` i18n keys.
    pub fn validate(&self) -> Result<(), ModelError> {
        if !self.z_shell_width.is_finite() || self.z_shell_width <= 0.0 {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "tiling.z_shell_width".to_string()),
                    ("value", self.z_shell_width.to_string()),
                ],
            ));
        }
        if self.max_healpix_order > MAX_SUPPORTED_HEALPIX_ORDER {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "tiling.max_healpix_order".to_string()),
                    ("value", self.max_healpix_order.to_string()),
                ],
            ));
        }
        if self.base_healpix_order > self.max_healpix_order {
            return Err(ModelError::invalid_config(
                "error.config.invalid_bounds",
                vec![
                    ("name", "tiling.base_healpix_order".to_string()),
                    ("min", self.base_healpix_order.to_string()),
                    ("max", self.max_healpix_order.to_string()),
                ],
            ));
        }
        if !self.hysteresis_keep_scale.is_finite() || self.hysteresis_keep_scale < 1.0 {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "tiling.hysteresis_keep_scale".to_string()),
                    ("value", self.hysteresis_keep_scale.to_string()),
                ],
            ));
        }
        if !self.radial_guard_fraction.is_finite() || self.radial_guard_fraction < 0.0 {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "tiling.radial_guard_fraction".to_string()),
                    ("value", self.radial_guard_fraction.to_string()),
                ],
            ));
        }
        if self.max_resident_objects == 0 {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "tiling.max_resident_objects".to_string()),
                    ("value", self.max_resident_objects.to_string()),
                ],
            ));
        }
        if self.max_gpu_points == 0 {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "tiling.max_gpu_points".to_string()),
                    ("value", self.max_gpu_points.to_string()),
                ],
            ));
        }
        if self.max_concurrent_requests == 0 {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "tiling.max_concurrent_requests".to_string()),
                    ("value", self.max_concurrent_requests.to_string()),
                ],
            ));
        }
        Ok(())
    }
}

/// Unique cosmology-invariant key identifying one `(sky HEALPix pixel × redshift shell × LOD)` tile.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CatalogTileKey {
    /// Catalog source identifier (e.g. `"sdss_galaxy"`, `"desi_dr1_qso"`).
    pub source_id: String,
    /// Deterministic fingerprint of active server-side filter bounds (`zMin`, `zMax`, etc.).
    pub filters_hash: String,
    /// HEALPix order ($N_{\mathrm{side}} = 2^{\mathrm{healpix\_order}}$).
    pub healpix_order: u8,
    /// HEALPix RING pixel index in $[0, 12 N_{\mathrm{side}}^2)$.
    pub pix_id: u64,
    /// Zero-based redshift shell index covering $[z_{\mathrm{shell}} \Delta z, (z_{\mathrm{shell}}+1) \Delta z)$.
    pub z_shell_idx: u32,
    /// Level-of-detail tier (`0` = coarse all-sky / brightest sample, `1+` = refined detail).
    pub lod_tier: u8,
}

impl CatalogTileKey {
    /// Validates `healpix_order` against `max_order`, `pix_id` against $12 N_{\mathrm{side}}^2$,
    /// and ensures `source_id` is non-empty.
    pub fn validate(&self, max_order: u8) -> Result<(), &'static str> {
        if self.source_id.trim().is_empty() || self.filters_hash.trim().is_empty() {
            return Err("error.tile.invalid_key");
        }
        if self.healpix_order > max_order || self.healpix_order > MAX_SUPPORTED_HEALPIX_ORDER {
            return Err("error.tile.invalid_order");
        }
        let npix = npix_for_order(self.healpix_order)?;
        if self.pix_id >= npix {
            return Err("error.tile.invalid_pixel");
        }
        Ok(())
    }

    /// Returns a filesystem- and cache-safe canonical string key.
    pub fn canonical_id(&self) -> String {
        format!(
            "{}:{}:o{}_p{}:z{}:l{}",
            self.source_id,
            self.filters_hash,
            self.healpix_order,
            self.pix_id,
            self.z_shell_idx,
            self.lod_tier
        )
    }

    /// Returns the half-open redshift interval `[z_lo, z_hi)` spanned by this shell.
    pub fn z_bounds(&self, shell_width: f64) -> (f64, f64) {
        let z_lo = (self.z_shell_idx as f64) * shell_width;
        let z_hi = ((self.z_shell_idx + 1) as f64) * shell_width;
        (z_lo, z_hi)
    }
}

/// HEALPix pixel cone geometry in ICRS equatorial degrees for server ADQL/SQL queries.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TileSkyConeDeg {
    /// Pixel center right ascension $\alpha$, in degrees in $[0, 360)$.
    pub ra_deg: f64,
    /// Pixel center declination $\delta$, in degrees in $[-90, +90]$.
    pub dec_deg: f64,
    /// Conservative circumscribed cone radius covering the HEALPix diamond, in degrees.
    pub cone_radius_deg: f64,
    /// Lower redshift bound of the shell (inclusive).
    pub z_lo: f64,
    /// Upper redshift bound of the shell (exclusive).
    pub z_hi: f64,
}

/// Candidate tile returned by [`plan_camera_tiles`], ordered by fetch priority.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedTile {
    /// Cosmology-invariant tile identifier.
    pub key: CatalogTileKey,
    /// Equivalent equatorial cone + redshift shell bounds for server queries.
    pub query_cone: TileSkyConeDeg,
    /// Angular distance between the tile center and the camera view axis, in degrees.
    pub angular_offset_deg: f64,
    /// Lower is fetched earlier (`lod_tier`, angular offset, and radial proximity combined).
    pub priority_score: f64,
}

/// Complete camera frustum tiling plan separating acquisition ($R_{\mathrm{load}}$) and
/// hysteresis retention ($R_{\mathrm{keep}}$).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraTilePlan {
    /// Active detail HEALPix order chosen from current camera zoom / apparent scale.
    pub active_order: u8,
    /// Effective observed sky center right ascension (degrees).
    pub load_center_ra_deg: f64,
    /// Effective observed sky center declination (degrees).
    pub load_center_dec_deg: f64,
    /// Acquisition sky cone radius (degrees, $180^\circ$ = full sky).
    pub load_radius_deg: f64,
    /// Retention sky cone radius $R_{\mathrm{keep}} \ge R_{\mathrm{load}}$ (degrees).
    pub keep_radius_deg: f64,
    /// Minimum acquisition redshift bound derived from camera depth + radial margin.
    pub load_z_min: f64,
    /// Maximum acquisition redshift bound derived from camera depth + radial margin.
    pub load_z_max: f64,
    /// Minimum hysteresis retention redshift bound.
    pub keep_z_min: f64,
    /// Maximum hysteresis retention redshift bound.
    pub keep_z_max: f64,
    /// Ordered list of tiles inside $R_{\mathrm{load}}$ (coarse LOD 0 first, then center-out).
    pub load_tiles: Vec<PlannedTile>,
    /// Canonical tile IDs inside $R_{\mathrm{keep}}$ that must NOT be evicted while moving nearby.
    pub keep_tile_ids: Vec<String>,
}

/// Camera state in 3D scene Mpc + user filter domain passed from the frontend.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraFrustumRequest {
    /// Orbit target `[x, y, z]` in Mpc (`[0, 0, 0]` for standard Earth-centered orbit).
    pub target_xyz: [f64; 3],
    /// Camera eye `[x, y, z]` in Mpc.
    pub eye_xyz: [f64; 3],
    /// Orbit distance from eye to target, in Mpc.
    pub camera_distance_mpc: f64,
    /// Vertical perspective field of view, in radians.
    pub fov_y_rad: f64,
    /// Viewport aspect ratio `width / height` ($> 0$).
    pub aspect: f64,
    /// User-configured lower redshift bound (inclusive).
    pub filter_z_min: f64,
    /// User-configured upper redshift bound (exclusive/inclusive upper bound).
    pub filter_z_max: f64,
    /// Whether the viewport is displaying all 6 orthogonal projections simultaneously.
    pub six_views: bool,
}

/// Returns HEALPix $N_{\mathrm{side}} = 2^{\mathrm{order}}$ for `order <= 8`.
pub fn nside_for_order(order: u8) -> Result<u64, &'static str> {
    if order > MAX_SUPPORTED_HEALPIX_ORDER {
        return Err("error.tile.invalid_order");
    }
    Ok(1u64 << order)
}

/// Returns total HEALPix pixel count $N_{\mathrm{pix}} = 12 N_{\mathrm{side}}^2$.
pub fn npix_for_order(order: u8) -> Result<u64, &'static str> {
    let nside = nside_for_order(order)?;
    Ok(12 * nside * nside)
}

/// Conservative circumscribed angular radius (radians) of one HEALPix pixel at `nside`.
///
/// The equal-area radius is $\theta_{\mathrm{eq}} = \sqrt{\pi / (3 N_{\mathrm{side}}^2)}$;
/// multiplying by [`DISC_PIXEL_RADIUS_SAFETY`] covers the longest polar diamond semi-diagonal.
pub fn pixel_bounding_radius_rad(nside: u64) -> f64 {
    let eq_rad = (PI / (3.0 * (nside as f64) * (nside as f64))).sqrt();
    (eq_rad * DISC_PIXEL_RADIUS_SAFETY).min(PI)
}

/// Wraps an angle in radians into $[0, 2\pi)$.
#[inline]
fn wrap_tau(rad: f64) -> f64 {
    let mut wrapped = rad.rem_euclid(TAU);
    if wrapped >= TAU {
        wrapped = 0.0;
    }
    wrapped
}

/// Maps equatorial sky coordinates `(ra_rad, dec_rad)` (ICRS, radians) to a HEALPix RING pixel index.
pub fn ang2pix_ring(nside: u64, ra_rad: f64, dec_rad: f64) -> Result<u64, &'static str> {
    if nside == 0 || !nside.is_power_of_two() || !ra_rad.is_finite() || !dec_rad.is_finite() {
        return Err("error.tile.invalid_pixel");
    }
    let dec = dec_rad.clamp(-FRAC_PI_2, FRAC_PI_2);
    let z = dec.sin();
    let za = z.abs();
    let phi = wrap_tau(ra_rad);
    let tt = phi / FRAC_PI_2; // [0, 4)

    let npix = 12 * nside * nside;
    let ncap = 2 * nside * (nside - 1);

    if za <= HEALPIX_Z_TRANSITION {
        // Equatorial belt (|sin(dec)| <= 2/3).
        let nside_f = nside as f64;
        let temp1 = nside_f * (0.5 + tt);
        let temp2 = nside_f * 0.75 * z;
        let jp = (temp1 - temp2).floor() as i64;
        let jm = (temp1 + temp2).floor() as i64;
        let ir = (nside as i64) + 1 + jp - jm; // 1 ..= 2*nside + 1 (1 = ring nside)
        let kshift = 1 - (ir & 1);
        let ip_raw = (jp + jm - (nside as i64) + kshift + 1) / 2;
        let nl4 = (4 * nside) as i64;
        let ip = ip_raw.rem_euclid(nl4) as u64;
        Ok(ncap + ((ir - 1) as u64) * 4 * nside + ip)
    } else {
        // North and south polar caps (|sin(dec)| > 2/3).
        let tp = tt - tt.floor();
        let tmp = (nside as f64) * (3.0 * (1.0 - za).max(0.0)).sqrt();
        let jp = (tp * tmp).floor() as u64;
        let jm = ((1.0 - tp) * tmp).floor() as u64;
        let ir = (jp + jm + 1).clamp(1, nside);
        let ring_pix = 4 * ir;
        let ip = ((tt * (ir as f64)).floor() as u64) % ring_pix;
        if z > 0.0 {
            Ok(2 * ir * (ir - 1) + ip)
        } else {
            Ok(npix - 2 * ir * (ir + 1) + ip)
        }
    }
}

/// Maps a HEALPix RING pixel index `pix_id` at resolution `nside` back to center `(ra_rad, dec_rad)`.
pub fn pix2ang_ring(nside: u64, pix_id: u64) -> Result<(f64, f64), &'static str> {
    if nside == 0 || !nside.is_power_of_two() {
        return Err("error.tile.invalid_pixel");
    }
    let npix = 12 * nside * nside;
    if pix_id >= npix {
        return Err("error.tile.invalid_pixel");
    }
    let ncap = 2 * nside * (nside - 1);
    let nside_f = nside as f64;

    if pix_id < ncap {
        // North polar cap.
        let iph = pix_id + 1;
        let ph = 0.5 * (iph as f64);
        let mut iring = ((ph - ph.sqrt().floor()).sqrt().floor() as u64).max(1);
        while 2 * iring * (iring + 1) < iph {
            iring += 1;
        }
        while 2 * iring * (iring - 1) >= iph {
            iring -= 1;
        }
        let iphi = iph - 2 * iring * (iring - 1);
        let z = (1.0 - ((iring * iring) as f64) / (3.0 * nside_f * nside_f)).clamp(-1.0, 1.0);
        let phi = ((iphi as f64) - 0.5) * FRAC_PI_2 / (iring as f64);
        Ok((wrap_tau(phi), z.asin()))
    } else if pix_id < npix - ncap {
        // Equatorial belt (includes boundary rings at z = +-2/3).
        let ip = pix_id - ncap;
        let nl4 = 4 * nside;
        let iring = ip / nl4 + nside;
        let iphi = (ip % nl4) + 1;
        let fodd = if (iring + nside) % 2 == 1 { 1.0 } else { 0.5 };
        let z = ((2 * nside) as f64 - (iring as f64)) * 2.0 / (3.0 * nside_f);
        let phi = ((iphi as f64) - fodd) * FRAC_PI_2 / nside_f;
        Ok((wrap_tau(phi), z.clamp(-1.0, 1.0).asin()))
    } else {
        // South polar cap.
        let ip = npix - pix_id;
        let ph = 0.5 * (ip as f64);
        let mut iring = ((ph - ph.sqrt().floor()).sqrt().floor() as u64).max(1);
        while 2 * iring * (iring + 1) < ip {
            iring += 1;
        }
        while 2 * iring * (iring - 1) >= ip {
            iring -= 1;
        }
        let iphi = 4 * iring + 1 - (ip - 2 * iring * (iring - 1));
        let z = (-1.0 + ((iring * iring) as f64) / (3.0 * nside_f * nside_f)).clamp(-1.0, 1.0);
        let phi = ((iphi as f64) - 0.5) * FRAC_PI_2 / (iring as f64);
        Ok((wrap_tau(phi), z.asin()))
    }
}

/// Converts `(ra_rad, dec_rad)` to a unit vector on $S^2$.
pub fn radec_to_unit_vec3(ra_rad: f64, dec_rad: f64) -> [f64; 3] {
    let (sin_dec, cos_dec) = dec_rad.sin_cos();
    let (sin_ra, cos_ra) = ra_rad.sin_cos();
    [cos_dec * cos_ra, cos_dec * sin_ra, sin_dec]
}

/// Returns the unit vector center of HEALPix RING pixel `pix_id`.
pub fn pix2vec_ring(nside: u64, pix_id: u64) -> Result<[f64; 3], &'static str> {
    let (ra, dec) = pix2ang_ring(nside, pix_id)?;
    Ok(radec_to_unit_vec3(ra, dec))
}

/// Returns all HEALPix RING pixel IDs whose pixel footprint intersects the spherical cone
/// centered at `(center_ra_rad, center_dec_rad)` with angular radius `radius_rad`.
pub fn query_disc_ring(
    nside: u64,
    center_ra_rad: f64,
    center_dec_rad: f64,
    radius_rad: f64,
) -> Result<Vec<u64>, &'static str> {
    if nside == 0 || !nside.is_power_of_two() || !radius_rad.is_finite() || radius_rad < 0.0 {
        return Err("error.tile.invalid_pixel");
    }
    let npix = 12 * nside * nside;
    if radius_rad >= PI {
        return Ok((0..npix).collect());
    }
    let center = radec_to_unit_vec3(center_ra_rad, center_dec_rad);
    let eff_radius = (radius_rad + pixel_bounding_radius_rad(nside)).min(PI);
    let cos_thresh = eff_radius.cos();

    let mut out = Vec::new();
    for pix_id in 0..npix {
        let pvec = pix2vec_ring(nside, pix_id)?;
        let dot = center[0] * pvec[0] + center[1] * pvec[1] + center[2] * pvec[2];
        if dot >= cos_thresh {
            out.push(pix_id);
        }
    }
    Ok(out)
}

/// Converts a unit Cartesian vector in the observer equatorial frame back to `(ra_rad, dec_rad)`.
pub fn vec3_to_radec(v: [f64; 3]) -> (f64, f64) {
    let norm = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if norm <= f64::EPSILON {
        return (0.0, 0.0);
    }
    let z = (v[2] / norm).clamp(-1.0, 1.0);
    let dec = z.asin();
    let ra = wrap_tau(v[1].atan2(v[0]));
    (ra, dec)
}

/// Numerically inverts $D_C(z)$ to redshift $z$ on $[z_{\min}, z_{\max}]$ via monotonic bisection.
fn invert_comoving_distance_to_z(
    model: &dyn CosmologyModel,
    target_dc_mpc: f64,
    z_min: f64,
    z_max: f64,
) -> f64 {
    if !target_dc_mpc.is_finite() || target_dc_mpc <= 0.0 {
        return z_min;
    }
    let Ok(Some(dc_hi)) = model.comoving_distance_at(z_max) else {
        return z_max;
    };
    if !dc_hi.is_finite() || target_dc_mpc >= dc_hi {
        return z_max;
    }
    let mut lo = z_min.max(0.0);
    let mut hi = z_max;
    for _ in 0..DISTANCE_TO_Z_BISECTION_STEPS {
        let mid = 0.5 * (lo + hi);
        match model.comoving_distance_at(mid) {
            Ok(Some(dc_mid)) if dc_mid.is_finite() && dc_mid < target_dc_mpc => lo = mid,
            _ => hi = mid,
        }
    }
    0.5 * (lo + hi)
}

/// Selects the detail HEALPix order between `base_healpix_order` and `max_healpix_order`
/// based on the effective angular half-cone radius in radians.
pub fn select_healpix_order_for_cone(cone_radius_rad: f64, cfg: &TileConfig) -> u8 {
    if !cone_radius_rad.is_finite() || cone_radius_rad >= FRAC_PI_2 {
        return cfg.base_healpix_order;
    }
    // Aim for ~4–8 pixels across the visible cone diameter while clamping to configured bounds.
    let target_pix_rad = (cone_radius_rad / 4.0).max(1e-4);
    let mut chosen = cfg.base_healpix_order;
    for order in cfg.base_healpix_order..=cfg.max_healpix_order {
        let nside = 1u64 << order;
        if pixel_bounding_radius_rad(nside) <= target_pix_rad {
            chosen = order;
            break;
        }
        chosen = order;
    }
    chosen
}

/// Plans priority-ordered acquisition tiles inside $R_{\mathrm{load}}$ and protected hysteresis keys
/// inside $R_{\mathrm{keep}}$ in cosmology-invariant $(RA, Dec, z)$ space.
pub fn plan_camera_tiles(
    model: &dyn CosmologyModel,
    cfg: &TileConfig,
    source_id: &str,
    filters_hash: &str,
    req: &CameraFrustumRequest,
) -> Result<CameraTilePlan, &'static str> {
    cfg.validate().map_err(|err| err.i18n_key())?;
    if source_id.trim().is_empty() || filters_hash.trim().is_empty() {
        return Err("error.tile.invalid_key");
    }

    let z_filter_lo = req.filter_z_min.max(0.0);
    let z_filter_hi = req.filter_z_max.max(z_filter_lo + cfg.z_shell_width * 0.1);
    let z_search_max = z_filter_hi.min(MAX_SHELL_SEARCH_Z);

    let target_r_mpc =
        (req.target_xyz[0].powi(2) + req.target_xyz[1].powi(2) + req.target_xyz[2].powi(2)).sqrt();
    let cam_dist = req.camera_distance_mpc.max(1.0);
    let half_fov_y = (req.fov_y_rad * 0.5).clamp(0.05, FRAC_PI_2 - 0.05);
    let aspect = req.aspect.clamp(0.25, 4.0);
    let frustum_half_angle = (half_fov_y.tan() * (1.0 + aspect * aspect).sqrt()).atan();

    // Determine visible radial span centered around the camera target.
    let frustum_span_mpc = cam_dist * frustum_half_angle.tan().max(0.25);
    let load_d_min = (target_r_mpc - frustum_span_mpc * (1.0 + cfg.radial_guard_fraction)).max(0.0);
    let load_d_max = target_r_mpc + frustum_span_mpc * (1.0 + cfg.radial_guard_fraction);

    let keep_span =
        frustum_span_mpc * (1.0 + cfg.radial_guard_fraction) * cfg.hysteresis_keep_scale;
    let keep_d_min = (target_r_mpc - keep_span).max(0.0);
    let keep_d_max = target_r_mpc + keep_span;

    // Sky cone seen from the coordinate origin enclosing the target region.
    let (center_ra_rad, center_dec_rad, load_cone_rad) =
        if req.six_views || target_r_mpc <= frustum_span_mpc * (1.0 + ORIGIN_PROXIMITY_FRACTION) {
            // When the origin (observer/Earth) lies inside the visible sphere, the full 4π sky is visible.
            let eye_dir = [-req.eye_xyz[0], -req.eye_xyz[1], -req.eye_xyz[2]];
            let (ra, dec) = vec3_to_radec(eye_dir);
            (ra, dec, PI)
        } else {
            let (ra, dec) = vec3_to_radec(req.target_xyz);
            let sin_theta = (frustum_span_mpc / target_r_mpc).clamp(0.0, 1.0);
            (ra, dec, sin_theta.asin().min(PI))
        };

    let keep_cone_rad = (load_cone_rad * cfg.hysteresis_keep_scale).min(PI);
    let active_order = select_healpix_order_for_cone(load_cone_rad, cfg);

    let load_z_min = invert_comoving_distance_to_z(model, load_d_min, z_filter_lo, z_search_max)
        .max(z_filter_lo);
    let load_z_max = invert_comoving_distance_to_z(model, load_d_max, z_filter_lo, z_search_max)
        .min(z_filter_hi)
        .max(load_z_min);
    let keep_z_min = invert_comoving_distance_to_z(model, keep_d_min, z_filter_lo, z_search_max)
        .max(z_filter_lo);
    let keep_z_max = invert_comoving_distance_to_z(model, keep_d_max, z_filter_lo, z_search_max)
        .min(z_filter_hi)
        .max(keep_z_min);

    let shell_range = |z_lo: f64, z_hi: f64| -> (u32, u32) {
        let lo_idx = (z_lo / cfg.z_shell_width).floor().max(0.0) as u32;
        let hi_idx = ((z_hi / cfg.z_shell_width).ceil().max(1.0) as u32).saturating_sub(1);
        (lo_idx, hi_idx.max(lo_idx))
    };

    let (load_shell_lo, load_shell_hi) = shell_range(load_z_min, load_z_max);
    let (keep_shell_lo, keep_shell_hi) = shell_range(keep_z_min, keep_z_max);
    let full_sky_centered =
        req.six_views || target_r_mpc <= frustum_span_mpc * (1.0 + ORIGIN_PROXIMITY_FRACTION);
    let target_z_mid = if full_sky_centered {
        z_filter_lo
    } else {
        0.5 * (load_z_min + load_z_max)
    };
    let center_vec = radec_to_unit_vec3(center_ra_rad, center_dec_rad);

    let mut load_tiles = Vec::new();
    let mut keep_tile_ids = Vec::new();

    // Helper generating planned tiles + keep IDs for one LOD order.
    let mut collect_order = |order: u8, lod_tier: u8| -> Result<(), &'static str> {
        let nside = nside_for_order(order)?;
        let cone_deg_pad = pixel_bounding_radius_rad(nside).to_degrees();

        let load_pixels = query_disc_ring(nside, center_ra_rad, center_dec_rad, load_cone_rad)?;
        for pix_id in load_pixels {
            let (pix_ra, pix_dec) = pix2ang_ring(nside, pix_id)?;
            let pvec = radec_to_unit_vec3(pix_ra, pix_dec);
            let dot = (center_vec[0] * pvec[0] + center_vec[1] * pvec[1] + center_vec[2] * pvec[2])
                .clamp(-1.0, 1.0);
            let ang_offset_deg = dot.acos().to_degrees();

            for shell_idx in load_shell_lo..=load_shell_hi {
                let key = CatalogTileKey {
                    source_id: source_id.to_string(),
                    filters_hash: filters_hash.to_string(),
                    healpix_order: order,
                    pix_id,
                    z_shell_idx: shell_idx,
                    lod_tier,
                };
                let (raw_lo, raw_hi) = key.z_bounds(cfg.z_shell_width);
                let z_lo = raw_lo.max(z_filter_lo);
                let z_hi = raw_hi.min(z_filter_hi);
                if z_hi <= z_lo {
                    continue;
                }
                let z_mid = 0.5 * (z_lo + z_hi);
                // Prioritize populated nearby shells before distant high-z shells when viewing full sky.
                let priority_score = (lod_tier as f64) * 1000.0
                    + (z_mid - target_z_mid).abs() * 60.0
                    + ang_offset_deg;
                load_tiles.push(PlannedTile {
                    key,
                    query_cone: TileSkyConeDeg {
                        ra_deg: pix_ra.to_degrees(),
                        dec_deg: pix_dec.to_degrees(),
                        cone_radius_deg: cone_deg_pad,
                        z_lo,
                        z_hi,
                    },
                    angular_offset_deg: ang_offset_deg,
                    priority_score,
                });
            }
        }

        let keep_pixels = query_disc_ring(nside, center_ra_rad, center_dec_rad, keep_cone_rad)?;
        for pix_id in keep_pixels {
            for shell_idx in keep_shell_lo..=keep_shell_hi {
                let key = CatalogTileKey {
                    source_id: source_id.to_string(),
                    filters_hash: filters_hash.to_string(),
                    healpix_order: order,
                    pix_id,
                    z_shell_idx: shell_idx,
                    lod_tier,
                };
                keep_tile_ids.push(key.canonical_id());
            }
        }
        Ok(())
    };

    // Always maintain coarse all-sky LOD 0 + finer active_order LOD 1 when zoomed in.
    collect_order(cfg.base_healpix_order, 0)?;
    if active_order > cfg.base_healpix_order {
        collect_order(active_order, 1)?;
    }

    load_tiles.sort_by(|a, b| {
        a.priority_score
            .partial_cmp(&b.priority_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    Ok(CameraTilePlan {
        active_order,
        load_center_ra_deg: center_ra_rad.to_degrees(),
        load_center_dec_deg: center_dec_rad.to_degrees(),
        load_radius_deg: load_cone_rad.to_degrees(),
        keep_radius_deg: keep_cone_rad.to_degrees(),
        load_z_min,
        load_z_max,
        keep_z_min,
        keep_z_max,
        load_tiles,
        keep_tile_ids,
    })
}
