//! Per-tile cosmological cache and LRU memory manager for camera-driven streaming (`uv-wasm`).
//!
//! Each tile stores observations in cosmology-invariant coordinates `(RA, Dec, z)` alongside
//! independent per-slot (`A`, `B`) cached comoving distances and 4D embeddings so adding,
//! evicting, or re-projecting one tile never invalidates neighboring tiles.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::mem::size_of;

use serde::Serialize;
use uv_core::catalog::CatalogObject;
use uv_core::config::NumericsConfig;
use uv_core::geometry::{CompactTopologyConfig, MetricSignature, Vec4};
use uv_core::model::{CosmologyModel, ModelError};
use uv_core::numerics::DistanceTable;
use uv_core::tiles::{CatalogTileKey, TileConfig, ang2pix_ring, nside_for_order};

const BISECTION_STEPS: usize = 28;
const OOB_SCALE: f64 = 1.06;

/// Cached per-slot distances and 4D coordinates belonging exclusively to a single tile.
#[derive(Debug, Default)]
pub struct TileSlotCache {
    pub distances_mpc: Option<Vec<f64>>,
    pub embedded_4d: Option<Vec<Vec4>>,
    pub boundary_radius_mpc: f64,
    pub angular_boundary_radius_mpc: f64,
}

impl TileSlotCache {
    pub fn invalidate(&mut self) {
        self.distances_mpc = None;
        self.embedded_4d = None;
    }
}

/// One resident sky $\times$ redshift tile stored in WASM session memory.
#[derive(Debug)]
pub struct ResidentTile {
    pub canonical_id: String,
    pub lod_tier: u8,
    pub revision: u64,
    pub objects: Vec<CatalogObject>,
    pub last_access_tick: u64,
    pub estimated_bytes: usize,
    pub cache_a: RefCell<TileSlotCache>,
    pub cache_b: RefCell<TileSlotCache>,
}

impl ResidentTile {
    pub fn slot_cache(&self, slot_a: bool) -> &RefCell<TileSlotCache> {
        if slot_a { &self.cache_a } else { &self.cache_b }
    }

    pub fn invalidate_slot(&self, slot_a: bool) {
        self.slot_cache(slot_a).borrow_mut().invalidate();
    }

    pub fn invalidate_all(&self) {
        self.cache_a.borrow_mut().invalidate();
        self.cache_b.borrow_mut().invalidate();
    }
}

/// Live statistics of the resident tile registry returned to the web scheduler / UI.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TileRegistryStats {
    pub tiled_mode: bool,
    pub tile_count: usize,
    pub resident_objects: usize,
    pub estimated_bytes: usize,
    pub max_resident_objects: usize,
    pub max_gpu_points: usize,
    pub evictions_total: usize,
    pub tile_ids: Vec<String>,
}

/// Lightweight descriptor enabling delta GPU VBO synchronization without redundant uploads.
#[derive(Debug, Clone, Serialize)]
pub struct TileGpuDescriptor {
    pub canonical_id: String,
    pub revision: u64,
    pub lod_tier: u8,
    pub point_count: usize,
}

/// Active out-of-core tile store enforcing bounded WASM RAM via LRU eviction outside $R_{\mathrm{keep}}$.
#[derive(Debug, Default)]
pub struct TileRegistry {
    pub tiled_mode: bool,
    pub tiles: BTreeMap<String, ResidentTile>,
    pub resident_objects: usize,
    pub estimated_bytes: usize,
    pub evictions_total: usize,
    next_revision: u64,
}

impl TileRegistry {
    pub fn clear(&mut self) {
        self.tiled_mode = false;
        self.tiles.clear();
        self.resident_objects = 0;
        self.estimated_bytes = 0;
        self.evictions_total = 0;
    }

    pub fn invalidate_slot(&self, slot_a: bool) {
        for tile in self.tiles.values() {
            tile.invalidate_slot(slot_a);
        }
    }

    pub fn invalidate_all(&self) {
        for tile in self.tiles.values() {
            tile.invalidate_all();
        }
    }

    pub fn stats(&self, cfg: &TileConfig) -> TileRegistryStats {
        TileRegistryStats {
            tiled_mode: self.tiled_mode,
            tile_count: self.tiles.len(),
            resident_objects: self.resident_objects,
            estimated_bytes: self.estimated_bytes,
            max_resident_objects: cfg.max_resident_objects,
            max_gpu_points: cfg.max_gpu_points,
            evictions_total: self.evictions_total,
            tile_ids: self.tiles.keys().cloned().collect(),
        }
    }

    /// Inserts, replaces (`append = false`), or incrementally appends (`append = true`) parsed
    /// objects belonging to `(HEALPix pixel × redshift shell)`, clipping to exact tile bounds.
    pub fn upsert_or_append(
        &mut self,
        key: CatalogTileKey,
        raw_objects: Vec<CatalogObject>,
        cfg: &TileConfig,
        access_tick: u64,
        clip_to_tile: bool,
        append: bool,
    ) -> Result<(), &'static str> {
        key.validate(cfg.max_healpix_order)?;
        let nside = nside_for_order(key.healpix_order)?;
        let (z_lo, z_hi) = key.z_bounds(cfg.z_shell_width);

        let objects = if clip_to_tile {
            let mut filtered = Vec::with_capacity(raw_objects.len());
            for obj in raw_objects {
                if !obj.redshift.is_finite() || obj.redshift < z_lo || obj.redshift >= z_hi {
                    continue;
                }
                if ang2pix_ring(nside, obj.ra_rad, obj.dec_rad)? != key.pix_id {
                    continue;
                }
                filtered.push(obj);
            }
            filtered
        } else {
            raw_objects
        };

        let canonical_id = key.canonical_id();
        if append && let Some(existing) = self.tiles.get_mut(&canonical_id) {
            let seen_ids: HashSet<&str> = existing
                .objects
                .iter()
                .filter_map(|o| o.id.as_deref().map(str::trim).filter(|s| !s.is_empty()))
                .collect();
            let mut to_add = Vec::with_capacity(objects.len());
            for obj in objects {
                if let Some(id_str) = obj.id.as_deref().map(str::trim).filter(|s| !s.is_empty())
                    && seen_ids.contains(id_str)
                {
                    continue;
                }
                to_add.push(obj);
            }
            if !to_add.is_empty() {
                let prev_count = existing.objects.len();
                let prev_bytes = existing.estimated_bytes;
                existing.objects.extend(to_add);
                self.next_revision = self.next_revision.wrapping_add(1);
                existing.revision = self.next_revision;
                existing.last_access_tick = existing.last_access_tick.max(access_tick);
                existing.invalidate_all();
                let new_bytes = estimate_tile_bytes(&existing.objects);
                existing.estimated_bytes = new_bytes;
                self.resident_objects = self
                    .resident_objects
                    .saturating_sub(prev_count)
                    .saturating_add(existing.objects.len());
                self.estimated_bytes = self
                    .estimated_bytes
                    .saturating_sub(prev_bytes)
                    .saturating_add(new_bytes);
            }
            self.tiled_mode = true;
            return Ok(());
        }

        if let Some(prev) = self.tiles.remove(&canonical_id) {
            self.resident_objects = self.resident_objects.saturating_sub(prev.objects.len());
            self.estimated_bytes = self.estimated_bytes.saturating_sub(prev.estimated_bytes);
        }

        let estimated_bytes = estimate_tile_bytes(&objects);
        self.resident_objects = self.resident_objects.saturating_add(objects.len());
        self.estimated_bytes = self.estimated_bytes.saturating_add(estimated_bytes);
        self.tiled_mode = true;

        self.next_revision = self.next_revision.wrapping_add(1);
        let revision = self.next_revision;
        let lod_tier = key.lod_tier;
        self.tiles.insert(
            canonical_id.clone(),
            ResidentTile {
                canonical_id,
                lod_tier,
                revision,
                objects,
                last_access_tick: access_tick,
                estimated_bytes,
                cache_a: RefCell::new(TileSlotCache::default()),
                cache_b: RefCell::new(TileSlotCache::default()),
            },
        );
        Ok(())
    }

    /// Inserts or replaces a resident tile, clipping incoming results to its disjoint bounds.
    pub fn upsert(
        &mut self,
        key: CatalogTileKey,
        raw_objects: Vec<CatalogObject>,
        cfg: &TileConfig,
        access_tick: u64,
        clip_to_tile: bool,
    ) -> Result<(), &'static str> {
        self.upsert_or_append(key, raw_objects, cfg, access_tick, clip_to_tile, false)
    }

    /// Marks visible or hysteresis-kept tiles as recently used.
    pub fn touch_many(&mut self, tile_ids: &[String], access_tick: u64) {
        for id in tile_ids {
            if let Some(tile) = self.tiles.get_mut(id) {
                tile.last_access_tick = tile.last_access_tick.max(access_tick);
            }
        }
    }

    /// Evicts oldest-accessed tiles outside `protected_ids` ($R_{\mathrm{keep}}$) until resident
    /// objects fall below `max_objects` (keeping at least the protected envelope unless resident
    /// objects exceed `2 * max_objects`, which prevents OOM in constrained `wasm32` heaps).
    pub fn evict_lru(&mut self, protected_ids: &HashSet<&str>, max_objects: usize) {
        let cap = max_objects.max(1);
        if self.resident_objects <= cap {
            return;
        }
        let mut removable: Vec<(u64, String)> = self
            .tiles
            .iter()
            .filter(|(id, _)| !protected_ids.contains(id.as_str()))
            .map(|(id, t)| (t.last_access_tick, id.clone()))
            .collect();
        removable.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        for (_, id) in removable {
            if self.resident_objects <= cap {
                break;
            }
            if let Some(removed) = self.tiles.remove(&id) {
                self.resident_objects = self.resident_objects.saturating_sub(removed.objects.len());
                self.estimated_bytes = self.estimated_bytes.saturating_sub(removed.estimated_bytes);
                self.evictions_total += 1;
            }
        }

        // Hard safety guard if the protected envelope itself grows beyond 2x budget.
        let hard_cap = cap.saturating_mul(2);
        if self.resident_objects > hard_cap {
            let mut remaining: Vec<(u64, String)> = self
                .tiles
                .iter()
                .map(|(id, t)| (t.last_access_tick, id.clone()))
                .collect();
            remaining.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            for (_, id) in remaining {
                if self.resident_objects <= cap {
                    break;
                }
                if let Some(removed) = self.tiles.remove(&id) {
                    self.resident_objects =
                        self.resident_objects.saturating_sub(removed.objects.len());
                    self.estimated_bytes =
                        self.estimated_bytes.saturating_sub(removed.estimated_bytes);
                    self.evictions_total += 1;
                }
            }
        }
    }
}

fn estimate_tile_bytes(objects: &[CatalogObject]) -> usize {
    let base = objects.len().saturating_mul(size_of::<CatalogObject>());
    let ids: usize = objects
        .iter()
        .map(|o| o.id.as_ref().map_or(0, |s| s.capacity()))
        .sum();
    // Account for cached per-slot Vec<f64> distances (2 slots) and Vec<Vec4> embeddings (2 slots).
    let slot_caches = objects
        .len()
        .saturating_mul(2 * (size_of::<f64>() + size_of::<Vec4>()));
    base.saturating_add(ids).saturating_add(slot_caches)
}

fn oob_vec4(obj: &CatalogObject, boundary_radius_mpc: f64) -> Vec4 {
    let (sin_dec, cos_dec) = obj.dec_rad.sin_cos();
    let (sin_ra, cos_ra) = obj.ra_rad.sin_cos();
    Vec4 {
        x: boundary_radius_mpc * cos_dec * cos_ra,
        y: boundary_radius_mpc * cos_dec * sin_ra,
        z: boundary_radius_mpc * sin_dec,
        t: 0.0,
    }
}

/// Evaluates or retrieves cached distances and 4D embeddings for a single `ResidentTile` in `slot`.
#[allow(clippy::too_many_arguments)]
pub fn ensure_tile_slot_cache(
    tile: &ResidentTile,
    slot_a: bool,
    model: &dyn CosmologyModel,
    numerics: &NumericsConfig,
    topology: CompactTopologyConfig,
    angular_mode: bool,
    fallback_boundary_r: f64,
) -> Result<(), &'static str> {
    {
        let cache = tile.slot_cache(slot_a).borrow();
        if cache.distances_mpc.is_some() && cache.embedded_4d.is_some() {
            return Ok(());
        }
    }

    let objects = &tile.objects;
    let total = objects.len();
    let mut distances = Vec::with_capacity(total);

    if total > numerics.distance_table_steps {
        let mut z_min = f64::INFINITY;
        let mut z_max = f64::NEG_INFINITY;
        for obj in objects {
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
        match DistanceTable::build_with_config(model, z_min, z_max, numerics) {
            Ok(table) => {
                for obj in objects {
                    let d = table.eval(obj.redshift).map_err(|err| err.i18n_key())?;
                    distances.push(if d.is_finite() && d >= 0.0 {
                        d
                    } else {
                        f64::NAN
                    });
                }
            }
            Err(ModelError::InvalidDomain) => {
                let mut lo = z_min;
                let mut hi = z_max;
                let z_min_valid = matches!(
                    model.comoving_distance_at(z_min),
                    Ok(Some(d)) if d.is_finite() && d >= 0.0
                );
                if z_min_valid {
                    for _ in 0..BISECTION_STEPS {
                        let mid = 0.5 * (lo + hi);
                        match model.comoving_distance_at(mid) {
                            Ok(Some(d)) if d.is_finite() && d >= 0.0 => lo = mid,
                            _ => hi = mid,
                        }
                    }
                    if let Ok(table) = DistanceTable::build_with_config(model, z_min, lo, numerics)
                    {
                        let z_bound = table.z_max();
                        for obj in objects {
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
                    } else {
                        distances.resize(total, f64::NAN);
                    }
                } else {
                    distances.resize(total, f64::NAN);
                }
            }
            Err(err) => return Err(err.i18n_key()),
        }
    } else {
        for obj in objects {
            let d = match model.comoving_distance_at(obj.redshift) {
                Ok(Some(v)) if v.is_finite() && v >= 0.0 => v,
                Ok(Some(_)) | Err(ModelError::InvalidDomain) => f64::NAN,
                Ok(None) => return Err("error.diagnostics.missing_distance"),
                Err(err) => return Err(err.i18n_key()),
            };
            distances.push(d);
        }
    }

    let mut max_d = 0.0_f64;
    let mut max_da = 0.0_f64;
    for (obj, &d) in objects.iter().zip(distances.iter()) {
        if d.is_finite() {
            max_d = max_d.max(d);
            if let Ok(Some(da)) = model.angular_diameter_distance_from_comoving(obj.redshift, d)
                && da.is_finite()
                && da >= 0.0
            {
                max_da = max_da.max(da);
            }
        }
    }
    let boundary_r = if max_d > 0.0 {
        max_d * OOB_SCALE
    } else {
        fallback_boundary_r
    };
    let angular_boundary_r = if max_da > 0.0 {
        max_da * OOB_SCALE
    } else {
        fallback_boundary_r
    };
    let active_boundary = if angular_mode {
        angular_boundary_r
    } else {
        boundary_r
    };

    let signature = model.metric_signature();
    let r0 = model.curvature_radius();
    let apply_fold = match topology {
        CompactTopologyConfig::None => false,
        CompactTopologyConfig::FlatTorus3 { .. } => true,
        CompactTopologyConfig::PoincareDodecahedron => signature == MetricSignature::Euclidean4D,
    };

    let mut embedded = Vec::with_capacity(total);
    for (obj, &d_c) in objects.iter().zip(distances.iter()) {
        if d_c.is_finite() {
            let raw_pt = if angular_mode {
                match model.angular_diameter_distance_from_comoving(obj.redshift, d_c) {
                    Ok(Some(d_a)) if d_a.is_finite() && d_a >= 0.0 => Some(oob_vec4(obj, d_a)),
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
                        embedded.push(
                            topology
                                .fold_point(p, folded_sig, r0)
                                .map_err(|err| err.i18n_key())?,
                        );
                    } else {
                        embedded.push(p);
                    }
                }
                None => embedded.push(oob_vec4(obj, active_boundary)),
            }
        } else {
            embedded.push(oob_vec4(obj, active_boundary));
        }
    }

    let mut cache = tile.slot_cache(slot_a).borrow_mut();
    cache.distances_mpc = Some(distances);
    cache.embedded_4d = Some(embedded);
    cache.boundary_radius_mpc = boundary_r;
    cache.angular_boundary_radius_mpc = angular_boundary_r;
    Ok(())
}
