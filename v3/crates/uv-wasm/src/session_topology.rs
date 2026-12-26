//! Compact topology configuration, wireframes, and quotient replica generators.

use uv_core::geometry::{CompactTopologyConfig, MetricSignature, Vec4, project_4d_to_3d};

use crate::{
    DEFAULT_MAX_REPLICA_POINTS, ERR_INVALID_TOPOLOGY_MODE, POINCARE_REPLICA_SHELLS, RADIAL_ANGULAR,
    SLOT_A, STRIDE_XYZ, STRIDE_XYZT, TOPO_FLAT_TORUS, TOPO_NONE, TOPO_POINCARE_S3,
    TORUS_REPLICA_SHELLS, TopologyStatus, UniverseSession, parse_projection_3d,
};

impl UniverseSession {
    pub(super) fn slot_uses_topology(&self, signature: MetricSignature) -> bool {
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

    pub(super) fn effective_topology_for(
        &self,
        signature: MetricSignature,
    ) -> Option<CompactTopologyConfig> {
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
}
