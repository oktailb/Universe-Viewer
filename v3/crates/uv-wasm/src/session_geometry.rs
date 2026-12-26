//! Isotropic cone generation, observer basis, 6-view projection, hypercube selection, and geodesics.

use uv_core::catalog::CatalogObject;
use uv_core::diagnostics::compute_present_age_gyr;
use uv_core::galactic::{equatorial_to_galactic, parallax_mas_to_pc};
use uv_core::geometry::{
    Hypercube4D, MetricSignature, ObserverFrame, ProjectionBasis, Vec4, project_4d_to_3d,
};
use uv_core::model::ModelError;
use uv_core::numerics::{IsotropicConeConfig, generate_isotropic_catalog_with_rsd};

use crate::{
    ARCSEC_PER_RAD, CatalogObjectInfo, ERR_INVALID_OBJECT_INDEX, ERR_NO_CATALOG, EarthMarker,
    GeodesicMeasurement, IsotropicCache, KPC_PER_MPC, PROJ_ORTHOGONAL, RADIAL_ANGULAR, SLOT_A,
    SLOT_B, STRIDE_XYZ, SelectionSummary, UniverseSession, iso_config_key, oob_boundary_vec4,
    parse_projection_3d, project_embedded_six_views,
};

/// Builds [`CatalogObjectInfo`] for `obj` under `model` (shared between standard and tiled modes).
pub(crate) fn build_object_info(
    model: &dyn uv_core::model::CosmologyModel,
    obj: &uv_core::catalog::CatalogObject,
    index: usize,
) -> Result<CatalogObjectInfo, &'static str> {
    let is_stellar = obj.parallax_mas.is_some() && obj.redshift == 0.0;
    let distance_pc = obj.parallax_mas.and_then(parallax_mas_to_pc);
    let (galactic_l_deg, galactic_b_deg) = if obj.parallax_mas.is_some() {
        let (l_rad, b_rad) = equatorial_to_galactic(obj.ra_rad, obj.dec_rad);
        (
            Some(l_rad.to_degrees().rem_euclid(360.0)),
            Some(b_rad.to_degrees()),
        )
    } else {
        (None, None)
    };
    let (d_c, d_a, t_l, cosmic_age_gyr, kpc_per_arcsec) = if is_stellar {
        (None, None, None, None, None)
    } else {
        let obs = match model.observables_at(obj.redshift) {
            Ok(obs) => Some(obs),
            Err(ModelError::InvalidDomain) => None,
            Err(err) => return Err(err.i18n_key()),
        };
        let d_c = obs.as_ref().and_then(|o| o.comoving_distance_mpc);
        let d_a = obs.as_ref().and_then(|o| o.angular_diameter_distance_mpc);
        let t_l = obs.as_ref().and_then(|o| o.lookback_time_gyr);
        let t_0 = if t_l.is_some() {
            match compute_present_age_gyr(model) {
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
        (d_c, d_a, t_l, cosmic_age_gyr, kpc_per_arcsec)
    };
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
        parallax_mas: obj.parallax_mas,
        distance_pc,
        color_index: obj.color_index,
        galactic_l_deg,
        galactic_b_deg,
    })
}

impl UniverseSession {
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
        if self.spatial_mode == crate::SPATIAL_GALACTIC_PC {
            return Ok(EarthMarker {
                xyz: [0.0, 0.0, 0.0],
                proj_xyzt: [0.0, 0.0, 0.0, 0.0],
            });
        }
        let model = self.slot_model(slot)?;
        let signature = model.metric_signature();
        let r0 = model.curvature_radius();
        let earth_obj = CatalogObject {
            id: None,
            ra_rad: 0.0,
            dec_rad: 0.0,
            redshift: 0.0,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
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
        build_object_info(model_a, obj, index)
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
}
