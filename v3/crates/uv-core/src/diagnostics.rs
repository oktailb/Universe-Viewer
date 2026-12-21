//! Cosmological diagnostic curves, parameter planes, and A/B comparison metrics.
//!
//! All curve labels and error identifiers use stable English i18n keys resolved by the
//! presentation layer (`v3/config/i18n/`).

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::geometry::Point2D;
use crate::model::{CosmologyModel, ModelError};

/// Minimum number of samples required to construct a diagnostic curve over $[0, z_{\max}]$.
const MIN_CURVE_SAMPLES: usize = 2;

/// i18n key identifying a radial comoving distance curve $d(z)$.
const LABEL_DISTANCE_CURVE: &str = "diagnostic.curve.distance";
/// i18n key identifying a lookback-time curve $t_L(z)$.
const LABEL_LOOKBACK_CURVE: &str = "diagnostic.curve.lookback_time";
/// i18n keys for the $(\Omega_m, \Omega_\Lambda)$ parameter-plane boundary curves.
const LABEL_PLANE_FLATNESS: &str = "diagnostic.plane.flatness";
const LABEL_PLANE_COASTING: &str = "diagnostic.plane.coasting";
const LABEL_PLANE_BOUNCE: &str = "diagnostic.plane.bounce";
const LABEL_PLANE_RECOLLAPSE: &str = "diagnostic.plane.recollapse";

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
