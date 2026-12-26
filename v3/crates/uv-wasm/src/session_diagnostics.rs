//! Diagnostic curves, parameter planes, redshift histograms, homogeneity, and correlations.

use uv_core::catalog::CatalogObject;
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
use uv_core::galactic::{HrDiagramReport, compute_hr_diagram};
use uv_core::geometry::CompactTopologyConfig;
use uv_core::model::ModelError;

use crate::{ERR_NO_CATALOG, SLOT_A, SLOT_B, UniverseSession};

impl UniverseSession {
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

    /// Evaluates a Hertzsprung–Russell diagram (`M` vs `BP-RP` / `B-V`) for stellar catalogs.
    pub fn hr_diagram_key(
        &self,
        mask: &[u8],
        max_points: usize,
    ) -> Result<HrDiagramReport, &'static str> {
        let selected = self.selected_objects(mask)?;
        Ok(compute_hr_diagram(&selected, max_points))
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

    pub(super) fn selected_objects(
        &self,
        mask: &[u8],
    ) -> Result<Vec<&CatalogObject>, &'static str> {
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
}
