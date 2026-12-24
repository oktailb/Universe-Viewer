//! `uv-wasm` — WebAssembly bridge exposing `uv-core` to the TypeScript / WebGL frontend.
//!
//! All errors exposed to JavaScript carry stable English i18n keys matching
//! `v3/config/i18n/` rather than hardcoded user-facing prose.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::hash::{Hash as _, Hasher as _};

mod tile_registry;

use wasm_bindgen::prelude::*;

use crate::tile_registry::{
    TileGpuDescriptor, TileRegistry, TileRegistryStats, ensure_tile_slot_cache,
};
use serde::Serialize;
use uv_core::catalog::{
    Catalog, CatalogError, CatalogFormat, CatalogObject, parse_catalog, parse_fits_bytes,
};
use uv_core::columnar::{
    export_objects_arrow_ipc, export_objects_uvcol, is_columnar_magic, parse_columnar_bytes,
};
use uv_core::config::{CustomModelConfig, NumericsConfig, PhysicalConstants};
use uv_core::diagnostics::{
    ComparisonReport, Correlation2DReport, CorrelationOptions, CorrelationReport, Curve2D,
    OmegaPlaneCurves, RadialHomogeneityReport, RadialSelectionMode, RedshiftHistogram,
    SchmidtFluxConfig, compute_causal_cells, compute_correlation_2d_with_options,
    compute_correlation_xi_with_options, compute_distance_curve, compute_integrand_curve,
    compute_iso_age_curve, compute_iso_causal_cells_curve, compute_lookback_curve,
    compute_omega_plane_curves, compute_present_age_gyr, compute_radial_homogeneity,
    compute_redshift_histogram, compute_scale_factor_curve, compute_schmidt_v_vmax,
    compute_spacetime_curve, compute_volume_distortion_curve, summarize_distance_comparison,
};
use uv_core::geometry::{
    CompactTopologyConfig, Hypercube4D, MetricSignature, ObserverFrame, Projection3D,
    ProjectionBasis, Vec4, ViewKind, project_4d_to_3d,
};
use uv_core::model::{CosmologyModel, ModelError, ModelRegistry, ParameterSpec};
use uv_core::models::custom::{CustomEquationModel, SANDBOX_MODEL_ID};
use uv_core::numerics::{DistanceTable, IsotropicConeConfig, generate_isotropic_catalog_with_rsd};
use uv_core::sandbox::{EquationProgram, EquationSource};
use uv_core::tiles::{CameraFrustumRequest, CameraTilePlan, CatalogTileKey, plan_camera_tiles};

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

/// Public metadata of a registered cosmological model (localized via i18n keys).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelInfo {
    /// Stable programmatic model identifier (e.g. `"flrw_lcdm"`, `"tired_light"`).
    pub id: String,
    /// Stable i18n key for the human-readable model display name.
    pub name_key: String,
    /// Stable i18n key for the short scientific model description.
    pub description_key: String,
}

/// 128-bit double digest `(SipHash-1-3, FNV-1a-64)` for zero-allocation ID deduplication.
fn digest_id_128(id: &str) -> (u64, u64) {
    let mut sip = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut sip);
    let h1 = sip.finish();

    const FNV_OFFSET: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;
    let mut h2 = FNV_OFFSET;
    for &b in id.as_bytes() {
        h2 ^= b as u64;
        h2 = h2.wrapping_mul(FNV_PRIME);
    }
    (h1, h2)
}

/// Summary statistics for objects inside a 4D hypercube selection.
#[derive(Debug, Clone, Serialize)]
pub struct SelectionSummary {
    /// Binary mask (`1` = inside hypercube, `0` = outside) aligned with catalog order.
    pub mask: Vec<u8>,
    /// Number of selected objects.
    pub selected_count: usize,
    /// Total number of objects in the catalog.
    pub total_count: usize,
    /// Minimum redshift among selected objects (`None` if empty).
    pub z_min: Option<f64>,
    /// Maximum redshift among selected objects (`None` if empty).
    pub z_max: Option<f64>,
    /// Mean redshift among selected objects (`None` if empty).
    pub z_mean: Option<f64>,
    /// Right ascension of the mean unit direction vector, in degrees (`None` if empty).
    pub centroid_ra_deg: Option<f64>,
    /// Declination of the mean unit direction vector, in degrees (`None` if empty).
    pub centroid_dec_deg: Option<f64>,
    /// Mean 3D spatial position `[x, y, z]` in Mpc (`None` if empty).
    pub centroid_xyz: Option<[f64; 3]>,
    /// Mean projected 4D coordinates `[px, py, pz, pt]` in observer basis, in Mpc (`None` if empty).
    pub centroid_proj_xyzt: Option<[f64; 4]>,
}

/// Selection metadata serialized to JS without copying the multi-megabyte binary mask buffer.
#[derive(Debug, Clone, Serialize)]
pub struct SelectionMetadata {
    /// Number of selected objects.
    pub selected_count: usize,
    /// Total number of objects in the catalog.
    pub total_count: usize,
    /// Minimum redshift among selected objects (`None` if empty).
    pub z_min: Option<f64>,
    /// Maximum redshift among selected objects (`None` if empty).
    pub z_max: Option<f64>,
    /// Mean redshift among selected objects (`None` if empty).
    pub z_mean: Option<f64>,
    /// Right ascension of the mean unit direction vector, in degrees (`None` if empty).
    pub centroid_ra_deg: Option<f64>,
    /// Declination of the mean unit direction vector, in degrees (`None` if empty).
    pub centroid_dec_deg: Option<f64>,
    /// Mean 3D spatial position `[x, y, z]` in Mpc (`None` if empty).
    pub centroid_xyz: Option<[f64; 3]>,
    /// Mean projected 4D coordinates `[px, py, pz, pt]` in observer basis, in Mpc (`None` if empty).
    pub centroid_proj_xyzt: Option<[f64; 4]>,
}

impl SelectionMetadata {
    fn from_summary(s: &SelectionSummary) -> Self {
        Self {
            selected_count: s.selected_count,
            total_count: s.total_count,
            z_min: s.z_min,
            z_max: s.z_max,
            z_mean: s.z_mean,
            centroid_ra_deg: s.centroid_ra_deg,
            centroid_dec_deg: s.centroid_dec_deg,
            centroid_xyz: s.centroid_xyz,
            centroid_proj_xyzt: s.centroid_proj_xyzt,
        }
    }
}

/// High-volume selection handle returning small JSON metadata alongside a zero-boxing `Uint8Array` mask.
#[wasm_bindgen]
pub struct SelectionResult {
    mask: Vec<u8>,
    meta: SelectionMetadata,
}

#[wasm_bindgen]
impl SelectionResult {
    /// Returns `{ selected_count, total_count, z_min, ... }` without the binary mask array.
    pub fn meta(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.meta).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    /// Takes ownership of the binary mask as a raw JS `Uint8Array`.
    pub fn take_mask(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.mask)
    }
}

/// Lightweight metadata describing one per-tile GPU VBO upload (`TileGpuPayloadHandle`).
#[derive(Debug, Clone, Serialize)]
pub struct TileGpuPayloadMeta {
    pub canonical_id: String,
    pub revision: u64,
    pub lod_tier: u8,
    pub point_count: usize,
    pub bounding_sphere: [f32; 4],
}

/// Zero-copy WebGL2 tile upload handle transferring typed `Float32Array` buffers out of WASM.
#[wasm_bindgen]
pub struct TileGpuPayloadHandle {
    meta: TileGpuPayloadMeta,
    positions: Vec<f32>,
    scalars: Vec<f32>,
}

#[wasm_bindgen]
impl TileGpuPayloadHandle {
    pub fn meta(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.meta).map_err(|_| JsValue::from_str(ERR_SERIALIZE))
    }

    pub fn take_positions(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.positions)
    }

    pub fn take_scalars(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.scalars)
    }
}

/// Observer Earth `(z = 0)` coordinates in both 3D viewport space and 4D observer-basis space.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct EarthMarker {
    /// Projected 3D viewport coordinates `[x, y, z]`, in Mpc.
    pub xyz: [f64; 3],
    /// Projected 4D coordinates `[px, py, pz, pt]` in the active observer basis, in Mpc.
    pub proj_xyzt: [f64; 4],
}

/// Public summary metadata and cosmological observables of a catalog object identified by index.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogObjectInfo {
    /// Zero-based object index in the loaded catalog.
    pub index: usize,
    /// Optional identifier from the source catalog.
    pub id: Option<String>,
    /// Right ascension $\alpha$ in degrees $[0, 360)$.
    pub ra_deg: f64,
    /// Declination $\delta$ in degrees $[-90, 90]$.
    pub dec_deg: f64,
    /// Observed spectroscopic/photometric redshift $z$.
    pub redshift: f64,
    /// Optional apparent magnitude.
    pub magnitude: Option<f64>,
    /// Radial comoving distance $D_C(z)$ under active slot A (Mpc).
    pub comoving_distance_mpc: Option<f64>,
    /// Angular diameter distance $D_A(z)$ under active slot A (Mpc).
    pub angular_diameter_distance_mpc: Option<f64>,
    /// Lookback time $t_L(z)$ under active slot A (Gyr), if model has expansion history.
    pub lookback_time_gyr: Option<f64>,
    /// Cosmic age $t(z) = t_0 - t_L(z)$ at emission epoch under active slot A (Gyr).
    pub cosmic_age_gyr: Option<f64>,
    /// Physical transverse angular scale $D_A(z) \times 1000 \times \pi / 648000$ in $\mathrm{kpc}/\mathrm{arcsec}$.
    pub kpc_per_arcsec: Option<f64>,
}

/// Comoving geodesic measurement between two catalog objects.
#[derive(Debug, Clone, Serialize)]
pub struct GeodesicMeasurement {
    /// First selected catalog object.
    pub first: CatalogObjectInfo,
    /// Second selected catalog object.
    pub second: CatalogObjectInfo,
    /// Exact geodesic comoving distance under model A, in Mpc.
    pub distance_a_mpc: f64,
    /// Optional exact geodesic comoving distance under model B, in Mpc.
    pub distance_b_mpc: Option<f64>,
    /// Sky angular separation between the two lines of sight, in degrees.
    pub angular_separation_deg: f64,
}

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
const ERR_INVALID_TOPOLOGY_MODE: &str = "error.wasm.invalid_topology_mode";
const ERR_INVALID_SCALAR_METRIC: &str = "error.wasm.invalid_scalar_metric";
const ERR_INVALID_OBJECT_INDEX: &str = "error.wasm.invalid_object_index";
const ERR_NO_CATALOG: &str = "error.wasm.no_catalog";
const ERR_SERIALIZE: &str = "error.wasm.serialize";

/// Runtime domain validity summary for one cosmological slot against the loaded catalog.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SlotDomainStatus {
    pub total_count: usize,
    pub valid_count: usize,
    pub out_of_domain_count: usize,
    pub valid_z_max: Option<f64>,
    pub oob_min_z: Option<f64>,
    pub oob_max_z: Option<f64>,
    pub boundary_radius_mpc: f64,
    pub angular_boundary_radius_mpc: f64,
}

/// Active compact topology summary serialized to JavaScript for a cosmological slot.
#[derive(Debug, Clone, Serialize)]
pub struct TopologyStatus {
    pub mode: String,
    pub lx_mpc: f64,
    pub ly_mpc: f64,
    pub lz_mpc: f64,
    pub compatible: bool,
    pub replica_shells: usize,
    pub fundamental_volume_mpc3: Option<f64>,
}

/// Summary of the loaded astronomical catalog for thesis/scientific reporting.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogReportSummary {
    pub name: String,
    pub count: usize,
    pub z_min: Option<f64>,
    pub z_max: Option<f64>,
    pub z_mean: Option<f64>,
    pub with_magnitude_count: usize,
}

/// Runtime scientific constants, numerics tolerances, and catalog summary for PDF reporting.
#[derive(Debug, Clone, Serialize)]
pub struct SessionReportMetadata {
    pub crate_version: String,
    pub constants: PhysicalConstants,
    pub numerics: NumericsConfig,
    pub catalog: Option<CatalogReportSummary>,
}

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

/// Structured error DTO forwarded to JS when `i18n_params` are available.
#[derive(Serialize)]
struct WasmI18nErrorDto {
    key: &'static str,
    params: BTreeMap<&'static str, String>,
}

fn serialize_wasm_error(dto: &WasmI18nErrorDto) -> JsValue {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    dto.serialize(&serializer)
        .unwrap_or_else(|_| JsValue::from_str(dto.key))
}

fn catalog_error_to_js(err: CatalogError) -> JsValue {
    let key = err.i18n_key();
    let params: BTreeMap<&'static str, String> = err.i18n_params().into_iter().collect();
    serialize_wasm_error(&WasmI18nErrorDto { key, params })
}

fn model_error_to_js(err: &ModelError) -> JsValue {
    let key = err.i18n_key();
    let params_vec = err.i18n_params();
    if params_vec.is_empty() {
        return JsValue::from_str(key);
    }
    let params: BTreeMap<&'static str, String> = params_vec.into_iter().collect();
    serialize_wasm_error(&WasmI18nErrorDto { key, params })
}

#[derive(Debug)]
enum SessionError {
    Key(&'static str),
    Model(ModelError),
}

impl SessionError {
    fn i18n_key(&self) -> &'static str {
        match self {
            Self::Key(k) => k,
            Self::Model(m) => m.i18n_key(),
        }
    }

    fn to_js(&self) -> JsValue {
        match self {
            Self::Key(k) => JsValue::from_str(k),
            Self::Model(m) => model_error_to_js(m),
        }
    }
}

fn key_error_to_js(key: &'static str, format: &str) -> JsValue {
    if key == ERR_UNKNOWN_FORMAT {
        let mut params = BTreeMap::new();
        params.insert("format", format.to_string());
        return serialize_wasm_error(&WasmI18nErrorDto { key, params });
    }
    JsValue::from_str(key)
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

    fn slot_uses_topology(&self, signature: MetricSignature) -> bool {
        match self.topology {
            CompactTopologyConfig::None => false,
            CompactTopologyConfig::FlatTorus3 { .. } => true,
            CompactTopologyConfig::PoincareDodecahedron => {
                signature == MetricSignature::Euclidean4D
            }
        }
    }

    /// Configures compact spatial quotient topology (`"none"`, `"flat_torus"`, `"poincare_s3"`).
    pub fn set_topology_config_key(
        &mut self,
        mode: &str,
        lx_mpc: f64,
        ly_mpc: f64,
        lz_mpc: f64,
    ) -> Result<(), &'static str> {
        let next = match mode.trim().to_ascii_lowercase().as_str() {
            TOPO_NONE => CompactTopologyConfig::None,
            TOPO_FLAT_TORUS => {
                let cfg = CompactTopologyConfig::FlatTorus3 {
                    lx_mpc,
                    ly_mpc,
                    lz_mpc,
                };
                cfg.validate().map_err(|err| err.i18n_key())?;
                cfg
            }
            TOPO_POINCARE_S3 => {
                let sig = self.slot_model(SLOT_A)?.metric_signature();
                if sig != MetricSignature::Euclidean4D {
                    return Err("error.geometry.poincare_requires_closed");
                }
                CompactTopologyConfig::PoincareDodecahedron
            }
            _ => return Err(ERR_INVALID_TOPOLOGY_MODE),
        };
        if self.topology == next {
            return Ok(());
        }
        self.topology = next;
        self.cache_a.borrow_mut().embedded_4d = None;
        self.cache_b.borrow_mut().embedded_4d = None;
        self.tile_registry.invalidate_all();
        Ok(())
    }

    /// Returns metadata describing active compact topology compatibility and fundamental volume.
    pub fn topology_status_key(&self, slot: &str) -> Result<TopologyStatus, &'static str> {
        let model = self.slot_model(slot)?;
        let sig = model.metric_signature();
        let r0 = model.curvature_radius();
        let angular = self.radial_mode == RADIAL_ANGULAR;
        Ok(match self.topology {
            CompactTopologyConfig::None => TopologyStatus {
                mode: TOPO_NONE.to_string(),
                lx_mpc: 0.0,
                ly_mpc: 0.0,
                lz_mpc: 0.0,
                compatible: true,
                replica_shells: 0,
                fundamental_volume_mpc3: None,
            },
            CompactTopologyConfig::FlatTorus3 {
                lx_mpc,
                ly_mpc,
                lz_mpc,
            } => TopologyStatus {
                mode: TOPO_FLAT_TORUS.to_string(),
                lx_mpc,
                ly_mpc,
                lz_mpc,
                compatible: true,
                replica_shells: TORUS_REPLICA_SHELLS,
                fundamental_volume_mpc3: Some(lx_mpc * ly_mpc * lz_mpc),
            },
            CompactTopologyConfig::PoincareDodecahedron => {
                let compatible = !angular && sig == MetricSignature::Euclidean4D;
                let vol = r0.filter(|_| compatible).map(|r| {
                    // Total S³ volume = 2 π² R₀³, partitioned equally across 120 copies of I*.
                    (2.0 * std::f64::consts::PI * std::f64::consts::PI * r * r * r) / 120.0
                });
                TopologyStatus {
                    mode: TOPO_POINCARE_S3.to_string(),
                    lx_mpc: 0.0,
                    ly_mpc: 0.0,
                    lz_mpc: 0.0,
                    compatible,
                    replica_shells: if compatible {
                        POINCARE_REPLICA_SHELLS
                    } else {
                        0
                    },
                    fundamental_volume_mpc3: vol,
                }
            }
        })
    }

    fn effective_topology_for(&self, signature: MetricSignature) -> Option<CompactTopologyConfig> {
        match self.topology {
            CompactTopologyConfig::None => None,
            CompactTopologyConfig::FlatTorus3 { .. } => Some(self.topology),
            CompactTopologyConfig::PoincareDodecahedron => {
                (!matches!(self.radial_mode.as_str(), RADIAL_ANGULAR)
                    && signature == MetricSignature::Euclidean4D)
                    .then_some(self.topology)
            }
        }
    }

    /// Generates fundamental-domain wireframe edge endpoints projected to 3D `[x0, y0, z0, x1, y1, z1, ...]`.
    pub fn topology_wireframe_3d_key(
        &self,
        slot: &str,
        projection: &str,
    ) -> Result<Vec<f32>, &'static str> {
        let mode = parse_projection_3d(projection)?;
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let Some(topo) = self.effective_topology_for(signature) else {
            return Ok(Vec::new());
        };
        let eff_sig = if self.radial_mode == RADIAL_ANGULAR {
            MetricSignature::Flat3D
        } else {
            signature
        };
        let segments = topo
            .wireframe_segments(eff_sig, r0)
            .map_err(|err| err.i18n_key())?;
        let mut out = Vec::with_capacity(segments.len() * STRIDE_XYZ * 2);
        let push_pt = |out: &mut Vec<f32>, p: Vec4| {
            if self.radial_mode != RADIAL_ANGULAR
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
        };
        for (a, b) in segments {
            push_pt(&mut out, a);
            push_pt(&mut out, b);
        }
        Ok(out)
    }

    /// Generates fundamental-domain wireframe edge endpoints in 4D `[x, y, z, t, ...]` for 6-view projection.
    pub fn topology_wireframe_4d_key(&self, slot: &str) -> Result<Vec<f32>, &'static str> {
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let Some(topo) = self.effective_topology_for(signature) else {
            return Ok(Vec::new());
        };
        let eff_sig = if self.radial_mode == RADIAL_ANGULAR {
            MetricSignature::Flat3D
        } else {
            signature
        };
        let segments = topo
            .wireframe_segments(eff_sig, r0)
            .map_err(|err| err.i18n_key())?;
        let mut out = Vec::with_capacity(segments.len() * STRIDE_XYZT * 2);
        for (a, b) in segments {
            out.extend_from_slice(&[a.x as f32, a.y as f32, a.z as f32, a.t as f32]);
            out.extend_from_slice(&[b.x as f32, b.y as f32, b.z as f32, b.t as f32]);
        }
        Ok(out)
    }

    fn slot_adjacent_replicas_4d(
        &self,
        slot: &str,
        max_total_points: usize,
    ) -> Result<Vec<Vec4>, &'static str> {
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let Some(topo) = self.effective_topology_for(signature) else {
            return Ok(Vec::new());
        };
        let shells = match topo {
            CompactTopologyConfig::None => return Ok(Vec::new()),
            CompactTopologyConfig::FlatTorus3 { .. } => TORUS_REPLICA_SHELLS,
            CompactTopologyConfig::PoincareDodecahedron => POINCARE_REPLICA_SHELLS,
        };
        let budget = if max_total_points == 0 {
            DEFAULT_MAX_REPLICA_POINTS
        } else {
            max_total_points
        };
        self.with_slot_embedded(slot, |embedded| {
            let cache = self.slot_cache(slot)?.borrow();
            let distances = cache.distances_mpc.as_deref();
            let valid: Vec<Vec4> = embedded
                .iter()
                .enumerate()
                .filter_map(|(idx, &p)| {
                    let ok = distances
                        .and_then(|d| d.get(idx))
                        .is_none_or(|d| d.is_finite());
                    ok.then_some(p)
                })
                .collect();
            if valid.is_empty() {
                return Ok(Vec::new());
            }
            let total_unthrottled = valid.len().saturating_mul(shells);
            let stride = total_unthrottled.div_ceil(budget).max(1);
            let eff_sig = if self.radial_mode == RADIAL_ANGULAR {
                MetricSignature::Flat3D
            } else {
                signature
            };
            topo.adjacent_replicas(&valid, eff_sig, r0, stride)
                .map_err(|err| err.i18n_key())
        })?
    }

    /// Generates bounded ghost replica positions in 3D `[x, y, z, ...]`.
    pub fn topology_replicas_3d_key(
        &self,
        slot: &str,
        projection: &str,
        max_total_points: usize,
    ) -> Result<Vec<f32>, &'static str> {
        let mode = parse_projection_3d(projection)?;
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let angular = self.radial_mode == RADIAL_ANGULAR;
        let reps = self.slot_adjacent_replicas_4d(slot, max_total_points)?;
        let mut out = Vec::with_capacity(reps.len() * STRIDE_XYZ);
        for p in reps {
            if !angular && let Ok(xyz) = project_4d_to_3d(p, signature, r0, mode) {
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
    }

    /// Generates bounded ghost replica positions in 4D `[x, y, z, t, ...]`.
    pub fn topology_replicas_4d_key(
        &self,
        slot: &str,
        max_total_points: usize,
    ) -> Result<Vec<f32>, &'static str> {
        let reps = self.slot_adjacent_replicas_4d(slot, max_total_points)?;
        let mut out = Vec::with_capacity(reps.len() * STRIDE_XYZT);
        for p in reps {
            out.extend_from_slice(&[p.x as f32, p.y as f32, p.z as f32, p.t as f32]);
        }
        Ok(out)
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

    fn store_catalog(&mut self, catalog: Catalog) -> usize {
        let count = catalog.objects.len();
        self.tile_registry.clear();
        self.catalog = Some(catalog);
        self.invalidate_all_caches();
        count
    }

    fn merge_catalog(&mut self, mut incoming: Catalog) -> usize {
        if let Some(existing) = self.catalog.as_mut() {
            existing.objects.append(&mut incoming.objects);
            let total = existing.objects.len();
            self.invalidate_all_caches();
            return total;
        }
        self.store_catalog(incoming)
    }

    fn merge_catalog_dedup(&mut self, incoming: Catalog) -> usize {
        let Some(existing) = self.catalog.as_mut() else {
            return self.store_catalog(incoming);
        };
        let mut seen_digests: HashSet<(u64, u64)> = HashSet::with_capacity(existing.objects.len());
        for obj in &existing.objects {
            if let Some(id_str) = obj.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                seen_digests.insert(digest_id_128(id_str));
            }
        }
        existing.objects.reserve(incoming.objects.len());
        for obj in incoming.objects {
            if let Some(id_str) = obj.id.as_deref().map(str::trim).filter(|s| !s.is_empty())
                && !seen_digests.insert(digest_id_128(id_str))
            {
                continue;
            }
            existing.objects.push(obj);
        }
        existing.objects.shrink_to_fit();
        let total = existing.objects.len();
        self.invalidate_all_caches();
        total
    }

    /// Drops cached distances, lookback times, and 4D embeddings for `slot` to reclaim WASM RAM.
    pub fn release_slot_cache_key(&self, slot: &str) -> Result<(), &'static str> {
        self.slot_cache(slot)?.borrow_mut().invalidate();
        Ok(())
    }

    /// Parses and stores a catalog in session memory (native-testable core).
    pub fn load_catalog_key(&mut self, raw: &str, format: &str) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        Ok(self.store_catalog(catalog))
    }

    /// Parses and stores a catalog slice strictly for global statistical diagnostics (`self.catalog`)
    /// without clearing active camera tiles (`self.tile_registry`).
    pub fn load_diagnostic_catalog_key(
        &mut self,
        raw: &str,
        format: &str,
    ) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        let count = catalog.objects.len();
        self.catalog = Some(catalog);
        self.cache_a.borrow_mut().invalidate();
        self.cache_b.borrow_mut().invalidate();
        Ok(count)
    }

    /// Parses and appends objects to the active session catalog (native-testable core).
    pub fn append_catalog_key(&mut self, raw: &str, format: &str) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        Ok(self.merge_catalog(catalog))
    }

    /// Parses a catalog slice and merges only non-duplicate object IDs into the active catalog.
    pub fn append_catalog_dedup_key(
        &mut self,
        raw: &str,
        format: &str,
    ) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        Ok(self.merge_catalog_dedup(catalog))
    }

    fn parse_catalog_bytes_shared(bytes: &[u8], format: &str) -> Result<Catalog, &'static str> {
        if format.trim().eq_ignore_ascii_case(FORMAT_FITS) {
            return parse_fits_bytes(bytes).map_err(|err| err.i18n_key());
        }
        let fmt_lower = format.trim().to_ascii_lowercase();
        if fmt_lower == FORMAT_UVCOL || fmt_lower == FORMAT_ARROW || is_columnar_magic(bytes) {
            return parse_columnar_bytes(bytes).map_err(|err| err.i18n_key());
        }
        let fmt = parse_format_key(format)?;
        let raw = String::from_utf8_lossy(bytes);
        parse_catalog(&raw, fmt).map_err(|err| err.i18n_key())
    }

    /// Parses and stores a binary or text catalog buffer in session memory (native-testable core).
    ///
    /// Non-FITS text inputs use lossy UTF-8 decoding so legacy ISO-8859-1 astronomical tables
    /// (such as VizieR VOTables containing Latin-1 flag bytes) load cleanly like `File.text()`.
    pub fn load_catalog_bytes_key(
        &mut self,
        bytes: &[u8],
        format: &str,
    ) -> Result<usize, &'static str> {
        let catalog = Self::parse_catalog_bytes_shared(bytes, format)?;
        Ok(self.store_catalog(catalog))
    }

    /// Parses and stores an external random baseline catalog $R$ for masked two-point
    /// correlation diagnostics (native-testable core).
    pub fn load_random_catalog_key(
        &mut self,
        raw: &str,
        format: &str,
    ) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        let count = catalog.objects.len();
        self.random_catalog = Some(catalog);
        Ok(count)
    }

    /// Parses and stores an external random baseline catalog $R$ from raw bytes or FITS.
    pub fn load_random_catalog_bytes_key(
        &mut self,
        bytes: &[u8],
        format: &str,
    ) -> Result<usize, &'static str> {
        let catalog = Self::parse_catalog_bytes_shared(bytes, format)?;
        let count = catalog.objects.len();
        self.random_catalog = Some(catalog);
        Ok(count)
    }

    /// Clears any loaded external random catalog $R$.
    pub fn clear_random_catalog_key(&mut self) {
        self.random_catalog = None;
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
            SCALAR_METRIC_ABS_MAGNITUDE => self.compute_abs_magnitudes(slot, catalog),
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

    /// Samples boundary curves on the $(\Omega_m, \Omega_\Lambda)$ plane (native-testable core).
    pub fn omega_plane_curves_key(
        &self,
        om_max: f64,
        samples: usize,
    ) -> Result<OmegaPlaneCurves, &'static str> {
        compute_omega_plane_curves(om_max, samples).map_err(|err| err.i18n_key())
    }

    /// Computes an A/B comparison report between slot A and slot B (native-testable core).
    pub fn compare_ab_key(&self) -> Result<ComparisonReport, &'static str> {
        let object_count = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?.objects.len();
        let model_a_id = self.slot_model_id(SLOT_A)?;
        let model_b_id = self.slot_model_id(SLOT_B)?;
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
        Ok(summarize_distance_comparison(
            model_a_id,
            model_b_id,
            object_count,
            dist_a.iter().copied().zip(dist_b.iter().copied()),
        ))
    }

    /// Samples the distance curve $d(z)$ for the model bound to `slot` (native-testable core).
    pub fn distance_curve_key(
        &self,
        slot: &str,
        z_max: f64,
        samples: usize,
    ) -> Result<Curve2D, &'static str> {
        let model = self.slot_model(slot)?;
        compute_distance_curve(model, z_max, samples).map_err(|err| err.i18n_key())
    }

    /// Samples the differential volume distortion ratio $(dV_B/dz)/(dV_A/dz)$ over $[0, z_{\max}]$.
    pub fn volume_distortion_curve_key(
        &self,
        z_max: f64,
        samples: usize,
    ) -> Result<Curve2D, &'static str> {
        let model_a = self.slot_model(SLOT_A)?;
        let model_b = self.slot_model(SLOT_B)?;
        compute_volume_distortion_curve(model_a, model_b, z_max, samples)
            .map_err(|err| err.i18n_key())
    }

    /// Evaluates radial $V/V_{\max}$ homogeneity, KS $D$, and reduced $\chi^2_\nu$ for A (and optional B).
    pub fn compute_radial_homogeneity_key(
        &self,
        mask: &[u8],
        bins: usize,
        include_b: bool,
    ) -> Result<RadialHomogeneityReport, &'static str> {
        let selected = self.selected_objects(mask)?;
        let redshifts: Vec<f64> = selected.iter().map(|o| o.redshift).collect();
        let model_a = self.slot_model(SLOT_A)?;
        let model_b = if include_b {
            Some(self.slot_model(SLOT_B)?)
        } else {
            None
        };
        compute_radial_homogeneity(model_a, model_b, &redshifts, bins, &self.numerics)
            .map_err(|err| err.i18n_key())
    }

    /// Evaluates radial $V/V_{\max}$ homogeneity with optional Schmidt (1968) flux-limit
    /// completeness (`apparent_mag_limit`, `k_corr_alpha`) when `use_flux_limit` is `true`.
    pub fn compute_schmidt_v_vmax_key(
        &self,
        mask: &[u8],
        bins: usize,
        include_b: bool,
        use_flux_limit: bool,
        apparent_mag_limit: f64,
        k_corr_alpha: f64,
    ) -> Result<RadialHomogeneityReport, &'static str> {
        let selected = self.selected_objects(mask)?;
        let model_a = self.slot_model(SLOT_A)?;
        let model_b = if include_b {
            Some(self.slot_model(SLOT_B)?)
        } else {
            None
        };
        let flux = use_flux_limit.then_some(SchmidtFluxConfig {
            apparent_mag_limit,
            k_corr_alpha,
        });
        compute_schmidt_v_vmax(model_a, model_b, &selected, bins, flux, &self.numerics)
            .map_err(|err| err.i18n_key())
    }

    /// Evaluates fast cached per-object lookback times $t_L(z)$ in Julian Gyr (`f32::NAN` when
    /// undefined or outside domain), enabling instantaneous epoch-slice filtering.
    pub fn compute_lookback_times_key(&self, slot: &str) -> Result<Vec<f32>, &'static str> {
        if let Some(cached) = self.slot_cache(slot)?.borrow().lookback_gyr.as_ref() {
            return Ok(cached.clone());
        }
        let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
        let model = self.slot_model(slot)?;
        let count = catalog.objects.len();
        if count == 0 {
            self.slot_cache(slot)?.borrow_mut().lookback_gyr = Some(Vec::new());
            return Ok(Vec::new());
        }

        let mut out = if count <= self.numerics.distance_table_steps {
            let mut vals = Vec::with_capacity(count);
            for obj in &catalog.objects {
                let tl = match model.observables_at(obj.redshift) {
                    Ok(obs) => obs.lookback_time_gyr.unwrap_or(f64::NAN),
                    Err(ModelError::InvalidDomain) => f64::NAN,
                    Err(err) => return Err(err.i18n_key()),
                };
                vals.push(if tl.is_finite() { tl as f32 } else { f32::NAN });
            }
            vals
        } else {
            let mut z_min = f64::INFINITY;
            let mut z_max = f64::NEG_INFINITY;
            for obj in &catalog.objects {
                if obj.redshift.is_finite() && obj.redshift >= 0.0 {
                    z_min = z_min.min(obj.redshift);
                    z_max = z_max.max(obj.redshift);
                }
            }
            if !z_min.is_finite() || !z_max.is_finite() {
                vec![f32::NAN; count]
            } else {
                let steps = self.numerics.distance_table_steps.max(1);
                let span = (z_max - z_min).max(1e-12);
                let mut table_tl = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let z = z_min + (i as f64 / steps as f64) * span;
                    let tl = match model.observables_at(z) {
                        Ok(obs) => obs.lookback_time_gyr,
                        Err(ModelError::InvalidDomain) => None,
                        Err(err) => return Err(err.i18n_key()),
                    };
                    table_tl.push(tl);
                }
                let mut vals = Vec::with_capacity(count);
                for obj in &catalog.objects {
                    if !obj.redshift.is_finite() || obj.redshift < z_min {
                        vals.push(f32::NAN);
                        continue;
                    }
                    let t = ((obj.redshift - z_min) / span).clamp(0.0, 1.0) * steps as f64;
                    let lo = (t.floor() as usize).min(steps);
                    let hi = (lo + 1).min(steps);
                    let frac = t - lo as f64;
                    let tl = match (table_tl[lo], table_tl[hi]) {
                        (Some(a), Some(b)) => a + (b - a) * frac,
                        (Some(a), None) if frac < 1e-6 => a,
                        _ => f64::NAN,
                    };
                    vals.push(if tl.is_finite() { tl as f32 } else { f32::NAN });
                }
                vals
            }
        };
        if out.len() != count {
            out.resize(count, f32::NAN);
        }
        self.slot_cache(slot)?.borrow_mut().lookback_gyr = Some(out.clone());
        Ok(out)
    }

    /// Samples the lookback-time curve $t_L(z)$ (Gyr) for `slot`.
    pub fn lookback_curve_key(
        &self,
        slot: &str,
        z_max: f64,
        samples: usize,
    ) -> Result<Curve2D, &'static str> {
        let model = self.slot_model(slot)?;
        compute_lookback_curve(model, z_max, samples).map_err(|err| err.i18n_key())
    }

    /// Samples the past-light-cone spacetime curve $(d_C(z), t_L(z))$ for `slot`.
    pub fn spacetime_curve_key(
        &self,
        slot: &str,
        z_max: f64,
        samples: usize,
    ) -> Result<Curve2D, &'static str> {
        let model = self.slot_model(slot)?;
        compute_spacetime_curve(model, z_max, samples).map_err(|err| err.i18n_key())
    }

    /// Computes present-day cosmic age $t_0$ (Gyr) for `slot`, if defined by an expansion history.
    pub fn present_age_gyr_key(&self, slot: &str) -> Result<Option<f64>, &'static str> {
        let model = self.slot_model(slot)?;
        compute_present_age_gyr(model).map_err(|err| err.i18n_key())
    }

    /// Samples the scale-factor curve $a(t)$ for `slot`.
    pub fn scale_factor_curve_key(
        &self,
        slot: &str,
        a_max: f64,
        samples: usize,
    ) -> Result<Curve2D, &'static str> {
        let model = self.slot_model(slot)?;
        compute_scale_factor_curve(model, a_max, samples).map_err(|err| err.i18n_key())
    }

    /// Samples the expansion integrand $1/\sqrt{P(a)}$ for `slot`.
    pub fn integrand_curve_key(
        &self,
        slot: &str,
        a_min: f64,
        a_max: f64,
        samples: usize,
    ) -> Result<Curve2D, &'static str> {
        let model = self.slot_model(slot)?;
        compute_integrand_curve(model, a_min, a_max, samples).map_err(|err| err.i18n_key())
    }

    /// Samples an iso-age contour $t_0(\Omega_m, \Omega_\Lambda) = t_{\mathrm{target}}$ (Gyr).
    pub fn iso_age_curve_key(
        &self,
        om_max: f64,
        target_age_gyr: f64,
        h0: f64,
        samples: usize,
    ) -> Result<Curve2D, &'static str> {
        compute_iso_age_curve(om_max, target_age_gyr, h0, samples).map_err(|err| err.i18n_key())
    }

    /// Computes causal-horizon patch count $N_{\mathrm{cell}}(\Omega_m, \Omega_\Lambda, z_{\mathrm{dec}})$.
    pub fn causal_cells_key(&self, om0: f64, ol0: f64, z_dec: f64) -> Result<f64, &'static str> {
        compute_causal_cells(om0, ol0, z_dec).map_err(|err| err.i18n_key())
    }

    /// Samples an iso-causal-cells contour $N_{\mathrm{cell}}(\Omega_m, \Omega_\Lambda, z_{\mathrm{dec}}) = N_{\mathrm{target}}$.
    pub fn iso_causal_cells_curve_key(
        &self,
        om_max: f64,
        target_cells: f64,
        z_dec: f64,
        samples: usize,
    ) -> Result<Curve2D, &'static str> {
        compute_iso_causal_cells_curve(om_max, target_cells, z_dec, samples)
            .map_err(|err| err.i18n_key())
    }

    fn with_isotropic_embedded<R>(
        &self,
        slot: &str,
        config: IsotropicConeConfig,
        sigma_v_km_s: f64,
        f: impl FnOnce(&[Vec4]) -> R,
    ) -> Result<R, &'static str> {
        let model = self.slot_model(slot)?;
        let model_id = model.id().to_string();
        let key = iso_config_key(&config, sigma_v_km_s);
        let needs_rebuild = {
            let guard = self.iso_cache.borrow();
            !guard
                .as_ref()
                .is_some_and(|c| c.slot == slot && c.model_id == model_id && c.config_key == key)
        };
        if needs_rebuild {
            let objs =
                generate_isotropic_catalog_with_rsd(model, config, sigma_v_km_s, &self.numerics)
                    .map_err(|err| err.i18n_key())?;
            let angular_mode = self.radial_mode == RADIAL_ANGULAR;
            let mut embedded_4d = Vec::with_capacity(objs.len());
            for obj in &objs {
                if angular_mode {
                    let Some(d_c) = model
                        .comoving_distance_at(obj.redshift)
                        .map_err(|err| err.i18n_key())?
                    else {
                        return Err(ModelError::InvalidDomain.i18n_key());
                    };
                    let Some(d_a) = model
                        .angular_diameter_distance_from_comoving(obj.redshift, d_c)
                        .map_err(|err| err.i18n_key())?
                    else {
                        return Err(ModelError::InvalidDomain.i18n_key());
                    };
                    embedded_4d.push(oob_boundary_vec4(obj, d_a));
                } else {
                    embedded_4d.push(model.embed_object(obj).map_err(|err| err.i18n_key())?);
                }
            }
            *self.iso_cache.borrow_mut() = Some(IsotropicCache {
                slot: slot.to_string(),
                model_id,
                config_key: key,
                embedded_4d,
            });
        }
        let guard = self.iso_cache.borrow();
        let entry = guard.as_ref().expect("isotropic cache populated above");
        Ok(f(&entry.embedded_4d))
    }

    /// Generates an isotropic synthetic cone with optional peculiar-velocity RSD $\sigma_v$ (km/s)
    /// and returns projected flat `[x, y, z, ...]` (`f32`).
    pub fn generate_isotropic_projected_with_rsd_xyz_key(
        &self,
        slot: &str,
        config: IsotropicConeConfig,
        sigma_v_km_s: f64,
        projection: &str,
    ) -> Result<Vec<f32>, &'static str> {
        let mode = parse_projection_3d(projection)?;
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let angular_mode = self.radial_mode == RADIAL_ANGULAR;
        self.with_isotropic_embedded(slot, config, sigma_v_km_s, |embedded| {
            let mut out = Vec::with_capacity(embedded.len() * STRIDE_XYZ);
            for &p in embedded {
                if !angular_mode && let Ok(xyz) = project_4d_to_3d(p, signature, r0, mode) {
                    out.push(xyz[0] as f32);
                    out.push(xyz[1] as f32);
                    out.push(xyz[2] as f32);
                } else {
                    out.push(p.x as f32);
                    out.push(p.y as f32);
                    out.push(p.z as f32);
                }
            }
            out
        })
    }

    /// Generates an isotropic synthetic cone with optional peculiar-velocity RSD $\sigma_v$ (km/s)
    /// and returns all 6 orthogonal 2D projections.
    pub fn generate_isotropic_six_projections_with_rsd_xy_key(
        &self,
        slot: &str,
        config: IsotropicConeConfig,
        sigma_v_km_s: f64,
        obs_ra_rad: f64,
        obs_dec_rad: f64,
        obs_beta_rad: f64,
    ) -> Result<Vec<f32>, &'static str> {
        let signature = self.slot_model(slot)?.metric_signature();
        self.with_isotropic_embedded(slot, config, sigma_v_km_s, |embedded| {
            project_embedded_six_views(embedded, signature, obs_ra_rad, obs_dec_rad, obs_beta_rad)
        })
    }

    /// Generates an isotropic synthetic cone for `slot` and returns flat `[x, y, z, ...]` (`f32`).
    pub fn generate_isotropic_xyz_key(
        &self,
        slot: &str,
        config: IsotropicConeConfig,
    ) -> Result<Vec<f32>, &'static str> {
        self.generate_isotropic_projected_xyz_key(slot, config, PROJ_ORTHOGONAL)
    }

    /// Generates an isotropic synthetic cone projected via `projection` (`"orthogonal"`,
    /// `"stereographic"`, or `"gnomonic"`).
    pub fn generate_isotropic_projected_xyz_key(
        &self,
        slot: &str,
        config: IsotropicConeConfig,
        projection: &str,
    ) -> Result<Vec<f32>, &'static str> {
        self.generate_isotropic_projected_with_rsd_xyz_key(slot, config, 0.0, projection)
    }

    /// Generates an isotropic synthetic cone and returns all 6 orthogonal 2D projections.
    pub fn generate_isotropic_six_projections_xy_key(
        &self,
        slot: &str,
        config: IsotropicConeConfig,
        obs_ra_rad: f64,
        obs_dec_rad: f64,
        obs_beta_rad: f64,
    ) -> Result<Vec<f32>, &'static str> {
        self.generate_isotropic_six_projections_with_rsd_xy_key(
            slot,
            config,
            0.0,
            obs_ra_rad,
            obs_dec_rad,
            obs_beta_rad,
        )
    }

    /// Computes the orthonormal observer basis `[Px, Py, Pz, Qx, Qy, Qz, Rx, Ry, Rz, tScale]`
    /// for `slot`, matching `uv_core::geometry::ProjectionBasis` sign conventions.
    pub fn compute_observer_basis_key(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
    ) -> Result<[f32; 10], &'static str> {
        let signature = self.slot_model(slot)?.metric_signature();
        let basis = ProjectionBasis::from_observer(
            ObserverFrame {
                ra_rad,
                dec_rad,
                beta_rad,
            },
            signature,
        );
        let t_scale = match signature {
            MetricSignature::Flat3D => 0.0,
            MetricSignature::Euclidean4D => 1.0,
            MetricSignature::Minkowski31 => -1.0,
        };
        Ok([
            basis.p.x as f32,
            basis.p.y as f32,
            basis.p.z as f32,
            basis.q.x as f32,
            basis.q.y as f32,
            basis.q.z as f32,
            basis.r.x as f32,
            basis.r.y as f32,
            basis.r.z as f32,
            t_scale,
        ])
    }

    /// Computes all six historical orthogonal 2D projections (`Edge1..3`, `Front1..3`)
    /// for `slot` under observer orientation `(ra_rad, dec_rad, beta_rad)`.
    ///
    /// Output layout: 6 contiguous blocks of `object_count * 2` floats `[x, y, ...]`,
    /// ordered `[Edge1, Edge2, Edge3, Front1, Front2, Front3]`.
    pub fn compute_six_projections_xy_key(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
    ) -> Result<Vec<f32>, &'static str> {
        let signature = self.slot_model(slot)?.metric_signature();
        self.with_slot_embedded(slot, |embedded| {
            project_embedded_six_views(embedded, signature, ra_rad, dec_rad, beta_rad)
        })
    }

    fn evaluate_hypercube_selection<'a, I>(
        pairs: I,
        capacity: usize,
        signature: MetricSignature,
        basis: ProjectionBasis,
        cube: Hypercube4D,
    ) -> SelectionSummary
    where
        I: Iterator<Item = (&'a CatalogObject, Vec4)>,
    {
        let mut mask = Vec::with_capacity(capacity);
        let mut selected_count = 0usize;
        let mut z_min = f64::INFINITY;
        let mut z_max = f64::NEG_INFINITY;
        let mut z_sum = 0.0;
        let mut ux_sum = 0.0;
        let mut uy_sum = 0.0;
        let mut uz_sum = 0.0;
        let mut sx_sum = 0.0;
        let mut sy_sum = 0.0;
        let mut sz_sum = 0.0;
        let mut px_sum = 0.0;
        let mut py_sum = 0.0;
        let mut pz_sum = 0.0;
        let mut pt_sum = 0.0;

        for (obj, p) in pairs {
            let coords = Vec4 {
                x: p.dot(basis.p, signature),
                y: p.dot(basis.q, signature),
                z: p.dot(basis.r, signature),
                t: p.dot(basis.t, signature),
            };
            if cube.contains(coords) {
                mask.push(1);
                selected_count += 1;
                if obj.redshift < z_min {
                    z_min = obj.redshift;
                }
                if obj.redshift > z_max {
                    z_max = obj.redshift;
                }
                z_sum += obj.redshift;
                sx_sum += p.x;
                sy_sum += p.y;
                sz_sum += p.z;
                px_sum += coords.x;
                py_sum += coords.y;
                pz_sum += coords.z;
                pt_sum += coords.t;
                let (sd, cd) = obj.dec_rad.sin_cos();
                let (sr, cr) = obj.ra_rad.sin_cos();
                ux_sum += cd * cr;
                uy_sum += cd * sr;
                uz_sum += sd;
            } else {
                mask.push(0);
            }
        }

        let total_count = mask.len();
        let (z_min_opt, z_max_opt, z_mean_opt, ra_opt, dec_opt, c_xyz, c_proj) =
            if selected_count == 0 {
                (None, None, None, None, None, None, None)
            } else {
                let norm = (ux_sum * ux_sum + uy_sum * uy_sum + uz_sum * uz_sum).sqrt();
                let (ra_deg, dec_deg) = if norm > 0.0 {
                    let dec = (uz_sum / norm).clamp(-1.0, 1.0).asin().to_degrees();
                    let ra = uy_sum
                        .atan2(ux_sum)
                        .rem_euclid(std::f64::consts::TAU)
                        .to_degrees();
                    (Some(ra), Some(dec))
                } else {
                    (None, None)
                };
                let inv = 1.0 / (selected_count as f64);
                (
                    Some(z_min),
                    Some(z_max),
                    Some(z_sum * inv),
                    ra_deg,
                    dec_deg,
                    Some([sx_sum * inv, sy_sum * inv, sz_sum * inv]),
                    Some([px_sum * inv, py_sum * inv, pz_sum * inv, pt_sum * inv]),
                )
            };

        SelectionSummary {
            mask,
            selected_count,
            total_count,
            z_min: z_min_opt,
            z_max: z_max_opt,
            z_mean: z_mean_opt,
            centroid_ra_deg: ra_opt,
            centroid_dec_deg: dec_opt,
            centroid_xyz: c_xyz,
            centroid_proj_xyzt: c_proj,
        }
    }

    /// Selects all objects inside the orthogonal 4D hypercube aligned with `(observer basis, T)`.
    ///
    /// Returns a [`SelectionSummary`] containing a `0`/`1` mask and descriptive statistics.
    #[allow(clippy::too_many_arguments)]
    pub fn select_hypercube_key(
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
    ) -> Result<SelectionSummary, &'static str> {
        let signature = self.slot_model(slot)?.metric_signature();
        let basis = ProjectionBasis::from_observer(
            ObserverFrame {
                ra_rad,
                dec_rad,
                beta_rad,
            },
            signature,
        );
        let cube = Hypercube4D {
            min: Vec4 {
                x: min_x,
                y: min_y,
                z: min_z,
                t: min_t,
            },
            max: Vec4 {
                x: max_x,
                y: max_y,
                z: max_z,
                t: max_t,
            },
        };

        if self.tile_registry_stats_key().tiled_mode {
            self.ensure_all_tiles_cached(slot)?;
            let slot_a = slot == SLOT_A;
            let stride = self.tiled_stride(0);
            let total_est = self.tile_registry.resident_objects.div_ceil(stride);
            let mut objs = Vec::with_capacity(total_est);
            let mut pts = Vec::with_capacity(total_est);
            let mut global_idx = 0usize;
            for tile in self.tile_registry.tiles.values() {
                let cache = tile.slot_cache(slot_a).borrow();
                let embedded = cache.embedded_4d.as_deref().unwrap_or(&[]);
                for (obj, &p) in tile.objects.iter().zip(embedded.iter()) {
                    let take = global_idx.is_multiple_of(stride);
                    global_idx += 1;
                    if take {
                        objs.push(obj);
                        pts.push(p);
                    }
                }
            }
            return Ok(Self::evaluate_hypercube_selection(
                objs.into_iter().zip(pts),
                total_est,
                signature,
                basis,
                cube,
            ));
        }

        let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
        self.with_slot_embedded(slot, |embedded| {
            Self::evaluate_hypercube_selection(
                catalog.objects.iter().zip(embedded.iter().copied()),
                catalog.objects.len(),
                signature,
                basis,
                cube,
            )
        })
    }

    /// Computes observer Earth (`z = 0`) marker coordinates in 3D and 4D observer-basis space.
    pub fn earth_marker_key(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
        projection: &str,
    ) -> Result<EarthMarker, &'static str> {
        let mode = parse_projection_3d(projection)?;
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let earth_obj = CatalogObject {
            id: None,
            ra_rad: 0.0,
            dec_rad: 0.0,
            redshift: 0.0,
            magnitude: None,
        };
        let p = model
            .embed_object(&earth_obj)
            .map_err(|err| err.i18n_key())?;
        let xyz = project_4d_to_3d(p, signature, r0, mode).map_err(|err| err.i18n_key())?;
        let basis = ProjectionBasis::from_observer(
            ObserverFrame {
                ra_rad,
                dec_rad,
                beta_rad,
            },
            signature,
        );
        Ok(EarthMarker {
            xyz,
            proj_xyzt: [
                p.dot(basis.p, signature),
                p.dot(basis.q, signature),
                p.dot(basis.r, signature),
                p.dot(basis.t, signature),
            ],
        })
    }

    /// Returns object metadata `(RA, Dec, z, mag, id)` and slot A observables (`d_C`, `d_A`,
    /// lookback time, cosmic age $t(z)$, physical `kpc/arcsec` scale) at `index`.
    pub fn object_info_key(&self, index: usize) -> Result<CatalogObjectInfo, &'static str> {
        let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
        let obj = catalog.objects.get(index).ok_or(ERR_INVALID_OBJECT_INDEX)?;
        let model_a = self.slot_model(SLOT_A)?;
        let obs = match model_a.observables_at(obj.redshift) {
            Ok(obs) => Some(obs),
            Err(ModelError::InvalidDomain) => None,
            Err(err) => return Err(err.i18n_key()),
        };
        let d_c = obs.as_ref().and_then(|o| o.comoving_distance_mpc);
        let d_a = obs.as_ref().and_then(|o| o.angular_diameter_distance_mpc);
        let t_l = obs.as_ref().and_then(|o| o.lookback_time_gyr);
        let t_0 = if t_l.is_some() {
            match compute_present_age_gyr(model_a) {
                Ok(age) => age,
                Err(ModelError::InvalidDomain) => None,
                Err(err) => return Err(err.i18n_key()),
            }
        } else {
            None
        };
        let cosmic_age_gyr = t_0.and_then(|age0| t_l.map(|tl| (age0 - tl).max(0.0)));
        let kpc_per_arcsec = d_a
            .filter(|&da| da.is_finite() && da > 0.0)
            .map(|da| (da * KPC_PER_MPC) / ARCSEC_PER_RAD);
        Ok(CatalogObjectInfo {
            index,
            id: obj.id.clone(),
            ra_deg: obj.ra_rad.to_degrees().rem_euclid(360.0),
            dec_deg: obj.dec_rad.to_degrees(),
            redshift: obj.redshift,
            magnitude: obj.magnitude,
            comoving_distance_mpc: d_c,
            angular_diameter_distance_mpc: d_a,
            lookback_time_gyr: t_l,
            cosmic_age_gyr,
            kpc_per_arcsec,
        })
    }

    /// Measures the exact comoving geodesic distance (Mpc) and angular separation (deg)
    /// between catalog objects `index_a` and `index_b` under slot A (and optionally slot B).
    pub fn measure_geodesic_key(
        &self,
        index_a: usize,
        index_b: usize,
        include_b: bool,
    ) -> Result<GeodesicMeasurement, &'static str> {
        let first = self.object_info_key(index_a)?;
        let second = self.object_info_key(index_b)?;
        let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
        let obj_a = &catalog.objects[index_a];
        let obj_b = &catalog.objects[index_b];

        let (sin_d1, cos_d1) = obj_a.dec_rad.sin_cos();
        let (sin_d2, cos_d2) = obj_b.dec_rad.sin_cos();
        let cos_sep = (sin_d1 * sin_d2 + cos_d1 * cos_d2 * (obj_a.ra_rad - obj_b.ra_rad).cos())
            .clamp(-1.0, 1.0);
        let angular_separation_deg = cos_sep.acos().to_degrees();

        let model_a = self.slot_model(SLOT_A)?;
        self.ensure_slot_distances(SLOT_A)?;
        let valid_a = {
            let cache = self.slot_cache(SLOT_A)?.borrow();
            let dist = cache
                .distances_mpc
                .as_deref()
                .expect("slot A distances populated");
            dist[index_a].is_finite() && dist[index_b].is_finite()
        };
        let distance_a_mpc = if valid_a {
            let sig_a = model_a.metric_signature();
            let r0_a = model_a.curvature_radius();
            self.with_slot_embedded(SLOT_A, |embedded| {
                if self.slot_uses_topology(sig_a) {
                    let eff_sig = if self.radial_mode == RADIAL_ANGULAR {
                        MetricSignature::Flat3D
                    } else {
                        sig_a
                    };
                    self.topology
                        .minimal_geodesic_distance(
                            embedded[index_a],
                            embedded[index_b],
                            eff_sig,
                            r0_a,
                        )
                        .map_err(|err| err.i18n_key())
                } else {
                    model_a
                        .geodesic_distance(embedded[index_a], embedded[index_b])
                        .map_err(|err| err.i18n_key())
                }
            })??
        } else {
            f64::NAN
        };

        let distance_b_mpc = if include_b {
            let model_b = self.slot_model(SLOT_B)?;
            self.ensure_slot_distances(SLOT_B)?;
            let valid_b = {
                let cache = self.slot_cache(SLOT_B)?.borrow();
                let dist = cache
                    .distances_mpc
                    .as_deref()
                    .expect("slot B distances populated");
                dist[index_a].is_finite() && dist[index_b].is_finite()
            };
            Some(if valid_b {
                let sig_b = model_b.metric_signature();
                let r0_b = model_b.curvature_radius();
                self.with_slot_embedded(SLOT_B, |embedded| {
                    if self.slot_uses_topology(sig_b) {
                        let eff_sig = if self.radial_mode == RADIAL_ANGULAR {
                            MetricSignature::Flat3D
                        } else {
                            sig_b
                        };
                        self.topology
                            .minimal_geodesic_distance(
                                embedded[index_a],
                                embedded[index_b],
                                eff_sig,
                                r0_b,
                            )
                            .map_err(|err| err.i18n_key())
                    } else {
                        model_b
                            .geodesic_distance(embedded[index_a], embedded[index_b])
                            .map_err(|err| err.i18n_key())
                    }
                })??
            } else {
                f64::NAN
            })
        } else {
            None
        };

        Ok(GeodesicMeasurement {
            first,
            second,
            distance_a_mpc,
            distance_b_mpc,
            angular_separation_deg,
        })
    }

    fn selected_objects(&self, mask: &[u8]) -> Result<Vec<&CatalogObject>, &'static str> {
        let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
        Ok(if mask.is_empty() {
            catalog.objects.iter().collect()
        } else {
            catalog
                .objects
                .iter()
                .zip(mask.iter())
                .filter_map(|(o, &flag)| if flag == 1 { Some(o) } else { None })
                .collect()
        })
    }

    /// Computes the observed $N(z)$ redshift histogram and isotropic volume predictions
    /// for slot A (and optionally slot B), filtered by `mask` when non-empty.
    pub fn compute_redshift_histogram_key(
        &self,
        mask: &[u8],
        bins: usize,
        include_b: bool,
    ) -> Result<RedshiftHistogram, &'static str> {
        let selected = self.selected_objects(mask)?;
        let redshifts: Vec<f64> = selected.iter().map(|o| o.redshift).collect();
        let model_a = self.slot_model(SLOT_A)?;
        let model_b = if include_b {
            Some(self.slot_model(SLOT_B)?)
        } else {
            None
        };
        compute_redshift_histogram(model_a, model_b, &redshifts, bins).map_err(|err| err.i18n_key())
    }

    /// Computes the Landy-Szalay two-point correlation function $\xi(r)$ for the full catalog
    /// or active selection `mask` (`r_max_mpc == 0.0` triggers automatic scale selection).
    pub fn compute_correlation_xi_key(
        &self,
        mask: &[u8],
        bins: usize,
        r_max_mpc: f64,
        include_b: bool,
    ) -> Result<CorrelationReport, &'static str> {
        self.compute_correlation_xi_opts_key(mask, bins, r_max_mpc, include_b, false, false)
    }

    /// Computes $\xi(r)$ with configurable radial baseline mode (`empirical_nz`) and optional
    /// user-supplied external random catalog $R$ (`use_external_randoms`).
    pub fn compute_correlation_xi_opts_key(
        &self,
        mask: &[u8],
        bins: usize,
        r_max_mpc: f64,
        include_b: bool,
        empirical_nz: bool,
        use_external_randoms: bool,
    ) -> Result<CorrelationReport, &'static str> {
        let selected = self.selected_objects(mask)?;
        let model_a = self.slot_model(SLOT_A)?;
        let model_b = if include_b {
            Some(self.slot_model(SLOT_B)?)
        } else {
            None
        };
        let r_max = if r_max_mpc == 0.0 {
            None
        } else {
            Some(r_max_mpc)
        };
        let topo_a = self
            .effective_topology_for(model_a.metric_signature())
            .unwrap_or(CompactTopologyConfig::None);
        let topo_b = model_b
            .and_then(|mb| self.effective_topology_for(mb.metric_signature()))
            .unwrap_or(CompactTopologyConfig::None);
        let external_randoms = if use_external_randoms {
            Some(
                self.random_catalog
                    .as_ref()
                    .ok_or("error.diagnostics.invalid_external_randoms")?
                    .objects
                    .as_slice(),
            )
        } else {
            None
        };
        let radial_selection = if use_external_randoms {
            RadialSelectionMode::ExternalCatalog
        } else if empirical_nz {
            RadialSelectionMode::EmpiricalSmoothedNz
        } else {
            RadialSelectionMode::IsotropicVolume
        };
        compute_correlation_xi_with_options(
            model_a,
            model_b,
            &selected,
            bins,
            r_max,
            None,
            &self.numerics,
            CorrelationOptions {
                topology_a: topo_a,
                topology_b: topo_b,
                radial_selection,
                external_randoms,
            },
        )
        .map_err(|err| err.i18n_key())
    }

    /// Computes the 2D anisotropic correlation $\xi(r_\perp, r_\parallel)$ for the full catalog
    /// or active selection `mask` (`r_max_mpc == 0.0` triggers automatic scale selection).
    pub fn compute_correlation_xi_2d_key(
        &self,
        mask: &[u8],
        bins_perp: usize,
        bins_para: usize,
        r_max_mpc: f64,
        include_b: bool,
    ) -> Result<Correlation2DReport, &'static str> {
        self.compute_correlation_xi_2d_opts_key(
            mask, bins_perp, bins_para, r_max_mpc, include_b, false, false,
        )
    }

    /// Computes $\xi(r_\perp, r_\parallel)$ with configurable radial baseline mode (`empirical_nz`)
    /// and optional user-supplied external random catalog $R$ (`use_external_randoms`).
    #[allow(clippy::too_many_arguments)]
    pub fn compute_correlation_xi_2d_opts_key(
        &self,
        mask: &[u8],
        bins_perp: usize,
        bins_para: usize,
        r_max_mpc: f64,
        include_b: bool,
        empirical_nz: bool,
        use_external_randoms: bool,
    ) -> Result<Correlation2DReport, &'static str> {
        let selected = self.selected_objects(mask)?;
        let model_a = self.slot_model(SLOT_A)?;
        let model_b = if include_b {
            Some(self.slot_model(SLOT_B)?)
        } else {
            None
        };
        let r_max = if r_max_mpc == 0.0 {
            None
        } else {
            Some(r_max_mpc)
        };
        let topo_a = self
            .effective_topology_for(model_a.metric_signature())
            .unwrap_or(CompactTopologyConfig::None);
        let topo_b = model_b
            .and_then(|mb| self.effective_topology_for(mb.metric_signature()))
            .unwrap_or(CompactTopologyConfig::None);
        let external_randoms = if use_external_randoms {
            Some(
                self.random_catalog
                    .as_ref()
                    .ok_or("error.diagnostics.invalid_external_randoms")?
                    .objects
                    .as_slice(),
            )
        } else {
            None
        };
        let radial_selection = if use_external_randoms {
            RadialSelectionMode::ExternalCatalog
        } else if empirical_nz {
            RadialSelectionMode::EmpiricalSmoothedNz
        } else {
            RadialSelectionMode::IsotropicVolume
        };
        compute_correlation_2d_with_options(
            model_a,
            model_b,
            &selected,
            bins_perp,
            bins_para,
            r_max,
            None,
            &self.numerics,
            CorrelationOptions {
                topology_a: topo_a,
                topology_b: topo_b,
                radial_selection,
                external_randoms,
            },
        )
        .map_err(|err| err.i18n_key())
    }

    /// Exports the active catalog (or masked selection when `mask` is non-empty) as RFC-4180 CSV
    /// (`id,ra_deg,dec_deg,z,mag`), ready for local download or IndexedDB caching.
    pub fn export_catalog_csv_key(&self, mask: &[u8]) -> Result<String, &'static str> {
        let selected = self.selected_objects(mask)?;
        Ok(Self::write_catalog_csv_slice(&selected, true))
    }

    /// Exports a bounded slice `[start .. start + limit)` of the catalog or masked selection as
    /// RFC-4180 CSV so multi-million catalogs can stream without overflowing JS string limits.
    pub fn export_catalog_csv_range_key(
        &self,
        mask: &[u8],
        start: usize,
        limit: usize,
        include_header: bool,
    ) -> Result<String, &'static str> {
        let selected = self.selected_objects(mask)?;
        let from = start.min(selected.len());
        let to = from.saturating_add(limit).min(selected.len());
        Ok(Self::write_catalog_csv_slice(
            &selected[from..to],
            include_header,
        ))
    }

    fn write_catalog_csv_slice(selected: &[&CatalogObject], include_header: bool) -> String {
        let header_len = if include_header { 24 } else { 0 };
        let mut out = String::with_capacity(selected.len() * 48 + header_len);
        if include_header {
            out.push_str("id,ra_deg,dec_deg,z,mag\n");
        }
        for obj in selected {
            if let Some(id) = obj.id.as_deref() {
                if id.contains([',', '"', '\r', '\n']) {
                    out.push('"');
                    for ch in id.chars() {
                        if ch == '"' {
                            out.push_str("\"\"");
                        } else {
                            out.push(ch);
                        }
                    }
                    out.push('"');
                } else {
                    out.push_str(id);
                }
            }
            let ra_deg = obj.ra_rad.to_degrees().rem_euclid(360.0);
            let dec_deg = obj.dec_rad.to_degrees();
            let _ = write!(out, ",{ra_deg},{dec_deg},{},", obj.redshift);
            if let Some(mag) = obj.magnitude {
                let _ = writeln!(out, "{mag}");
            } else {
                out.push('\n');
            }
        }
        out
    }

    /// Exports the active catalog (or masked selection when `mask` is non-empty) as IVOA VOTable 1.3 XML.
    pub fn export_catalog_votable_xml_key(&self, mask: &[u8]) -> Result<String, &'static str> {
        let selected = self.selected_objects(mask)?;
        let name = self
            .catalog
            .as_ref()
            .map(|c| c.name.as_str())
            .unwrap_or("universe_viewer_catalog");
        Ok(uv_core::catalog::export_objects_votable_xml(
            name, &selected,
        ))
    }

    /// Exports the active catalog (or masked selection when `mask` is non-empty) as structured JSON
    /// containing active slot A model metadata + selected object array `(id, ra_deg, dec_deg, redshift, magnitude)`.
    pub fn export_catalog_json_key(&self, mask: &[u8]) -> Result<String, &'static str> {
        let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
        let selected = self.selected_objects(mask)?;
        let model_a = self.slot_model(SLOT_A)?;
        let mut parameters = BTreeMap::new();
        for spec in model_a.parameters() {
            if let Ok(val) = model_a.get_parameter(&spec.id) {
                parameters.insert(spec.id.clone(), val);
            }
        }
        let topology_str = match self.topology {
            CompactTopologyConfig::None => TOPO_NONE,
            CompactTopologyConfig::FlatTorus3 { .. } => TOPO_FLAT_TORUS,
            CompactTopologyConfig::PoincareDodecahedron => TOPO_POINCARE_S3,
        };
        uv_core::catalog::export_objects_json(
            &catalog.name,
            catalog.objects.len(),
            uv_core::catalog::CatalogJsonModelMetadata {
                id: model_a.id().to_string(),
                geometry: self.slot_geometry_key(SLOT_A)?.to_string(),
                radial_mode: self.radial_mode.clone(),
                topology: topology_str.to_string(),
                parameters,
            },
            &selected,
        )
        .map_err(|_| ERR_SERIALIZE)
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

impl UniverseSession {
    /// Plans visible & hysteresis tiles in `(RA, Dec, z)` space for `slot` (native-testable core).
    pub fn plan_camera_tiles_key(
        &self,
        slot: &str,
        source_id: &str,
        filters_hash: &str,
        request: &CameraFrustumRequest,
    ) -> Result<CameraTilePlan, &'static str> {
        let model = self.slot_model(slot)?;
        plan_camera_tiles(
            model,
            &self.numerics.tiling,
            source_id,
            filters_hash,
            request,
        )
    }

    /// Inserts or replaces a catalog tile in the resident LRU registry (native-testable core).
    pub fn upsert_catalog_tile_key(
        &mut self,
        key: CatalogTileKey,
        raw: &str,
        format: &str,
        access_tick: u64,
        clip_to_tile: bool,
    ) -> Result<TileRegistryStats, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        self.tile_registry.upsert(
            key,
            catalog.objects,
            &self.numerics.tiling,
            access_tick,
            clip_to_tile,
        )?;
        Ok(self.tile_registry_stats_key())
    }

    /// Incrementally appends a redshift sub-slice to a resident tile (native-testable core).
    pub fn append_catalog_tile_chunk_key(
        &mut self,
        key: CatalogTileKey,
        raw: &str,
        format: &str,
        access_tick: u64,
        clip_to_tile: bool,
    ) -> Result<TileRegistryStats, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        self.tile_registry.upsert_or_append(
            key,
            catalog.objects,
            &self.numerics.tiling,
            access_tick,
            clip_to_tile,
            true,
        )?;
        Ok(self.tile_registry_stats_key())
    }

    /// Marks resident tiles as recently accessed (native-testable core).
    pub fn touch_tiles_key(&mut self, tile_ids: &[String], access_tick: u64) -> TileRegistryStats {
        self.tile_registry.touch_many(tile_ids, access_tick);
        self.tile_registry_stats_key()
    }

    /// Evicts oldest-used tiles outside `protected_ids` down to `max_objects` (native-testable core).
    pub fn evict_tiles_lru_key(
        &mut self,
        protected_ids: &[String],
        max_objects: usize,
    ) -> TileRegistryStats {
        let budget = if max_objects == 0 {
            self.numerics.tiling.max_resident_objects
        } else {
            max_objects
        };
        let keep_set: HashSet<&str> = protected_ids.iter().map(String::as_str).collect();
        self.tile_registry.evict_lru(&keep_set, budget);
        self.tile_registry_stats_key()
    }

    /// Clears all resident tiles and exits tiled streaming mode (native-testable core).
    pub fn clear_tile_registry_key(&mut self) -> TileRegistryStats {
        self.tile_registry.clear();
        self.tile_registry_stats_key()
    }

    /// Returns lightweight per-tile revision descriptors for GPU VBO delta synchronization.
    pub fn tile_gpu_descriptors_key(&self) -> Vec<TileGpuDescriptor> {
        self.tile_registry
            .tiles
            .values()
            .map(|t| TileGpuDescriptor {
                canonical_id: t.canonical_id.clone(),
                revision: t.revision,
                lod_tier: t.lod_tier,
                point_count: t.objects.len(),
            })
            .collect()
    }

    /// Computes projected positions, scalars, and bounding sphere `[cx, cy, cz, r]` for ONE tile.
    pub fn compute_single_tile_gpu_payload_key(
        &self,
        slot: &str,
        canonical_id: &str,
        projection: &str,
        metric: &str,
    ) -> Result<(TileGpuPayloadMeta, Vec<f32>, Vec<f32>), &'static str> {
        let mode = parse_projection_3d(projection)?;
        let slot_a = match slot {
            SLOT_A => true,
            SLOT_B => false,
            _ => return Err(ERR_INVALID_SLOT),
        };
        let tile = self
            .tile_registry
            .tiles
            .get(canonical_id)
            .ok_or("error.tile.invalid_key")?;
        let model = self.slot_model(slot)?;
        let fallback_r = self.fallback_boundary_radius_mpc(model);
        let angular_mode = self.radial_mode == RADIAL_ANGULAR;
        ensure_tile_slot_cache(
            tile,
            slot_a,
            model,
            &self.numerics,
            self.topology,
            angular_mode,
            fallback_r,
        )?;

        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let cache = tile.slot_cache(slot_a).borrow();
        let embedded = cache.embedded_4d.as_deref().unwrap_or(&[]);
        let distances = cache.distances_mpc.as_deref().unwrap_or(&[]);
        let point_count = embedded.len();
        let mut positions = Vec::with_capacity(point_count * STRIDE_XYZ);

        let mut min_xyz = [f64::INFINITY; 3];
        let mut max_xyz = [f64::NEG_INFINITY; 3];
        for (idx, &p) in embedded.iter().enumerate() {
            let is_valid = distances.get(idx).is_none_or(|d| d.is_finite());
            let xyz = if !angular_mode
                && is_valid
                && let Ok(proj) = project_4d_to_3d(p, signature, r0, mode)
            {
                proj
            } else {
                [p.x, p.y, p.z]
            };
            for k in 0..3 {
                min_xyz[k] = min_xyz[k].min(xyz[k]);
                max_xyz[k] = max_xyz[k].max(xyz[k]);
                positions.push(xyz[k] as f32);
            }
        }

        let bounding_sphere = if point_count > 0 && min_xyz[0].is_finite() {
            let cx = 0.5 * (min_xyz[0] + max_xyz[0]);
            let cy = 0.5 * (min_xyz[1] + max_xyz[1]);
            let cz = 0.5 * (min_xyz[2] + max_xyz[2]);
            let dx = 0.5 * (max_xyz[0] - min_xyz[0]);
            let dy = 0.5 * (max_xyz[1] - min_xyz[1]);
            let dz = 0.5 * (max_xyz[2] - min_xyz[2]);
            let r = (dx * dx + dy * dy + dz * dz).sqrt();
            [cx as f32, cy as f32, cz as f32, r as f32]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        };

        let token = metric.trim().to_ascii_lowercase();
        let scalars = if token == "solid" || token.is_empty() {
            Vec::new()
        } else {
            match token.as_str() {
                SCALAR_METRIC_REDSHIFT => tile.objects.iter().map(|o| o.redshift as f32).collect(),
                SCALAR_METRIC_DISTANCE => distances.iter().map(|&d| d as f32).collect(),
                SCALAR_METRIC_MAGNITUDE => tile
                    .objects
                    .iter()
                    .map(|o| o.magnitude.map_or(f32::NAN, |m| m as f32))
                    .collect(),
                SCALAR_METRIC_ABS_MAGNITUDE => {
                    let tile_cat = Catalog {
                        name: tile.canonical_id.clone(),
                        objects: tile.objects.clone(),
                    };
                    self.compute_abs_magnitudes(slot, &tile_cat)?
                }
                SCALAR_METRIC_AB_DIFF => {
                    let other_model = self.slot_model(SLOT_B)?;
                    let other_fallback = self.fallback_boundary_radius_mpc(other_model);
                    ensure_tile_slot_cache(
                        tile,
                        false,
                        other_model,
                        &self.numerics,
                        self.topology,
                        angular_mode,
                        other_fallback,
                    )?;
                    ensure_tile_slot_cache(
                        tile,
                        true,
                        self.slot_model(SLOT_A)?,
                        &self.numerics,
                        self.topology,
                        angular_mode,
                        self.fallback_boundary_radius_mpc(self.slot_model(SLOT_A)?),
                    )?;
                    let ca = tile.cache_a.borrow();
                    let cb = tile.cache_b.borrow();
                    let da = ca.distances_mpc.as_deref().unwrap_or(&[]);
                    let db = cb.distances_mpc.as_deref().unwrap_or(&[]);
                    da.iter()
                        .zip(db.iter())
                        .map(|(&va, &vb)| {
                            if va.is_finite() && vb.is_finite() && va > 0.0 {
                                (((vb - va).abs() / va) * PERCENT_FACTOR) as f32
                            } else {
                                f32::NAN
                            }
                        })
                        .collect()
                }
                _ => return Err(ERR_INVALID_SCALAR_METRIC),
            }
        };

        Ok((
            TileGpuPayloadMeta {
                canonical_id: tile.canonical_id.clone(),
                revision: tile.revision,
                lod_tier: tile.lod_tier,
                point_count,
                bounding_sphere,
            },
            positions,
            scalars,
        ))
    }

    /// Returns current resident tile registry statistics (native-testable core).
    pub fn tile_registry_stats_key(&self) -> TileRegistryStats {
        self.tile_registry.stats(&self.numerics.tiling)
    }

    fn tiled_stride(&self, max_points: usize) -> usize {
        let cap = if max_points == 0 {
            self.numerics.tiling.max_gpu_points
        } else {
            max_points
        };
        let total = self.tile_registry.resident_objects;
        if cap > 0 && total > cap {
            total.div_ceil(cap).max(1)
        } else {
            1
        }
    }

    fn ensure_all_tiles_cached(&self, slot: &str) -> Result<(), &'static str> {
        let slot_a = match slot {
            SLOT_A => true,
            SLOT_B => false,
            _ => return Err(ERR_INVALID_SLOT),
        };
        let model = self.slot_model(slot)?;
        let fallback_r = self.fallback_boundary_radius_mpc(model);
        let angular_mode = self.radial_mode == RADIAL_ANGULAR;
        for tile in self.tile_registry.tiles.values() {
            ensure_tile_slot_cache(
                tile,
                slot_a,
                model,
                &self.numerics,
                self.topology,
                angular_mode,
                fallback_r,
            )?;
        }
        Ok(())
    }

    /// Projects all resident tiles into `[x, y, z, ...]` (`f32`) for `slot` (native-testable core).
    pub fn compute_tiled_positions_projected_xyz_key(
        &self,
        slot: &str,
        projection: &str,
        max_points: usize,
    ) -> Result<Vec<f32>, &'static str> {
        let mode = parse_projection_3d(projection)?;
        self.ensure_all_tiles_cached(slot)?;
        let slot_a = slot == SLOT_A;
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let angular_mode = self.radial_mode == RADIAL_ANGULAR;
        let stride = self.tiled_stride(max_points);
        let est_pts = self.tile_registry.resident_objects.div_ceil(stride);
        let mut out = Vec::with_capacity(est_pts * STRIDE_XYZ);
        let mut global_idx = 0usize;

        for tile in self.tile_registry.tiles.values() {
            let cache = tile.slot_cache(slot_a).borrow();
            let embedded = cache.embedded_4d.as_deref().unwrap_or(&[]);
            let distances = cache.distances_mpc.as_deref().unwrap_or(&[]);
            for (idx, &p) in embedded.iter().enumerate() {
                let take = global_idx.is_multiple_of(stride);
                global_idx += 1;
                if !take {
                    continue;
                }
                let is_valid = distances.get(idx).is_none_or(|d| d.is_finite());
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
        }
        Ok(out)
    }

    /// Returns flat `[x, y, z, t, ...]` across all resident tiles for `slot` (native-testable core).
    pub fn compute_tiled_positions_xyzt_key(
        &self,
        slot: &str,
        max_points: usize,
    ) -> Result<Vec<f32>, &'static str> {
        self.ensure_all_tiles_cached(slot)?;
        let slot_a = slot == SLOT_A;
        let stride = self.tiled_stride(max_points);
        let est_pts = self.tile_registry.resident_objects.div_ceil(stride);
        let mut out = Vec::with_capacity(est_pts * STRIDE_XYZT);
        let mut global_idx = 0usize;
        for tile in self.tile_registry.tiles.values() {
            let cache = tile.slot_cache(slot_a).borrow();
            for p in cache.embedded_4d.as_deref().unwrap_or(&[]) {
                let take = global_idx.is_multiple_of(stride);
                global_idx += 1;
                if !take {
                    continue;
                }
                out.push(p.x as f32);
                out.push(p.y as f32);
                out.push(p.z as f32);
                out.push(p.t as f32);
            }
        }
        Ok(out)
    }

    /// Returns 6 orthogonal `[x, y, ...]` projections across all resident tiles (native-testable core).
    pub fn compute_tiled_six_projections_xy_key(
        &self,
        slot: &str,
        ra_rad: f64,
        dec_rad: f64,
        beta_rad: f64,
        max_points: usize,
    ) -> Result<Vec<f32>, &'static str> {
        self.ensure_all_tiles_cached(slot)?;
        let slot_a = slot == SLOT_A;
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let stride = self.tiled_stride(max_points);
        let est_pts = self.tile_registry.resident_objects.div_ceil(stride);
        let mut sampled = Vec::with_capacity(est_pts);
        let mut global_idx = 0usize;
        for tile in self.tile_registry.tiles.values() {
            let cache = tile.slot_cache(slot_a).borrow();
            for &p in cache.embedded_4d.as_deref().unwrap_or(&[]) {
                let take = global_idx.is_multiple_of(stride);
                global_idx += 1;
                if take {
                    sampled.push(p);
                }
            }
        }
        Ok(project_embedded_six_views(
            &sampled, signature, ra_rad, dec_rad, beta_rad,
        ))
    }

    /// Computes strided per-object scalar values across all resident tiles (native-testable core).
    pub fn compute_tiled_scalars_key(
        &self,
        slot: &str,
        metric: &str,
        max_points: usize,
    ) -> Result<Vec<f32>, &'static str> {
        let token = metric.trim().to_ascii_lowercase();
        let stride = self.tiled_stride(max_points);
        let est_pts = self.tile_registry.resident_objects.div_ceil(stride);
        match token.as_str() {
            SCALAR_METRIC_REDSHIFT => {
                let mut out = Vec::with_capacity(est_pts);
                let mut global_idx = 0usize;
                for tile in self.tile_registry.tiles.values() {
                    for obj in &tile.objects {
                        let take = global_idx.is_multiple_of(stride);
                        global_idx += 1;
                        if take {
                            out.push(obj.redshift as f32);
                        }
                    }
                }
                Ok(out)
            }
            SCALAR_METRIC_DISTANCE => {
                self.ensure_all_tiles_cached(slot)?;
                let slot_a = slot == SLOT_A;
                let mut out = Vec::with_capacity(est_pts);
                let mut global_idx = 0usize;
                for tile in self.tile_registry.tiles.values() {
                    let cache = tile.slot_cache(slot_a).borrow();
                    for &d in cache.distances_mpc.as_deref().unwrap_or(&[]) {
                        let take = global_idx.is_multiple_of(stride);
                        global_idx += 1;
                        if take {
                            out.push(d as f32);
                        }
                    }
                }
                Ok(out)
            }
            SCALAR_METRIC_MAGNITUDE => {
                let mut out = Vec::with_capacity(est_pts);
                let mut global_idx = 0usize;
                for tile in self.tile_registry.tiles.values() {
                    for obj in &tile.objects {
                        let take = global_idx.is_multiple_of(stride);
                        global_idx += 1;
                        if take {
                            out.push(obj.magnitude.map_or(f32::NAN, |m| m as f32));
                        }
                    }
                }
                Ok(out)
            }
            SCALAR_METRIC_ABS_MAGNITUDE => {
                let model = self.slot_model(slot)?;
                let mut out = Vec::with_capacity(est_pts);
                let mut global_idx = 0usize;
                for tile in self.tile_registry.tiles.values() {
                    let tile_cat = Catalog {
                        name: tile.canonical_id.clone(),
                        objects: tile.objects.clone(),
                    };
                    let mut all_valid = Vec::with_capacity(tile_cat.objects.len());
                    for obj in &tile_cat.objects {
                        let take = global_idx.is_multiple_of(stride);
                        global_idx += 1;
                        if take {
                            all_valid.push(obj.clone());
                        }
                    }
                    if all_valid.is_empty() {
                        continue;
                    }
                    let sampled_cat = Catalog {
                        name: tile.canonical_id.clone(),
                        objects: all_valid,
                    };
                    let _ = model;
                    out.extend(self.compute_abs_magnitudes(slot, &sampled_cat)?);
                }
                Ok(out)
            }
            SCALAR_METRIC_AB_DIFF => {
                self.ensure_all_tiles_cached(SLOT_A)?;
                self.ensure_all_tiles_cached(SLOT_B)?;
                let mut out = Vec::with_capacity(est_pts);
                let mut global_idx = 0usize;
                for tile in self.tile_registry.tiles.values() {
                    let ca = tile.cache_a.borrow();
                    let cb = tile.cache_b.borrow();
                    let da = ca.distances_mpc.as_deref().unwrap_or(&[]);
                    let db = cb.distances_mpc.as_deref().unwrap_or(&[]);
                    for (&va, &vb) in da.iter().zip(db.iter()) {
                        let take = global_idx.is_multiple_of(stride);
                        global_idx += 1;
                        if take {
                            if va.is_finite() && vb.is_finite() && va > 0.0 {
                                out.push((((vb - va).abs() / va) * PERCENT_FACTOR) as f32);
                            } else {
                                out.push(f32::NAN);
                            }
                        }
                    }
                }
                Ok(out)
            }
            _ => Err(ERR_INVALID_SCALAR_METRIC),
        }
    }
}

impl Default for UniverseSession {
    fn default() -> Self {
        Self::new()
    }
}
