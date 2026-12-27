//! Out-of-core camera-driven HEALPix tile management methods on [`UniverseSession`].

use std::collections::HashSet;

use uv_core::catalog::{Catalog, parse_catalog};
use uv_core::geometry::project_4d_to_3d;
use uv_core::tiles::{CameraFrustumRequest, CameraTilePlan, CatalogTileKey, plan_camera_tiles};

use crate::session_geometry::build_object_info;
use crate::tile_registry::{TileGpuDescriptor, TileRegistryStats, ensure_tile_slot_cache};
use crate::{
    CatalogObjectInfo, ERR_INVALID_OBJECT_INDEX, ERR_INVALID_SCALAR_METRIC, ERR_INVALID_SLOT,
    PERCENT_FACTOR, RADIAL_ANGULAR, SCALAR_METRIC_AB_DIFF, SCALAR_METRIC_ABS_MAGNITUDE,
    SCALAR_METRIC_COLOR_INDEX, SCALAR_METRIC_DISTANCE, SCALAR_METRIC_MAGNITUDE,
    SCALAR_METRIC_REDSHIFT, SLOT_A, SLOT_B, STRIDE_XYZ, STRIDE_XYZT, TileGpuPayloadMeta,
    UniverseSession, parse_format_key, parse_projection_3d, project_embedded_six_views,
};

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

    /// Returns object metadata and slot observables for an object inside a resident tile.
    pub fn tile_object_info_key(
        &self,
        slot: &str,
        canonical_id: &str,
        obj_index: usize,
    ) -> Result<CatalogObjectInfo, &'static str> {
        let model = self.slot_model(slot)?;
        let tile = self
            .tile_registry
            .tiles
            .get(canonical_id)
            .ok_or("error.tile.invalid_key")?;
        let obj = tile
            .objects
            .get(obj_index)
            .ok_or(ERR_INVALID_OBJECT_INDEX)?;
        build_object_info(model, obj, obj_index)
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
        let token = metric.trim().to_ascii_lowercase();
        let (point_count, positions, bounding_sphere, distance_scalars) = {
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

            let distance_scalars = if token == SCALAR_METRIC_DISTANCE {
                distances.iter().map(|&d| d as f32).collect()
            } else {
                Vec::new()
            };
            (point_count, positions, bounding_sphere, distance_scalars)
        };

        let scalars = if token == "solid" || token.is_empty() {
            Vec::new()
        } else {
            match token.as_str() {
                SCALAR_METRIC_REDSHIFT => tile.objects.iter().map(|o| o.redshift as f32).collect(),
                SCALAR_METRIC_DISTANCE => distance_scalars,
                SCALAR_METRIC_MAGNITUDE => tile
                    .objects
                    .iter()
                    .map(|o| o.magnitude.map_or(f32::NAN, |m| m as f32))
                    .collect(),
                SCALAR_METRIC_COLOR_INDEX => tile
                    .objects
                    .iter()
                    .map(|o| o.color_index.map_or(f32::NAN, |c| c as f32))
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

    pub(super) fn tiled_stride(&self, max_points: usize) -> usize {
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

    pub(super) fn ensure_all_tiles_cached(&self, slot: &str) -> Result<(), &'static str> {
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
            SCALAR_METRIC_COLOR_INDEX => {
                let mut out = Vec::with_capacity(est_pts);
                let mut global_idx = 0usize;
                for tile in self.tile_registry.tiles.values() {
                    for obj in &tile.objects {
                        let take = global_idx.is_multiple_of(stride);
                        global_idx += 1;
                        if take {
                            out.push(obj.color_index.map_or(f32::NAN, |c| c as f32));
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
