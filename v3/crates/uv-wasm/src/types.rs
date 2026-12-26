//! Public DTOs and transferable typed-array handles exposed across the WASM boundary.

use std::hash::{Hash as _, Hasher as _};

use serde::Serialize;
use uv_core::config::{NumericsConfig, PhysicalConstants};
use wasm_bindgen::prelude::*;

use crate::ERR_SERIALIZE;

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
pub(super) fn digest_id_128(id: &str) -> (u64, u64) {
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
    pub(super) fn from_summary(s: &SelectionSummary) -> Self {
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
    pub(super) mask: Vec<u8>,
    pub(super) meta: SelectionMetadata,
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
    pub(super) meta: TileGpuPayloadMeta,
    pub(super) positions: Vec<f32>,
    pub(super) scalars: Vec<f32>,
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
    /// Optional trigonometric parallax $\varpi$ (mas) for stellar catalogs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parallax_mas: Option<f64>,
    /// Optional heliocentric distance $d = 1000 / \varpi$ (pc) for stellar catalogs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance_pc: Option<f64>,
    /// Optional photometric color index (`BP-RP` or `B-V`, mag).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_index: Option<f64>,
    /// Optional Galactic longitude $l \in [0, 360)$ (deg) for stellar catalogs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub galactic_l_deg: Option<f64>,
    /// Optional Galactic latitude $b \in [-90, 90]$ (deg) for stellar catalogs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub galactic_b_deg: Option<f64>,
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

/// Active Friedmann closure constraint state for a cosmological slot (`flrw_lcdm`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ClosureStateDto {
    pub parameters: Vec<String>,
    pub target: Option<String>,
    pub flat_locked: bool,
}
