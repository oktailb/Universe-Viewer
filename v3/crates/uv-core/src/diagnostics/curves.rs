//! 1D/2D cosmological diagnostic curves, causal-cell contours, and A/B model comparison.

use crate::catalog::Catalog;
use crate::config::{NumericsConfig, PhysicalConstants};
use crate::geometry::Point2D;
use crate::model::{CosmologyModel, ModelError};
use crate::numerics::integrate;

use super::{ComparisonReport, Curve2D, MIN_CURVE_SAMPLES};

const LABEL_DISTANCE_CURVE: &str = "diagnostic.curve.distance";
const LABEL_LOOKBACK_CURVE: &str = "diagnostic.curve.lookback_time";
const LABEL_INTEGRAND_CURVE: &str = "diagnostic.curve.integrand";
const LABEL_SCALE_FACTOR_CURVE: &str = "diagnostic.curve.scale_factor";
const LABEL_SPACETIME_CURVE: &str = "diagnostic.curve.spacetime";
const LABEL_PLANE_ISO_AGE: &str = "diagnostic.plane.iso_age";
const LABEL_PLANE_ISO_CAUSAL: &str = "diagnostic.plane.iso_causal_cells";

const SCALE_FACTOR_U_ZERO: f64 = 0.0;
const ISO_AGE_MIN_OL: f64 = -1.5;
const ISO_AGE_BOUNCE_MARGIN: f64 = 1e-4;
const ISO_AGE_BISECTION_STEPS: usize = 36;
const CAUSAL_MIN_OM: f64 = 1e-3;
const CAUSAL_SCAN_STEPS: usize = 20;
const CAUSAL_BISECTION_STEPS: usize = 24;

/// Validates uniform redshift sampling bounds for diagnostic curves.
fn validate_curve_args(z_max: f64, samples: usize) -> Result<(), ModelError> {
    if !z_max.is_finite() || z_max < 0.0 {
        return Err(ModelError::OutOfRange {
            name: "z_max".to_string(),
            value: z_max,
        });
    }
    if samples < MIN_CURVE_SAMPLES {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }
    Ok(())
}

/// Uniformly samples a 2D curve over $z \in [0, z_{\max}]$ into a [`Curve2D`].
fn sample_xy_curve<F>(
    label: &str,
    z_max: f64,
    samples: usize,
    mut eval: F,
    clip_on_domain: bool,
) -> Result<Curve2D, ModelError>
where
    F: FnMut(f64) -> Result<Point2D, ModelError>,
{
    validate_curve_args(z_max, samples)?;
    let mut points = Vec::with_capacity(samples);
    let last_idx = samples - 1;
    let mut prev_z = 0.0_f64;
    for i in 0..samples {
        let z = if i == last_idx {
            z_max
        } else {
            z_max * (i as f64 / last_idx as f64)
        };
        match eval(z) {
            Ok(pt) => {
                points.push(pt);
                prev_z = z;
            }
            Err(ModelError::InvalidDomain) if clip_on_domain && !points.is_empty() => {
                // Refine the domain boundary so the plotted curve reaches the physical horizon cleanly.
                let mut lo = prev_z;
                let mut hi = z;
                let mut best: Option<Point2D> = None;
                for _ in 0..20 {
                    let mid = 0.5 * (lo + hi);
                    match eval(mid) {
                        Ok(pt) if pt.x.is_finite() && pt.y.is_finite() => {
                            lo = mid;
                            best = Some(pt);
                        }
                        _ => hi = mid,
                    }
                }
                if let Some(edge_pt) = best {
                    points.push(edge_pt);
                }
                break;
            }
            Err(err) => return Err(err),
        }
    }
    Ok(Curve2D {
        label: label.to_string(),
        points,
    })
}

/// Uniformly samples a scalar observable over $[0, z_{\max}]$ into a [`Curve2D`].
pub(super) fn sample_curve<F>(
    label: &str,
    z_max: f64,
    samples: usize,
    mut eval: F,
    clip_on_domain: bool,
) -> Result<Curve2D, ModelError>
where
    F: FnMut(f64) -> Result<f64, ModelError>,
{
    sample_xy_curve(
        label,
        z_max,
        samples,
        |z| Ok(Point2D { x: z, y: eval(z)? }),
        clip_on_domain,
    )
}

/// Samples the comoving distance curve $d(z)$ (in Mpc) uniformly over $[0, z_{\max}]$.
///
/// For models whose analytical/dynamical domain terminates at a finite redshift horizon
/// (e.g. Janus $1 + 2 q_0 z \ge 0$), sampling cleanly stops at the boundary instead of failing.
pub fn compute_distance_curve(
    model: &dyn CosmologyModel,
    z_max: f64,
    samples: usize,
) -> Result<Curve2D, ModelError> {
    sample_curve(
        LABEL_DISTANCE_CURVE,
        z_max,
        samples,
        |z| {
            model.comoving_distance_at(z)?.ok_or_else(|| {
                ModelError::numerical_with(
                    "error.diagnostics.missing_distance",
                    vec![("model_id", model.id().to_string())],
                )
            })
        },
        true,
    )
}

/// Samples the lookback-time curve $t_L(z)$ (in Julian Gyr) uniformly over $[0, z_{\max}]$.
///
/// Returns an `error.diagnostics.missing_lookback_time` error for static models without an
/// expansion history (e.g. tired light).
pub fn compute_lookback_curve(
    model: &dyn CosmologyModel,
    z_max: f64,
    samples: usize,
) -> Result<Curve2D, ModelError> {
    sample_curve(
        LABEL_LOOKBACK_CURVE,
        z_max,
        samples,
        |z| {
            let obs = model.observables_at(z)?;
            obs.lookback_time_gyr.ok_or_else(|| {
                ModelError::numerical_with(
                    "error.diagnostics.missing_lookback_time",
                    vec![("model_id", model.id().to_string())],
                )
            })
        },
        false,
    )
}

/// Samples the past-light-cone spacetime trajectory $(d_C(z), t_L(z))$ in (Mpc, Julian Gyr)
/// uniformly in redshift over $[0, z_{\max}]$.
///
/// Clips cleanly at finite-domain horizons and returns `error.diagnostics.missing_lookback_time`
/// for static models lacking an expansion history.
pub fn compute_spacetime_curve(
    model: &dyn CosmologyModel,
    z_max: f64,
    samples: usize,
) -> Result<Curve2D, ModelError> {
    sample_xy_curve(
        LABEL_SPACETIME_CURVE,
        z_max,
        samples,
        |z| {
            let obs = model.observables_at(z)?;
            let d_c = obs.comoving_distance_mpc.ok_or_else(|| {
                ModelError::numerical_with(
                    "error.diagnostics.missing_distance",
                    vec![("model_id", model.id().to_string())],
                )
            })?;
            let t_l = obs.lookback_time_gyr.ok_or_else(|| {
                ModelError::numerical_with(
                    "error.diagnostics.missing_lookback_time",
                    vec![("model_id", model.id().to_string())],
                )
            })?;
            Ok(Point2D { x: d_c, y: t_l })
        },
        true,
    )
}

/// Samples the comoving-distance integrand $1/\sqrt{P(a)} = \frac{1}{a^2 E(1/a - 1)}$
/// uniformly over $[a_{\min}, a_{\max}] \subseteq (0, 1]$.
pub fn compute_integrand_curve(
    model: &dyn CosmologyModel,
    a_min: f64,
    a_max: f64,
    samples: usize,
) -> Result<Curve2D, ModelError> {
    if !a_min.is_finite() || a_min <= 0.0 || a_min > 1.0 {
        return Err(ModelError::OutOfRange {
            name: "a_min".to_string(),
            value: a_min,
        });
    }
    if !a_max.is_finite() || a_max < a_min || a_max > 1.0 {
        return Err(ModelError::OutOfRange {
            name: "a_max".to_string(),
            value: a_max,
        });
    }
    if samples < MIN_CURVE_SAMPLES {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }

    let mut points = Vec::with_capacity(samples);
    let last_idx = samples - 1;
    let span = a_max - a_min;
    for i in 0..samples {
        let a = if i == last_idx {
            a_max
        } else {
            a_min + span * (i as f64 / last_idx as f64)
        };
        let z = 1.0 / a - 1.0;
        let e_z = model.dimensionless_hubble_at(z)?.ok_or_else(|| {
            ModelError::numerical_with(
                "error.diagnostics.missing_expansion",
                vec![("model_id", model.id().to_string())],
            )
        })?;
        let y = 1.0 / (a * a * e_z);
        if !y.is_finite() {
            return Err(ModelError::numerical("error.numerical.non_finite"));
        }
        points.push(Point2D { x: a, y });
    }
    Ok(Curve2D {
        label: LABEL_INTEGRAND_CURVE.to_string(),
        points,
    })
}

/// Samples the cosmic scale-factor history $a(t)$ (with $t$ in Gyr on the horizontal axis
/// and $a \in [0, a_{\max}]$ on the vertical axis) for expanding models exposing $E(z)$ and $t_H$.
pub fn compute_scale_factor_curve(
    model: &dyn CosmologyModel,
    a_max: f64,
    samples: usize,
) -> Result<Curve2D, ModelError> {
    if !a_max.is_finite() || a_max <= 0.0 || a_max > 1.0 {
        return Err(ModelError::OutOfRange {
            name: "a_max".to_string(),
            value: a_max,
        });
    }
    if samples < MIN_CURVE_SAMPLES {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }
    let t_h = model.hubble_time_gyr_opt().ok_or_else(|| {
        ModelError::numerical_with(
            "error.diagnostics.missing_expansion",
            vec![("model_id", model.id().to_string())],
        )
    })?;
    if model.dimensionless_hubble_at(0.0)?.is_none() {
        return Err(ModelError::numerical_with(
            "error.diagnostics.missing_expansion",
            vec![("model_id", model.id().to_string())],
        ));
    }

    let numerics = NumericsConfig::default_preset()?;
    let steps = samples - 1;
    let slice_quad = crate::numerics::QuadratureConfig {
        abs_tol: (numerics.quadrature.abs_tol / steps as f64).max(f64::MIN_POSITIVE),
        rel_tol: numerics.quadrature.rel_tol,
        max_depth: numerics.quadrature.max_depth,
    };

    // Substitute a = u² (da = 2u du) so √a cusps at the Big Bang become C^∞ smooth in u.
    let mut points = Vec::with_capacity(samples);
    let mut acc_gyr = 0.0;
    let mut prev_u = SCALE_FACTOR_U_ZERO;
    points.push(Point2D { x: 0.0, y: 0.0 });

    for i in 1..=steps {
        let a = if i == steps {
            a_max
        } else {
            a_max * (i as f64 / steps as f64)
        };
        let curr_u = a.sqrt();
        let delta = integrate(
            |u| {
                if u <= SCALE_FACTOR_U_ZERO {
                    return Ok(0.0);
                }
                let z = 1.0 / (u * u) - 1.0;
                let e_z = model
                    .dimensionless_hubble_at(z)?
                    .ok_or(ModelError::InvalidDomain)?;
                Ok(2.0 / (u * e_z))
            },
            prev_u,
            curr_u,
            slice_quad,
        )?;
        acc_gyr += t_h * delta;
        points.push(Point2D { x: acc_gyr, y: a });
        prev_u = curr_u;
    }

    Ok(Curve2D {
        label: LABEL_SCALE_FACTOR_CURVE.to_string(),
        points,
    })
}

/// Evaluates the present-day cosmic age $t_0 = \int_0^1 \frac{da}{a H(a)}$ in Julian Gyr
/// for expanding Big Bang models exposing $E(z)$ and $t_H$.
///
/// Returns `Ok(None)` for static models without an expansion rate or bounce/loitering models
/// whose expansion function leaves the real domain before $a \to 0$.
pub fn compute_present_age_gyr(model: &dyn CosmologyModel) -> Result<Option<f64>, ModelError> {
    let Some(t_h) = model.hubble_time_gyr_opt() else {
        return Ok(None);
    };
    if model.dimensionless_hubble_at(0.0)?.is_none() {
        return Ok(None);
    }
    let numerics = NumericsConfig::default_preset()?;
    // Substitute a = u² (da = 2u du) so √a cusps near the Big Bang become smooth.
    match integrate(
        |u| {
            if u <= SCALE_FACTOR_U_ZERO {
                return Ok(0.0);
            }
            let z = 1.0 / (u * u) - 1.0;
            let e_z = model
                .dimensionless_hubble_at(z)?
                .ok_or(ModelError::InvalidDomain)?;
            Ok(2.0 / (u * e_z))
        },
        SCALE_FACTOR_U_ZERO,
        1.0,
        numerics.quadrature,
    ) {
        Ok(integral) if integral.is_finite() && integral >= 0.0 => Ok(Some(t_h * integral)),
        Ok(_) | Err(ModelError::InvalidDomain) => Ok(None),
        Err(err) => Err(err),
    }
}

fn dust_lambda_age_gyr(
    om0: f64,
    ol0: f64,
    t_h: f64,
    quadrature: crate::numerics::QuadratureConfig,
) -> Option<f64> {
    let ok0 = 1.0 - om0 - ol0;
    // Substitute a = u² (da = 2u du) => a da / sqrt(P(a)) = 2 u² du / sqrt(Ω_Λ u⁶ + Ω_k u² + Ω_m).
    let integral = integrate(
        |u| {
            let u2 = u * u;
            let q = ol0 * u2 * u2 * u2 + ok0 * u2 + om0;
            if !q.is_finite() || q <= 0.0 {
                return Err(ModelError::InvalidDomain);
            }
            Ok((2.0 * u2) / q.sqrt())
        },
        0.0,
        1.0,
        quadrature,
    )
    .ok()?;
    Some(t_h * integral)
}

/// Samples an iso-age contour $t_0(\Omega_m, \Omega_\Lambda) = t_{\mathrm{target}}$ (in Gyr)
/// for dust+$\Lambda$ ($\Omega_r = 0$) universes at fixed `h0` (in $\mathrm{km\,s^{-1}\,Mpc^{-1}}$).
pub fn compute_iso_age_curve(
    om_max: f64,
    target_age_gyr: f64,
    h0: f64,
    samples: usize,
) -> Result<Curve2D, ModelError> {
    if !om_max.is_finite() || om_max < 0.0 {
        return Err(ModelError::OutOfRange {
            name: "om_max".to_string(),
            value: om_max,
        });
    }
    if !target_age_gyr.is_finite() || target_age_gyr <= 0.0 {
        return Err(ModelError::OutOfRange {
            name: "target_age_gyr".to_string(),
            value: target_age_gyr,
        });
    }
    if !h0.is_finite() || h0 <= 0.0 {
        return Err(ModelError::OutOfRange {
            name: "H0".to_string(),
            value: h0,
        });
    }
    if samples < MIN_CURVE_SAMPLES {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }

    let constants = PhysicalConstants::default_preset()?;
    let numerics = NumericsConfig::default_preset()?;
    let t_h = (constants.megaparsec_in_km / h0) / constants.julian_gyr_in_seconds();
    let last_idx = samples - 1;
    let mut points = Vec::new();

    for i in 0..samples {
        let om = if i == last_idx {
            om_max
        } else {
            om_max * (i as f64 / last_idx as f64)
        };
        let mut lo = ISO_AGE_MIN_OL;
        let mut hi = super::omega_lambda_bounce(om) - ISO_AGE_BOUNCE_MARGIN;
        if hi <= lo {
            continue;
        }
        let Some(age_lo) = dust_lambda_age_gyr(om, lo, t_h, numerics.quadrature) else {
            continue;
        };
        let Some(age_hi) = dust_lambda_age_gyr(om, hi, t_h, numerics.quadrature) else {
            continue;
        };
        if target_age_gyr < age_lo || target_age_gyr > age_hi {
            continue;
        }
        for _ in 0..ISO_AGE_BISECTION_STEPS {
            let mid = 0.5 * (lo + hi);
            match dust_lambda_age_gyr(om, mid, t_h, numerics.quadrature) {
                Some(age_mid) if age_mid < target_age_gyr => lo = mid,
                Some(_) => hi = mid,
                None => lo = mid,
            }
        }
        points.push(Point2D {
            x: om,
            y: 0.5 * (lo + hi),
        });
    }

    Ok(Curve2D {
        label: LABEL_PLANE_ISO_AGE.to_string(),
        points,
    })
}

fn dust_lambda_conformal_integral(
    om0: f64,
    ol0: f64,
    u_min: f64,
    u_max: f64,
    quadrature: crate::numerics::QuadratureConfig,
) -> Option<f64> {
    let ok0 = 1.0 - om0 - ol0;
    integrate(
        |u| {
            let u2 = u * u;
            let q = ol0 * u2 * u2 * u2 + ok0 * u2 + om0;
            if !q.is_finite() || q <= 0.0 {
                return Err(ModelError::InvalidDomain);
            }
            Ok(2.0 / q.sqrt())
        },
        u_min,
        u_max,
        quadrature,
    )
    .ok()
}

fn dust_lambda_causal_cells(
    om0: f64,
    ol0: f64,
    z_dec: f64,
    flat_eps: f64,
    quadrature: crate::numerics::QuadratureConfig,
) -> Option<f64> {
    if om0 <= 0.0 {
        return None;
    }
    let u_dec = (1.0 + z_dec).sqrt().recip();
    let chi_c = dust_lambda_conformal_integral(om0, ol0, 0.0, u_dec, quadrature)?;
    let chi_r = dust_lambda_conformal_integral(om0, ol0, u_dec, 1.0, quadrature)?;
    if chi_c <= 0.0 || chi_r <= 0.0 {
        return None;
    }

    let ok0 = 1.0 - om0 - ol0;
    let sin_ratio = if ok0.abs() <= flat_eps {
        chi_c / chi_r
    } else if ok0 < 0.0 {
        let sk = (-ok0).sqrt();
        let arg_c = sk * chi_c;
        let arg_r = sk * chi_r;
        if arg_c >= std::f64::consts::PI {
            return Some(1.0);
        }
        let sin_c = arg_c.sin();
        let sin_r = arg_r.sin();
        if sin_r <= 0.0 {
            return Some(1.0);
        }
        sin_c / sin_r
    } else {
        let sk = ok0.sqrt();
        (sk * chi_c).sinh() / (sk * chi_r).sinh()
    };

    if sin_ratio >= 1.0 {
        return Some(1.0);
    }
    let theta_h = sin_ratio.max(0.0).asin();
    let half_sin = (0.5 * theta_h).sin();
    if half_sin <= 0.0 {
        return None;
    }
    let cells = 1.0 / (half_sin * half_sin);
    cells.is_finite().then_some(cells.max(1.0))
}

/// Computes the causal-horizon patch count $N_{\mathrm{cell}}(\Omega_m, \Omega_\Lambda, z_{\mathrm{dec}})$
/// at decoupling redshift `z_dec` for a dust+$\Lambda$ ($\Omega_r = 0$) universe.
///
/// Uses the spherical-cap horizon formula $N_{\mathrm{cell}} = 1 / \sin^2(\theta_h / 2)$ where
/// $\sin\theta_h = S_k(\chi_c) / S_k(\chi_r)$ relates the particle horizon $\chi_c$ up to $z_{\mathrm{dec}}$
/// to the comoving distance $\chi_r$ from $z_{\mathrm{dec}}$ to $z = 0$ (capped at $1$ when the horizon spans
/// the full sky).
pub fn compute_causal_cells(om0: f64, ol0: f64, z_dec: f64) -> Result<f64, ModelError> {
    if !om0.is_finite() || om0 <= 0.0 {
        return Err(ModelError::OutOfRange {
            name: "Om0".to_string(),
            value: om0,
        });
    }
    if !ol0.is_finite() {
        return Err(ModelError::OutOfRange {
            name: "Ode0".to_string(),
            value: ol0,
        });
    }
    if !z_dec.is_finite() || z_dec <= 0.0 {
        return Err(ModelError::OutOfRange {
            name: "z_dec".to_string(),
            value: z_dec,
        });
    }
    let numerics = NumericsConfig::default_preset()?;
    dust_lambda_causal_cells(
        om0,
        ol0,
        z_dec,
        numerics.flat_curvature_epsilon,
        numerics.quadrature,
    )
    .ok_or(ModelError::InvalidDomain)
}

/// Samples an iso-causal-cells contour $N_{\mathrm{cell}}(\Omega_m, \Omega_\Lambda, z_{\mathrm{dec}}) = N_{\mathrm{target}}$
/// over $[0, \Omega_{m,\max}]$ on the $(\Omega_m, \Omega_\Lambda)$ plane.
pub fn compute_iso_causal_cells_curve(
    om_max: f64,
    target_cells: f64,
    z_dec: f64,
    samples: usize,
) -> Result<Curve2D, ModelError> {
    if !om_max.is_finite() || om_max < 0.0 {
        return Err(ModelError::OutOfRange {
            name: "om_max".to_string(),
            value: om_max,
        });
    }
    if !target_cells.is_finite() || target_cells < 1.0 {
        return Err(ModelError::OutOfRange {
            name: "target_cells".to_string(),
            value: target_cells,
        });
    }
    if !z_dec.is_finite() || z_dec <= 0.0 {
        return Err(ModelError::OutOfRange {
            name: "z_dec".to_string(),
            value: z_dec,
        });
    }
    if samples < MIN_CURVE_SAMPLES {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }

    let numerics = NumericsConfig::default_preset()?;
    let last_idx = samples - 1;
    let mut points = Vec::new();

    for i in 0..samples {
        let om = if i == last_idx {
            om_max.max(CAUSAL_MIN_OM)
        } else {
            (om_max * (i as f64 / last_idx as f64)).max(CAUSAL_MIN_OM)
        };
        let ol_min = ISO_AGE_MIN_OL;
        let ol_max = super::omega_lambda_bounce(om) - ISO_AGE_BOUNCE_MARGIN;
        if ol_max <= ol_min {
            continue;
        }
        let mut prev_ol = ol_min;
        let mut prev_val = dust_lambda_causal_cells(
            om,
            prev_ol,
            z_dec,
            numerics.flat_curvature_epsilon,
            numerics.quadrature,
        );
        for s in 1..=CAUSAL_SCAN_STEPS {
            let curr_ol = ol_min + (ol_max - ol_min) * (s as f64 / CAUSAL_SCAN_STEPS as f64);
            let curr_val = dust_lambda_causal_cells(
                om,
                curr_ol,
                z_dec,
                numerics.flat_curvature_epsilon,
                numerics.quadrature,
            );
            if let (Some(va), Some(vb)) = (prev_val, curr_val) {
                let da = va - target_cells;
                let db = vb - target_cells;
                if da == 0.0 || db == 0.0 || (da < 0.0) != (db < 0.0) {
                    let mut lo = prev_ol;
                    let mut hi = curr_ol;
                    let lo_less = da < 0.0;
                    for _ in 0..CAUSAL_BISECTION_STEPS {
                        let mid = 0.5 * (lo + hi);
                        match dust_lambda_causal_cells(
                            om,
                            mid,
                            z_dec,
                            numerics.flat_curvature_epsilon,
                            numerics.quadrature,
                        ) {
                            Some(vm) if (vm < target_cells) == lo_less => lo = mid,
                            Some(_) => hi = mid,
                            None => hi = mid,
                        }
                    }
                    points.push(Point2D {
                        x: om,
                        y: 0.5 * (lo + hi),
                    });
                    break;
                }
            }
            prev_ol = curr_ol;
            prev_val = curr_val;
        }
    }

    Ok(Curve2D {
        label: LABEL_PLANE_ISO_CAUSAL.to_string(),
        points,
    })
}

/// Incremental accumulator for symmetric relative distance discrepancies.
#[derive(Default)]
struct DistanceDiffAccumulator {
    compared_count: usize,
    sum_rel_diff: f64,
    max_rel_diff: f64,
}

impl DistanceDiffAccumulator {
    fn push(&mut self, d_a: f64, d_b: f64) {
        if !d_a.is_finite() || !d_b.is_finite() {
            return;
        }
        let denom = d_a.abs().max(d_b.abs());
        if denom == 0.0 {
            return;
        }
        let rel_diff = (d_a - d_b).abs() / denom;
        self.sum_rel_diff += rel_diff;
        self.max_rel_diff = self.max_rel_diff.max(rel_diff);
        self.compared_count += 1;
    }

    fn finish(self, model_a_id: &str, model_b_id: &str, object_count: usize) -> ComparisonReport {
        let (mean_relative_distance_diff, max_relative_distance_diff) = if self.compared_count == 0
        {
            (None, None)
        } else {
            (
                Some(self.sum_rel_diff / self.compared_count as f64),
                Some(self.max_rel_diff),
            )
        };
        ComparisonReport {
            model_a_id: model_a_id.to_string(),
            model_b_id: model_b_id.to_string(),
            object_count,
            mean_relative_distance_diff,
            max_relative_distance_diff,
        }
    }
}

/// Aggregates a [`ComparisonReport`] from an iterator of precomputed `(d_A, d_B)` pairs.
pub fn summarize_distance_comparison<I>(
    model_a_id: &str,
    model_b_id: &str,
    object_count: usize,
    pairs: I,
) -> ComparisonReport
where
    I: IntoIterator<Item = (f64, f64)>,
{
    let mut acc = DistanceDiffAccumulator::default();
    for (d_a, d_b) in pairs {
        acc.push(d_a, d_b);
    }
    acc.finish(model_a_id, model_b_id, object_count)
}

/// Quantitatively compares two models A and B on the same observed catalog using the
/// symmetric relative distance discrepancy $\delta_i = |d_A - d_B| / \max(|d_A|, |d_B|)$.
pub fn compare_models_ab(
    catalog: &Catalog,
    model_a: &dyn CosmologyModel,
    model_b: &dyn CosmologyModel,
) -> Result<ComparisonReport, ModelError> {
    let mut acc = DistanceDiffAccumulator::default();

    for obj in &catalog.objects {
        let d_a = model_a.comoving_distance_at(obj.redshift)?.ok_or_else(|| {
            ModelError::numerical_with(
                "error.diagnostics.missing_distance",
                vec![("model_id", model_a.id().to_string())],
            )
        })?;
        let d_b = model_b.comoving_distance_at(obj.redshift)?.ok_or_else(|| {
            ModelError::numerical_with(
                "error.diagnostics.missing_distance",
                vec![("model_id", model_b.id().to_string())],
            )
        })?;
        acc.push(d_a, d_b);
    }

    Ok(acc.finish(model_a.id(), model_b.id(), catalog.objects.len()))
}
