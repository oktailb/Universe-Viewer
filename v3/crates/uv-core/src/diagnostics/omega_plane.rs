//! Analytical Carroll–Press–Turner (1992) boundary curves on the $(\Omega_m, \Omega_\Lambda)$ plane.

use serde::{Deserialize, Serialize};

use crate::geometry::Point2D;
use crate::model::ModelError;

use super::{Curve2D, MIN_CURVE_SAMPLES};

const LABEL_PLANE_FLATNESS: &str = "diagnostic.plane.flatness";
const LABEL_PLANE_COASTING: &str = "diagnostic.plane.coasting";
const LABEL_PLANE_BOUNCE: &str = "diagnostic.plane.bounce";
const LABEL_PLANE_RECOLLAPSE: &str = "diagnostic.plane.recollapse";

const BOUNCE_CRITICAL_OM0: f64 = 0.5;
const RECOLLAPSE_THRESHOLD_OM0: f64 = 1.0;
const COASTING_SLOPE: f64 = 0.5;
const RECOLLAPSE_PHASE_OFFSET_RAD: f64 = 4.0 * std::f64::consts::PI / 3.0;
const ONE_THIRD: f64 = 1.0 / 3.0;
const CUBIC_BOUNDARY_FACTOR: f64 = 4.0;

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
