//! Differential comoving-volume distortion and radial $V/V_{\max}$ homogeneity diagnostics.

use serde::{Deserialize, Serialize};

use crate::catalog::CatalogObject;
use crate::config::NumericsConfig;
use crate::model::{CosmologyModel, ModelError};

use super::Curve2D;
use super::curves::sample_curve;

const MIN_HISTOGRAM_BINS: usize = 2;
const MAX_HISTOGRAM_BINS: usize = 200;
const LABEL_VOLUME_DISTORTION_CURVE: &str = "diagnostic.curve.volume_distortion";

/// Single uniform quantile bin $u \in [0, 1]$ of the radial $V/V_{\max}$ homogeneity test.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RadialHomogeneityBin {
    /// Inclusive lower normalized cumulative volume edge $u_{\mathrm{low}} \in [0, 1)$.
    pub u_low: f64,
    /// Upper normalized cumulative volume edge $u_{\mathrm{high}} \in (0, 1]$.
    pub u_high: f64,
    /// Observed fraction of in-domain objects falling in this volume bin (`sum == 1.0`).
    pub observed_fraction_a: Option<f64>,
    /// Optional observed fraction under comparison model B.
    pub observed_fraction_b: Option<f64>,
    /// Homogeneous uniform baseline fraction ($1 / \mathrm{bins}$).
    pub expected_fraction: f64,
}

/// Radial homogeneity diagnostics via the $V/V_{\max}$ test (Schmidt 1968), Kolmogorov–Smirnov $D$,
/// and Pearson reduced $\chi^2_\nu$ against uniform cumulative comoving volume $\mathcal{U}(0, 1)$.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RadialHomogeneityReport {
    /// Total finite redshifts in the input sample.
    pub total_count: usize,
    /// `true` when evaluated with an explicit apparent magnitude completeness limit $m_{\lim}$
    /// (Schmidt 1968); `false` for pure geometric volume normalization over $[z_{\min}, z_{\max}]$.
    #[serde(default)]
    pub flux_limited: bool,
    /// Number of objects inside model A's valid domain (and $\le m_{\lim}$ when flux-limited).
    pub valid_count_a: usize,
    /// Sample mean $\langle (V(z) - V_{\min}) / (V_{\max} - V_{\min}) \rangle_A$ (exact $0.5$ if uniform).
    pub v_vmax_mean_a: Option<f64>,
    /// Analytical $1\sigma$ standard error on the uniform mean $1/\sqrt{12 N_A}$.
    pub v_vmax_sigma_a: Option<f64>,
    /// Kolmogorov–Smirnov statistic $D_A = \sup_u |F_N(u) - u| \in [0, 1]$.
    pub ks_stat_a: Option<f64>,
    /// Pearson reduced $\chi^2_\nu = \chi^2 / (\mathrm{bins} - 1)$ across uniform $u$-bins for A.
    pub chi2_reduced_a: Option<f64>,
    /// Number of objects inside model B's valid domain (if evaluated).
    pub valid_count_b: usize,
    /// Mean normalized volume $V/V_{\max}$ under comparison model B.
    pub v_vmax_mean_b: Option<f64>,
    /// Kolmogorov–Smirnov statistic $D_B$ under comparison model B.
    pub ks_stat_b: Option<f64>,
    /// Pearson reduced $\chi^2_\nu$ under comparison model B.
    pub chi2_reduced_b: Option<f64>,
    /// Uniform $u \in [0, 1]$ histogram bins comparing observed radial fractions to $1 / \mathrm{bins}$.
    pub bins: Vec<RadialHomogeneityBin>,
}

/// Flux-completeness parameters for Schmidt (1968) $V/V_{\max}$ evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SchmidtFluxConfig {
    /// Apparent magnitude completeness limit $m_{\lim}$.
    pub apparent_mag_limit: f64,
    /// Power-law spectral index $\alpha_\nu$ ($f_\nu \propto \nu^{\alpha_\nu}$) in the
    /// $K$-correction $K(z) = -2.5 (1 + \alpha_\nu) \log_{10}(1 + z)$ (e.g. `-0.5` for quasars,
    /// `-1.0` for zero $K$-correction).
    pub k_corr_alpha: f64,
}

impl SchmidtFluxConfig {
    /// Validates that flux limit and spectral index are finite numbers.
    pub fn validate(&self) -> Result<(), ModelError> {
        if !self.apparent_mag_limit.is_finite() {
            return Err(ModelError::OutOfRange {
                name: "apparent_mag_limit".to_string(),
                value: self.apparent_mag_limit,
            });
        }
        if !self.k_corr_alpha.is_finite() {
            return Err(ModelError::OutOfRange {
                name: "k_corr_alpha".to_string(),
                value: self.k_corr_alpha,
            });
        }
        Ok(())
    }
}

fn comoving_volume_derivative(
    model: &dyn CosmologyModel,
    z: f64,
    dz_step: f64,
) -> Result<f64, ModelError> {
    let missing = || {
        ModelError::numerical_with(
            "error.numerical.missing_comoving_volume",
            vec![("model_id", model.id().to_string())],
        )
    };
    let z_probe = if z <= dz_step { dz_step } else { z };
    let h = (0.5 * z_probe).min(dz_step).max(1e-5);
    let z_lo = (z_probe - h).max(0.0);
    let z_hi = z_probe + h;
    let v_lo = model.comoving_volume_at(z_lo)?.ok_or_else(missing)?;
    let v_hi = model.comoving_volume_at(z_hi)?.ok_or_else(missing)?;
    let deriv = (v_hi - v_lo) / (z_hi - z_lo);
    if !deriv.is_finite() || deriv <= 0.0 {
        return Err(ModelError::InvalidDomain);
    }
    Ok(deriv)
}

/// Samples the differential comoving-volume distortion ratio $(dV_B/dz) / (dV_A/dz)$
/// over $[0, z_{\max}]$, quantifying relative shell volume stretching between two models.
///
/// Uses a symmetric centered difference (evaluated right above $z = 0$ so the common $z^2$
/// volume element cancels and $\lim_{z \to 0^+} (dV_B/dz)/(dV_A/dz) = (H_{0,A}/H_{0,B})^3$
/// is recovered cleanly). Stops cleanly at either model's domain horizon.
pub fn compute_volume_distortion_curve(
    model_a: &dyn CosmologyModel,
    model_b: &dyn CosmologyModel,
    z_max: f64,
    samples: usize,
) -> Result<Curve2D, ModelError> {
    let dz_step = (z_max.abs() * 1e-3).max(1e-4);
    sample_curve(
        LABEL_VOLUME_DISTORTION_CURVE,
        z_max,
        samples,
        |z| {
            let dv_a = comoving_volume_derivative(model_a, z, dz_step)?;
            let dv_b = comoving_volume_derivative(model_b, z, dz_step)?;
            let ratio = dv_b / dv_a;
            if !ratio.is_finite() {
                return Err(ModelError::InvalidDomain);
            }
            Ok(ratio)
        },
        true,
    )
}

struct SlotRadialStats {
    valid_count: usize,
    v_vmax_mean: f64,
    v_vmax_sigma: f64,
    ks_stat: f64,
    chi2_reduced: f64,
    bin_fractions: Vec<f64>,
}

fn eval_volumes_fast(
    model: &dyn CosmologyModel,
    valid_z: &[f64],
    steps: usize,
) -> Result<Vec<f64>, ModelError> {
    let mut vols = Vec::with_capacity(valid_z.len());
    if valid_z.len() <= steps {
        for &z in valid_z {
            match model.comoving_volume_at(z) {
                Ok(Some(v)) if v.is_finite() && v >= 0.0 => vols.push(v),
                Ok(Some(_)) | Err(ModelError::InvalidDomain) => vols.push(f64::NAN),
                Ok(None) => {
                    return Err(ModelError::numerical_with(
                        "error.numerical.missing_comoving_volume",
                        vec![("model_id", model.id().to_string())],
                    ));
                }
                Err(err) => return Err(err),
            }
        }
        return Ok(vols);
    }

    let z_min = valid_z.iter().copied().fold(f64::INFINITY, f64::min);
    let z_max = valid_z.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (z_max - z_min).max(1e-12);
    let mut grid_v = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let zi = z_min + span * (i as f64 / steps as f64);
        let vi = match model.comoving_volume_at(zi) {
            Ok(Some(v)) if v.is_finite() && v >= 0.0 => v,
            Ok(Some(_)) | Err(ModelError::InvalidDomain) => f64::NAN,
            Ok(None) => {
                return Err(ModelError::numerical_with(
                    "error.numerical.missing_comoving_volume",
                    vec![("model_id", model.id().to_string())],
                ));
            }
            Err(err) => return Err(err),
        };
        grid_v.push(vi);
    }

    for &z in valid_z {
        let pos = ((z - z_min) / span).clamp(0.0, 1.0) * steps as f64;
        let lo = (pos.floor() as usize).min(steps);
        let hi = (lo + 1).min(steps);
        let frac = pos - lo as f64;
        let v_interp = match (grid_v[lo].is_finite(), grid_v[hi].is_finite()) {
            (true, true) => grid_v[lo] + (grid_v[hi] - grid_v[lo]) * frac,
            (true, false) | (false, true) => match model.comoving_volume_at(z) {
                Ok(Some(v)) if v.is_finite() && v >= 0.0 => v,
                _ => f64::NAN,
            },
            (false, false) => f64::NAN,
        };
        vols.push(v_interp);
    }
    Ok(vols)
}

fn summarize_radial_u_values(mut u_vals: Vec<f64>, bins: usize) -> Option<SlotRadialStats> {
    let valid_count = u_vals.len();
    if valid_count < 2 {
        return None;
    }
    let n_f = valid_count as f64;
    let mut sum_u = 0.0;
    let mut counts = vec![0usize; bins];
    for &u in &u_vals {
        sum_u += u;
        let idx = ((u * bins as f64).floor() as isize).clamp(0, (bins - 1) as isize) as usize;
        counts[idx] += 1;
    }

    u_vals.sort_by(f64::total_cmp);
    let mut ks_stat = 0.0_f64;
    for (k, &u) in u_vals.iter().enumerate() {
        let d_plus = ((k + 1) as f64 / n_f - u).abs();
        let d_minus = (u - (k as f64 / n_f)).abs();
        ks_stat = ks_stat.max(d_plus).max(d_minus);
    }

    let expected_cnt = n_f / bins as f64;
    let mut chi2 = 0.0;
    let mut bin_fractions = Vec::with_capacity(bins);
    for &cnt in &counts {
        let diff = cnt as f64 - expected_cnt;
        chi2 += (diff * diff) / expected_cnt;
        bin_fractions.push(cnt as f64 / n_f);
    }
    let chi2_reduced = chi2 / (bins - 1) as f64;

    Some(SlotRadialStats {
        valid_count,
        v_vmax_mean: sum_u / n_f,
        v_vmax_sigma: 1.0 / (12.0 * n_f).sqrt(),
        ks_stat,
        chi2_reduced,
        bin_fractions,
    })
}

fn evaluate_slot_radial_homogeneity(
    model: &dyn CosmologyModel,
    valid_z: &[f64],
    bins: usize,
    numerics: &NumericsConfig,
) -> Result<Option<SlotRadialStats>, ModelError> {
    let raw_vols = eval_volumes_fast(model, valid_z, numerics.distance_table_steps.max(8))?;
    let mut in_domain = Vec::with_capacity(valid_z.len());
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    for &v in &raw_vols {
        if v.is_finite() {
            in_domain.push(v);
            v_min = v_min.min(v);
            v_max = v_max.max(v);
        }
    }
    let v_span = v_max - v_min;
    if in_domain.len() < 2 || !v_span.is_finite() || v_span <= 0.0 {
        return Ok(None);
    }

    let u_vals: Vec<f64> = in_domain
        .into_iter()
        .map(|v| ((v - v_min) / v_span).clamp(0.0, 1.0))
        .collect();
    Ok(summarize_radial_u_values(u_vals, bins))
}

fn schmidt_flux_modulus(dl_mpc: f64, z: f64, k_corr_alpha: f64) -> Option<f64> {
    if !dl_mpc.is_finite() || dl_mpc <= 0.0 || !z.is_finite() || z <= 0.0 {
        return None;
    }
    let val = 5.0 * dl_mpc.log10() - 2.5 * (1.0 + k_corr_alpha) * (1.0 + z).log10();
    val.is_finite().then_some(val)
}

fn eval_schmidt_point(
    model: &dyn CosmologyModel,
    z: f64,
    k_corr_alpha: f64,
) -> Result<Option<(f64, f64)>, ModelError> {
    match model.observables_at(z) {
        Ok(obs) => {
            let (Some(dl), Some(vc)) = (obs.luminosity_distance_mpc, obs.comoving_volume_mpc3)
            else {
                return Ok(None);
            };
            if !vc.is_finite() || vc < 0.0 {
                return Ok(None);
            }
            Ok(schmidt_flux_modulus(dl, z, k_corr_alpha).map(|f| (f, vc)))
        }
        Err(ModelError::InvalidDomain) => Ok(None),
        Err(err) => Err(err),
    }
}

fn evaluate_slot_schmidt_flux(
    model: &dyn CosmologyModel,
    eligible: &[(&CatalogObject, f64)],
    bins: usize,
    flux: SchmidtFluxConfig,
    numerics: &NumericsConfig,
) -> Result<Option<SlotRadialStats>, ModelError> {
    if eligible.len() < 2 {
        return Ok(None);
    }
    let z_min = eligible
        .iter()
        .map(|(o, _)| o.redshift)
        .fold(f64::INFINITY, f64::min);
    let z_max_obs = eligible
        .iter()
        .map(|(o, _)| o.redshift)
        .fold(f64::NEG_INFINITY, f64::max);
    let z_cap = (z_max_obs * 4.0).max(100.0);

    let steps = numerics.distance_table_steps.max(64);
    let log_lo = (1.0 + z_min).ln();
    let log_hi = (1.0 + z_cap).ln();
    let log_span = (log_hi - log_lo).max(1e-9);

    let mut grid_z = Vec::with_capacity(steps + 1);
    let mut grid_f = Vec::with_capacity(steps + 1);
    let mut grid_v = Vec::with_capacity(steps + 1);
    let mut prev_z = z_min;

    for i in 0..=steps {
        let z = if i == 0 {
            z_min
        } else {
            (log_lo + log_span * (i as f64 / steps as f64)).exp() - 1.0
        };
        if let Some((f_val, v_val)) = eval_schmidt_point(model, z, flux.k_corr_alpha)? {
            grid_z.push(z);
            grid_f.push(f_val);
            grid_v.push(v_val);
            prev_z = z;
        } else if !grid_z.is_empty() {
            // Refine the model domain horizon cleanly by bisection so z_max_i stops at horizon.
            let mut lo = prev_z;
            let mut hi = z;
            let mut edge: Option<(f64, f64, f64)> = None;
            for _ in 0..20 {
                let mid = 0.5 * (lo + hi);
                if let Some((fm, vm)) = eval_schmidt_point(model, mid, flux.k_corr_alpha)? {
                    lo = mid;
                    edge = Some((mid, fm, vm));
                } else {
                    hi = mid;
                }
            }
            if let Some((ze, fe, ve)) = edge {
                grid_z.push(ze);
                grid_f.push(fe);
                grid_v.push(ve);
            }
            break;
        } else {
            return Ok(None);
        }
    }

    if grid_z.len() < 2 {
        return Ok(None);
    }

    let v_min = grid_v[0];
    let use_grid_for_obj = eligible.len() > steps;
    let mut u_vals = Vec::with_capacity(eligible.len());

    for &(obj, mag) in eligible {
        let z_i = obj.redshift;
        if z_i > *grid_z.last().expect("grid non-empty") {
            continue;
        }
        let k_start = grid_z.partition_point(|&zg| zg < z_i).saturating_sub(1);
        let (f_i, v_i) = if use_grid_for_obj {
            let k_next = (k_start + 1).min(grid_z.len() - 1);
            if k_next == k_start {
                (grid_f[k_start], grid_v[k_start])
            } else {
                let frac =
                    ((z_i - grid_z[k_start]) / (grid_z[k_next] - grid_z[k_start])).clamp(0.0, 1.0);
                (
                    grid_f[k_start] + (grid_f[k_next] - grid_f[k_start]) * frac,
                    grid_v[k_start] + (grid_v[k_next] - grid_v[k_start]) * frac,
                )
            }
        } else {
            match eval_schmidt_point(model, z_i, flux.k_corr_alpha)? {
                Some(pair) => pair,
                None => continue,
            }
        };

        let target_f = f_i + (flux.apparent_mag_limit - mag);
        let mut v_max_i = *grid_v.last().expect("grid non-empty");
        for k in k_start..(grid_f.len() - 1) {
            if grid_f[k + 1] >= target_f {
                let df = grid_f[k + 1] - grid_f[k];
                let frac = if df > 0.0 {
                    ((target_f - grid_f[k]) / df).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                v_max_i = grid_v[k] + (grid_v[k + 1] - grid_v[k]) * frac;
                break;
            }
        }

        let span = v_max_i - v_min;
        if span.is_finite() && span > 0.0 {
            u_vals.push(((v_i - v_min) / span).clamp(0.0, 1.0));
        }
    }

    Ok(summarize_radial_u_values(u_vals, bins))
}

fn build_radial_report(
    total_count: usize,
    flux_limited: bool,
    bins: usize,
    stats_a: Option<SlotRadialStats>,
    stats_b: Option<SlotRadialStats>,
) -> RadialHomogeneityReport {
    let expected_fraction = 1.0 / bins as f64;
    let out_bins = (0..bins)
        .map(|i| RadialHomogeneityBin {
            u_low: i as f64 / bins as f64,
            u_high: (i + 1) as f64 / bins as f64,
            observed_fraction_a: stats_a.as_ref().map(|s| s.bin_fractions[i]),
            observed_fraction_b: stats_b.as_ref().map(|s| s.bin_fractions[i]),
            expected_fraction,
        })
        .collect();

    RadialHomogeneityReport {
        total_count,
        flux_limited,
        valid_count_a: stats_a.as_ref().map_or(0, |s| s.valid_count),
        v_vmax_mean_a: stats_a.as_ref().map(|s| s.v_vmax_mean),
        v_vmax_sigma_a: stats_a.as_ref().map(|s| s.v_vmax_sigma),
        ks_stat_a: stats_a.as_ref().map(|s| s.ks_stat),
        chi2_reduced_a: stats_a.as_ref().map(|s| s.chi2_reduced),
        valid_count_b: stats_b.as_ref().map_or(0, |s| s.valid_count),
        v_vmax_mean_b: stats_b.as_ref().map(|s| s.v_vmax_mean),
        ks_stat_b: stats_b.as_ref().map(|s| s.ks_stat),
        chi2_reduced_b: stats_b.as_ref().map(|s| s.chi2_reduced),
        bins: out_bins,
    }
}

/// Evaluates radial comoving homogeneity via the $V/V_{\max}$ statistic, Kolmogorov–Smirnov $D$,
/// and reduced $\chi^2_\nu$ across `bins` uniform cumulative-volume quantiles.
///
/// Note: when called with redshifts only (without an apparent magnitude completeness limit),
/// this test evaluates pure geometric volume uniformity over $[z_{\min}, z_{\max}]$ and assumes a
/// volume-complete sample; on flux-limited surveys, deviations from $0.5$ blend geometry with
/// Malmquist selection bias. Use [`compute_schmidt_v_vmax`] for flux-limited catalogs.
pub fn compute_radial_homogeneity(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    redshifts: &[f64],
    bins: usize,
    numerics: &NumericsConfig,
) -> Result<RadialHomogeneityReport, ModelError> {
    if !(MIN_HISTOGRAM_BINS..=MAX_HISTOGRAM_BINS).contains(&bins) {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }
    let valid_z: Vec<f64> = redshifts
        .iter()
        .copied()
        .filter(|z| z.is_finite() && *z >= 0.0)
        .collect();
    if valid_z.len() < 2 {
        return Ok(RadialHomogeneityReport {
            total_count: valid_z.len(),
            ..RadialHomogeneityReport::default()
        });
    }

    let eval_opt = |m: &dyn CosmologyModel| -> Result<Option<SlotRadialStats>, ModelError> {
        match evaluate_slot_radial_homogeneity(m, &valid_z, bins, numerics) {
            Ok(s) => Ok(s),
            Err(ModelError::Numerical {
                key: "error.numerical.missing_comoving_volume",
                ..
            }) => Ok(None),
            Err(err) => Err(err),
        }
    };
    let stats_a = eval_opt(model_a)?;
    let stats_b = match model_b {
        Some(mb) => eval_opt(mb)?,
        None => None,
    };

    Ok(build_radial_report(
        valid_z.len(),
        false,
        bins,
        stats_a,
        stats_b,
    ))
}

/// Evaluates the radial $V/V_{\max}$ homogeneity test with optional Schmidt (1968) flux-limit
/// completeness modeling (`flux = Some(SchmidtFluxConfig)`).
///
/// When `flux` is `Some(cfg)`, each object with $z_i > 0$ and apparent magnitude
/// $m_i \le m_{\lim}$ gets its individual accessible maximum redshift $z_{\max, i}$ satisfying
/// $5 \log_{10}(D_L(z_{\max,i}) / D_L(z_i)) + K(z_{\max,i}) - K(z_i) = m_{\lim} - m_i$ (capped at
/// the model horizon), and $u_i = (V_C(z_i) - V_{\min}) / (V_C(z_{\max,i}) - V_{\min})$.
/// When `flux` is `None`, delegates to the geometric volume-complete [`compute_radial_homogeneity`].
pub fn compute_schmidt_v_vmax(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins: usize,
    flux: Option<SchmidtFluxConfig>,
    numerics: &NumericsConfig,
) -> Result<RadialHomogeneityReport, ModelError> {
    let Some(cfg) = flux else {
        let redshifts: Vec<f64> = objects.iter().map(|o| o.redshift).collect();
        return compute_radial_homogeneity(model_a, model_b, &redshifts, bins, numerics);
    };
    if !(MIN_HISTOGRAM_BINS..=MAX_HISTOGRAM_BINS).contains(&bins) {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }
    cfg.validate()?;

    let total_count = objects
        .iter()
        .filter(|o| o.redshift.is_finite() && o.redshift >= 0.0)
        .count();
    let eligible: Vec<(&CatalogObject, f64)> = objects
        .iter()
        .filter_map(|&o| {
            let m = o.magnitude?;
            if o.redshift.is_finite()
                && o.redshift > 0.0
                && m.is_finite()
                && m <= cfg.apparent_mag_limit
            {
                Some((o, m))
            } else {
                None
            }
        })
        .collect();

    if eligible.len() < 2 {
        return Ok(RadialHomogeneityReport {
            total_count,
            flux_limited: true,
            ..RadialHomogeneityReport::default()
        });
    }

    let stats_a = evaluate_slot_schmidt_flux(model_a, &eligible, bins, cfg, numerics)?;
    let stats_b = match model_b {
        Some(mb) => evaluate_slot_schmidt_flux(mb, &eligible, bins, cfg, numerics)?,
        None => None,
    };

    Ok(build_radial_report(
        total_count,
        true,
        bins,
        stats_a,
        stats_b,
    ))
}
