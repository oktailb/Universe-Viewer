//! Cosmological diagnostic curves, parameter planes, and A/B comparison metrics.
//!
//! All curve labels and error identifiers use stable English i18n keys resolved by the
//! presentation layer (`v3/config/i18n/`).

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, CatalogObject};
use crate::config::{NumericsConfig, PhysicalConstants};
use crate::geometry::{
    CompactTopologyConfig, MetricSignature, ObserverFrame, Point2D, ProjectionBasis,
    UnitQuaternion, Vec4, binary_icosahedral_group, geodesic_distance_4d,
};
use crate::model::{CosmologyModel, ModelError};
use crate::numerics::{
    DistanceTable, IsotropicConeConfig, SeededRng, generate_isotropic_catalog_with_config,
    integrate, sample_cone_direction,
};

/// Minimum number of samples required to construct a diagnostic curve over $[0, z_{\max}]$.
const MIN_CURVE_SAMPLES: usize = 2;
/// Minimum and maximum bin counts supported for redshift distribution histograms $N(z)$.
const MIN_HISTOGRAM_BINS: usize = 2;
const MAX_HISTOGRAM_BINS: usize = 200;
/// Half-width used when all selected objects share an identical redshift.
const DEGENERATE_Z_HALF_SPAN: f64 = 0.05;
/// Bounds and sampling caps for two-point correlation function $\xi(r)$ pair counts ($O(N^2)$).
const MIN_CORR_BINS: usize = 2;
const MAX_CORR_BINS: usize = 80;
const MIN_CORR2D_BINS: usize = 2;
const MAX_CORR2D_BINS: usize = 32;
const MAX_CORR_DATA_SAMPLES: usize = 1000;
const MAX_CORR_TOPO_DATA_SAMPLES: usize = 600;
const MIN_CORR_RANDOM_SAMPLES: usize = 200;
const MAX_CORR_RANDOM_SAMPLES: usize = 1200;
const MAX_CORR_TOPO_RANDOM_SAMPLES: usize = 800;
const CORR_RANDOM_MULTIPLIER: usize = 2;
const JACKKNIFE_SECTORS: usize = 8;
const RADIAL_PRUNE_EPS_MPC: f64 = 1e-6;
const AUTO_RMAX_PROBE_POINTS: usize = 48;
const AUTO_RMAX_FRACTION: f64 = 0.75;
const MIN_AUTO_RMAX_MPC: f64 = 10.0;
const BOUNDING_CONE_MIN_HALF_ANGLE_RAD: f64 = 1e-4;
const BOUNDING_CENTROID_EPS: f64 = 1e-6;
const FULL_SKY_HALF_ANGLE_EPS: f64 = 1e-3;
const DEFAULT_RANDOM_SEED: u64 = 42;

/// i18n key identifying a radial comoving distance curve $d(z)$.
const LABEL_DISTANCE_CURVE: &str = "diagnostic.curve.distance";
/// i18n key identifying a lookback-time curve $t_L(z)$.
const LABEL_LOOKBACK_CURVE: &str = "diagnostic.curve.lookback_time";
/// i18n key identifying the expansion integrand $1/\sqrt{P(a)} = 1 / (a^2 E(1/a - 1))$.
const LABEL_INTEGRAND_CURVE: &str = "diagnostic.curve.integrand";
/// i18n key identifying the cosmic scale-factor trajectory $a(t)$.
const LABEL_SCALE_FACTOR_CURVE: &str = "diagnostic.curve.scale_factor";
/// i18n key identifying the past-light-cone spacetime curve $(d_C(z), t_L(z))$.
const LABEL_SPACETIME_CURVE: &str = "diagnostic.curve.spacetime";
/// i18n key identifying the A/B differential comoving-volume distortion $(dV_B/dz) / (dV_A/dz)$.
const LABEL_VOLUME_DISTORTION_CURVE: &str = "diagnostic.curve.volume_distortion";
/// i18n keys for the $(\Omega_m, \Omega_\Lambda)$ parameter-plane boundary curves.
const LABEL_PLANE_FLATNESS: &str = "diagnostic.plane.flatness";
const LABEL_PLANE_COASTING: &str = "diagnostic.plane.coasting";
const LABEL_PLANE_BOUNCE: &str = "diagnostic.plane.bounce";
const LABEL_PLANE_RECOLLAPSE: &str = "diagnostic.plane.recollapse";
const LABEL_PLANE_ISO_AGE: &str = "diagnostic.plane.iso_age";
const LABEL_PLANE_ISO_CAUSAL: &str = "diagnostic.plane.iso_causal_cells";

/// Small positive $u = \sqrt{a}$ guard when evaluating $E(1/u^2 - 1)$ at $u = 0$.
const SCALE_FACTOR_U_ZERO: f64 = 0.0;
/// Minimum $\Omega_\Lambda$ probed when bracketing iso-age curves on the $(\Omega_m, \Omega_\Lambda)$ plane.
const ISO_AGE_MIN_OL: f64 = -1.5;
/// Margin below the bounce singularity $\Omega_\Lambda^{\mathrm{bounce}}(\Omega_m)$ where age diverges.
const ISO_AGE_BOUNCE_MARGIN: f64 = 1e-4;
/// Number of bisection steps when solving $t_0(\Omega_m, \Omega_\Lambda) = t_{\mathrm{target}}$.
const ISO_AGE_BISECTION_STEPS: usize = 36;
/// Minimum $\Omega_m > 0$ used to avoid $Q(0) = 0$ singularity at $\Omega_m = 0$ in causal-cell contours.
const CAUSAL_MIN_OM: f64 = 1e-3;
/// Coarse $\Omega_\Lambda$ scan subdivisions before bisecting each iso-causal-cells crossing.
const CAUSAL_SCAN_STEPS: usize = 20;
/// Bisection steps for iso-causal-cells contour solving.
const CAUSAL_BISECTION_STEPS: usize = 24;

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
fn sample_curve<F>(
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
        let ol_max = omega_lambda_bounce(om) - ISO_AGE_BOUNCE_MARGIN;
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
        let vc = match model.comoving_volume_at(z) {
            Ok(Some(v)) if v.is_finite() => v,
            Ok(_) | Err(ModelError::InvalidDomain) => return Ok(None),
            Err(err) => return Err(err),
        };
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

/// Radial selection prescription $S(z)$ used when synthesizing or supplying the Landy-Szalay
/// random baseline catalog $R$.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadialSelectionMode {
    /// Homogeneous comoving-volume baseline $dN_R \propto dV_C(z)$ predicted by each model.
    #[default]
    IsotropicVolume,
    /// Empirical smoothed survey selection $S(z) \propto n_{\mathrm{obs}}(z)$ estimated via
    /// Gaussian-kernel smoothing with reflecting redshift boundaries.
    EmpiricalSmoothedNz,
    /// User-supplied external random catalog $R$ capturing arbitrary sky masks and $n(z)$.
    ExternalCatalog,
}

/// Optional topology, radial selection, and external random catalog configuration for two-point
/// correlation diagnostics.
#[derive(Debug, Clone, Copy, Default)]
pub struct CorrelationOptions<'a> {
    /// Compact quotient topology for model A.
    pub topology_a: CompactTopologyConfig,
    /// Compact quotient topology for model B.
    pub topology_b: CompactTopologyConfig,
    /// Radial selection prescription when synthesizing random catalog $R$.
    pub radial_selection: RadialSelectionMode,
    /// Optional external random catalog $R$ overriding synthetic cone/selection generation.
    pub external_randoms: Option<&'a [CatalogObject]>,
}

/// Single comoving-separation bin of the Landy-Szalay two-point correlation function $\xi(r)$.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CorrelationBin {
    /// Inclusive lower comoving separation edge $r_{\mathrm{low}}$ (Mpc).
    pub r_low_mpc: f64,
    /// Upper comoving separation edge $r_{\mathrm{high}}$ (Mpc).
    pub r_high_mpc: f64,
    /// Separation bin center $r_{\mathrm{mid}}$ (Mpc).
    pub r_mid_mpc: f64,
    /// Raw data-data pair count $DD(r)$ under model A.
    pub dd_count: usize,
    /// Raw data-random pair count $DR(r)$ under model A.
    pub dr_count: usize,
    /// Raw random-random pair count $RR(r)$ under model A.
    pub rr_count: usize,
    /// Landy-Szalay correlation $\xi_A(r) = (\widehat{DD} - 2\widehat{DR} + \widehat{RR}) / \widehat{RR}$.
    pub xi_a: Option<f64>,
    /// Optional Landy-Szalay correlation $\xi_B(r)$ under comparison model B.
    pub xi_b: Option<f64>,
    /// Poisson pair uncertainty estimate $\sigma_\xi \approx (1 + \xi_A) / \sqrt{\max(DD, 1)}$.
    pub sigma_a: Option<f64>,
    /// Spatial azimuthal-wedge Jackknife uncertainty estimate $\sigma_{\mathrm{JK}}(r)$ across up to 8 sky sectors.
    pub jackknife_sigma_a: Option<f64>,
}

/// Pair distance statistics and Landy-Szalay two-point correlation function $\xi(r)$.
///
/// Compares the 3D/4D geodesic pair separation distribution of an observed sample $D$
/// against a homogeneous isotropic Poisson catalog $R$ bounded by the same sky cone and
/// redshift span:
///
/// $$\xi_{\mathrm{LS}}(r) = \frac{\widehat{DD}(r) - 2\widehat{DR}(r) + \widehat{RR}(r)}{\widehat{RR}(r)}$$
///
/// # References
/// - Landy, S. D., & Szalay, A. S. (1993), *ApJ* 412, 64–71.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CorrelationReport {
    /// Total valid objects in the input sample (full catalog or active selection).
    pub total_count: usize,
    /// Number of observed objects included in $O(N^2)$ pair counting.
    pub sampled_count: usize,
    /// Number of isotropic random objects generated for the baseline.
    pub random_count: usize,
    /// Maximum comoving separation $r_{\max}$ covered by the bins (Mpc).
    pub r_max_mpc: f64,
    /// Ordered comoving separation bins over $[0, r_{\max}]$.
    pub bins: Vec<CorrelationBin>,
    /// Mean $\xi_A(r)$ across populated bins ($> 0$ indicates clustering excess).
    pub mean_xi_a: Option<f64>,
    /// Peak positive clustering excess $\max_r (\xi_A(r) / \sigma_\xi(r))$, in units of $\sigma$.
    pub peak_significance: Option<f64>,
    /// Radial selection prescription applied to generate the random baseline $R$.
    #[serde(default)]
    pub radial_selection: RadialSelectionMode,
}

/// Single $(r_\perp, r_\parallel)$ cell of the 2D anisotropic correlation function $\xi(r_\perp, r_\parallel)$.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Correlation2DCell {
    /// Transverse separation bin index (`0..bins_perp`).
    pub rp_bin: usize,
    /// Line-of-sight separation bin index (`0..bins_para`).
    pub pi_bin: usize,
    /// Raw data-data pair count $DD(r_\perp, r_\parallel)$ under model A.
    pub dd_count: usize,
    /// Raw data-random pair count $DR(r_\perp, r_\parallel)$ under model A.
    pub dr_count: usize,
    /// Raw random-random pair count $RR(r_\perp, r_\parallel)$ under model A.
    pub rr_count: usize,
    /// Landy-Szalay correlation $\xi_A(r_\perp, r_\parallel)$.
    pub xi_a: Option<f64>,
    /// Optional Landy-Szalay correlation $\xi_B(r_\perp, r_\parallel)$ under model B.
    pub xi_b: Option<f64>,
}

/// 2D anisotropic pair correlation $\xi(r_\perp, r_\parallel)$ probing redshift-space distortions
/// (transverse $r_\perp$ vs line-of-sight $r_\parallel$, e.g. *Fingers of God* & Kaiser squashing).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Correlation2DReport {
    /// Total valid objects in the input sample (full catalog or active selection).
    pub total_count: usize,
    /// Number of observed objects included in pair counting.
    pub sampled_count: usize,
    /// Number of isotropic random objects generated for the baseline.
    pub random_count: usize,
    /// Upper transverse separation bound $r_{\perp,\max}$ (Mpc).
    pub r_perp_max_mpc: f64,
    /// Upper line-of-sight separation bound $r_{\parallel,\max}$ (Mpc).
    pub r_para_max_mpc: f64,
    /// Number of transverse bins $N_\perp$.
    pub bins_perp: usize,
    /// Number of line-of-sight bins $N_\parallel$.
    pub bins_para: usize,
    /// Flattened row-major grid (`pi_bin * bins_perp + rp_bin`).
    pub cells: Vec<Correlation2DCell>,
    /// Peak absolute correlation magnitude $\max |\xi_A|$ across populated cells.
    pub max_abs_xi_a: Option<f64>,
    /// Radial selection prescription applied to generate the random baseline $R$.
    #[serde(default)]
    pub radial_selection: RadialSelectionMode,
}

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

fn sample_uniform_strided<'a>(
    objects: &[&'a CatalogObject],
    max_len: usize,
) -> Vec<&'a CatalogObject> {
    if objects.len() <= max_len {
        return objects.to_vec();
    }
    let n = objects.len();
    (0..max_len)
        .map(|i| {
            let idx = (i * n) / max_len;
            objects[idx]
        })
        .collect()
}

fn bounding_cone_config(
    objects: &[&CatalogObject],
    random_count: usize,
    seed: u64,
) -> IsotropicConeConfig {
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut sz = 0.0;
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;

    let mut dirs = Vec::with_capacity(objects.len());
    for obj in objects {
        let (sin_dec, cos_dec) = obj.dec_rad.sin_cos();
        let (sin_ra, cos_ra) = obj.ra_rad.sin_cos();
        let ux = cos_dec * cos_ra;
        let uy = cos_dec * sin_ra;
        let uz = sin_dec;
        sx += ux;
        sy += uy;
        sz += uz;
        dirs.push((ux, uy, uz));
        z_min = z_min.min(obj.redshift);
        z_max = z_max.max(obj.redshift);
    }

    let norm = (sx * sx + sy * sy + sz * sz).sqrt();
    let (center_ra_rad, center_dec_rad, half_angle_rad) = if norm < BOUNDING_CENTROID_EPS {
        (0.0, 0.0, std::f64::consts::PI)
    } else {
        let cx = sx / norm;
        let cy = sy / norm;
        let cz = sz / norm;
        let c_dec = cz.clamp(-1.0, 1.0).asin();
        let c_ra = cy.atan2(cx).rem_euclid(std::f64::consts::TAU);
        let mut max_ang = 0.0f64;
        for &(ux, uy, uz) in &dirs {
            let dot = (ux * cx + uy * cy + uz * cz).clamp(-1.0, 1.0);
            max_ang = max_ang.max(dot.acos());
        }
        let capped = if max_ang >= std::f64::consts::PI - FULL_SKY_HALF_ANGLE_EPS {
            std::f64::consts::PI
        } else {
            max_ang.max(BOUNDING_CONE_MIN_HALF_ANGLE_RAD)
        };
        (c_ra, c_dec, capped)
    };

    IsotropicConeConfig {
        count: random_count,
        z_min,
        z_max,
        center_ra_rad,
        center_dec_rad,
        half_angle_rad,
        seed,
    }
}

/// Grid resolution for Gaussian KDE smoothing of empirical survey selection $n(z)$.
const EMPIRICAL_NZ_GRID_BINS: usize = 128;

/// Draws `count` redshifts from a Gaussian-kernel smoothed empirical distribution $n_{\mathrm{obs}}(z)$
/// with reflecting boundaries at $[z_{\min}, z_{\max}]$.
///
/// Uses Silverman's robust bandwidth $h = 0.9 \min(\sigma_z, \mathrm{IQR}/1.34) N^{-1/5}$
/// clamped to $[0.02\,\Delta z, 0.25\,\Delta z]$ so small-scale radial BAO/shot-noise spikes are
/// smoothed out while large-scale survey selection envelopes $S(z)$ (e.g. magnitude limits or
/// Gaussian shells) are preserved strictly within $[z_{\min}, z_{\max}]$.
fn sample_empirical_smoothed_nz(redshifts: &[f64], count: usize, seed: u64) -> Vec<f64> {
    let mut sorted: Vec<f64> = redshifts
        .iter()
        .copied()
        .filter(|z| z.is_finite() && *z >= 0.0)
        .collect();
    if sorted.is_empty() || count == 0 {
        return Vec::new();
    }
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let z_min = sorted[0];
    let z_max = sorted[n - 1];
    let z_span = z_max - z_min;
    if z_span <= 1e-12 {
        return vec![z_min; count];
    }

    let mean = sorted.iter().sum::<f64>() / n as f64;
    let var = sorted
        .iter()
        .map(|&z| {
            let d = z - mean;
            d * d
        })
        .sum::<f64>()
        / n as f64;
    let std_dev = var.sqrt();
    let q25 = sorted[(n - 1) / 4];
    let q75 = sorted[((n - 1) * 3) / 4];
    let iqr_scale = (q75 - q25) / 1.34;
    let scale = if iqr_scale > 0.0 {
        std_dev.min(iqr_scale)
    } else {
        std_dev
    };
    let silverman = 0.9 * scale * (n as f64).powf(-0.2);
    let bandwidth = silverman.clamp(0.02 * z_span, 0.25 * z_span);
    let inv_h2 = 0.5 / (bandwidth * bandwidth);

    let m = EMPIRICAL_NZ_GRID_BINS;
    let dz_bin = z_span / m as f64;
    let mut hist = vec![0.0_f64; m];
    for &z in &sorted {
        let bin = (((z - z_min) / dz_bin).floor() as usize).min(m - 1);
        hist[bin] += 1.0;
    }

    let mut cdf = Vec::with_capacity(m + 1);
    cdf.push(0.0);
    let mut accum = 0.0;
    for k in 0..m {
        let ck = z_min + (k as f64 + 0.5) * dz_bin;
        let mut density = 0.0;
        for (j, &w) in hist.iter().enumerate() {
            if w <= 0.0 {
                continue;
            }
            let cj = z_min + (j as f64 + 0.5) * dz_bin;
            let d_direct = ck - cj;
            let d_low = ck + cj - 2.0 * z_min;
            let d_high = ck + cj - 2.0 * z_max;
            let kern = (-d_direct * d_direct * inv_h2).exp()
                + (-d_low * d_low * inv_h2).exp()
                + (-d_high * d_high * inv_h2).exp();
            density += w * kern;
        }
        accum += density.max(0.0);
        cdf.push(accum);
    }

    if accum <= 0.0 || !accum.is_finite() {
        let mut rng = SeededRng::new(seed);
        return (0..count)
            .map(|_| z_min + rng.next_unit_f64() * z_span)
            .collect();
    }
    for v in &mut cdf {
        *v /= accum;
    }
    cdf[m] = 1.0;

    let mut rng = SeededRng::new(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let u = rng.next_unit_f64().clamp(0.0, 1.0 - f64::EPSILON);
        let idx = cdf
            .partition_point(|&c| c <= u)
            .saturating_sub(1)
            .min(m - 1);
        let c0 = cdf[idx];
        let c1 = cdf[idx + 1];
        let frac = if c1 > c0 {
            ((u - c0) / (c1 - c0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let z = (z_min + (idx as f64 + frac) * dz_bin).clamp(z_min, z_max);
        out.push(z);
    }
    out
}

fn generate_empirical_nz_baseline(
    objects: &[&CatalogObject],
    cone: IsotropicConeConfig,
) -> Vec<CatalogObject> {
    let redshifts_obs: Vec<f64> = objects.iter().map(|o| o.redshift).collect();
    let sampled_z = sample_empirical_smoothed_nz(&redshifts_obs, cone.count, cone.seed);
    let basis = cone_basis_from_config(&cone);
    // Decorrelate angular RNG stream from redshift inversion RNG stream.
    let mut angle_rng = SeededRng::new(cone.seed ^ 0x9E37_79B9_7F4A_7C15);
    sampled_z
        .into_iter()
        .map(|redshift| {
            let (ra_rad, dec_rad) =
                sample_cone_direction(&basis, cone.half_angle_rad, &mut angle_rng);
            CatalogObject {
                id: None,
                ra_rad,
                dec_rad,
                redshift,
                magnitude: None,
            }
        })
        .collect()
}

enum PreparedRandomBaselines {
    Shared(Vec<CatalogObject>),
    PerSlot {
        a: Vec<CatalogObject>,
        b: Option<Vec<CatalogObject>>,
    },
}

fn prepare_correlation_randoms(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    sampled: &[&CatalogObject],
    cone: IsotropicConeConfig,
    max_rand: usize,
    numerics: &NumericsConfig,
    options: &CorrelationOptions<'_>,
) -> Result<(RadialSelectionMode, PreparedRandomBaselines), ModelError> {
    if let Some(ext) = options.external_randoms {
        let valid_ext: Vec<&CatalogObject> = ext
            .iter()
            .filter(|o| {
                o.ra_rad.is_finite()
                    && o.dec_rad.is_finite()
                    && o.redshift.is_finite()
                    && o.redshift >= 0.0
            })
            .collect();
        if valid_ext.len() < 2 {
            return Err(ModelError::numerical(
                "error.diagnostics.invalid_external_randoms",
            ));
        }
        let randoms: Vec<CatalogObject> = sample_uniform_strided(&valid_ext, max_rand)
            .into_iter()
            .cloned()
            .collect();
        return Ok((
            RadialSelectionMode::ExternalCatalog,
            PreparedRandomBaselines::Shared(randoms),
        ));
    }

    match options.radial_selection {
        RadialSelectionMode::ExternalCatalog => Err(ModelError::numerical(
            "error.diagnostics.invalid_external_randoms",
        )),
        RadialSelectionMode::EmpiricalSmoothedNz => Ok((
            RadialSelectionMode::EmpiricalSmoothedNz,
            PreparedRandomBaselines::Shared(generate_empirical_nz_baseline(sampled, cone)),
        )),
        RadialSelectionMode::IsotropicVolume => {
            let a = generate_random_baseline(
                model_a,
                sampled,
                cone,
                numerics,
                RadialSelectionMode::IsotropicVolume,
            )?;
            let b = match model_b {
                Some(mb) => Some(generate_random_baseline(
                    mb,
                    sampled,
                    cone,
                    numerics,
                    RadialSelectionMode::IsotropicVolume,
                )?),
                None => None,
            };
            Ok((
                RadialSelectionMode::IsotropicVolume,
                PreparedRandomBaselines::PerSlot { a, b },
            ))
        }
    }
}

fn generate_random_baseline(
    model: &dyn CosmologyModel,
    objects: &[&CatalogObject],
    cone: IsotropicConeConfig,
    numerics: &NumericsConfig,
    radial_selection: RadialSelectionMode,
) -> Result<Vec<CatalogObject>, ModelError> {
    if radial_selection == RadialSelectionMode::EmpiricalSmoothedNz {
        return Ok(generate_empirical_nz_baseline(objects, cone));
    }
    match generate_isotropic_catalog_with_config(model, cone, numerics) {
        Ok(randoms) => Ok(randoms),
        Err(_) => {
            // Fallback for custom equation models without a comoving-volume override:
            // preserve exact empirical redshift distribution and uniform cone directions.
            let basis = cone_basis_from_config(&cone);
            let mut rng = SeededRng::new(cone.seed);
            let mut out = Vec::with_capacity(cone.count);
            for _ in 0..cone.count {
                let z_idx = (rng.next_unit_f64() * objects.len() as f64).floor() as usize;
                let redshift = objects[z_idx.min(objects.len() - 1)].redshift;
                let (ra_rad, dec_rad) =
                    sample_cone_direction(&basis, cone.half_angle_rad, &mut rng);
                out.push(CatalogObject {
                    id: None,
                    ra_rad,
                    dec_rad,
                    redshift,
                    magnitude: None,
                });
            }
            Ok(out)
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct CorrPoint {
    pt: Vec4,
    dc: f64,
    sector: usize,
}

fn cone_basis_from_config(cone: &IsotropicConeConfig) -> ProjectionBasis {
    ProjectionBasis::from_observer(
        ObserverFrame {
            ra_rad: cone.center_ra_rad,
            dec_rad: cone.center_dec_rad,
            beta_rad: 0.0,
        },
        MetricSignature::Flat3D,
    )
}

fn sky_sector(basis: &ProjectionBasis, obj: &CatalogObject) -> usize {
    let (sin_dec, cos_dec) = obj.dec_rad.sin_cos();
    let (sin_ra, cos_ra) = obj.ra_rad.sin_cos();
    let ux = cos_dec * cos_ra;
    let uy = cos_dec * sin_ra;
    let uz = sin_dec;
    let proj_q = ux * basis.q.x + uy * basis.q.y + uz * basis.q.z;
    let proj_r = ux * basis.r.x + uy * basis.r.y + uz * basis.r.z;
    if proj_q == 0.0 && proj_r == 0.0 {
        return 0;
    }
    let phi = proj_r.atan2(proj_q) + std::f64::consts::PI;
    let wedge_width = std::f64::consts::TAU / JACKKNIFE_SECTORS as f64;
    ((phi / wedge_width).floor() as isize).clamp(0, (JACKKNIFE_SECTORS - 1) as isize) as usize
}

fn prepare_corr_points(
    model: &dyn CosmologyModel,
    objects: &[&CatalogObject],
    cone_basis: &ProjectionBasis,
    topology: CompactTopologyConfig,
    numerics: &NumericsConfig,
) -> Result<Vec<CorrPoint>, ModelError> {
    if objects.is_empty() {
        return Ok(Vec::new());
    }
    let sig = model.metric_signature();
    let r0 = model.curvature_radius();
    let z_min = objects
        .iter()
        .map(|o| o.redshift)
        .fold(f64::INFINITY, f64::min);
    let z_max = objects
        .iter()
        .map(|o| o.redshift)
        .fold(f64::NEG_INFINITY, f64::max);

    let mut out = Vec::with_capacity(objects.len());
    let mut push_point = |obj: &CatalogObject, dc: f64| -> Result<(), ModelError> {
        let embedded = model.embed_with_distance(obj, dc)?;
        let pt = if matches!(topology, CompactTopologyConfig::None) {
            embedded
        } else {
            topology.fold_point(embedded, sig, r0)?
        };
        out.push(CorrPoint {
            pt,
            dc,
            sector: sky_sector(cone_basis, obj),
        });
        Ok(())
    };

    if objects.len() > 64
        && let Ok(table) = DistanceTable::build_with_config(model, z_min, z_max, numerics)
    {
        for obj in objects {
            let dc = table.eval(obj.redshift)?;
            push_point(obj, dc)?;
        }
    } else {
        for obj in objects {
            match model.comoving_distance_at(obj.redshift) {
                Ok(Some(dc)) if dc.is_finite() => push_point(obj, dc)?,
                Ok(Some(_)) | Err(ModelError::InvalidDomain) => continue,
                Ok(None) => {
                    return Err(ModelError::numerical_with(
                        "error.diagnostics.missing_distance",
                        vec![("model_id", model.id().to_string())],
                    ));
                }
                Err(err) => return Err(err),
            }
        }
    }

    if matches!(topology, CompactTopologyConfig::None) {
        out.sort_by(|a, b| a.dc.total_cmp(&b.dc));
    }
    Ok(out)
}

fn can_prune_radially(
    data_pts: &[CorrPoint],
    rand_pts: &[CorrPoint],
    sig: MetricSignature,
    r0: Option<f64>,
    topology: CompactTopologyConfig,
) -> bool {
    if !matches!(topology, CompactTopologyConfig::None) {
        return false;
    }
    if sig != MetricSignature::Euclidean4D {
        return true;
    }
    let max_dc = data_pts
        .last()
        .map_or(0.0, |p| p.dc)
        .max(rand_pts.last().map_or(0.0, |p| p.dc));
    r0.is_some_and(|r| max_dc <= std::f64::consts::PI * r)
}

fn corr_sample_caps(
    topology_a: CompactTopologyConfig,
    topology_b: Option<CompactTopologyConfig>,
    r_max_mpc: Option<f64>,
) -> (usize, usize) {
    let uses_compact = !matches!(topology_a, CompactTopologyConfig::None)
        || topology_b.is_some_and(|t| !matches!(t, CompactTopologyConfig::None));
    if uses_compact || r_max_mpc.is_none() {
        (MAX_CORR_TOPO_DATA_SAMPLES, MAX_CORR_TOPO_RANDOM_SAMPLES)
    } else {
        (MAX_CORR_DATA_SAMPLES, MAX_CORR_RANDOM_SAMPLES)
    }
}

fn estimate_auto_r_max(
    embedded: &[CorrPoint],
    signature: MetricSignature,
    curvature_radius: Option<f64>,
    topology: CompactTopologyConfig,
    poincare_group: Option<&[UnitQuaternion]>,
) -> Result<f64, ModelError> {
    let n = embedded.len();
    let step = (n / AUTO_RMAX_PROBE_POINTS).max(1);
    let mut probe = Vec::new();
    for i in (0..n).step_by(step) {
        probe.push(embedded[i].pt);
    }
    let mut max_d = 0.0f64;
    for i in 0..probe.len() {
        for j in (i + 1)..probe.len() {
            let d = if matches!(topology, CompactTopologyConfig::None) {
                geodesic_distance_4d(probe[i], probe[j], signature, curvature_radius)?
            } else {
                topology
                    .closest_image_pair(
                        probe[i],
                        probe[j],
                        signature,
                        curvature_radius,
                        poincare_group,
                    )?
                    .2
            };
            if d > max_d {
                max_d = d;
            }
        }
    }
    Ok((max_d * AUTO_RMAX_FRACTION).max(MIN_AUTO_RMAX_MPC))
}

fn prepare_topology_group(
    topology: CompactTopologyConfig,
    signature: MetricSignature,
) -> Result<Option<Vec<UnitQuaternion>>, ModelError> {
    topology.validate()?;
    if matches!(topology, CompactTopologyConfig::PoincareDodecahedron)
        && signature != MetricSignature::Euclidean4D
    {
        return Err(ModelError::numerical(
            "error.geometry.poincare_requires_closed",
        ));
    }
    Ok(
        matches!(topology, CompactTopologyConfig::PoincareDodecahedron)
            .then(binary_icosahedral_group),
    )
}

fn separation_to_chord_sq(
    r_mpc: f64,
    signature: MetricSignature,
    curvature_radius: Option<f64>,
) -> f64 {
    match signature {
        MetricSignature::Flat3D => r_mpc * r_mpc,
        MetricSignature::Euclidean4D => {
            let r0 = curvature_radius.unwrap_or(1.0);
            let half_chi = (0.5 * r_mpc / r0).min(std::f64::consts::FRAC_PI_2);
            let chord = 2.0 * r0 * half_chi.sin();
            chord * chord
        }
        MetricSignature::Minkowski31 => {
            let r0 = curvature_radius.unwrap_or(1.0);
            let half_chi = 0.5 * r_mpc / r0;
            let chord = 2.0 * r0 * half_chi.sinh();
            chord * chord
        }
    }
}

#[inline]
fn pair_chord_sq(a: Vec4, b: Vec4, signature: MetricSignature) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    let dz = a.z - b.z;
    let spatial = dx * dx + dy * dy + dz * dz;
    match signature {
        MetricSignature::Flat3D => spatial,
        MetricSignature::Euclidean4D => {
            let dt = a.t - b.t;
            spatial + dt * dt
        }
        MetricSignature::Minkowski31 => {
            let dt = a.t - b.t;
            (spatial - dt * dt).max(0.0)
        }
    }
}

#[inline]
fn landy_szalay_xi(
    dd: usize,
    dr: usize,
    rr: usize,
    norm_dd: f64,
    norm_dr: f64,
    norm_rr: f64,
) -> Option<f64> {
    if rr == 0 || norm_rr <= 0.0 || norm_dd <= 0.0 || norm_dr <= 0.0 {
        return None;
    }
    let dd_hat = dd as f64 / norm_dd;
    let dr_hat = dr as f64 / norm_dr;
    let rr_hat = rr as f64 / norm_rr;
    Some((dd_hat - 2.0 * dr_hat + rr_hat) / rr_hat)
}

struct SlotPairCounts {
    dd: Vec<usize>,
    dr: Vec<usize>,
    rr: Vec<usize>,
    xi: Vec<Option<f64>>,
    sigma: Vec<Option<f64>>,
    jackknife_sigma: Vec<Option<f64>>,
}

#[allow(clippy::too_many_arguments)]
fn count_slot_correlation(
    model: &dyn CosmologyModel,
    sampled: &[&CatalogObject],
    randoms: &[CatalogObject],
    r_edges: &[f64],
    cone_basis: &ProjectionBasis,
    numerics: &NumericsConfig,
    pre_embedded_data: Option<Vec<CorrPoint>>,
    topology: CompactTopologyConfig,
    compute_jackknife: bool,
) -> Result<SlotPairCounts, ModelError> {
    let bins = r_edges.len() - 1;
    let sig = model.metric_signature();
    let r0 = model.curvature_radius();
    let poincare_group = prepare_topology_group(topology, sig)?;

    let data_pts = match pre_embedded_data {
        Some(v) => v,
        None => prepare_corr_points(model, sampled, cone_basis, topology, numerics)?,
    };
    let rand_refs: Vec<&CatalogObject> = randoms.iter().collect();
    let rand_pts = prepare_corr_points(model, &rand_refs, cone_basis, topology, numerics)?;

    let mut sector_d_counts = [0usize; JACKKNIFE_SECTORS];
    for p in &data_pts {
        sector_d_counts[p.sector] += 1;
    }
    let mut sector_r_counts = [0usize; JACKKNIFE_SECTORS];
    for p in &rand_pts {
        sector_r_counts[p.sector] += 1;
    }

    let mut dd = vec![0usize; bins];
    let mut dr = vec![0usize; bins];
    let mut rr = vec![0usize; bins];
    let mut dd_drop = if compute_jackknife {
        vec![0usize; JACKKNIFE_SECTORS * bins]
    } else {
        Vec::new()
    };
    let mut dr_drop = if compute_jackknife {
        vec![0usize; JACKKNIFE_SECTORS * bins]
    } else {
        Vec::new()
    };
    let mut rr_drop = if compute_jackknife {
        vec![0usize; JACKKNIFE_SECTORS * bins]
    } else {
        Vec::new()
    };

    let record_pair =
        |counts: &mut [usize], drop: &mut [usize], s1: usize, s2: usize, bin: usize| {
            counts[bin] += 1;
            if compute_jackknife {
                drop[s1 * bins + bin] += 1;
                if s2 != s1 {
                    drop[s2 * bins + bin] += 1;
                }
            }
        };

    let max_dist_guard = r_edges[bins] + RADIAL_PRUNE_EPS_MPC;
    let prune_radial = can_prune_radially(&data_pts, &rand_pts, sig, r0, topology);

    if matches!(topology, CompactTopologyConfig::None) {
        let inner_edges: Vec<f64> = r_edges[1..bins]
            .iter()
            .map(|&r| separation_to_chord_sq(r, sig, r0))
            .collect();
        let max_edge_sq = separation_to_chord_sq(r_edges[bins], sig, r0);

        let bin_pair = |a: Vec4, b: Vec4| -> Option<usize> {
            let m = pair_chord_sq(a, b, sig);
            if m > max_edge_sq {
                return None;
            }
            Some(inner_edges.partition_point(|&edge| edge <= m))
        };

        for i in 0..data_pts.len() {
            let pi = data_pts[i];
            for &pj in &data_pts[(i + 1)..] {
                if prune_radial && pj.dc - pi.dc > max_dist_guard {
                    break;
                }
                if let Some(idx) = bin_pair(pi.pt, pj.pt) {
                    record_pair(&mut dd, &mut dd_drop, pi.sector, pj.sector, idx);
                }
            }
        }
        for &pi in &data_pts {
            let start = if prune_radial {
                rand_pts.partition_point(|r| r.dc < pi.dc - max_dist_guard)
            } else {
                0
            };
            for &rj in &rand_pts[start..] {
                if prune_radial && rj.dc - pi.dc > max_dist_guard {
                    break;
                }
                if let Some(idx) = bin_pair(pi.pt, rj.pt) {
                    record_pair(&mut dr, &mut dr_drop, pi.sector, rj.sector, idx);
                }
            }
        }
        for i in 0..rand_pts.len() {
            let ri = rand_pts[i];
            for &rj in &rand_pts[(i + 1)..] {
                if prune_radial && rj.dc - ri.dc > max_dist_guard {
                    break;
                }
                if let Some(idx) = bin_pair(ri.pt, rj.pt) {
                    record_pair(&mut rr, &mut rr_drop, ri.sector, rj.sector, idx);
                }
            }
        }
    } else {
        let r_max = r_edges[bins];
        let inner_r = &r_edges[1..bins];
        let bin_pair_topo = |a: Vec4, b: Vec4| -> Result<Option<usize>, ModelError> {
            let (_, _, dist) =
                topology.closest_image_pair(a, b, sig, r0, poincare_group.as_deref())?;
            if dist > r_max {
                return Ok(None);
            }
            Ok(Some(inner_r.partition_point(|&edge| edge <= dist)))
        };

        for i in 0..data_pts.len() {
            let pi = data_pts[i];
            for &pj in &data_pts[(i + 1)..] {
                if let Some(idx) = bin_pair_topo(pi.pt, pj.pt)? {
                    record_pair(&mut dd, &mut dd_drop, pi.sector, pj.sector, idx);
                }
            }
        }
        for &pi in &data_pts {
            for &rj in &rand_pts {
                if let Some(idx) = bin_pair_topo(pi.pt, rj.pt)? {
                    record_pair(&mut dr, &mut dr_drop, pi.sector, rj.sector, idx);
                }
            }
        }
        for i in 0..rand_pts.len() {
            let ri = rand_pts[i];
            for &rj in &rand_pts[(i + 1)..] {
                if let Some(idx) = bin_pair_topo(ri.pt, rj.pt)? {
                    record_pair(&mut rr, &mut rr_drop, ri.sector, rj.sector, idx);
                }
            }
        }
    }

    let nd = data_pts.len() as f64;
    let nr = rand_pts.len() as f64;
    let norm_dd = 0.5 * nd * (nd - 1.0);
    let norm_dr = nd * nr;
    let norm_rr = 0.5 * nr * (nr - 1.0);

    let mut xi = Vec::with_capacity(bins);
    let mut sigma = Vec::with_capacity(bins);
    let mut jackknife_sigma = Vec::with_capacity(bins);
    let mut jk_vals = Vec::with_capacity(JACKKNIFE_SECTORS);

    for b in 0..bins {
        let Some(val) = landy_szalay_xi(dd[b], dr[b], rr[b], norm_dd, norm_dr, norm_rr) else {
            xi.push(None);
            sigma.push(None);
            jackknife_sigma.push(None);
            continue;
        };
        let sig_est = (1.0 + val.max(-0.99)) / (dd[b].max(1) as f64).sqrt();
        xi.push(Some(val));
        sigma.push(Some(sig_est));

        if !compute_jackknife {
            jackknife_sigma.push(None);
            continue;
        }
        jk_vals.clear();
        for s in 0..JACKKNIFE_SECTORS {
            if sector_d_counts[s] == 0 && sector_r_counts[s] == 0 {
                continue;
            }
            let nd_s = (data_pts.len() - sector_d_counts[s]) as f64;
            let nr_s = (rand_pts.len() - sector_r_counts[s]) as f64;
            let norm_dd_s = 0.5 * nd_s * (nd_s - 1.0);
            let norm_dr_s = nd_s * nr_s;
            let norm_rr_s = 0.5 * nr_s * (nr_s - 1.0);
            if let Some(jk_xi) = landy_szalay_xi(
                dd[b] - dd_drop[s * bins + b],
                dr[b] - dr_drop[s * bins + b],
                rr[b] - rr_drop[s * bins + b],
                norm_dd_s,
                norm_dr_s,
                norm_rr_s,
            ) {
                jk_vals.push(jk_xi);
            }
        }
        let jk_sig = if jk_vals.len() >= 2 {
            let k = jk_vals.len() as f64;
            let mean_jk = jk_vals.iter().sum::<f64>() / k;
            let var = ((k - 1.0) / k)
                * jk_vals
                    .iter()
                    .map(|v| (v - mean_jk) * (v - mean_jk))
                    .sum::<f64>();
            Some(var.sqrt())
        } else {
            None
        };
        jackknife_sigma.push(jk_sig);
    }

    Ok(SlotPairCounts {
        dd,
        dr,
        rr,
        xi,
        sigma,
        jackknife_sigma,
    })
}

/// Computes the Landy-Szalay two-point spatial correlation function $\xi(r)$ for a set of
/// catalog objects (full catalog or active selection) compared to an isotropic random catalog.
///
/// - When `r_max_mpc` is `None`, automatically chooses an informative scale from the sample diameter.
/// - Samples above the configured correlation cap (`1000` in standard geometry, `600` in compact
///   topologies) are uniformly strided to bound runtime in WASM.
pub fn compute_correlation_xi(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
) -> Result<CorrelationReport, ModelError> {
    compute_correlation_xi_with_topology(
        model_a,
        model_b,
        objects,
        bins,
        r_max_mpc,
        seed,
        numerics,
        CompactTopologyConfig::None,
        CompactTopologyConfig::None,
    )
}

/// Computes the Landy-Szalay two-point spatial correlation function $\xi(r)$ under optional
/// compact quotient topologies (`topology_a`, `topology_b`) for models A and B.
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_xi_with_topology(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
    topology_a: CompactTopologyConfig,
    topology_b: CompactTopologyConfig,
) -> Result<CorrelationReport, ModelError> {
    compute_correlation_xi_with_options(
        model_a,
        model_b,
        objects,
        bins,
        r_max_mpc,
        seed,
        numerics,
        CorrelationOptions {
            topology_a,
            topology_b,
            radial_selection: RadialSelectionMode::IsotropicVolume,
            external_randoms: None,
        },
    )
}

/// Computes the Landy-Szalay two-point spatial correlation function $\xi(r)$ with full
/// topology, radial selection, and external random catalog configuration [`CorrelationOptions`].
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_xi_with_options(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
    options: CorrelationOptions<'_>,
) -> Result<CorrelationReport, ModelError> {
    let topology_a = options.topology_a;
    let topology_b = options.topology_b;
    if !(MIN_CORR_BINS..=MAX_CORR_BINS).contains(&bins) {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }
    if let Some(rmax) = r_max_mpc
        && (!rmax.is_finite() || rmax <= 0.0)
    {
        return Err(ModelError::OutOfRange {
            name: "r_max_mpc".to_string(),
            value: rmax,
        });
    }
    let poincare_a = prepare_topology_group(topology_a, model_a.metric_signature())?;
    if let Some(mb) = model_b {
        let _ = prepare_topology_group(topology_b, mb.metric_signature())?;
    }

    let valid: Vec<&CatalogObject> = objects
        .iter()
        .copied()
        .filter(|o| o.redshift.is_finite() && o.redshift >= 0.0)
        .collect();
    if valid.len() < 2 {
        let reported_mode = if options.external_randoms.is_some() {
            RadialSelectionMode::ExternalCatalog
        } else {
            options.radial_selection
        };
        return Ok(CorrelationReport {
            total_count: valid.len(),
            radial_selection: reported_mode,
            ..CorrelationReport::default()
        });
    }

    let (max_data, max_rand) = corr_sample_caps(topology_a, model_b.map(|_| topology_b), r_max_mpc);
    let sampled = sample_uniform_strided(&valid, max_data);
    let random_count =
        (sampled.len() * CORR_RANDOM_MULTIPLIER).clamp(MIN_CORR_RANDOM_SAMPLES, max_rand);
    let cone = bounding_cone_config(&sampled, random_count, seed.unwrap_or(DEFAULT_RANDOM_SEED));
    let cone_basis = cone_basis_from_config(&cone);

    let embedded_a = prepare_corr_points(model_a, &sampled, &cone_basis, topology_a, numerics)?;
    let r_max = match r_max_mpc {
        Some(v) => v,
        None => estimate_auto_r_max(
            &embedded_a,
            model_a.metric_signature(),
            model_a.curvature_radius(),
            topology_a,
            poincare_a.as_deref(),
        )?,
    };

    let mut r_edges = Vec::with_capacity(bins + 1);
    for i in 0..=bins {
        let edge = if i == bins {
            r_max
        } else {
            r_max * (i as f64 / bins as f64)
        };
        r_edges.push(edge);
    }

    let (radial_selection, prepared_randoms) = prepare_correlation_randoms(
        model_a, model_b, &sampled, cone, max_rand, numerics, &options,
    )?;
    let (randoms_a_ref, randoms_b_opt_ref): (&[CatalogObject], Option<&[CatalogObject]>) =
        match &prepared_randoms {
            PreparedRandomBaselines::Shared(shared) => (shared.as_slice(), Some(shared.as_slice())),
            PreparedRandomBaselines::PerSlot { a, b } => (a.as_slice(), b.as_deref()),
        };

    let counts_a = count_slot_correlation(
        model_a,
        &sampled,
        randoms_a_ref,
        &r_edges,
        &cone_basis,
        numerics,
        Some(embedded_a),
        topology_a,
        true,
    )?;

    let counts_b = match model_b {
        Some(mb) => {
            let randoms_b_ref = randoms_b_opt_ref.unwrap_or(randoms_a_ref);
            Some(count_slot_correlation(
                mb,
                &sampled,
                randoms_b_ref,
                &r_edges,
                &cone_basis,
                numerics,
                None,
                topology_b,
                false,
            )?)
        }
        None => None,
    };

    let mut out_bins = Vec::with_capacity(bins);
    let mut xi_sum = 0.0;
    let mut xi_count = 0usize;
    let mut peak_sig: Option<f64> = None;

    for b in 0..bins {
        let xi_a = counts_a.xi[b];
        let sigma_a = counts_a.sigma[b];
        if let (Some(xv), Some(sv)) = (xi_a, sigma_a) {
            xi_sum += xv;
            xi_count += 1;
            if sv > 0.0 {
                let z_score = xv / sv;
                peak_sig = Some(peak_sig.map_or(z_score, |prev| prev.max(z_score)));
            }
        }
        out_bins.push(CorrelationBin {
            r_low_mpc: r_edges[b],
            r_high_mpc: r_edges[b + 1],
            r_mid_mpc: 0.5 * (r_edges[b] + r_edges[b + 1]),
            dd_count: counts_a.dd[b],
            dr_count: counts_a.dr[b],
            rr_count: counts_a.rr[b],
            xi_a,
            xi_b: counts_b.as_ref().and_then(|cb| cb.xi[b]),
            sigma_a,
            jackknife_sigma_a: counts_a.jackknife_sigma[b],
        });
    }

    Ok(CorrelationReport {
        total_count: valid.len(),
        sampled_count: sampled.len(),
        random_count: randoms_a_ref.len(),
        r_max_mpc: r_max,
        bins: out_bins,
        mean_xi_a: (xi_count > 0).then(|| xi_sum / xi_count as f64),
        peak_significance: peak_sig,
        radial_selection,
    })
}

/// Decomposes pair separation `(a, b)` into `(r_perp, r_parallel)` along the midpoint line of sight.
///
/// In flat $\mathbb{R}^3$, projects $\vec{s} = b - a$ onto the midpoint direction $\frac{1}{2}(a + b)$.
/// In curved spaces ($S^3 \subset \mathbb{R}^4$ and $H^3 \subset \mathbb{R}^{3,1}$), projects the exact
/// geodesic tangent $\hat{e}_{ab} \propto b - a$ at the manifold midpoint $M \propto a + b$ onto the
/// unit radial geodesic tangent $\hat{\ell}_M \in T_M \mathcal{M}$ pointing away from the observer
/// $O = (0, 0, 0, R_0)$, guaranteeing $r_\perp^2 + r_\parallel^2 = d_{\mathrm{geod}}(a, b)^2$ even near
/// or beyond the hyperspherical equator ($\chi \ge \pi/2$).
pub fn pair_perp_para(
    a: Vec4,
    b: Vec4,
    sig: MetricSignature,
    r0: Option<f64>,
) -> Result<(f64, f64), ModelError> {
    if sig == MetricSignature::Flat3D {
        let sx = b.x - a.x;
        let sy = b.y - a.y;
        let sz = b.z - a.z;
        let s_sq = sx * sx + sy * sy + sz * sz;
        if s_sq <= 0.0 {
            return Ok((0.0, 0.0));
        }
        let s_norm = s_sq.sqrt();

        let mut mx = 0.5 * (a.x + b.x);
        let mut my = 0.5 * (a.y + b.y);
        let mut mz = 0.5 * (a.z + b.z);
        let mut m_norm = (mx * mx + my * my + mz * mz).sqrt();
        if m_norm <= 1e-12 {
            mx = a.x;
            my = a.y;
            mz = a.z;
            m_norm = (mx * mx + my * my + mz * mz).sqrt();
        }
        let (pi_flat, rp_flat) = if m_norm > 1e-12 {
            let inv_m = 1.0 / m_norm;
            let ux = mx * inv_m;
            let uy = my * inv_m;
            let uz = mz * inv_m;
            let s_para = sx * ux + sy * uy + sz * uz;
            // Compute orthogonal residual vector directly to avoid sqrt(s^2 - s_para^2) cancellation on radial pairs.
            let px = sx - s_para * ux;
            let py = sy - s_para * uy;
            let pz = sz - s_para * uz;
            let rp = (px * px + py * py + pz * pz).sqrt();
            (s_para.abs(), rp)
        } else {
            (s_norm, 0.0)
        };
        return Ok((rp_flat, pi_flat));
    }

    let d_geod = geodesic_distance_4d(a, b, sig, r0)?;
    if d_geod <= 0.0 {
        return Ok((0.0, 0.0));
    }
    let Some(r0_val) = r0 else {
        return Err(ModelError::numerical(
            "error.model.missing_curvature_radius",
        ));
    };

    let diff = Vec4 {
        x: b.x - a.x,
        y: b.y - a.y,
        z: b.z - a.z,
        t: b.t - a.t,
    };
    let diff_norm_sq = diff.dot(diff, sig);
    if diff_norm_sq <= 0.0 {
        return Ok((0.0, 0.0));
    }

    let sum = Vec4 {
        x: a.x + b.x,
        y: a.y + b.y,
        z: a.z + b.z,
        t: a.t + b.t,
    };
    let sum_norm_sq = match sig {
        MetricSignature::Euclidean4D => sum.dot(sum, sig),
        MetricSignature::Minkowski31 => -sum.dot(sum, sig),
        MetricSignature::Flat3D => unreachable!(),
    };
    let eps_sq = 1e-24 * r0_val * r0_val;
    if sum_norm_sq <= eps_sq {
        // Antipodal pair on S^3 (a + b = 0): minimizing geodesic passes through the observer plane.
        return Ok((0.0, d_geod));
    }

    let sum_spatial_sq = sum.x * sum.x + sum.y * sum.y + sum.z * sum.z;
    if sum_spatial_sq <= eps_sq {
        // Symmetric pair whose manifold midpoint lies at the observer (or antipode) O.
        return Ok((0.0, d_geod));
    }

    // Radial geodesic tangent at midpoint M proportional to sum, avoiding t^2 - R0^2 cancellation:
    // scale-invariant form (sum.t * sum_xyz, +/- sum_spatial_sq) orthogonal to M in both S^3 and H^3.
    let v_los_t = match sig {
        MetricSignature::Euclidean4D => -sum_spatial_sq,
        MetricSignature::Minkowski31 => sum_spatial_sq,
        MetricSignature::Flat3D => unreachable!(),
    };
    let v_los = Vec4 {
        x: sum.t * sum.x,
        y: sum.t * sum.y,
        z: sum.t * sum.z,
        t: v_los_t,
    };
    let los_norm_sq = v_los.dot(v_los, sig);
    if los_norm_sq <= 0.0 {
        return Ok((0.0, d_geod));
    }

    let inv_d = 1.0 / diff_norm_sq.sqrt();
    let inv_l = 1.0 / los_norm_sq.sqrt();
    let u_delta = Vec4 {
        x: diff.x * inv_d,
        y: diff.y * inv_d,
        z: diff.z * inv_d,
        t: diff.t * inv_d,
    };
    let u_los = Vec4 {
        x: v_los.x * inv_l,
        y: v_los.y * inv_l,
        z: v_los.z * inv_l,
        t: v_los.t * inv_l,
    };
    let cos_theta = u_delta.dot(u_los, sig).clamp(-1.0, 1.0);
    // Project orthogonal tangent residual directly in T_M M to avoid sqrt(1 - cos^2) cancellation near theta = 0.
    let perp = Vec4 {
        x: u_delta.x - cos_theta * u_los.x,
        y: u_delta.y - cos_theta * u_los.y,
        z: u_delta.z - cos_theta * u_los.z,
        t: u_delta.t - cos_theta * u_los.t,
    };
    let sin_theta = perp.dot(perp, sig).max(0.0).sqrt().min(1.0);
    let pi = d_geod * cos_theta.abs();
    let rp = d_geod * sin_theta;
    Ok((rp, pi))
}

struct SlotPairCounts2D {
    dd: Vec<usize>,
    dr: Vec<usize>,
    rr: Vec<usize>,
    xi: Vec<Option<f64>>,
}

#[allow(clippy::too_many_arguments)]
fn count_slot_correlation_2d(
    model: &dyn CosmologyModel,
    sampled: &[&CatalogObject],
    randoms: &[CatalogObject],
    bins_perp: usize,
    bins_para: usize,
    r_perp_max: f64,
    r_para_max: f64,
    cone_basis: &ProjectionBasis,
    numerics: &NumericsConfig,
    pre_embedded_data: Option<Vec<CorrPoint>>,
    topology: CompactTopologyConfig,
) -> Result<SlotPairCounts2D, ModelError> {
    let total_cells = bins_perp * bins_para;
    let sig = model.metric_signature();
    let r0 = model.curvature_radius();
    let poincare_group = prepare_topology_group(topology, sig)?;

    let data_pts = match pre_embedded_data {
        Some(v) => v,
        None => prepare_corr_points(model, sampled, cone_basis, topology, numerics)?,
    };
    let rand_refs: Vec<&CatalogObject> = randoms.iter().collect();
    let rand_pts = prepare_corr_points(model, &rand_refs, cone_basis, topology, numerics)?;

    let pair_sig = match topology {
        CompactTopologyConfig::FlatTorus3 { .. } => MetricSignature::Flat3D,
        CompactTopologyConfig::None | CompactTopologyConfig::PoincareDodecahedron => sig,
    };
    let pair_r0 = match topology {
        CompactTopologyConfig::FlatTorus3 { .. } => None,
        CompactTopologyConfig::None | CompactTopologyConfig::PoincareDodecahedron => r0,
    };

    let bin_pair = |a: Vec4, b: Vec4| -> Result<Option<usize>, ModelError> {
        let (a_rep, b_rep) = if matches!(topology, CompactTopologyConfig::None) {
            (a, b)
        } else {
            let (ar, br, _) =
                topology.closest_image_pair(a, b, sig, r0, poincare_group.as_deref())?;
            (ar, br)
        };
        let (rp, pi) = pair_perp_para(a_rep, b_rep, pair_sig, pair_r0)?;
        if rp > r_perp_max || pi > r_para_max {
            return Ok(None);
        }
        let rp_idx = ((rp / r_perp_max) * bins_perp as f64)
            .floor()
            .clamp(0.0, (bins_perp - 1) as f64) as usize;
        let pi_idx = ((pi / r_para_max) * bins_para as f64)
            .floor()
            .clamp(0.0, (bins_para - 1) as f64) as usize;
        Ok(Some(pi_idx * bins_perp + rp_idx))
    };

    let max_dist_guard = r_perp_max.hypot(r_para_max) + RADIAL_PRUNE_EPS_MPC;
    let prune_radial = can_prune_radially(&data_pts, &rand_pts, sig, r0, topology);

    let mut dd = vec![0usize; total_cells];
    for i in 0..data_pts.len() {
        let pi = data_pts[i];
        for &pj in &data_pts[(i + 1)..] {
            if prune_radial && pj.dc - pi.dc > max_dist_guard {
                break;
            }
            if let Some(idx) = bin_pair(pi.pt, pj.pt)? {
                dd[idx] += 1;
            }
        }
    }

    let mut dr = vec![0usize; total_cells];
    for &pi in &data_pts {
        let start = if prune_radial {
            rand_pts.partition_point(|r| r.dc < pi.dc - max_dist_guard)
        } else {
            0
        };
        for &rj in &rand_pts[start..] {
            if prune_radial && rj.dc - pi.dc > max_dist_guard {
                break;
            }
            if let Some(idx) = bin_pair(pi.pt, rj.pt)? {
                dr[idx] += 1;
            }
        }
    }

    let mut rr = vec![0usize; total_cells];
    for i in 0..rand_pts.len() {
        let ri = rand_pts[i];
        for &rj in &rand_pts[(i + 1)..] {
            if prune_radial && rj.dc - ri.dc > max_dist_guard {
                break;
            }
            if let Some(idx) = bin_pair(ri.pt, rj.pt)? {
                rr[idx] += 1;
            }
        }
    }

    let nd = data_pts.len() as f64;
    let nr = rand_pts.len() as f64;
    let norm_dd = 0.5 * nd * (nd - 1.0);
    let norm_dr = nd * nr;
    let norm_rr = 0.5 * nr * (nr - 1.0);

    let xi = (0..total_cells)
        .map(|k| landy_szalay_xi(dd[k], dr[k], rr[k], norm_dd, norm_dr, norm_rr))
        .collect();

    Ok(SlotPairCounts2D { dd, dr, rr, xi })
}

/// Computes the 2D anisotropic Landy-Szalay correlation $\xi(r_\perp, r_\parallel)$
/// decomposing pair separations into transverse $r_\perp$ and line-of-sight $r_\parallel$ bins.
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_2d(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins_perp: usize,
    bins_para: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
) -> Result<Correlation2DReport, ModelError> {
    compute_correlation_2d_with_topology(
        model_a,
        model_b,
        objects,
        bins_perp,
        bins_para,
        r_max_mpc,
        seed,
        numerics,
        CompactTopologyConfig::None,
        CompactTopologyConfig::None,
    )
}

/// Computes the 2D anisotropic Landy-Szalay correlation $\xi(r_\perp, r_\parallel)$ under
/// optional compact quotient topologies (`topology_a`, `topology_b`) for models A and B.
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_2d_with_topology(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins_perp: usize,
    bins_para: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
    topology_a: CompactTopologyConfig,
    topology_b: CompactTopologyConfig,
) -> Result<Correlation2DReport, ModelError> {
    compute_correlation_2d_with_options(
        model_a,
        model_b,
        objects,
        bins_perp,
        bins_para,
        r_max_mpc,
        seed,
        numerics,
        CorrelationOptions {
            topology_a,
            topology_b,
            radial_selection: RadialSelectionMode::IsotropicVolume,
            external_randoms: None,
        },
    )
}

/// Computes the 2D anisotropic Landy-Szalay correlation $\xi(r_\perp, r_\parallel)$ with full
/// topology, radial selection, and external random catalog configuration [`CorrelationOptions`].
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_2d_with_options(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins_perp: usize,
    bins_para: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
    options: CorrelationOptions<'_>,
) -> Result<Correlation2DReport, ModelError> {
    let topology_a = options.topology_a;
    let topology_b = options.topology_b;
    if !(MIN_CORR2D_BINS..=MAX_CORR2D_BINS).contains(&bins_perp)
        || !(MIN_CORR2D_BINS..=MAX_CORR2D_BINS).contains(&bins_para)
    {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }
    if let Some(rmax) = r_max_mpc
        && (!rmax.is_finite() || rmax <= 0.0)
    {
        return Err(ModelError::OutOfRange {
            name: "r_max_mpc".to_string(),
            value: rmax,
        });
    }
    let poincare_a = prepare_topology_group(topology_a, model_a.metric_signature())?;
    if let Some(mb) = model_b {
        let _ = prepare_topology_group(topology_b, mb.metric_signature())?;
    }

    let valid: Vec<&CatalogObject> = objects
        .iter()
        .copied()
        .filter(|o| o.redshift.is_finite() && o.redshift >= 0.0)
        .collect();
    if valid.len() < 2 {
        let reported_mode = if options.external_randoms.is_some() {
            RadialSelectionMode::ExternalCatalog
        } else {
            options.radial_selection
        };
        return Ok(Correlation2DReport {
            total_count: valid.len(),
            radial_selection: reported_mode,
            ..Correlation2DReport::default()
        });
    }

    let (max_data, max_rand) = corr_sample_caps(topology_a, model_b.map(|_| topology_b), r_max_mpc);
    let sampled = sample_uniform_strided(&valid, max_data);
    let random_count =
        (sampled.len() * CORR_RANDOM_MULTIPLIER).clamp(MIN_CORR_RANDOM_SAMPLES, max_rand);
    let cone = bounding_cone_config(&sampled, random_count, seed.unwrap_or(DEFAULT_RANDOM_SEED));
    let cone_basis = cone_basis_from_config(&cone);

    let embedded_a = prepare_corr_points(model_a, &sampled, &cone_basis, topology_a, numerics)?;
    let r_max = match r_max_mpc {
        Some(v) => v,
        None => estimate_auto_r_max(
            &embedded_a,
            model_a.metric_signature(),
            model_a.curvature_radius(),
            topology_a,
            poincare_a.as_deref(),
        )?,
    };

    let (radial_selection, prepared_randoms) = prepare_correlation_randoms(
        model_a, model_b, &sampled, cone, max_rand, numerics, &options,
    )?;
    let (randoms_a_ref, randoms_b_opt_ref): (&[CatalogObject], Option<&[CatalogObject]>) =
        match &prepared_randoms {
            PreparedRandomBaselines::Shared(shared) => (shared.as_slice(), Some(shared.as_slice())),
            PreparedRandomBaselines::PerSlot { a, b } => (a.as_slice(), b.as_deref()),
        };

    let counts_a = count_slot_correlation_2d(
        model_a,
        &sampled,
        randoms_a_ref,
        bins_perp,
        bins_para,
        r_max,
        r_max,
        &cone_basis,
        numerics,
        Some(embedded_a),
        topology_a,
    )?;

    let counts_b = match model_b {
        Some(mb) => {
            let randoms_b_ref = randoms_b_opt_ref.unwrap_or(randoms_a_ref);
            Some(count_slot_correlation_2d(
                mb,
                &sampled,
                randoms_b_ref,
                bins_perp,
                bins_para,
                r_max,
                r_max,
                &cone_basis,
                numerics,
                None,
                topology_b,
            )?)
        }
        None => None,
    };

    let mut cells = Vec::with_capacity(bins_perp * bins_para);
    let mut max_abs_xi_a: Option<f64> = None;
    for pi_bin in 0..bins_para {
        for rp_bin in 0..bins_perp {
            let idx = pi_bin * bins_perp + rp_bin;
            let xi_a = counts_a.xi[idx];
            if let Some(xv) = xi_a {
                max_abs_xi_a = Some(max_abs_xi_a.map_or(xv.abs(), |m| m.max(xv.abs())));
            }
            cells.push(Correlation2DCell {
                rp_bin,
                pi_bin,
                dd_count: counts_a.dd[idx],
                dr_count: counts_a.dr[idx],
                rr_count: counts_a.rr[idx],
                xi_a,
                xi_b: counts_b.as_ref().and_then(|cb| cb.xi[idx]),
            });
        }
    }

    Ok(Correlation2DReport {
        total_count: valid.len(),
        sampled_count: sampled.len(),
        random_count: randoms_a_ref.len(),
        r_perp_max_mpc: r_max,
        r_para_max_mpc: r_max,
        bins_perp,
        bins_para,
        cells,
        max_abs_xi_a,
        radial_selection,
    })
}
