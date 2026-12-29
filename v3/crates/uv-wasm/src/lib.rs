//! `uv-wasm` — WebAssembly bridge exposing `uv-core` to the TypeScript / WebGL frontend.
//!
//! All errors exposed to JavaScript carry stable English i18n keys matching
//! `v3/config/i18n/` rather than hardcoded user-facing prose.

use std::cell::RefCell;

mod errors;
mod session_diagnostics;
mod session_geometry;
mod session_io;
mod session_topology;
mod tile_registry;
mod tiled_session;
mod types;

use errors::{SessionError, catalog_error_to_js, key_error_to_js};
pub use types::{
    CatalogObjectInfo, CatalogReportSummary, ClosureStateDto, EarthMarker, GeodesicMeasurement,
    ModelInfo, SelectionMetadata, SelectionResult, SelectionSummary, SessionReportMetadata,
    SlotDomainStatus, TileGpuPayloadHandle, TileGpuPayloadMeta, TopologyStatus,
};
use wasm_bindgen::prelude::*;

use crate::tile_registry::TileRegistry;
use uv_core::catalog::{Catalog, CatalogFormat, CatalogObject, parse_catalog, parse_fits_bytes};
use uv_core::columnar::{
    export_objects_arrow_ipc, export_objects_uvcol, is_columnar_magic, parse_columnar_bytes,
};
use uv_core::config::{CustomModelConfig, NumericsConfig, PhysicalConstants};
use uv_core::geometry::{
    CompactTopologyConfig, MetricSignature, ObserverFrame, Projection3D, ProjectionBasis, Vec4,
    ViewKind, project_4d_to_3d,
};
use uv_core::model::{CosmologyModel, ModelError, ModelRegistry, ParameterSpec};
use uv_core::models::custom::{CustomEquationModel, SANDBOX_MODEL_ID};
use uv_core::numerics::{DistanceTable, IsotropicConeConfig};
use uv_core::sandbox::{EquationProgram, EquationSource};
use uv_core::tiles::{CameraFrustumRequest, CatalogTileKey};

/// Slot identifier for model A in comparative A/B mode.
const SLOT_A: &str = "A";
/// Slot identifier for model B in comparative A/B mode.
const SLOT_B: &str = "B";
/// Default model ID assigned to slot A.
const DEFAULT_MODEL_A_ID: &str = "flrw_lcdm";
/// Default model ID assigned to slot B.
const DEFAULT_MODEL_B_ID: &str = "tired_light";
/// Default Hubble parameter bounds for the live Sandbox model (km/s/Mpc).
const SANDBOX_H0_MIN: f64 = 10.0;
const SANDBOX_H0_MAX: f64 = 200.0;
const SANDBOX_H0_STEP: f64 = 0.1;

/// Accepted format string aliases for `load_catalog`.
const FORMAT_ASCII: &str = "ascii_legacy";
const FORMAT_CSV: &str = "csv";
const FORMAT_TSV: &str = "tsv";
const FORMAT_VOTABLE: &str = "votable_xml";
const FORMAT_JSON: &str = "json";
const FORMAT_HTML: &str = "html";
const FORMAT_HTM: &str = "htm";
const FORMAT_FITS: &str = "fits";
const FORMAT_UVCOL: &str = "uvcol";
const FORMAT_ARROW: &str = "arrow";

/// Flat float32 components per embedded 3D point `(x, y, z)`.
const STRIDE_XYZ: usize = 3;
/// Flat float32 components per embedded 4D point `(x, y, z, t)`.
const STRIDE_XYZT: usize = 4;
/// Flat float32 components per 2D projected point `(x, y)`.
const STRIDE_XY: usize = 2;
/// Ordered list of the six historical Universe Viewer orthogonal projections.
const SIX_VIEWS: [ViewKind; 6] = [
    ViewKind::Edge1,
    ViewKind::Edge2,
    ViewKind::Edge3,
    ViewKind::Front1,
    ViewKind::Front2,
    ViewKind::Front3,
];

/// Suffix appended to default Sandbox ID when targeting slot B.
const SANDBOX_SLOT_B_ID: &str = "sandbox_custom_b";
/// Projection mode string tokens for 4D -> 3D viewport rendering.
const PROJ_ORTHOGONAL: &str = "orthogonal";
const PROJ_STEREOGRAPHIC: &str = "stereographic";
const PROJ_GNOMONIC: &str = "gnomonic";
/// Radial distance embedding mode string tokens (`d_C(z)` vs `d_A(z)`).
const RADIAL_COMOVING: &str = "comoving";
const RADIAL_ANGULAR: &str = "angular_diameter";
/// Compact quotient topology string tokens.
const TOPO_NONE: &str = "none";
const TOPO_FLAT_TORUS: &str = "flat_torus";
const TOPO_POINCARE_S3: &str = "poincare_s3";
/// Default total replica point budget when capping dense catalogs in visualization buffers.
const DEFAULT_MAX_REPLICA_POINTS: usize = 60_000;
/// Number of adjacent quotient cells in $T^3$ and Poincaré dodecahedron $S^3/I^*$.
const TORUS_REPLICA_SHELLS: usize = 26;
const POINCARE_REPLICA_SHELLS: usize = 12;
/// Conversion factors for physical angular scale (`kpc/arcsec = d_A [Mpc] * 1000 / (648000 / pi)`).
const KPC_PER_MPC: f64 = 1000.0;
const ARCSEC_PER_RAD: f64 = 648_000.0 / std::f64::consts::PI;
/// Supported scalar metric tokens for per-object color mapping.
const SCALAR_METRIC_REDSHIFT: &str = "redshift";
const SCALAR_METRIC_DISTANCE: &str = "distance";
const SCALAR_METRIC_MAGNITUDE: &str = "magnitude";
const SCALAR_METRIC_ABS_MAGNITUDE: &str = "abs_magnitude";
const SCALAR_METRIC_AB_DIFF: &str = "ab_diff";
const SCALAR_METRIC_COLOR_INDEX: &str = "color_index";
/// Supported spatial coordinate modes (`"cosmology"` in Mpc vs `"galactic_pc"` in parsecs).
const SPATIAL_COSMOLOGY: &str = "cosmology";
const SPATIAL_GALACTIC_PC: &str = "galactic_pc";
/// Distance-modulus conversion constants: $M = m - (5 \log_{10}(d_L/\text{Mpc}) + 25)$.
const DISTANCE_MODULUS_FACTOR: f64 = 5.0;
const DISTANCE_MODULUS_OFFSET_MPC: f64 = 25.0;
const PERCENT_FACTOR: f64 = 100.0;
/// Boundary shell radius multiplier placed slightly beyond the farthest valid catalog object.
const OOB_BOUNDARY_RADIUS_SCALE: f64 = 1.06;
/// Fallback boundary shell radius (Mpc) when a catalog contains zero valid objects and no H₀.
const DEFAULT_OOB_BOUNDARY_RADIUS_MPC: f64 = 4000.0;
/// Bisection steps used to locate a monotonic upper domain limit on large catalogs.
const DOMAIN_BISECTION_STEPS: usize = 28;

/// Stable i18n error keys emitted by the WASM bridge.
const ERR_INVALID_SLOT: &str = "error.wasm.invalid_slot";
const ERR_UNKNOWN_MODEL: &str = "error.wasm.unknown_model";
const ERR_UNKNOWN_FORMAT: &str = "error.wasm.unknown_format";
const ERR_INVALID_PROJECTION: &str = "error.wasm.invalid_projection";
const ERR_INVALID_RADIAL_MODE: &str = "error.wasm.invalid_radial_mode";
const ERR_INVALID_SPATIAL_MODE: &str = "error.wasm.invalid_spatial_mode";
const ERR_INVALID_TOPOLOGY_MODE: &str = "error.wasm.invalid_topology_mode";
const ERR_INVALID_SCALAR_METRIC: &str = "error.wasm.invalid_scalar_metric";
const ERR_INVALID_OBJECT_INDEX: &str = "error.wasm.invalid_object_index";
const ERR_NO_CATALOG: &str = "error.wasm.no_catalog";
const ERR_SERIALIZE: &str = "error.wasm.serialize";

/// Returns the workspace build version (injected from `v3/Cargo.toml`).
#[wasm_bindgen]
pub fn crate_version() -> String {
    option_env!("UV_BUILD_VERSION")
        .unwrap_or(env!("CARGO_PKG_VERSION"))
        .to_string()
}

/// Parses a catalog format token passed from JavaScript.
fn parse_format_key(format: &str) -> Result<CatalogFormat, &'static str> {
    match format.trim().to_ascii_lowercase().as_str() {
        FORMAT_ASCII => Ok(CatalogFormat::AsciiLegacy),
        FORMAT_CSV | FORMAT_TSV => Ok(CatalogFormat::Csv),
        FORMAT_VOTABLE => Ok(CatalogFormat::VoTableXml),
        FORMAT_JSON => Ok(CatalogFormat::Json),
        FORMAT_HTML | FORMAT_HTM => Ok(CatalogFormat::Html),
        _ => Err(ERR_UNKNOWN_FORMAT),
    }
}

/// Parses a 3D projection mode token passed from JavaScript.
fn parse_projection_3d(mode: &str) -> Result<Projection3D, &'static str> {
    match mode.trim().to_ascii_lowercase().as_str() {
        PROJ_ORTHOGONAL => Ok(Projection3D::Orthogonal),
        PROJ_STEREOGRAPHIC => Ok(Projection3D::Stereographic),
        PROJ_GNOMONIC => Ok(Projection3D::Gnomonic),
        _ => Err(ERR_INVALID_PROJECTION),
    }
}

fn project_embedded_six_views(
    embedded: &[Vec4],
    signature: MetricSignature,
    ra_rad: f64,
    dec_rad: f64,
    beta_rad: f64,
) -> Vec<f32> {
    let basis = ProjectionBasis::from_observer(
        ObserverFrame {
            ra_rad,
            dec_rad,
            beta_rad,
        },
        signature,
    );
    let per_view_len = embedded.len() * STRIDE_XY;
    let mut out = Vec::with_capacity(per_view_len * SIX_VIEWS.len());
    for view in SIX_VIEWS {
        for &point in embedded {
            let p2 = basis.project(point, view, signature);
            out.push(p2.x as f32);
            out.push(p2.y as f32);
        }
    }
    out
}

#[derive(Debug, Clone)]
struct IsotropicCache {
    slot: String,
    model_id: String,
    config_key: (usize, u64, u64, u64, u64, u64, u64, u64),
    embedded_4d: Vec<Vec4>,
}

fn iso_config_key(
    cfg: &IsotropicConeConfig,
    sigma_v_km_s: f64,
) -> (usize, u64, u64, u64, u64, u64, u64, u64) {
    (
        cfg.count,
        cfg.z_min.to_bits(),
        cfg.z_max.to_bits(),
        cfg.center_ra_rad.to_bits(),
        cfg.center_dec_rad.to_bits(),
        cfg.half_angle_rad.to_bits(),
        cfg.seed,
        sigma_v_km_s.to_bits(),
    )
}

/// Per-slot cached comoving distances, domain diagnostics, lookback times, and 4D coordinates.
#[derive(Debug, Default)]
struct SlotCache {
    distances_mpc: Option<Vec<f64>>,
    domain_status: Option<SlotDomainStatus>,
    lookback_gyr: Option<Vec<f32>>,
    embedded_4d: Option<Vec<Vec4>>,
    distance_recomputes: usize,
    embed_recomputes: usize,
}

impl SlotCache {
    fn invalidate(&mut self) {
        self.distances_mpc = None;
        self.domain_status = None;
        self.lookback_gyr = None;
        self.embedded_4d = None;
    }
}

fn oob_boundary_vec4(obj: &CatalogObject, boundary_radius_mpc: f64) -> Vec4 {
    let (sin_dec, cos_dec) = obj.dec_rad.sin_cos();
    let (sin_ra, cos_ra) = obj.ra_rad.sin_cos();
    Vec4 {
        x: boundary_radius_mpc * cos_dec * cos_ra,
        y: boundary_radius_mpc * cos_dec * sin_ra,
        z: boundary_radius_mpc * sin_dec,
        t: 0.0,
    }
}

/// Cosmography session stored in WASM memory (loaded catalog plus A/B comparison models).
#[wasm_bindgen]
pub struct UniverseSession {
    registry: ModelRegistry,
    numerics: NumericsConfig,
    slot_a_id: String,
    slot_b_id: String,
    radial_mode: String,
    spatial_mode: String,
    topology: CompactTopologyConfig,
    catalog: Option<Catalog>,
    random_catalog: Option<Catalog>,
    tile_registry: TileRegistry,
    last_sandbox_config: Option<CustomModelConfig>,
    last_sandbox_config_b: Option<CustomModelConfig>,
    cache_a: RefCell<SlotCache>,
    cache_b: RefCell<SlotCache>,
    iso_cache: RefCell<Option<IsotropicCache>>,
}

impl UniverseSession {
    fn slot_cache(&self, slot: &str) -> Result<&RefCell<SlotCache>, &'static str> {
        match slot {
            SLOT_A => Ok(&self.cache_a),
            SLOT_B => Ok(&self.cache_b),
            _ => Err(ERR_INVALID_SLOT),
        }
    }

    fn invalidate_all_caches(&self) {
        self.cache_a.borrow_mut().invalidate();
        self.cache_b.borrow_mut().invalidate();
        self.tile_registry.invalidate_all();
    }

    fn invalidate_slot_cache(&self, slot: &str) {
        if let Ok(cache) = self.slot_cache(slot) {
            cache.borrow_mut().invalidate();
            self.tile_registry.invalidate_slot(slot == SLOT_A);
        }
        let drop_iso = self
            .iso_cache
            .borrow()
            .as_ref()
            .is_some_and(|c| c.slot == slot);
        if drop_iso {
            *self.iso_cache.borrow_mut() = None;
        }
    }

    fn invalidate_model_caches(&self, model_id: &str) {
        if self.slot_a_id == model_id {
            self.cache_a.borrow_mut().invalidate();
            self.tile_registry.invalidate_slot(true);
        }
        if self.slot_b_id == model_id {
            self.cache_b.borrow_mut().invalidate();
            self.tile_registry.invalidate_slot(false);
        }
        let drop_iso = self
            .iso_cache
            .borrow()
            .as_ref()
            .is_some_and(|c| c.model_id == model_id);
        if drop_iso {
            *self.iso_cache.borrow_mut() = None;
        }
    }

    /// Returns `(distance_recomputes, embed_recomputes)` counters for `slot` (native diagnostics).
    pub fn slot_recompute_counts(&self, slot: &str) -> Result<(usize, usize), &'static str> {
        let cache = self.slot_cache(slot)?.borrow();
        Ok((cache.distance_recomputes, cache.embed_recomputes))
    }

    fn fallback_boundary_radius_mpc(&self, model: &dyn CosmologyModel) -> f64 {
        if let Ok(h0) = model.get_parameter("H0")
            && h0.is_finite()
            && h0 > 0.0
            && let Ok(constants) = PhysicalConstants::default_preset()
        {
            return constants.speed_of_light_km_s / h0;
        }
        DEFAULT_OOB_BOUNDARY_RADIUS_MPC
    }

    fn eval_distance_or_nan(model: &dyn CosmologyModel, z: f64) -> Result<f64, &'static str> {
        match model.comoving_distance_at(z) {
            Ok(Some(d)) if d.is_finite() && d >= 0.0 => Ok(d),
            Ok(Some(_)) | Err(ModelError::InvalidDomain) => Ok(f64::NAN),
            Ok(None) => Err("error.diagnostics.missing_distance"),
            Err(err) => Err(err.i18n_key()),
        }
    }

    fn ensure_slot_distances(&self, slot: &str) -> Result<(), &'static str> {
        {
            let cache = self.slot_cache(slot)?.borrow();
            if cache.distances_mpc.is_some() && cache.domain_status.is_some() {
                return Ok(());
            }
        }
        let model = self.slot_model(slot)?;
        let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;

        let total_count = catalog.objects.len();
        let mut distances = Vec::with_capacity(total_count);
        if !catalog.objects.is_empty() {
            if total_count > self.numerics.distance_table_steps {
                let mut z_min = f64::INFINITY;
                let mut z_max = f64::NEG_INFINITY;
                for obj in &catalog.objects {
                    if !obj.redshift.is_finite() || obj.redshift < 0.0 {
                        return Err(ModelError::OutOfRange {
                            name: "z".to_string(),
                            value: obj.redshift,
                        }
                        .i18n_key());
                    }
                    z_min = z_min.min(obj.redshift);
                    z_max = z_max.max(obj.redshift);
                }
                match DistanceTable::build_with_config(model, z_min, z_max, &self.numerics) {
                    Ok(table) => {
                        for obj in &catalog.objects {
                            let d = table.eval(obj.redshift).map_err(|err| err.i18n_key())?;
                            distances.push(if d.is_finite() && d >= 0.0 {
                                d
                            } else {
                                f64::NAN
                            });
                        }
                    }
                    Err(ModelError::InvalidDomain) => {
                        // Fast mixed-domain path: bisect monotonic upper domain bound when z_min is valid.
                        let z_min_valid = matches!(
                            model.comoving_distance_at(z_min),
                            Ok(Some(d)) if d.is_finite() && d >= 0.0
                        );
                        let mut valid_table: Option<DistanceTable> = None;
                        if z_min_valid {
                            let mut lo = z_min;
                            let mut hi = z_max;
                            for _ in 0..DOMAIN_BISECTION_STEPS {
                                let mid = 0.5 * (lo + hi);
                                match model.comoving_distance_at(mid) {
                                    Ok(Some(d)) if d.is_finite() && d >= 0.0 => lo = mid,
                                    _ => hi = mid,
                                }
                            }
                            if let Ok(table) =
                                DistanceTable::build_with_config(model, z_min, lo, &self.numerics)
                            {
                                valid_table = Some(table);
                            }
                        }
                        if let Some(table) = valid_table {
                            let z_bound = table.z_max();
                            for obj in &catalog.objects {
                                if obj.redshift <= z_bound {
                                    let d = table.eval(obj.redshift).unwrap_or(f64::NAN);
                                    distances.push(if d.is_finite() && d >= 0.0 {
                                        d
                                    } else {
                                        f64::NAN
                                    });
                                } else {
                                    distances.push(f64::NAN);
                                }
                            }
                        } else if !z_min_valid
                            && model
                                .dimensionless_hubble_at(z_min)
                                .ok()
                                .flatten()
                                .is_none()
                        {
                            for obj in &catalog.objects {
                                distances.push(Self::eval_distance_or_nan(model, obj.redshift)?);
                            }
                        } else {
                            distances.resize(total_count, f64::NAN);
                        }
                    }
                    Err(err) => return Err(err.i18n_key()),
                }
            } else {
                for obj in &catalog.objects {
                    distances.push(Self::eval_distance_or_nan(model, obj.redshift)?);
                }
            }
        }

        let mut valid_count = 0usize;
        let mut out_of_domain_count = 0usize;
        let mut max_valid_d = 0.0_f64;
        let mut max_valid_da = 0.0_f64;
        let mut valid_z_max: Option<f64> = None;
        let mut oob_min_z: Option<f64> = None;
        let mut oob_max_z: Option<f64> = None;
        for (obj, &d) in catalog.objects.iter().zip(distances.iter()) {
            if d.is_finite() {
                valid_count += 1;
                max_valid_d = max_valid_d.max(d);
                if let Ok(Some(da)) = model.angular_diameter_distance_from_comoving(obj.redshift, d)
                    && da.is_finite()
                    && da >= 0.0
                {
                    max_valid_da = max_valid_da.max(da);
                }
                valid_z_max = Some(valid_z_max.map_or(obj.redshift, |m| m.max(obj.redshift)));
            } else {
                out_of_domain_count += 1;
                oob_min_z = Some(oob_min_z.map_or(obj.redshift, |m| m.min(obj.redshift)));
                oob_max_z = Some(oob_max_z.map_or(obj.redshift, |m| m.max(obj.redshift)));
            }
        }
        let fallback_r = self.fallback_boundary_radius_mpc(model);
        let boundary_radius_mpc = if max_valid_d > 0.0 {
            max_valid_d * OOB_BOUNDARY_RADIUS_SCALE
        } else {
            fallback_r
        };
        let angular_boundary_radius_mpc = if max_valid_da > 0.0 {
            max_valid_da * OOB_BOUNDARY_RADIUS_SCALE
        } else {
            fallback_r
        };

        let mut cache = self.slot_cache(slot)?.borrow_mut();
        cache.distances_mpc = Some(distances);
        cache.domain_status = Some(SlotDomainStatus {
            total_count,
            valid_count,
            out_of_domain_count,
            valid_z_max,
            oob_min_z,
            oob_max_z,
            boundary_radius_mpc,
            angular_boundary_radius_mpc,
        });
        cache.distance_recomputes += 1;
        Ok(())
    }

    fn with_slot_embedded<R>(
        &self,
        slot: &str,
        f: impl FnOnce(&[Vec4]) -> R,
    ) -> Result<R, &'static str> {
        if self.slot_cache(slot)?.borrow().embedded_4d.is_none() {
            if self.spatial_mode == SPATIAL_GALACTIC_PC {
                let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
                let mut pts = Vec::with_capacity(catalog.objects.len());
                let mut dists = Vec::with_capacity(catalog.objects.len());
                for obj in &catalog.objects {
                    if let Some(d_pc) = obj
                        .parallax_mas
                        .and_then(uv_core::galactic::parallax_mas_to_pc)
                    {
                        let [x, y, z] =
                            uv_core::galactic::star_cartesian_pc(obj.ra_rad, obj.dec_rad, d_pc);
                        pts.push(Vec4 { x, y, z, t: 0.0 });
                        dists.push(d_pc);
                    } else {
                        pts.push(Vec4 {
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                            t: 0.0,
                        });
                        dists.push(f64::NAN);
                    }
                }
                let mut cache = self.slot_cache(slot)?.borrow_mut();
                cache.distances_mpc = Some(dists);
                cache.embedded_4d = Some(pts);
                drop(cache);
                let guard = self.slot_cache(slot)?.borrow();
                let pts = guard
                    .embedded_4d
                    .as_deref()
                    .expect("galactic positions populated above");
                return Ok(f(pts));
            }
            self.ensure_slot_distances(slot)?;
            let model = self.slot_model(slot)?;
            let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
            let angular_mode = self.radial_mode == RADIAL_ANGULAR;
            let embedded = {
                let cache = self.slot_cache(slot)?.borrow();
                let distances = cache
                    .distances_mpc
                    .as_deref()
                    .expect("distances populated above");
                let boundary_r =
                    cache
                        .domain_status
                        .as_ref()
                        .map_or(DEFAULT_OOB_BOUNDARY_RADIUS_MPC, |s| {
                            if angular_mode {
                                s.angular_boundary_radius_mpc
                            } else {
                                s.boundary_radius_mpc
                            }
                        });
                let signature = model.metric_signature();
                let r0 = model.curvature_radius();
                let apply_fold = match self.topology {
                    CompactTopologyConfig::None => false,
                    CompactTopologyConfig::FlatTorus3 { .. } => true,
                    CompactTopologyConfig::PoincareDodecahedron => {
                        signature == MetricSignature::Euclidean4D
                    }
                };
                let mut pts = Vec::with_capacity(catalog.objects.len());
                for (obj, &d_c) in catalog.objects.iter().zip(distances.iter()) {
                    if d_c.is_finite() {
                        let raw_pt = if angular_mode {
                            match model.angular_diameter_distance_from_comoving(obj.redshift, d_c) {
                                Ok(Some(d_a)) if d_a.is_finite() && d_a >= 0.0 => {
                                    Some(oob_boundary_vec4(obj, d_a))
                                }
                                Ok(_) | Err(ModelError::InvalidDomain) => None,
                                Err(err) => return Err(err.i18n_key()),
                            }
                        } else {
                            Some(
                                model
                                    .embed_with_distance(obj, d_c)
                                    .map_err(|err| err.i18n_key())?,
                            )
                        };
                        match raw_pt {
                            Some(p) => {
                                if apply_fold {
                                    let folded_sig = if angular_mode {
                                        MetricSignature::Flat3D
                                    } else {
                                        signature
                                    };
                                    pts.push(
                                        self.topology
                                            .fold_point(p, folded_sig, r0)
                                            .map_err(|err| err.i18n_key())?,
                                    );
                                } else {
                                    pts.push(p);
                                }
                            }
                            None => pts.push(oob_boundary_vec4(obj, boundary_r)),
                        }
                    } else {
                        pts.push(oob_boundary_vec4(obj, boundary_r));
                    }
                }
                pts
            };
            let mut cache = self.slot_cache(slot)?.borrow_mut();
            cache.embedded_4d = Some(embedded);
            cache.embed_recomputes += 1;
        }
        let cache = self.slot_cache(slot)?.borrow();
        let pts = cache
            .embedded_4d
            .as_deref()
            .expect("embedded positions populated above");
        Ok(f(pts))
    }

    /// Sets the radial embedding convention (`"comoving"` $D_C(z)$ or `"angular_diameter"` $D_A(z)$).
    pub fn set_radial_mode_key(&mut self, mode: &str) -> Result<(), &'static str> {
        let normalized = match mode.trim().to_ascii_lowercase().as_str() {
            RADIAL_COMOVING => RADIAL_COMOVING,
            RADIAL_ANGULAR => RADIAL_ANGULAR,
            _ => return Err(ERR_INVALID_RADIAL_MODE),
        };
        if self.radial_mode == normalized {
            return Ok(());
        }
        self.radial_mode = normalized.to_string();
        // Distance scalar caches (d_C and lookback t_L) remain valid; only 3D/4D embeddings change.
        self.cache_a.borrow_mut().embedded_4d = None;
        self.cache_b.borrow_mut().embedded_4d = None;
        self.tile_registry.invalidate_all();
        *self.iso_cache.borrow_mut() = None;
        Ok(())
    }

    /// Returns the active radial embedding convention (`"comoving"` or `"angular_diameter"`).
    pub fn radial_mode_key(&self) -> &str {
        &self.radial_mode
    }

    /// Sets the active spatial coordinate mode (`"cosmology"` Mpc or `"galactic_pc"` parsecs).
    pub fn set_spatial_mode_key(&mut self, mode: &str) -> Result<(), &'static str> {
        let normalized = match mode.trim().to_ascii_lowercase().as_str() {
            SPATIAL_COSMOLOGY => SPATIAL_COSMOLOGY,
            SPATIAL_GALACTIC_PC => SPATIAL_GALACTIC_PC,
            _ => return Err(ERR_INVALID_SPATIAL_MODE),
        };
        if self.spatial_mode == normalized {
            return Ok(());
        }
        self.spatial_mode = normalized.to_string();
        self.invalidate_all_caches();
        Ok(())
    }

    /// Returns the active spatial coordinate mode (`"cosmology"` or `"galactic_pc"`).
    pub fn spatial_mode_key(&self) -> &str {
        &self.spatial_mode
    }

    /// Lists metadata (`id`, `name_key`, `description_key`) for all registered models.
    pub fn list_models_info(&self) -> Vec<ModelInfo> {
        self.registry
            .list_ids()
            .into_iter()
            .filter_map(|id| {
                let model = self.registry.get(id)?;
                Some(ModelInfo {
                    id: model.id().to_string(),
                    name_key: model.name().to_string(),
                    description_key: model.description().to_string(),
                })
            })
            .collect()
    }

    /// Resolves a slot label (`"A"` or `"B"`) to its currently bound model ID.
    pub fn slot_model_id(&self, slot: &str) -> Result<&str, &'static str> {
        match slot {
            SLOT_A => Ok(&self.slot_a_id),
            SLOT_B => Ok(&self.slot_b_id),
            _ => Err(ERR_INVALID_SLOT),
        }
    }

    fn slot_model(&self, slot: &str) -> Result<&dyn CosmologyModel, &'static str> {
        let id = self.slot_model_id(slot)?;
        self.registry.get(id).ok_or(ERR_UNKNOWN_MODEL)
    }

    /// Assigns a registered model ID to slot `"A"` or `"B"` (native-testable core).
    pub fn set_slot_model_key(&mut self, slot: &str, model_id: &str) -> Result<(), &'static str> {
        if self.registry.get(model_id).is_none() {
            return Err(ERR_UNKNOWN_MODEL);
        }
        match slot {
            SLOT_A => self.slot_a_id = model_id.to_string(),
            SLOT_B => self.slot_b_id = model_id.to_string(),
            _ => return Err(ERR_INVALID_SLOT),
        }
        self.invalidate_slot_cache(slot);
        Ok(())
    }

    /// Compiles and registers a live Sandbox model (`"sandbox_custom"`) and binds it to `slot`.
    pub fn set_sandbox_model_key(
        &mut self,
        slot: &str,
        hubble_expr: Option<&str>,
        distance_expr: Option<&str>,
        h0: f64,
    ) -> Result<(), &'static str> {
        if slot != SLOT_A && slot != SLOT_B {
            return Err(ERR_INVALID_SLOT);
        }
        if !h0.is_finite() || !(SANDBOX_H0_MIN..=SANDBOX_H0_MAX).contains(&h0) {
            return Err("error.model.out_of_range");
        }
        let program = EquationProgram::compile(EquationSource {
            hubble_expr: hubble_expr.map(str::to_string),
            distance_expr: distance_expr.map(str::to_string),
            ..EquationSource::default()
        })
        .map_err(|err| err.i18n_key())?;
        let spec = ParameterSpec {
            id: "H0".to_string(),
            label: "param.h0.label".to_string(),
            symbol: "H₀".to_string(),
            unit: Some("unit.km_s_mpc".to_string()),
            default_value: h0,
            min: SANDBOX_H0_MIN,
            max: SANDBOX_H0_MAX,
            step: SANDBOX_H0_STEP,
        };
        let model = CustomEquationModel::from_program(
            "model.sandbox.name".to_string(),
            MetricSignature::Flat3D,
            vec![spec],
            program,
        );
        self.last_sandbox_config = Some(model.to_config());
        let model_id = model.id().to_string();
        self.registry.register(Box::new(model));
        self.invalidate_model_caches(&model_id);
        match slot {
            SLOT_A => self.slot_a_id = model_id,
            SLOT_B => self.slot_b_id = model_id,
            _ => return Err(ERR_INVALID_SLOT),
        }
        self.invalidate_slot_cache(slot);
        Ok(())
    }

    /// Compiles and registers a full [`CustomModelConfig`] JSON document and binds it to `slot`.
    ///
    /// When `slot` is `"B"` and the payload uses the default `"sandbox_custom"` ID, it is stored
    /// under `"sandbox_custom_b"` so slots A and B can hold independent Sandbox models.
    fn set_sandbox_config_json_err(
        &mut self,
        slot: &str,
        config_json: &str,
    ) -> Result<(), SessionError> {
        if slot != SLOT_A && slot != SLOT_B {
            return Err(SessionError::Key(ERR_INVALID_SLOT));
        }
        let mut config = CustomModelConfig::from_json(config_json).map_err(SessionError::Model)?;
        if slot == SLOT_B && config.id == SANDBOX_MODEL_ID {
            config.id = SANDBOX_SLOT_B_ID.to_string();
        }
        let model = CustomEquationModel::from_config(config).map_err(SessionError::Model)?;
        let exported = model.to_config();
        let model_id = model.id().to_string();
        self.registry.register(Box::new(model));
        self.invalidate_model_caches(&model_id);
        match slot {
            SLOT_A => {
                self.last_sandbox_config = Some(exported);
                self.slot_a_id = model_id;
            }
            SLOT_B => {
                self.last_sandbox_config_b = Some(exported);
                self.slot_b_id = model_id;
            }
            _ => return Err(SessionError::Key(ERR_INVALID_SLOT)),
        }
        self.invalidate_slot_cache(slot);
        Ok(())
    }

    pub fn set_sandbox_config_json_key(
        &mut self,
        slot: &str,
        config_json: &str,
    ) -> Result<(), &'static str> {
        self.set_sandbox_config_json_err(slot, config_json)
            .map_err(|err| err.i18n_key())
    }

    /// Exports the latest Sandbox model configuration as JSON with live tuned parameter values.
    pub fn export_sandbox_config_json_key(&self) -> Result<Option<String>, &'static str> {
        self.export_sandbox_config_json_for_key(SLOT_A)
    }

    /// Exports the latest Sandbox model configuration for `slot` (`"A"` or `"B"`).
    pub fn export_sandbox_config_json_for_key(
        &self,
        slot: &str,
    ) -> Result<Option<String>, &'static str> {
        let cfg_opt = match slot {
            SLOT_A => self.last_sandbox_config.clone(),
            SLOT_B => self.last_sandbox_config_b.clone(),
            _ => return Err(ERR_INVALID_SLOT),
        };
        let Some(mut cfg) = cfg_opt else {
            return Ok(None);
        };
        if let Some(model) = self.registry.get(&cfg.id) {
            for spec in &mut cfg.parameters {
                if let Ok(val) = model.get_parameter(&spec.id) {
                    spec.default_value = val;
                }
            }
        }
        cfg.to_json_pretty().map(Some).map_err(|err| err.i18n_key())
    }

    /// Exports any registered model (`model_id`) as an editable Sandbox JSON template.
    pub fn export_model_template_json_key(&self, model_id: &str) -> Result<String, &'static str> {
        let model = self.registry.get(model_id).ok_or(ERR_UNKNOWN_MODEL)?;
        let cfg = model.export_custom_config().ok_or(ERR_UNKNOWN_MODEL)?;
        cfg.to_json_pretty().map_err(|err| err.i18n_key())
    }

    /// Exports the live model bound to `slot` (`"A"` or `"B"`) as an equation JSON config.
    pub fn export_slot_equation_config_json_key(&self, slot: &str) -> Result<String, &'static str> {
        let model = self.slot_model(slot)?;
        let cfg = model.export_custom_config().ok_or(ERR_UNKNOWN_MODEL)?;
        cfg.to_json_pretty().map_err(|err| err.i18n_key())
    }

    /// Reads declarative parameter specifications for the model bound to `slot`.
    pub fn model_parameters_for(&self, slot: &str) -> Result<&[ParameterSpec], &'static str> {
        Ok(self.slot_model(slot)?.parameters())
    }

    /// Reads the live value of a parameter on `slot` (native-testable core).
    pub fn get_model_parameter_key(&self, slot: &str, param_id: &str) -> Result<f64, &'static str> {
        let model = self.slot_model(slot)?;
        model.get_parameter(param_id).map_err(|err| err.i18n_key())
    }

    /// Returns the geometry signature tag (`"flat"`, `"closed"`, or `"open"`) for `slot`.
    pub fn slot_geometry_key(&self, slot: &str) -> Result<&'static str, &'static str> {
        let sig = self.slot_model(slot)?.metric_signature();
        Ok(match sig {
            MetricSignature::Flat3D => "flat",
            MetricSignature::Euclidean4D => "closed",
            MetricSignature::Minkowski31 => "open",
        })
    }

    fn set_model_parameter_err(
        &mut self,
        slot: &str,
        param_id: &str,
        value: f64,
    ) -> Result<(), SessionError> {
        let id = self
            .slot_model_id(slot)
            .map_err(SessionError::Key)?
            .to_string();
        let model = self
            .registry
            .get_mut(&id)
            .ok_or(SessionError::Key(ERR_UNKNOWN_MODEL))?;
        model
            .set_parameter(param_id, value)
            .map_err(SessionError::Model)?;
        self.invalidate_model_caches(&id);
        Ok(())
    }

    /// Updates a parameter on the model bound to `slot` (native-testable core).
    pub fn set_model_parameter_key(
        &mut self,
        slot: &str,
        param_id: &str,
        value: f64,
    ) -> Result<(), &'static str> {
        self.set_model_parameter_err(slot, param_id, value)
            .map_err(|err| err.i18n_key())
    }

    /// Returns the Friedmann closure coupling state (`parameters`, `target`, `flat_locked`).
    pub fn closure_state_key(&self, slot: &str) -> Result<ClosureStateDto, &'static str> {
        let model = self.slot_model(slot)?;
        Ok(ClosureStateDto {
            parameters: model
                .closure_parameters()
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            target: model.closure_target().map(ToString::to_string),
            flat_locked: model.is_flat_locked(),
        })
    }

    /// Selects which coupled closure parameter absorbs changes on `slot`.
    pub fn set_closure_target_key(
        &mut self,
        slot: &str,
        param_id: &str,
    ) -> Result<(), &'static str> {
        let id = self.slot_model_id(slot)?.to_string();
        let model = self.registry.get_mut(&id).ok_or(ERR_UNKNOWN_MODEL)?;
        model
            .set_closure_target(param_id)
            .map_err(|err| err.i18n_key())
    }

    /// Locks or unlocks flat spatial geometry ($\Omega_k = 0$) on `slot`.
    pub fn set_flat_universe_key(&mut self, slot: &str, flat: bool) -> Result<(), &'static str> {
        let id = self.slot_model_id(slot)?.to_string();
        let model = self.registry.get_mut(&id).ok_or(ERR_UNKNOWN_MODEL)?;
        model
            .set_flat_universe(flat)
            .map_err(|err| err.i18n_key())?;
        self.invalidate_model_caches(&id);
        Ok(())
    }

    /// Computes flat `[x, y, z, ...]` positions (Mpc, `f32`) for GPU upload (native-testable core).
    pub fn compute_positions_xyz_key(&self, slot: &str) -> Result<Vec<f32>, &'static str> {
        self.compute_positions_projected_xyz_key(slot, PROJ_ORTHOGONAL)
    }

    /// Computes flat `[x, y, z, ...]` positions projected from 4D via `projection`
    /// (`"orthogonal"`, `"stereographic"`, or `"gnomonic"`).
    pub fn compute_positions_projected_xyz_key(
        &self,
        slot: &str,
        projection: &str,
    ) -> Result<Vec<f32>, &'static str> {
        let mode = parse_projection_3d(projection)?;
        if self.spatial_mode == SPATIAL_GALACTIC_PC {
            return self.with_slot_embedded(slot, |embedded| {
                let mut out = Vec::with_capacity(embedded.len() * STRIDE_XYZ);
                for p in embedded {
                    out.push(p.x as f32);
                    out.push(p.y as f32);
                    out.push(p.z as f32);
                }
                out
            });
        }
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let angular_mode = self.radial_mode == RADIAL_ANGULAR;
        self.with_slot_embedded(slot, |embedded| {
            let cache = self.slot_cache(slot)?.borrow();
            let distances = cache.distances_mpc.as_deref();
            let mut out = Vec::with_capacity(embedded.len() * STRIDE_XYZ);
            for (idx, &p) in embedded.iter().enumerate() {
                let is_valid = distances
                    .and_then(|d| d.get(idx))
                    .is_none_or(|d| d.is_finite());
                if !angular_mode
                    && is_valid
                    && let Ok(xyz) = project_4d_to_3d(p, signature, r0, mode)
                {
                    out.push(xyz[0] as f32);
                    out.push(xyz[1] as f32);
                    out.push(xyz[2] as f32);
                } else {
                    out.push(p.x as f32);
                    out.push(p.y as f32);
                    out.push(p.z as f32);
                }
            }
            Ok(out)
        })?
    }

    /// Computes flat `[x, y, z, t, ...]` 4D embedding positions (Mpc, `f32`) (native-testable core).
    pub fn compute_positions_xyzt_key(&self, slot: &str) -> Result<Vec<f32>, &'static str> {
        self.with_slot_embedded(slot, |embedded| {
            let mut out = Vec::with_capacity(embedded.len() * STRIDE_XYZT);
            for p in embedded {
                out.push(p.x as f32);
                out.push(p.y as f32);
                out.push(p.z as f32);
                out.push(p.t as f32);
            }
            out
        })
    }

    /// Evaluates per-object scalar values (`Float32Array`) for color mapping (native-testable core).
    ///
    /// Supported `metric` tokens: `"redshift"`, `"distance"` (Mpc), `"magnitude"` (apparent mag),
    /// `"abs_magnitude"` ($M = m - 5\log_{10}(d_L/\mathrm{Mpc}) - 25$), and `"ab_diff"`
    /// (relative A/B distance discrepancy $|d_B - d_A|/d_A \times 100$, in percent).
    /// Missing magnitudes or undefined luminosity distances yield `NaN` so the renderer can style
    /// those objects neutrally without dropping them from the point cloud.
    pub fn compute_object_scalars_key(
        &self,
        slot: &str,
        metric: &str,
    ) -> Result<Vec<f32>, &'static str> {
        let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
        let token = metric.trim().to_ascii_lowercase();
        match token.as_str() {
            SCALAR_METRIC_REDSHIFT => {
                Ok(catalog.objects.iter().map(|o| o.redshift as f32).collect())
            }
            SCALAR_METRIC_DISTANCE => {
                if self.spatial_mode == SPATIAL_GALACTIC_PC {
                    return Ok(catalog
                        .objects
                        .iter()
                        .map(|o| {
                            o.parallax_mas
                                .and_then(uv_core::galactic::parallax_mas_to_pc)
                                .map_or(f32::NAN, |d| d as f32)
                        })
                        .collect());
                }
                self.ensure_slot_distances(slot)?;
                let cache = self.slot_cache(slot)?.borrow();
                let dist = cache
                    .distances_mpc
                    .as_deref()
                    .expect("slot distances populated above");
                Ok(dist.iter().map(|&d| d as f32).collect())
            }
            SCALAR_METRIC_MAGNITUDE => Ok(catalog
                .objects
                .iter()
                .map(|o| o.magnitude.map_or(f32::NAN, |m| m as f32))
                .collect()),
            SCALAR_METRIC_COLOR_INDEX => Ok(catalog
                .objects
                .iter()
                .map(|o| o.color_index.map_or(f32::NAN, |c| c as f32))
                .collect()),
            SCALAR_METRIC_ABS_MAGNITUDE => {
                if self.spatial_mode == SPATIAL_GALACTIC_PC {
                    return Ok(catalog
                        .objects
                        .iter()
                        .map(|o| {
                            o.magnitude
                                .zip(
                                    o.parallax_mas
                                        .and_then(uv_core::galactic::parallax_mas_to_pc),
                                )
                                .and_then(|(m, d)| {
                                    uv_core::galactic::absolute_magnitude_from_pc(m, d)
                                })
                                .map_or(f32::NAN, |v| v as f32)
                        })
                        .collect());
                }
                self.compute_abs_magnitudes(slot, catalog)
            }
            SCALAR_METRIC_AB_DIFF => {
                self.ensure_slot_distances(SLOT_A)?;
                self.ensure_slot_distances(SLOT_B)?;
                let cache_a = self.cache_a.borrow();
                let cache_b = self.cache_b.borrow();
                let dist_a = cache_a
                    .distances_mpc
                    .as_deref()
                    .expect("slot A distances populated above");
                let dist_b = cache_b
                    .distances_mpc
                    .as_deref()
                    .expect("slot B distances populated above");
                Ok(dist_a
                    .iter()
                    .zip(dist_b.iter())
                    .map(|(&da, &db)| {
                        if da.is_finite() && db.is_finite() && da > 0.0 {
                            (((db - da).abs() / da) * PERCENT_FACTOR) as f32
                        } else {
                            f32::NAN
                        }
                    })
                    .collect())
            }
            _ => Err(ERR_INVALID_SCALAR_METRIC),
        }
    }

    fn compute_abs_magnitudes(
        &self,
        slot: &str,
        catalog: &Catalog,
    ) -> Result<Vec<f32>, &'static str> {
        let model = self.slot_model(slot)?;
        let count = catalog.objects.len();
        if count == 0 || !catalog.objects.iter().any(|o| o.magnitude.is_some()) {
            return Ok(vec![f32::NAN; count]);
        }

        let dl_to_abs_mag = |mag: Option<f64>, dl_mpc: Option<f64>| -> f32 {
            match (mag, dl_mpc) {
                (Some(m), Some(dl)) if m.is_finite() && dl.is_finite() && dl > 0.0 => {
                    (m - (DISTANCE_MODULUS_FACTOR * dl.log10() + DISTANCE_MODULUS_OFFSET_MPC))
                        as f32
                }
                _ => f32::NAN,
            }
        };

        if count <= self.numerics.distance_table_steps {
            let mut out = Vec::with_capacity(count);
            for obj in &catalog.objects {
                let dl = match model.observables_at(obj.redshift) {
                    Ok(obs) => obs.luminosity_distance_mpc,
                    Err(ModelError::InvalidDomain) => None,
                    Err(err) => return Err(err.i18n_key()),
                };
                out.push(dl_to_abs_mag(obj.magnitude, dl));
            }
            return Ok(out);
        }

        // Batch linear table over [z_min, z_max] keeps 600k+ objects well below 2 ms.
        let mut z_min = f64::INFINITY;
        let mut z_max = f64::NEG_INFINITY;
        for obj in &catalog.objects {
            if obj.magnitude.is_some() && obj.redshift.is_finite() && obj.redshift >= 0.0 {
                z_min = z_min.min(obj.redshift);
                z_max = z_max.max(obj.redshift);
            }
        }
        if !z_min.is_finite() || !z_max.is_finite() {
            return Ok(vec![f32::NAN; count]);
        }
        let steps = self.numerics.distance_table_steps.max(1);
        let span = (z_max - z_min).max(1e-12);
        let mut table_dl = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let z = z_min + (i as f64 / steps as f64) * span;
            let dl = match model.observables_at(z) {
                Ok(obs) => obs.luminosity_distance_mpc,
                Err(ModelError::InvalidDomain) => None,
                Err(err) => return Err(err.i18n_key()),
            };
            table_dl.push(dl);
        }

        let mut out = Vec::with_capacity(count);
        for obj in &catalog.objects {
            if obj.magnitude.is_none() || !obj.redshift.is_finite() || obj.redshift < z_min {
                out.push(f32::NAN);
                continue;
            }
            let t = ((obj.redshift - z_min) / span).clamp(0.0, 1.0) * steps as f64;
            let lo = (t.floor() as usize).min(steps);
            let hi = (lo + 1).min(steps);
            let frac = t - lo as f64;
            let dl = match (table_dl[lo], table_dl[hi]) {
                (Some(a), Some(b)) => Some(a + (b - a) * frac),
                _ => None,
            };
            out.push(dl_to_abs_mag(obj.magnitude, dl));
        }
        Ok(out)
    }

    /// Returns domain coverage stats (`SlotDomainStatus`) for `slot` against the loaded catalog.
    pub fn slot_domain_status_key(&self, slot: &str) -> Result<SlotDomainStatus, &'static str> {
        self.ensure_slot_distances(slot)?;
        let cache = self.slot_cache(slot)?.borrow();
        Ok(cache.domain_status.clone().unwrap_or_default())
    }

    /// Returns a `0`/`1` out-of-domain mask for `slot`, or an empty `Vec` when all objects lie in domain.
    pub fn slot_oob_mask_key(&self, slot: &str) -> Result<Vec<u8>, &'static str> {
        self.ensure_slot_distances(slot)?;
        let cache = self.slot_cache(slot)?.borrow();
        let status = cache.domain_status.as_ref();
        if status.is_none_or(|s| s.out_of_domain_count == 0) {
            return Ok(Vec::new());
        }
        let dist = cache
            .distances_mpc
            .as_deref()
            .expect("distances populated above");
        Ok(dist
            .iter()
            .map(|&d| if d.is_finite() { 0 } else { 1 })
            .collect())
    }

    /// Returns active SI/IAU physical constants, numerical tolerances, and catalog summary stats.
    pub fn report_metadata_key(&self) -> Result<SessionReportMetadata, &'static str> {
        let constants = PhysicalConstants::default_preset().map_err(|err| err.i18n_key())?;
        let catalog = self.catalog.as_ref().map(|cat| {
            let count = cat.objects.len();
            let mut z_min = f64::INFINITY;
            let mut z_max = f64::NEG_INFINITY;
            let mut z_sum = 0.0;
            let mut z_count = 0usize;
            let mut with_magnitude_count = 0usize;
            for obj in &cat.objects {
                if obj.redshift.is_finite() {
                    if obj.redshift < z_min {
                        z_min = obj.redshift;
                    }
                    if obj.redshift > z_max {
                        z_max = obj.redshift;
                    }
                    z_sum += obj.redshift;
                    z_count += 1;
                }
                if obj.magnitude.is_some() {
                    with_magnitude_count += 1;
                }
            }
            CatalogReportSummary {
                name: cat.name.clone(),
                count,
                z_min: (z_count > 0).then_some(z_min),
                z_max: (z_count > 0).then_some(z_max),
                z_mean: (z_count > 0).then_some(z_sum / z_count as f64),
                with_magnitude_count,
            }
        });
        Ok(SessionReportMetadata {
            crate_version: crate_version(),
            constants,
            numerics: self.numerics,
            catalog,
        })
    }
}

#[wasm_bindgen]
impl UniverseSession {
    /// Creates a new session preloaded with default built-in models (A: FLRW, B: tired light).
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            registry: ModelRegistry::with_default_models(),
            numerics: NumericsConfig::default_preset()
                .expect("embedded v3/config/numerics.json must be valid"),
            slot_a_id: DEFAULT_MODEL_A_ID.to_string(),
            slot_b_id: DEFAULT_MODEL_B_ID.to_string(),
            radial_mode: RADIAL_COMOVING.to_string(),
            spatial_mode: SPATIAL_COSMOLOGY.to_string(),
            topology: CompactTopologyConfig::None,
            catalog: None,
            random_catalog: None,
            tile_registry: TileRegistry::default(),
            last_sandbox_config: None,
            last_sandbox_config_b: None,
            cache_a: RefCell::new(SlotCache::default()),
            cache_b: RefCell::new(SlotCache::default()),
            iso_cache: RefCell::new(None),
        }
    }

    /// Lists all registered model identifiers.
    pub fn list_model_ids(&self) -> Vec<String> {
        self.registry
            .list_ids()
            .into_iter()
            .map(ToString::to_string)
            .collect()
    }

    /// Lists metadata (`{ id, name_key, description_key }`) for all registered models.
    pub fn list_models(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.list_models_info())
            .map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Returns the number of objects in the currently loaded catalog (`0` if empty).
    pub fn object_count(&self) -> usize {
        self.catalog.as_ref().map_or(0, |c| c.objects.len())
    }

    /// Assigns a registered model identifier to slot `"A"` or `"B"`.
    pub fn set_slot_model(&mut self, slot: &str, model_id: &str) -> Result<(), JsValue> {
        self.set_slot_model_key(slot, model_id)
            .map_err(JsValue::from_str)
    }

    /// Returns the model identifier currently assigned to slot `"A"` or `"B"`.
    pub fn get_slot_model_id(&self, slot: &str) -> Result<String, JsValue> {
        self.slot_model_id(slot)
            .map(ToString::to_string)
            .map_err(JsValue::from_str)
    }

    /// Returns the declarative parameter schema (`ParameterSpec[]`) for `slot`.
    pub fn get_model_parameters(&self, slot: &str) -> Result<JsValue, JsValue> {
        let specs = self.model_parameters_for(slot).map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(specs).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Reads the live value of a single parameter on `slot`.
    pub fn get_model_parameter(&self, slot: &str, param_id: &str) -> Result<f64, JsValue> {
        self.get_model_parameter_key(slot, param_id)
            .map_err(JsValue::from_str)
    }

    /// Returns the geometry signature tag (`"flat"`, `"closed"`, or `"open"`) for `slot`.
    pub fn get_slot_geometry(&self, slot: &str) -> Result<String, JsValue> {
        self.slot_geometry_key(slot)
            .map(ToString::to_string)
            .map_err(JsValue::from_str)
    }

    /// Updates a parameter value on the model bound to `slot`.
    pub fn set_model_parameter(
        &mut self,
        slot: &str,
        param_id: &str,
        value: f64,
    ) -> Result<(), JsValue> {
        self.set_model_parameter_err(slot, param_id, value)
            .map_err(|err| err.to_js())
    }

    /// Returns the Friedmann closure coupling state (`parameters`, `target`, `flat_locked`).
    pub fn get_closure_state(&self, slot: &str) -> Result<JsValue, JsValue> {
        let dto = self.closure_state_key(slot).map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&dto).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Selects which coupled closure parameter absorbs variations of the others on `slot`.
    pub fn set_closure_target(&mut self, slot: &str, param_id: &str) -> Result<(), JsValue> {
        self.set_closure_target_key(slot, param_id)
            .map_err(JsValue::from_str)
    }

    /// Locks or unlocks flat spatial geometry ($\Omega_k = 0$) on `slot`.
    pub fn set_flat_universe(&mut self, slot: &str, flat: bool) -> Result<(), JsValue> {
        self.set_flat_universe_key(slot, flat)
            .map_err(JsValue::from_str)
    }

    /// Loads a raw catalog (`"ascii_legacy"`, `"csv"`, `"tsv"`, `"json"`, `"html"`, or `"votable_xml"`)
    /// into WASM memory.
    pub fn load_catalog(&mut self, raw: &str, format: &str) -> Result<usize, JsValue> {
        let fmt = parse_format_key(format).map_err(|k| key_error_to_js(k, format))?;
        let catalog = parse_catalog(raw, fmt).map_err(catalog_error_to_js)?;
        Ok(self.store_catalog(catalog))
    }

    /// Loads an all-sky stratified diagnostic sample into `self.catalog` without touching camera tiles.
    pub fn load_diagnostic_catalog(&mut self, raw: &str, format: &str) -> Result<usize, JsValue> {
        self.load_diagnostic_catalog_key(raw, format)
            .map_err(JsValue::from_str)
    }

    /// Parses a catalog slice and appends its objects to the active session catalog.
    pub fn append_catalog(&mut self, raw: &str, format: &str) -> Result<usize, JsValue> {
        let fmt = parse_format_key(format).map_err(|k| key_error_to_js(k, format))?;
        let catalog = parse_catalog(raw, fmt).map_err(catalog_error_to_js)?;
        Ok(self.merge_catalog(catalog))
    }

    /// Parses a catalog slice and merges only objects whose non-empty `id` is not already loaded.
    pub fn append_catalog_dedup(&mut self, raw: &str, format: &str) -> Result<usize, JsValue> {
        let fmt = parse_format_key(format).map_err(|k| key_error_to_js(k, format))?;
        let catalog = parse_catalog(raw, fmt).map_err(catalog_error_to_js)?;
        Ok(self.merge_catalog_dedup(catalog))
    }

    /// Loads a binary or text catalog buffer (`"fits"`, `"uvcol"`, `"arrow"`, `"votable_xml"`, `"csv"`, etc.) into WASM memory.
    pub fn load_catalog_bytes(&mut self, bytes: &[u8], format: &str) -> Result<usize, JsValue> {
        if format.trim().eq_ignore_ascii_case(FORMAT_FITS) {
            let catalog = parse_fits_bytes(bytes).map_err(catalog_error_to_js)?;
            return Ok(self.store_catalog(catalog));
        }
        let fmt_lower = format.trim().to_ascii_lowercase();
        if fmt_lower == FORMAT_UVCOL || fmt_lower == FORMAT_ARROW || is_columnar_magic(bytes) {
            let catalog = parse_columnar_bytes(bytes).map_err(catalog_error_to_js)?;
            return Ok(self.store_catalog(catalog));
        }
        let raw = String::from_utf8_lossy(bytes);
        self.load_catalog(&raw, format)
    }

    /// Exports the active catalog or selection as compact `UVC1` binary columnar bytes.
    pub fn export_catalog_uvcol_bytes(
        &self,
        mask: &[u8],
        compact_f32: bool,
    ) -> Result<Vec<u8>, JsValue> {
        let selected = self.selected_objects(mask).map_err(JsValue::from_str)?;
        Ok(export_objects_uvcol(&selected, compact_f32))
    }

    /// Exports the active catalog or selection as an Apache Arrow IPC File (`ARROW1`).
    pub fn export_catalog_arrow_bytes(&self, mask: &[u8]) -> Result<Vec<u8>, JsValue> {
        let selected = self.selected_objects(mask).map_err(JsValue::from_str)?;
        Ok(export_objects_arrow_ipc(&selected))
    }

    /// Parses binary columnar bytes (`UVC1` or `ARROW1`) directly into one resident camera tile.
    pub fn upsert_catalog_tile_bytes(
        &mut self,
        key_json: &str,
        bytes: &[u8],
        access_tick: u64,
        clip_to_tile: bool,
    ) -> Result<JsValue, JsValue> {
        let key: CatalogTileKey = serde_json::from_str(key_json)
            .map_err(|_| JsValue::from_str("error.tile.invalid_key"))?;
        let catalog = parse_columnar_bytes(bytes).map_err(catalog_error_to_js)?;
        self.tile_registry
            .upsert(
                key,
                catalog.objects,
                &self.numerics.tiling,
                access_tick,
                clip_to_tile,
            )
            .map_err(JsValue::from_str)?;
        let stats = self.tile_registry_stats_key();
        serde_wasm_bindgen::to_value(&stats).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Compiles and binds a live Sandbox equation model (`"sandbox_custom"`) to `slot`.
    pub fn set_sandbox_model(
        &mut self,
        slot: &str,
        hubble_expr: Option<String>,
        distance_expr: Option<String>,
        h0: f64,
    ) -> Result<(), JsValue> {
        self.set_sandbox_model_key(slot, hubble_expr.as_deref(), distance_expr.as_deref(), h0)
            .map_err(JsValue::from_str)
    }

    /// Compiles and binds a full [`CustomModelConfig`] JSON document to `slot`.
    pub fn set_sandbox_config_json(
        &mut self,
        slot: &str,
        config_json: &str,
    ) -> Result<(), JsValue> {
        self.set_sandbox_config_json_err(slot, config_json)
            .map_err(|err| err.to_js())
    }

    /// Exports the latest Sandbox configuration JSON (including live parameter values).
    pub fn get_sandbox_config_json(&self) -> Result<Option<String>, JsValue> {
        self.export_sandbox_config_json_key()
            .map_err(JsValue::from_str)
    }

    /// Exports the latest Sandbox configuration JSON for `slot` (`"A"` or `"B"`).
    pub fn get_sandbox_config_json_for(&self, slot: &str) -> Result<Option<String>, JsValue> {
        self.export_sandbox_config_json_for_key(slot)
            .map_err(JsValue::from_str)
    }

    /// Exports any registered model (`model_id`) as an editable JSON template for the Sandbox.
    pub fn export_model_template_json(&self, model_id: &str) -> Result<String, JsValue> {
        self.export_model_template_json_key(model_id)
            .map_err(JsValue::from_str)
    }

    /// Exports the live equation JSON configuration for the model bound to `slot` (`"A"` or `"B"`).
    pub fn get_slot_equation_config_json(&self, slot: &str) -> Result<String, JsValue> {
        self.export_slot_equation_config_json_key(slot)
            .map_err(JsValue::from_str)
    }

    /// Evaluates a 4D hypercube selection in the observer basis `(P, Q, R, T)` and returns
    /// `{ mask, selected_count, total_count, z_min, z_max, z_mean, centroid_ra_deg, centroid_dec_deg }`.
    #[allow(clippy::too_many_arguments)]
    pub fn select_hypercube(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
        min_x: f64,
        min_y: f64,
        min_z: f64,
        min_t: f64,
        max_x: f64,
        max_y: f64,
        max_z: f64,
        max_t: f64,
    ) -> Result<JsValue, JsValue> {
        let summary = self
            .select_hypercube_key(
                slot, ra_rad, dec_rad, beta_rad, min_x, min_y, min_z, min_t, max_x, max_y, max_z,
                max_t,
            )
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&summary).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// High-volume 4D hypercube selection returning lightweight metadata and a typed `Uint8Array` mask.
    #[allow(clippy::too_many_arguments)]
    pub fn select_hypercube_fast(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
        min_x: f64,
        min_y: f64,
        min_z: f64,
        min_t: f64,
        max_x: f64,
        max_y: f64,
        max_z: f64,
        max_t: f64,
    ) -> Result<SelectionResult, JsValue> {
        let summary = self
            .select_hypercube_key(
                slot, ra_rad, dec_rad, beta_rad, min_x, min_y, min_z, min_t, max_x, max_y, max_z,
                max_t,
            )
            .map_err(JsValue::from_str)?;
        let meta = SelectionMetadata::from_summary(&summary);
        Ok(SelectionResult {
            mask: summary.mask,
            meta,
        })
    }

    /// Frees cached distances, lookback times, and 4D embeddings for `slot` (`"A"` or `"B"`).
    pub fn release_slot_cache(&self, slot: &str) -> Result<(), JsValue> {
        self.release_slot_cache_key(slot).map_err(JsValue::from_str)
    }

    /// Returns flat `[x, y, z, ...]` positions (Mpc) as a `Float32Array` buffer for GPU rendering.
    pub fn compute_positions_f32(&self, slot: &str) -> Result<Vec<f32>, JsValue> {
        self.compute_positions_xyz_key(slot)
            .map_err(JsValue::from_str)
    }

    /// Returns flat `[x, y, z, ...]` positions projected from 4D using `projection`
    /// (`"orthogonal"`, `"stereographic"`, or `"gnomonic"`).
    pub fn compute_positions_projected_f32(
        &self,
        slot: &str,
        projection: &str,
    ) -> Result<Vec<f32>, JsValue> {
        self.compute_positions_projected_xyz_key(slot, projection)
            .map_err(JsValue::from_str)
    }

    /// Returns flat `[x, y, z, t, ...]` 4D embedding positions (Mpc) as a `Float32Array` buffer.
    pub fn compute_positions_4d_f32(&self, slot: &str) -> Result<Vec<f32>, JsValue> {
        self.compute_positions_xyzt_key(slot)
            .map_err(JsValue::from_str)
    }

    /// Returns `[Px, Py, Pz, Qx, Qy, Qz, Rx, Ry, Rz, tScale]` (`Float32Array`, 10 floats)
    /// for fast client-side 6-view projection of cached `[x, y, z, t]` coordinates.
    pub fn compute_observer_basis_f32(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
    ) -> Result<Vec<f32>, JsValue> {
        self.compute_observer_basis_key(slot, ra_rad, dec_rad, beta_rad)
            .map(|b| b.to_vec())
            .map_err(JsValue::from_str)
    }

    /// Returns 6 contiguous 2D projection blocks (`Edge1..3`, `Front1..3`) as a `Float32Array`
    /// of length `6 * object_count * 2`, computed using `uv_core::geometry::ProjectionBasis`.
    pub fn compute_six_projections_f32(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
    ) -> Result<Vec<f32>, JsValue> {
        self.compute_six_projections_xy_key(slot, ra_rad, dec_rad, beta_rad)
            .map_err(JsValue::from_str)
    }

    /// Samples classic boundary curves on the $(\Omega_m, \Omega_\Lambda)$ parameter plane.
    pub fn compute_omega_plane_curves(
        &self,
        om_max: f64,
        samples: usize,
    ) -> Result<JsValue, JsValue> {
        let curves = self
            .omega_plane_curves_key(om_max, samples)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&curves).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Runs a quantitative A/B comparison between slot A and slot B on the loaded catalog.
    pub fn compare_ab(&self) -> Result<JsValue, JsValue> {
        let report = self.compare_ab_key().map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&report).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Samples the distance curve $d(z)$ (Mpc) for the model bound to `slot`.
    pub fn compute_distance_curve(
        &self,
        slot: &str,
        z_max: f64,
        samples: usize,
    ) -> Result<JsValue, JsValue> {
        let curve = self
            .distance_curve_key(slot, z_max, samples)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&curve).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Samples the differential volume distortion ratio $(dV_B/dz)/(dV_A/dz)$ over $[0, z_{\max}]$.
    pub fn compute_volume_distortion_curve(
        &self,
        z_max: f64,
        samples: usize,
    ) -> Result<JsValue, JsValue> {
        let curve = self
            .volume_distortion_curve_key(z_max, samples)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&curve).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Evaluates radial $V/V_{\max}$ homogeneity, KS $D$, and reduced $\chi^2_\nu$.
    pub fn compute_radial_homogeneity(
        &self,
        mask: &[u8],
        bins: usize,
        include_b: bool,
    ) -> Result<JsValue, JsValue> {
        let report = self
            .compute_radial_homogeneity_key(mask, bins, include_b)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&report).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Evaluates radial $V/V_{\max}$ homogeneity with optional Schmidt (1968) flux-limit modeling.
    pub fn compute_schmidt_v_vmax(
        &self,
        mask: &[u8],
        bins: usize,
        include_b: bool,
        use_flux_limit: bool,
        apparent_mag_limit: f64,
        k_corr_alpha: f64,
    ) -> Result<JsValue, JsValue> {
        let report = self
            .compute_schmidt_v_vmax_key(
                mask,
                bins,
                include_b,
                use_flux_limit,
                apparent_mag_limit,
                k_corr_alpha,
            )
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&report).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Samples the lookback-time curve $t_L(z)$ (Gyr) for `slot`.
    pub fn compute_lookback_curve(
        &self,
        slot: &str,
        z_max: f64,
        samples: usize,
    ) -> Result<JsValue, JsValue> {
        let curve = self
            .lookback_curve_key(slot, z_max, samples)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&curve).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Samples the past-light-cone spacetime curve $(d_C(z), t_L(z))$ for `slot`.
    pub fn compute_spacetime_curve(
        &self,
        slot: &str,
        z_max: f64,
        samples: usize,
    ) -> Result<JsValue, JsValue> {
        let curve = self
            .spacetime_curve_key(slot, z_max, samples)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&curve).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Sets the active radial embedding convention (`"comoving"` or `"angular_diameter"`).
    pub fn set_radial_mode(&mut self, mode: &str) -> Result<(), JsValue> {
        self.set_radial_mode_key(mode).map_err(JsValue::from_str)
    }

    /// Returns the active radial embedding convention (`"comoving"` or `"angular_diameter"`).
    pub fn get_radial_mode(&self) -> String {
        self.radial_mode.clone()
    }

    /// Sets the active spatial coordinate mode (`"cosmology"` Mpc or `"galactic_pc"` parsecs).
    pub fn set_spatial_mode(&mut self, mode: &str) -> Result<(), JsValue> {
        self.set_spatial_mode_key(mode).map_err(JsValue::from_str)
    }

    /// Returns the active spatial coordinate mode (`"cosmology"` or `"galactic_pc"`).
    pub fn get_spatial_mode(&self) -> String {
        self.spatial_mode.clone()
    }

    /// Returns per-object lookback times $t_L(z)$ (Julian Gyr, `Float32Array`) for epoch slicing.
    pub fn compute_lookback_times_f32(&self, slot: &str) -> Result<Vec<f32>, JsValue> {
        self.compute_lookback_times_key(slot)
            .map_err(JsValue::from_str)
    }

    /// Returns present-day cosmic age $t_0$ (Gyr) for `slot` (`undefined` if static/non-Big-Bang).
    pub fn get_present_age_gyr(&self, slot: &str) -> Result<Option<f64>, JsValue> {
        self.present_age_gyr_key(slot).map_err(JsValue::from_str)
    }

    /// Samples the cosmic scale-factor trajectory $a(t)$ for `slot`.
    pub fn compute_scale_factor_curve(
        &self,
        slot: &str,
        a_max: f64,
        samples: usize,
    ) -> Result<JsValue, JsValue> {
        let curve = self
            .scale_factor_curve_key(slot, a_max, samples)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&curve).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Samples the expansion integrand $1/\sqrt{P(a)}$ for `slot`.
    pub fn compute_integrand_curve(
        &self,
        slot: &str,
        a_min: f64,
        a_max: f64,
        samples: usize,
    ) -> Result<JsValue, JsValue> {
        let curve = self
            .integrand_curve_key(slot, a_min, a_max, samples)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&curve).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Samples an iso-age curve on the $(\Omega_m, \Omega_\Lambda)$ plane at fixed `h0`.
    pub fn compute_iso_age_curve(
        &self,
        om_max: f64,
        target_age_gyr: f64,
        h0: f64,
        samples: usize,
    ) -> Result<JsValue, JsValue> {
        let curve = self
            .iso_age_curve_key(om_max, target_age_gyr, h0, samples)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&curve).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Computes causal-horizon patch count $N_{\mathrm{cell}}(\Omega_m, \Omega_\Lambda, z_{\mathrm{dec}})$.
    pub fn compute_causal_cells(&self, om0: f64, ol0: f64, z_dec: f64) -> Result<f64, JsValue> {
        self.causal_cells_key(om0, ol0, z_dec)
            .map_err(JsValue::from_str)
    }

    /// Samples an iso-causal-cells contour on the $(\Omega_m, \Omega_\Lambda)$ plane.
    pub fn compute_iso_causal_cells_curve(
        &self,
        om_max: f64,
        target_cells: f64,
        z_dec: f64,
        samples: usize,
    ) -> Result<JsValue, JsValue> {
        let curve = self
            .iso_causal_cells_curve_key(om_max, target_cells, z_dec, samples)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&curve).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Returns Earth `(z = 0)` marker coordinates in 3D and 4D observer-basis space.
    pub fn get_earth_marker(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
        projection: &str,
    ) -> Result<JsValue, JsValue> {
        let marker = self
            .earth_marker_key(slot, ra_rad, dec_rad, beta_rad, projection)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&marker).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Generates an isotropic synthetic cone for `slot` and returns flat `[x, y, z, ...]` (`f32`).
    #[allow(clippy::too_many_arguments)]
    pub fn generate_isotropic_cone_f32(
        &self,
        slot: &str,
        count: usize,
        z_min: f64,
        z_max: f64,
        center_ra_rad: f64,
        center_dec_rad: f64,
        half_angle_rad: f64,
        seed: u64,
        sigma_v_km_s: Option<f64>,
    ) -> Result<Vec<f32>, JsValue> {
        let config = IsotropicConeConfig {
            count,
            z_min,
            z_max,
            center_ra_rad,
            center_dec_rad,
            half_angle_rad,
            seed,
        };
        self.generate_isotropic_projected_with_rsd_xyz_key(
            slot,
            config,
            sigma_v_km_s.unwrap_or(0.0),
            PROJ_ORTHOGONAL,
        )
        .map_err(JsValue::from_str)
    }

    /// Generates an isotropic synthetic cone projected from 4D into 3D via `projection`.
    #[allow(clippy::too_many_arguments)]
    pub fn generate_isotropic_cone_projected_f32(
        &self,
        slot: &str,
        count: usize,
        z_min: f64,
        z_max: f64,
        center_ra_rad: f64,
        center_dec_rad: f64,
        half_angle_rad: f64,
        seed: u64,
        projection: &str,
        sigma_v_km_s: Option<f64>,
    ) -> Result<Vec<f32>, JsValue> {
        let config = IsotropicConeConfig {
            count,
            z_min,
            z_max,
            center_ra_rad,
            center_dec_rad,
            half_angle_rad,
            seed,
        };
        self.generate_isotropic_projected_with_rsd_xyz_key(
            slot,
            config,
            sigma_v_km_s.unwrap_or(0.0),
            projection,
        )
        .map_err(JsValue::from_str)
    }

    /// Generates an isotropic synthetic cone projected onto the 6 historical 2D views.
    #[allow(clippy::too_many_arguments)]
    pub fn generate_isotropic_six_projections_f32(
        &self,
        slot: &str,
        count: usize,
        z_min: f64,
        z_max: f64,
        center_ra_rad: f64,
        center_dec_rad: f64,
        half_angle_rad: f64,
        seed: u64,
        obs_ra_rad: f64,
        obs_dec_rad: f64,
        obs_beta_rad: f64,
        sigma_v_km_s: Option<f64>,
    ) -> Result<Vec<f32>, JsValue> {
        let config = IsotropicConeConfig {
            count,
            z_min,
            z_max,
            center_ra_rad,
            center_dec_rad,
            half_angle_rad,
            seed,
        };
        self.generate_isotropic_six_projections_with_rsd_xy_key(
            slot,
            config,
            sigma_v_km_s.unwrap_or(0.0),
            obs_ra_rad,
            obs_dec_rad,
            obs_beta_rad,
        )
        .map_err(JsValue::from_str)
    }

    /// Returns metadata `{ index, id, ra_deg, dec_deg, redshift, magnitude }` for a catalog object.
    pub fn get_object_info(&self, index: usize) -> Result<JsValue, JsValue> {
        let info = self.object_info_key(index).map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&info).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Finds the first catalog object index matching `query` (case-insensitive, prefix-normalized).
    pub fn find_object_index(&self, query: &str) -> Option<usize> {
        self.find_object_index_key(query)
    }

    /// Searches up to `limit` unique catalog object IDs matching `query` (prefix matches first).
    pub fn search_object_ids(&self, query: &str, limit: usize) -> Result<JsValue, JsValue> {
        let ids = self.search_object_ids_key(query, limit);
        serde_wasm_bindgen::to_value(&ids).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Returns metadata and slot observables for an object inside a resident HEALPix tile.
    pub fn get_tile_object_info(
        &self,
        slot: &str,
        canonical_id: &str,
        obj_index: usize,
    ) -> Result<JsValue, JsValue> {
        let info = self
            .tile_object_info_key(slot, canonical_id, obj_index)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&info).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Computes a Hertzsprung–Russell diagram (`M` vs `BP-RP` / `B-V`) for stellar catalogs.
    pub fn compute_hr_diagram(&self, mask: &[u8], max_points: usize) -> Result<JsValue, JsValue> {
        let report = self
            .hr_diagram_key(mask, max_points)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&report).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Measures exact comoving geodesic distance (Mpc) and angular separation between two objects.
    pub fn measure_geodesic(
        &self,
        index_a: usize,
        index_b: usize,
        include_b: bool,
    ) -> Result<JsValue, JsValue> {
        let report = self
            .measure_geodesic_key(index_a, index_b, include_b)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&report).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Computes the $N(z)$ redshift histogram and normalized isotropic predictions.
    pub fn compute_redshift_histogram(
        &self,
        mask: &[u8],
        bins: usize,
        include_b: bool,
    ) -> Result<JsValue, JsValue> {
        let hist = self
            .compute_redshift_histogram_key(mask, bins, include_b)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&hist).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Computes Landy-Szalay pair correlation $\xi(r)$ for the catalog or masked selection.
    pub fn compute_correlation_xi(
        &self,
        mask: &[u8],
        bins: usize,
        r_max_mpc: f64,
        include_b: bool,
    ) -> Result<JsValue, JsValue> {
        self.compute_correlation_xi_with_options(mask, bins, r_max_mpc, include_b, false, false)
    }

    /// Computes $\xi(r)$ with configurable smoothed empirical $n(z)$ baseline (`empirical_nz`)
    /// and optional external random catalog $R$ (`use_external_randoms`).
    pub fn compute_correlation_xi_with_options(
        &self,
        mask: &[u8],
        bins: usize,
        r_max_mpc: f64,
        include_b: bool,
        empirical_nz: bool,
        use_external_randoms: bool,
    ) -> Result<JsValue, JsValue> {
        let report = self
            .compute_correlation_xi_opts_key(
                mask,
                bins,
                r_max_mpc,
                include_b,
                empirical_nz,
                use_external_randoms,
            )
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&report).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Computes 2D anisotropic Landy-Szalay correlation $\xi(r_\perp, r_\parallel)$ for the catalog or selection.
    pub fn compute_correlation_xi_2d(
        &self,
        mask: &[u8],
        bins_perp: usize,
        bins_para: usize,
        r_max_mpc: f64,
        include_b: bool,
    ) -> Result<JsValue, JsValue> {
        self.compute_correlation_xi_2d_with_options(
            mask, bins_perp, bins_para, r_max_mpc, include_b, false, false,
        )
    }

    /// Computes 2D $\xi(r_\perp, r_\parallel)$ with configurable smoothed empirical $n(z)$ baseline
    /// (`empirical_nz`) and optional external random catalog $R$ (`use_external_randoms`).
    #[allow(clippy::too_many_arguments)]
    pub fn compute_correlation_xi_2d_with_options(
        &self,
        mask: &[u8],
        bins_perp: usize,
        bins_para: usize,
        r_max_mpc: f64,
        include_b: bool,
        empirical_nz: bool,
        use_external_randoms: bool,
    ) -> Result<JsValue, JsValue> {
        let report = self
            .compute_correlation_xi_2d_opts_key(
                mask,
                bins_perp,
                bins_para,
                r_max_mpc,
                include_b,
                empirical_nz,
                use_external_randoms,
            )
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&report).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Loads an external random baseline catalog $R$ from raw text (`csv`, `tsv`, `ascii`, `votable`, `json`).
    pub fn load_random_catalog(&mut self, raw: &str, format: &str) -> Result<usize, JsValue> {
        self.load_random_catalog_key(raw, format)
            .map_err(JsValue::from_str)
    }

    /// Loads an external random baseline catalog $R$ from raw bytes (`fits` or UTF-8 text).
    pub fn load_random_catalog_bytes(
        &mut self,
        bytes: &[u8],
        format: &str,
    ) -> Result<usize, JsValue> {
        self.load_random_catalog_bytes_key(bytes, format)
            .map_err(JsValue::from_str)
    }

    /// Clears the loaded external random catalog $R$.
    pub fn clear_random_catalog(&mut self) {
        self.clear_random_catalog_key();
    }

    /// Returns the number of objects currently stored in the external random catalog $R$.
    pub fn random_catalog_count(&self) -> usize {
        self.random_catalog
            .as_ref()
            .map_or(0, |catalog| catalog.objects.len())
    }

    /// Exports the active catalog (or masked selection when `mask` is non-empty) as RFC-4180 CSV.
    pub fn export_catalog_csv(&self, mask: &[u8]) -> Result<String, JsValue> {
        self.export_catalog_csv_key(mask).map_err(JsValue::from_str)
    }

    /// Exports a slice `[start .. start + limit)` of the catalog or masked selection as RFC-4180 CSV.
    pub fn export_catalog_csv_chunk(
        &self,
        mask: &[u8],
        start: usize,
        limit: usize,
        include_header: bool,
    ) -> Result<String, JsValue> {
        self.export_catalog_csv_range_key(mask, start, limit, include_header)
            .map_err(JsValue::from_str)
    }

    /// Exports the active catalog (or masked selection when `mask` is non-empty) as IVOA VOTable 1.3 XML.
    pub fn export_catalog_votable_xml(&self, mask: &[u8]) -> Result<String, JsValue> {
        self.export_catalog_votable_xml_key(mask)
            .map_err(JsValue::from_str)
    }

    /// Exports active slot A metadata and selected catalog objects as JSON.
    pub fn export_catalog_json(&self, mask: &[u8]) -> Result<String, JsValue> {
        self.export_catalog_json_key(mask)
            .map_err(JsValue::from_str)
    }

    /// Returns per-object scalar values (`Float32Array`) for UI color mapping (`"redshift"`,
    /// `"distance"`, `"magnitude"`, `"abs_magnitude"`, or `"ab_diff"`).
    pub fn compute_object_scalars_f32(
        &self,
        slot: &str,
        metric: &str,
    ) -> Result<Vec<f32>, JsValue> {
        self.compute_object_scalars_key(slot, metric)
            .map_err(JsValue::from_str)
    }

    /// Returns active runtime physical constants, numerical tolerances, and catalog summary metadata.
    pub fn get_report_metadata(&self) -> Result<JsValue, JsValue> {
        let meta = self.report_metadata_key().map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&meta).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Returns domain coverage diagnostics `{ total_count, valid_count, out_of_domain_count, ... }` for `slot`.
    pub fn get_slot_domain_status(&self, slot: &str) -> Result<JsValue, JsValue> {
        let status = self
            .slot_domain_status_key(slot)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&status).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Returns a per-object out-of-domain mask (`1` = out of domain, empty when all objects lie in domain).
    pub fn get_slot_oob_mask_u8(&self, slot: &str) -> Result<Vec<u8>, JsValue> {
        self.slot_oob_mask_key(slot).map_err(JsValue::from_str)
    }

    /// Configures compact quotient topology (`"none"`, `"flat_torus"`, `"poincare_s3"`).
    pub fn set_topology_config(
        &mut self,
        mode: &str,
        lx_mpc: f64,
        ly_mpc: f64,
        lz_mpc: f64,
    ) -> Result<(), JsValue> {
        self.set_topology_config_key(mode, lx_mpc, ly_mpc, lz_mpc)
            .map_err(JsValue::from_str)
    }

    /// Returns active compact topology status `{ mode, lx_mpc, ly_mpc, lz_mpc, compatible, ... }` for `slot`.
    pub fn get_topology_status(&self, slot: &str) -> Result<JsValue, JsValue> {
        let status = self.topology_status_key(slot).map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&status).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Returns fundamental-cell wireframe edge vertices `[x0, y0, z0, x1, y1, z1, ...]` (`f32`).
    pub fn get_topology_wireframe_3d_f32(
        &self,
        slot: &str,
        projection: &str,
    ) -> Result<Vec<f32>, JsValue> {
        self.topology_wireframe_3d_key(slot, projection)
            .map_err(JsValue::from_str)
    }

    /// Returns fundamental-cell wireframe edge vertices in 4D `[x, y, z, t, ...]` (`f32`).
    pub fn get_topology_wireframe_4d_f32(&self, slot: &str) -> Result<Vec<f32>, JsValue> {
        self.topology_wireframe_4d_key(slot)
            .map_err(JsValue::from_str)
    }

    /// Returns bounded ghost replicas in 3D `[x, y, z, ...]` (`f32`).
    pub fn compute_topology_replicas_3d_f32(
        &self,
        slot: &str,
        projection: &str,
        max_total_points: usize,
    ) -> Result<Vec<f32>, JsValue> {
        self.topology_replicas_3d_key(slot, projection, max_total_points)
            .map_err(JsValue::from_str)
    }

    /// Returns bounded ghost replicas in 4D `[x, y, z, t, ...]` (`f32`).
    pub fn compute_topology_replicas_4d_f32(
        &self,
        slot: &str,
        max_total_points: usize,
    ) -> Result<Vec<f32>, JsValue> {
        self.topology_replicas_4d_key(slot, max_total_points)
            .map_err(JsValue::from_str)
    }

    /// Computes a camera frustum acquisition/retention plan in cosmology-invariant `(RA, Dec, z)`
    /// tiles (`CameraTilePlan`) for `slot`.
    pub fn plan_camera_tiles(
        &self,
        slot: &str,
        source_id: &str,
        filters_hash: &str,
        request_json: &str,
    ) -> Result<JsValue, JsValue> {
        let req: CameraFrustumRequest = serde_json::from_str(request_json)
            .map_err(|_| JsValue::from_str("error.tile.invalid_key"))?;
        let plan = self
            .plan_camera_tiles_key(slot, source_id, filters_hash, &req)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&plan).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Parses and inserts or replaces a single `(HEALPix × z_shell × LOD)` tile into the active
    /// out-of-core registry, clipping to exact pixel/redshift bounds when `clip_to_tile` is `true`.
    pub fn upsert_catalog_tile(
        &mut self,
        key_json: &str,
        raw: &str,
        format: &str,
        access_tick: u64,
        clip_to_tile: bool,
    ) -> Result<JsValue, JsValue> {
        let key: CatalogTileKey = serde_json::from_str(key_json)
            .map_err(|_| JsValue::from_str("error.tile.invalid_key"))?;
        let stats = self
            .upsert_catalog_tile_key(key, raw, format, access_tick, clip_to_tile)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&stats).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Parses and incrementally appends a non-saturated redshift sub-slice to a resident tile.
    pub fn append_catalog_tile_chunk(
        &mut self,
        key_json: &str,
        raw: &str,
        format: &str,
        access_tick: u64,
        clip_to_tile: bool,
    ) -> Result<JsValue, JsValue> {
        let key: CatalogTileKey = serde_json::from_str(key_json)
            .map_err(|_| JsValue::from_str("error.tile.invalid_key"))?;
        let stats = self
            .append_catalog_tile_chunk_key(key, raw, format, access_tick, clip_to_tile)
            .map_err(JsValue::from_str)?;
        serde_wasm_bindgen::to_value(&stats).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Updates LRU `last_access_tick` stamps for all currently visible / retained tile IDs.
    pub fn touch_tiles(
        &mut self,
        tile_ids_json: &str,
        access_tick: u64,
    ) -> Result<JsValue, JsValue> {
        let ids: Vec<String> = serde_json::from_str(tile_ids_json)
            .map_err(|_| JsValue::from_str("error.tile.invalid_key"))?;
        let stats = self.touch_tiles_key(&ids, access_tick);
        serde_wasm_bindgen::to_value(&stats).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Evicts oldest-used resident tiles outside `protected_ids_json` ($R_{\mathrm{keep}}$)
    /// until resident object count satisfies `max_objects` (or default configured budget if `0`).
    pub fn evict_tiles_lru(
        &mut self,
        protected_ids_json: &str,
        max_objects: usize,
    ) -> Result<JsValue, JsValue> {
        let ids: Vec<String> = serde_json::from_str(protected_ids_json)
            .map_err(|_| JsValue::from_str("error.tile.invalid_key"))?;
        let stats = self.evict_tiles_lru_key(&ids, max_objects);
        serde_wasm_bindgen::to_value(&stats).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Returns `true` when `canonical_id` is currently loaded in the resident tile registry.
    pub fn has_tile(&self, canonical_id: &str) -> bool {
        self.tile_registry.tiles.contains_key(canonical_id)
    }

    /// Empties the resident tile registry and leaves tiled streaming mode.
    pub fn clear_tile_registry(&mut self) -> Result<JsValue, JsValue> {
        let stats = self.clear_tile_registry_key();
        serde_wasm_bindgen::to_value(&stats).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Returns live statistics about resident tiles, RAM budget, and GPU cap.
    pub fn get_tile_registry_stats(&self) -> Result<JsValue, JsValue> {
        let stats = self.tile_registry_stats_key();
        serde_wasm_bindgen::to_value(&stats).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Computes projected 3D `[x, y, z, ...]` positions across all resident tiles for `slot`
    /// (`"orthogonal"`, `"stereographic"`, or `"gnomonic"`), striding uniformly if above `max_points`.
    pub fn compute_tiled_positions_projected_f32(
        &self,
        slot: &str,
        projection: &str,
        max_points: usize,
    ) -> Result<Vec<f32>, JsValue> {
        self.compute_tiled_positions_projected_xyz_key(slot, projection, max_points)
            .map_err(JsValue::from_str)
    }

    /// Computes 4D `[x, y, z, t, ...]` coordinates across all resident tiles for `slot`.
    pub fn compute_tiled_positions_4d_f32(
        &self,
        slot: &str,
        max_points: usize,
    ) -> Result<Vec<f32>, JsValue> {
        self.compute_tiled_positions_xyzt_key(slot, max_points)
            .map_err(JsValue::from_str)
    }

    /// Computes 6-view `[x, y, ...]` projections across all resident tiles for `slot`.
    pub fn compute_tiled_six_projections_f32(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
        max_points: usize,
    ) -> Result<Vec<f32>, JsValue> {
        self.compute_tiled_six_projections_xy_key(slot, ra_rad, dec_rad, beta_rad, max_points)
            .map_err(JsValue::from_str)
    }

    /// Computes per-object scalar values across all resident tiles matching `compute_tiled_positions_*` stride.
    pub fn compute_tiled_scalars_f32(
        &self,
        slot: &str,
        metric: &str,
        max_points: usize,
    ) -> Result<Vec<f32>, JsValue> {
        self.compute_tiled_scalars_key(slot, metric, max_points)
            .map_err(JsValue::from_str)
    }

    /// Returns lightweight descriptors (`canonical_id, revision, lod_tier, point_count`) for delta GPU sync.
    pub fn get_tile_gpu_descriptors(&self) -> Result<JsValue, JsValue> {
        let list = self.tile_gpu_descriptors_key();
        serde_wasm_bindgen::to_value(&list).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Builds a zero-copy per-tile GPU upload handle (`positions`, `scalars`, `bounding_sphere`).
    pub fn compute_single_tile_gpu_payload_fast(
        &self,
        slot: &str,
        canonical_id: &str,
        projection: &str,
        metric: &str,
    ) -> Result<TileGpuPayloadHandle, JsValue> {
        let (meta, positions, scalars) = self
            .compute_single_tile_gpu_payload_key(slot, canonical_id, projection, metric)
            .map_err(JsValue::from_str)?;
        Ok(TileGpuPayloadHandle {
            meta,
            positions,
            scalars,
        })
    }
}

impl Default for UniverseSession {
    fn default() -> Self {
        Self::new()
    }
}
