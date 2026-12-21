//! Cosmological diagnostic curves, parameter planes, and A/B comparison metrics.
//!
//! All curve labels and error identifiers use stable English i18n keys resolved by the
//! presentation layer (`v3/config/i18n/`).

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::config::{NumericsConfig, PhysicalConstants};
use crate::geometry::Point2D;
use crate::model::{CosmologyModel, ModelError};
use crate::numerics::integrate;

/// Minimum number of samples required to construct a diagnostic curve over $[0, z_{\max}]$.
const MIN_CURVE_SAMPLES: usize = 2;
/// Minimum and maximum bin counts supported for redshift distribution histograms $N(z)$.
const MIN_HISTOGRAM_BINS: usize = 2;
const MAX_HISTOGRAM_BINS: usize = 200;
/// Half-width used when all selected objects share an identical redshift.
const DEGENERATE_Z_HALF_SPAN: f64 = 0.05;

/// i18n key identifying a radial comoving distance curve $d(z)$.
const LABEL_DISTANCE_CURVE: &str = "diagnostic.curve.distance";
/// i18n key identifying a lookback-time curve $t_L(z)$.
const LABEL_LOOKBACK_CURVE: &str = "diagnostic.curve.lookback_time";
/// i18n key identifying the expansion integrand $1/\sqrt{P(a)} = 1 / (a^2 E(1/a - 1))$.
const LABEL_INTEGRAND_CURVE: &str = "diagnostic.curve.integrand";
/// i18n key identifying the cosmic scale-factor trajectory $a(t)$.
const LABEL_SCALE_FACTOR_CURVE: &str = "diagnostic.curve.scale_factor";
/// i18n keys for the $(\Omega_m, \Omega_\Lambda)$ parameter-plane boundary curves.
const LABEL_PLANE_FLATNESS: &str = "diagnostic.plane.flatness";
const LABEL_PLANE_COASTING: &str = "diagnostic.plane.coasting";
const LABEL_PLANE_BOUNCE: &str = "diagnostic.plane.bounce";
const LABEL_PLANE_RECOLLAPSE: &str = "diagnostic.plane.recollapse";
const LABEL_PLANE_ISO_AGE: &str = "diagnostic.plane.iso_age";

/// Small positive $u = \sqrt{a}$ guard when evaluating $E(1/u^2 - 1)$ at $u = 0$.
const SCALE_FACTOR_U_ZERO: f64 = 0.0;
/// Minimum $\Omega_\Lambda$ probed when bracketing iso-age curves on the $(\Omega_m, \Omega_\Lambda)$ plane.
const ISO_AGE_MIN_OL: f64 = -1.5;
/// Margin below the bounce singularity $\Omega_\Lambda^{\mathrm{bounce}}(\Omega_m)$ where age diverges.
const ISO_AGE_BOUNCE_MARGIN: f64 = 1e-4;
/// Number of bisection steps when solving $t_0(\Omega_m, \Omega_\Lambda) = t_{\mathrm{target}}$.
const ISO_AGE_BISECTION_STEPS: usize = 36;

/// Exact critical matter density separating hyperbolic (`cosh`) and trigonometric (`cos`)
/// branches of the dust+$\Lambda$ no-Big-Bang boundary cubic.
const BOUNCE_CRITICAL_OM0: f64 = 0.5;
/// Recollapse boundary exists for positive $\Omega_\Lambda$ only above $\Omega_m = 1$.
const RECOLLAPSE_THRESHOLD_OM0: f64 = 1.0;
/// Deceleration-parameter coasting slope: $q_0 = \frac{1}{2}\Omega_m - \Omega_\Lambda = 0$.
const COASTING_SLOPE: f64 = 0.5;
/// Angle offset $4\pi/3$ selecting the lower real root of the depressed cubic for recollapse.
const RECOLLAPSE_PHASE_OFFSET_RAD: f64 = 4.0 * std::f64::consts::PI / 3.0;
/// Factor $1/3$ for trisection of the cubic angle.
const ONE_THIRD: f64 = 1.0 / 3.0;
/// Coefficient $4$ in Carroll-Press-Turner (1992) closed-form boundary expressions.
const CUBIC_BOUNDARY_FACTOR: f64 = 4.0;

/// Sampled 2D diagnostic curve (e.g. $d(z)$, $t_L(z)$, $a(t)$, $1/\sqrt{P(a)}$).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Curve2D {
    /// Stable i18n key identifying the curve.
    pub label: String,
    /// Ordered curve samples in plot coordinates.
    pub points: Vec<Point2D>,
}

/// Quantitative A/B comparison summary between two models evaluated on the same catalog.
///
/// For each object $i$ where $\max(|d_{A,i}|, |d_{B,i}|) > 0$, the symmetric relative
/// distance discrepancy is defined as:
///
/// $$\delta_i = \frac{|d_{A,i} - d_{B,i}|}{\max(|d_{A,i}|, |d_{B,i}|)} \in [0, 1]$$
///
/// Objects with $d_{A,i} = d_{B,i} = 0$ (e.g. $z = 0$) are excluded from the ratio statistics
/// to avoid division by zero.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComparisonReport {
    /// Identifier of model A.
    pub model_a_id: String,
    /// Identifier of model B.
    pub model_b_id: String,
    /// Total number of catalog objects inspected.
    pub object_count: usize,
    /// Mean symmetric relative distance discrepancy $\langle \delta_i \rangle$ (dimensionless).
    pub mean_relative_distance_diff: Option<f64>,
    /// Maximum symmetric relative distance discrepancy $\max_i \delta_i$ (dimensionless).
    pub max_relative_distance_diff: Option<f64>,
}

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

/// Uniformly samples a scalar observable over $[0, z_{\max}]$ into a [`Curve2D`].
fn sample_curve<F>(
    label: &str,
    z_max: f64,
    samples: usize,
    mut eval: F,
) -> Result<Curve2D, ModelError>
where
    F: FnMut(f64) -> Result<f64, ModelError>,
{
    validate_curve_args(z_max, samples)?;
    let mut points = Vec::with_capacity(samples);
    let last_idx = samples - 1;
    for i in 0..samples {
        let z = if i == last_idx {
            z_max
        } else {
            z_max * (i as f64 / last_idx as f64)
        };
        let y = eval(z)?;
        points.push(Point2D { x: z, y });
    }
    Ok(Curve2D {
        label: label.to_string(),
        points,
    })
}

/// Samples the comoving distance curve $d(z)$ (in Mpc) uniformly over $[0, z_{\max}]$.
pub fn compute_distance_curve(
    model: &dyn CosmologyModel,
    z_max: f64,
    samples: usize,
) -> Result<Curve2D, ModelError> {
    sample_curve(LABEL_DISTANCE_CURVE, z_max, samples, |z| {
        model.comoving_distance_at(z)?.ok_or_else(|| {
            ModelError::numerical_with(
                "error.diagnostics.missing_distance",
                vec![("model_id", model.id().to_string())],
            )
        })
    })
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
    sample_curve(LABEL_LOOKBACK_CURVE, z_max, samples, |z| {
        let obs = model.observables_at(z)?;
        obs.lookback_time_gyr.ok_or_else(|| {
            ModelError::numerical_with(
                "error.diagnostics.missing_lookback_time",
                vec![("model_id", model.id().to_string())],
            )
        })
    })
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
        let mut hi = omega_lambda_bounce(om) - ISO_AGE_BOUNCE_MARGIN;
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

/// Incremental accumulator for symmetric relative distance discrepancies.
#[derive(Default)]
struct DistanceDiffAccumulator {
    compared_count: usize,
    sum_rel_diff: f64,
    max_rel_diff: f64,
}

impl DistanceDiffAccumulator {
    fn push(&mut self, d_a: f64, d_b: f64) {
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

/// Collection of classic boundary curves on the dust+$\Lambda$ ($\Omega_r = 0$)
/// $(\Omega_m, \Omega_\Lambda)$ parameter plane.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OmegaPlaneCurves {
    /// Flatness line $\Omega_\Lambda = 1 - \Omega_m$ ($\Omega_k = 0$).
    pub flatness: Curve2D,
    /// Zero-acceleration line at $z = 0$: $\Omega_\Lambda = \Omega_m / 2$ ($q_0 = 0$).
    pub coasting: Curve2D,
    /// No-Big-Bang / bounce boundary (Carroll, Press & Turner 1992).
    pub bounce: Curve2D,
    /// Recollapse (Big Crunch) boundary for $\Omega_\Lambda \ge 0$.
    pub recollapse: Curve2D,
}

/// Evaluates the exact no-Big-Bang / bounce boundary $\Omega_\Lambda^{\mathrm{bounce}}(\Omega_m)$
/// for a dust+$\Lambda$ universe ($\Omega_r = 0$).
///
/// The Friedmann polynomial $f(a) = \Omega_\Lambda a^3 + (1 - \Omega_m - \Omega_\Lambda) a + \Omega_m$
/// admits a positive double root at $a_* = (\Omega_m / (2\Omega_\Lambda))^{1/3}$ when
/// $\Omega_\Lambda + \Omega_m - 1 = 3 \Omega_\Lambda^{1/3} (\Omega_m / 2)^{2/3}$.
/// Solving this depressed cubic in $u = \Omega_\Lambda^{1/3}$ yields:
///
/// - $\Omega_m = 0$: $\Omega_\Lambda = 1$
/// - $0 < \Omega_m \le \tfrac{1}{2}$:
///   $$\Omega_\Lambda = 4\Omega_m \cosh^3\!\left(\frac{1}{3}\operatorname{acosh}\!\left(\frac{1 - \Omega_m}{\Omega_m}\right)\right)$$
/// - $\Omega_m > \tfrac{1}{2}$:
///   $$\Omega_\Lambda = 4\Omega_m \cos^3\!\left(\frac{1}{3}\arccos\!\left(\frac{1 - \Omega_m}{\Omega_m}\right)\right)$$
///
/// # References
/// - Carroll, S. M., Press, W. H., & Turner, E. L. (1992), *ARA&A* 30, 499–542.
/// - Triay, R., Spinelli, L., & Lafaye, R. (1995), `CPT-94/P.3138`.
pub fn omega_lambda_bounce(om0: f64) -> f64 {
    if om0 <= 0.0 {
        return 1.0;
    }
    let ratio = (1.0 - om0) / om0;
    if om0 <= BOUNCE_CRITICAL_OM0 {
        let theta = ONE_THIRD * ratio.max(1.0).acosh();
        CUBIC_BOUNDARY_FACTOR * om0 * theta.cosh().powi(3)
    } else {
        let theta = ONE_THIRD * ratio.clamp(-1.0, 1.0).acos();
        CUBIC_BOUNDARY_FACTOR * om0 * theta.cos().powi(3)
    }
}

/// Evaluates the recollapse (Big Crunch) boundary $\Omega_\Lambda^{\mathrm{recollapse}}(\Omega_m)$
/// for a dust+$\Lambda$ universe ($\Omega_r = 0$):
///
/// - $\Omega_m \le 1$: $\Omega_\Lambda = 0$
/// - $\Omega_m > 1$:
///   $$\Omega_\Lambda = 4\Omega_m \cos^3\!\left(\frac{1}{3}\arccos\!\left(\frac{1 - \Omega_m}{\Omega_m}\right) + \frac{4\pi}{3}\right)$$
pub fn omega_lambda_recollapse(om0: f64) -> f64 {
    if om0 <= RECOLLAPSE_THRESHOLD_OM0 {
        return 0.0;
    }
    let ratio = ((1.0 - om0) / om0).clamp(-1.0, 1.0);
    let theta = ONE_THIRD * ratio.acos() + RECOLLAPSE_PHASE_OFFSET_RAD;
    CUBIC_BOUNDARY_FACTOR * om0 * theta.cos().powi(3)
}

/// Samples all four classic boundary curves on the $(\Omega_m, \Omega_\Lambda)$ plane over
/// $[0, \Omega_{m,\max}]$ with `samples >= 2`.
pub fn compute_omega_plane_curves(
    om_max: f64,
    samples: usize,
) -> Result<OmegaPlaneCurves, ModelError> {
    if !om_max.is_finite() || om_max < 0.0 {
        return Err(ModelError::OutOfRange {
            name: "om_max".to_string(),
            value: om_max,
        });
    }
    if samples < MIN_CURVE_SAMPLES {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }

    let mut flatness = Vec::with_capacity(samples);
    let mut coasting = Vec::with_capacity(samples);
    let mut bounce = Vec::with_capacity(samples);
    let mut recollapse = Vec::with_capacity(samples);
    let last_idx = samples - 1;

    for i in 0..samples {
        let om = if i == last_idx {
            om_max
        } else {
            om_max * (i as f64 / last_idx as f64)
        };
        flatness.push(Point2D { x: om, y: 1.0 - om });
        coasting.push(Point2D {
            x: om,
            y: COASTING_SLOPE * om,
        });
        bounce.push(Point2D {
            x: om,
            y: omega_lambda_bounce(om),
        });
        recollapse.push(Point2D {
            x: om,
            y: omega_lambda_recollapse(om),
        });
    }

    Ok(OmegaPlaneCurves {
        flatness: Curve2D {
            label: LABEL_PLANE_FLATNESS.to_string(),
            points: flatness,
        },
        coasting: Curve2D {
            label: LABEL_PLANE_COASTING.to_string(),
            points: coasting,
        },
        bounce: Curve2D {
            label: LABEL_PLANE_BOUNCE.to_string(),
            points: bounce,
        },
        recollapse: Curve2D {
            label: LABEL_PLANE_RECOLLAPSE.to_string(),
            points: recollapse,
        },
    })
}

/// Single redshift bin comparing observed counts against normalized isotropic predictions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RedshiftHistogramBin {
    /// Inclusive lower redshift edge of the bin.
    pub z_low: f64,
    /// Upper redshift edge of the bin (inclusive on the final bin).
    pub z_high: f64,
    /// Observed number of catalog objects falling in this bin.
    pub observed_count: usize,
    /// Expected count under model A assuming uniform comoving density $\propto \Delta V_C(z)$.
    pub expected_a: Option<f64>,
    /// Optional expected count under model B assuming uniform comoving density $\propto \Delta V_C(z)$.
    pub expected_b: Option<f64>,
}

/// Redshift distribution histogram $N(z)$ with homogeneous isotropic baselines.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RedshiftHistogram {
    /// Minimum redshift covered by the histogram.
    pub z_min: f64,
    /// Maximum redshift covered by the histogram.
    pub z_max: f64,
    /// Total number of finite objects included across all bins.
    pub total_count: usize,
    /// Ordered bins from `z_min` to `z_max`.
    pub bins: Vec<RedshiftHistogramBin>,
}

fn expected_counts_for_model(
    model: &dyn CosmologyModel,
    edges: &[f64],
    total_count: usize,
) -> Result<Option<Vec<f64>>, ModelError> {
    let mut volumes = Vec::with_capacity(edges.len());
    for &z in edges {
        let Some(vc) = model.comoving_volume_at(z)? else {
            return Ok(None);
        };
        if !vc.is_finite() {
            return Ok(None);
        }
        volumes.push(vc);
    }
    let total_vol = volumes[volumes.len() - 1] - volumes[0];
    if !total_vol.is_finite() || total_vol <= 0.0 {
        return Ok(None);
    }
    let n = total_count as f64;
    let bin_count = edges.len() - 1;
    let mut expected = Vec::with_capacity(bin_count);
    for i in 0..bin_count {
        let dv = (volumes[i + 1] - volumes[i]).max(0.0);
        expected.push(n * (dv / total_vol));
    }
    Ok(Some(expected))
}

/// Computes the binned redshift histogram $N(z)$ and normalized isotropic predictions
/// $\propto V_C(z_{i+1}) - V_C(z_i)$ for `model_a` and optional `model_b`.
pub fn compute_redshift_histogram(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    redshifts: &[f64],
    bins: usize,
) -> Result<RedshiftHistogram, ModelError> {
    if !(MIN_HISTOGRAM_BINS..=MAX_HISTOGRAM_BINS).contains(&bins) {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }

    let valid_z: Vec<f64> = redshifts
        .iter()
        .copied()
        .filter(|z| z.is_finite() && *z >= 0.0)
        .collect();
    if valid_z.is_empty() {
        return Ok(RedshiftHistogram::default());
    }

    let raw_min = valid_z.iter().copied().fold(f64::INFINITY, f64::min);
    let raw_max = valid_z.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (z_min, z_max) = if (raw_max - raw_min) < 1e-9 {
        let lo = (raw_min - DEGENERATE_Z_HALF_SPAN).max(0.0);
        (lo, lo + 2.0 * DEGENERATE_Z_HALF_SPAN)
    } else {
        (raw_min, raw_max)
    };

    let span = z_max - z_min;
    let mut edges = Vec::with_capacity(bins + 1);
    for i in 0..=bins {
        let edge = if i == bins {
            z_max
        } else {
            z_min + span * (i as f64 / bins as f64)
        };
        edges.push(edge);
    }

    let mut counts = vec![0usize; bins];
    for &z in &valid_z {
        let raw_idx = (((z - z_min) / span) * (bins as f64)).floor() as isize;
        let idx = raw_idx.clamp(0, (bins - 1) as isize) as usize;
        counts[idx] += 1;
    }

    let total_count = valid_z.len();
    let exp_a = expected_counts_for_model(model_a, &edges, total_count)?;
    let exp_b = match model_b {
        Some(m) => expected_counts_for_model(m, &edges, total_count)?,
        None => None,
    };

    let mut out_bins = Vec::with_capacity(bins);
    for i in 0..bins {
        out_bins.push(RedshiftHistogramBin {
            z_low: edges[i],
            z_high: edges[i + 1],
            observed_count: counts[i],
            expected_a: exp_a.as_ref().map(|v| v[i]),
            expected_b: exp_b.as_ref().map(|v| v[i]),
        });
    }

    Ok(RedshiftHistogram {
        z_min,
        z_max,
        total_count,
        bins: out_bins,
    })
}
