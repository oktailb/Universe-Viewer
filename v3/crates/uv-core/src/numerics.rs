//! Numerical tools: adaptive quadrature, volume lookup tables, and isotropic cone sampling.
//!
//! # References
//! - Burden, R. L., & Faires, J. D., *Numerical Analysis*, Adaptive Quadrature (Simpson's Rule).
//! - Steele, G. L., Lea, D., & Flood, C. H. (2014), *Fast Splittable Pseudorandom Number Generators*,
//!   OOPSLA '14 (SplitMix64).

use serde::{Deserialize, Serialize};

use crate::catalog::CatalogObject;
use crate::config::{NumericsConfig, PhysicalConstants};
use crate::geometry::{MetricSignature, ObserverFrame, ProjectionBasis};
use crate::model::{CosmologyModel, ModelError};

/// Weight of the midpoint evaluation in Simpson's rule: $\frac{b-a}{6}(f(a) + 4f(m) + f(b))$.
const SIMPSON_MIDPOINT_WEIGHT: f64 = 4.0;
/// Divisor in Simpson's rule: $\frac{b-a}{6}(f(a) + 4f(m) + f(b))$.
const SIMPSON_RULE_DIVISOR: f64 = 6.0;
/// Richardson error denominator for composite 4th-order Simpson: $2^4 - 1 = 15$.
const SIMPSON_RICHARDSON_FACTOR: f64 = 15.0;

/// Golden-ratio Weyl increment for SplitMix64 (Steele et al., 2014).
const SPLITMIX64_INCREMENT: u64 = 0x9E37_79B9_7F4A_7C15;
/// First mixing multiplier for SplitMix64 (Steele et al., 2014).
const SPLITMIX64_MULT_1: u64 = 0xBF58_476D_1CE4_E5B9;
/// Second mixing multiplier for SplitMix64 (Steele et al., 2014).
const SPLITMIX64_MULT_2: u64 = 0x94D0_49BB_1331_11EB;
/// First right shift in SplitMix64 finalizer.
const SPLITMIX64_SHIFT_1: u32 = 30;
/// Second right shift in SplitMix64 finalizer.
const SPLITMIX64_SHIFT_2: u32 = 27;
/// Third right shift in SplitMix64 finalizer.
const SPLITMIX64_SHIFT_3: u32 = 31;
/// Deterministic seed salt separating peculiar-velocity draws from cone sampling.
const RSD_SEED_SALT: u64 = 0x5253_445F_5645_4C31;
/// Maximum peculiar-velocity fraction $|v_\parallel|/c$ keeping Doppler factor strictly positive.
const MAX_PECULIAR_BETA: f64 = 0.9;
/// Minimum uniform $(0, 1)$ draw floor for Box–Muller $\ln(u_1)$.
const BOX_MULLER_U_MIN: f64 = 1e-12;
/// Number of low bits discarded to obtain the 53-bit IEEE-754 `f64` significand.
const UNIT_F64_DISCARD_BITS: u32 = 11;
/// Mantissa precision of IEEE-754 `f64` ($2^{53}$ values in $[0, 1)$).
const UNIT_F64_MANTISSA_BITS: u32 = 53;
/// Scaling factor $2^{-53}$ converting a 53-bit unsigned integer into $[0, 1)$.
const UNIT_F64_SCALE: f64 = 1.0 / (1u64 << UNIT_F64_MANTISSA_BITS) as f64;

/// Maximum slope multiplier relative to adjacent secants for Hyman monotonicity filtering.
const HERMITE_SLOPE_SECANT_LIMIT: f64 = 3.0;
/// Fourth-order 4-point endpoint stencil coefficients `(-11, 18, -9, 2) / 6`.
const ENDPOINT_STENCIL_C0: f64 = -11.0;
const ENDPOINT_STENCIL_C1: f64 = 18.0;
const ENDPOINT_STENCIL_C2: f64 = -9.0;
const ENDPOINT_STENCIL_C3: f64 = 2.0;
const ONE_SIDED_STENCIL_DIVISOR: f64 = 6.0;
/// Fourth-order 5-point endpoint stencil coefficients `(-25, 48, -36, 16, -3) / 12`.
const FIVE_PT_END_C0: f64 = -25.0;
const FIVE_PT_END_C1: f64 = 48.0;
const FIVE_PT_END_C2: f64 = -36.0;
const FIVE_PT_END_C3: f64 = 16.0;
const FIVE_PT_END_C4: f64 = -3.0;
/// Fourth-order 5-point near-endpoint stencil coefficients `(-3, -10, 18, -6, 1) / 12`.
const FIVE_PT_NEAR_C0: f64 = -3.0;
const FIVE_PT_NEAR_C1: f64 = -10.0;
const FIVE_PT_NEAR_C2: f64 = 18.0;
const FIVE_PT_NEAR_C3: f64 = -6.0;
const FIVE_PT_NEAR_C4: f64 = 1.0;
/// Fourth-order central stencil weight `8` and divisor `12` (`(f_{i-2} - 8 f_{i-1} + 8 f_{i+1} - f_{i+2}) / 12h`).
const CENTRAL_STENCIL_INNER_WEIGHT: f64 = 8.0;
const CENTRAL_STENCIL_DIVISOR: f64 = 12.0;

/// Configuration options for 1D adaptive quadrature.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct QuadratureConfig {
    /// Absolute error tolerance per full integral (same unit as the integral).
    pub abs_tol: f64,
    /// Relative error tolerance (dimensionless).
    pub rel_tol: f64,
    /// Maximum recursion depth for interval bisection.
    pub max_depth: usize,
}

/// Parameters defining an observation cone for synthetic isotropic catalog generation.
#[derive(Debug, Clone, Copy)]
pub struct IsotropicConeConfig {
    /// Number of synthetic objects to generate.
    pub count: usize,
    /// Minimum redshift $z_{\min} \ge 0$ (dimensionless).
    pub z_min: f64,
    /// Maximum redshift $z_{\max} \ge z_{\min}$ (dimensionless).
    pub z_max: f64,
    /// Cone axis right ascension $\alpha_0$, in radians.
    pub center_ra_rad: f64,
    /// Cone axis declination $\delta_0$, in radians in $[-\pi/2, +\pi/2]$.
    pub center_dec_rad: f64,
    /// Opening half-angle $\theta_{\max}$, in radians in $[0, \pi]$.
    pub half_angle_rad: f64,
    /// Deterministic PRNG seed.
    pub seed: u64,
}

/// Cached sub-interval for adaptive Simpson quadrature avoiding redundant evaluations of `f`.
#[derive(Debug, Clone, Copy)]
struct SimpsonInterval {
    a: f64,
    b: f64,
    fa: f64,
    fm: f64,
    fb: f64,
    whole: f64,
}

/// Evaluates the elementary Simpson rule on $[a, b]$:
///
/// $$S(a, b) = \frac{b - a}{6}\bigl(f(a) + 4 f(m) + f(b)\bigr), \quad m = \frac{a+b}{2}$$
fn simpson_rule(a: f64, b: f64, fa: f64, fm: f64, fb: f64) -> f64 {
    (b - a) / SIMPSON_RULE_DIVISOR * (fa + SIMPSON_MIDPOINT_WEIGHT * fm + fb)
}

/// Evaluates `f(x)` and rejects `NaN` or infinite values with an i18n-keyed error.
fn eval_finite<F>(f: &F, x: f64) -> Result<f64, ModelError>
where
    F: Fn(f64) -> Result<f64, ModelError>,
{
    let res = f(x)?;
    if !res.is_finite() {
        Err(ModelError::numerical("error.numerical.non_finite"))
    } else {
        Ok(res)
    }
}

/// Recursive adaptive Simpson step with Richardson error estimate $\Delta / 15$.
///
/// Error criterion on each sub-interval:
/// $$\frac{|S_L + S_R - S|}{15} \le \max\bigl(\epsilon_{\mathrm{abs}},\ \epsilon_{\mathrm{rel}} |S_L + S_R|\bigr)$$
///
/// When recursing, $\epsilon_{\mathrm{abs}}$ is halved for each half-interval so the summed
/// absolute error remains bounded by the caller's tolerance.
fn integrate_rec<F>(
    f: &F,
    interval: SimpsonInterval,
    config: QuadratureConfig,
    depth: usize,
) -> Result<f64, ModelError>
where
    F: Fn(f64) -> Result<f64, ModelError>,
{
    let m = (interval.a + interval.b) / 2.0;
    let ml = (interval.a + m) / 2.0;
    let mr = (m + interval.b) / 2.0;
    let fml = eval_finite(f, ml)?;
    let fmr = eval_finite(f, mr)?;
    let left = simpson_rule(interval.a, m, interval.fa, fml, interval.fm);
    let right = simpson_rule(m, interval.b, interval.fm, fmr, interval.fb);
    let tol = config.abs_tol.max(config.rel_tol * (left + right).abs());
    let delta = (left + right) - interval.whole;

    if delta.abs() / SIMPSON_RICHARDSON_FACTOR <= tol {
        Ok(left + right + delta / SIMPSON_RICHARDSON_FACTOR)
    } else if depth == 0 {
        Err(ModelError::numerical("error.numerical.max_depth_reached"))
    } else {
        let sil = SimpsonInterval {
            a: interval.a,
            b: m,
            fa: interval.fa,
            fm: fml,
            fb: interval.fm,
            whole: left,
        };
        let sir = SimpsonInterval {
            a: m,
            b: interval.b,
            fa: interval.fm,
            fm: fmr,
            fb: interval.fb,
            whole: right,
        };
        let config_rec = QuadratureConfig {
            abs_tol: config.abs_tol / 2.0,
            rel_tol: config.rel_tol,
            max_depth: config.max_depth,
        };
        Ok(integrate_rec(f, sil, config_rec, depth - 1)?
            + integrate_rec(f, sir, config_rec, depth - 1)?)
    }
}

/// Computes the 1D definite integral $\int_a^b f(x)\,dx$ via adaptive Simpson quadrature.
///
/// Guarantees antisymmetry $\int_b^a f(x)\,dx = -\int_a^b f(x)\,dx$ by normalizing
/// reversed bounds before recursion, and returns `0.0` when $a = b$.
pub fn integrate<F>(f: F, a: f64, b: f64, config: QuadratureConfig) -> Result<f64, ModelError>
where
    F: Fn(f64) -> Result<f64, ModelError>,
{
    if a == b {
        return Ok(0.0);
    }
    let m = (a + b) / 2.0;
    let fa = eval_finite(&f, a)?;
    let fm = eval_finite(&f, m)?;
    let fb = eval_finite(&f, b)?;
    if a < b {
        let whole = simpson_rule(a, b, fa, fm, fb);
        integrate_rec(
            &f,
            SimpsonInterval {
                a,
                b,
                fa,
                fm,
                fb,
                whole,
            },
            config,
            config.max_depth,
        )
    } else {
        let whole = simpson_rule(b, a, fb, fm, fa);
        Ok(-integrate_rec(
            &f,
            SimpsonInterval {
                a: b,
                b: a,
                fa: fb,
                fm,
                fb: fa,
                whole,
            },
            config,
            config.max_depth,
        )?)
    }
}

/// Deterministic seeded PRNG implementing SplitMix64 with no external dependencies.
///
/// # References
/// - Steele, G. L., Lea, D., & Flood, C. H. (2014), *OOPSLA '14*, §4.
#[derive(Debug, Clone)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    /// Creates a new generator initialized with `seed`.
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns a uniform pseudo-random floating-point number in $[0, 1)$.
    ///
    /// Uses the top 53 bits multiplied by $2^{-53}$ so all values lie strictly in $[0, 1)$
    /// with uniform spacing across IEEE-754 mantissa precision.
    pub fn next_unit_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(SPLITMIX64_INCREMENT);
        let mut z = self.state;
        z ^= z >> SPLITMIX64_SHIFT_1;
        z = z.wrapping_mul(SPLITMIX64_MULT_1);
        z ^= z >> SPLITMIX64_SHIFT_2;
        z = z.wrapping_mul(SPLITMIX64_MULT_2);
        z ^= z >> SPLITMIX64_SHIFT_3;
        ((z >> UNIT_F64_DISCARD_BITS) as f64) * UNIT_F64_SCALE
    }
}

/// Samples `scale * ∫₀^z f(z') dz'` on `steps + 1` uniform nodes over `[z_min, z_max]`
/// in a single incremental pass, integrating each sub-interval once rather than from `0.0`.
///
/// Each sub-interval uses `abs_tol / steps` so the summed absolute error over all slices
/// remains bounded by `quadrature.abs_tol`.
pub fn tabulate_integral<F>(
    f: F,
    scale: f64,
    z_min: f64,
    z_max: f64,
    steps: usize,
    quadrature: QuadratureConfig,
) -> Result<Vec<f64>, ModelError>
where
    F: Fn(f64) -> Result<f64, ModelError>,
{
    if steps == 0 {
        return Err(ModelError::numerical("error.numerical.invalid_table_steps"));
    }
    if !z_min.is_finite() || !z_max.is_finite() || z_min < 0.0 || z_max < z_min {
        return Err(ModelError::InvalidDomain);
    }

    let mut samples = Vec::with_capacity(steps + 1);
    let mut acc = if z_min == 0.0 {
        0.0
    } else {
        integrate(&f, 0.0, z_min, quadrature)?
    };
    samples.push(scale * acc);

    let span = z_max - z_min;
    if span == 0.0 {
        for _ in 1..=steps {
            samples.push(scale * acc);
        }
        return Ok(samples);
    }

    let slice_quad = QuadratureConfig {
        abs_tol: (quadrature.abs_tol / steps as f64).max(f64::MIN_POSITIVE),
        rel_tol: quadrature.rel_tol,
        max_depth: quadrature.max_depth,
    };

    let mut prev_z = z_min;
    for i in 1..=steps {
        let curr_z = if i == steps {
            z_max
        } else {
            z_min + span * (i as f64 / steps as f64)
        };
        acc += integrate(&f, prev_z, curr_z, slice_quad)?;
        samples.push(scale * acc);
        prev_z = curr_z;
    }

    Ok(samples)
}

/// Applies Hyman's monotonicity filter to a single endpoint slope `d` adjacent to `secant`.
fn clamp_endpoint_slope(d: f64, secant: f64) -> f64 {
    if secant == 0.0 || d * secant <= 0.0 {
        0.0
    } else if d.abs() > HERMITE_SLOPE_SECANT_LIMIT * secant.abs() {
        HERMITE_SLOPE_SECANT_LIMIT * secant
    } else {
        d
    }
}

/// Computes cubic Hermite slopes on a uniform grid with 4th-order stencils and Hyman
/// monotonicity preservation across kinks or flat segments.
fn compute_cubic_hermite_slopes(values: &[f64], step: f64) -> Vec<f64> {
    let n = values.len();
    if n < 2 || step == 0.0 {
        return vec![0.0; n];
    }
    if n == 2 {
        let s = (values[1] - values[0]) / step;
        return vec![s, s];
    }

    let secant = |idx: usize| (values[idx + 1] - values[idx]) / step;
    let mut slopes = vec![0.0; n];

    if n == 3 {
        let s0 = secant(0);
        let s1 = secant(1);
        slopes[0] = 0.5 * (3.0 * s0 - s1);
        slopes[1] = 0.5 * (s0 + s1);
        slopes[2] = 0.5 * (3.0 * s1 - s0);
    } else if n == 4 {
        slopes[0] = (ENDPOINT_STENCIL_C0 * values[0]
            + ENDPOINT_STENCIL_C1 * values[1]
            + ENDPOINT_STENCIL_C2 * values[2]
            + ENDPOINT_STENCIL_C3 * values[3])
            / (ONE_SIDED_STENCIL_DIVISOR * step);
        slopes[1] = 0.5 * (secant(0) + secant(1));
        slopes[2] = 0.5 * (secant(1) + secant(2));
        slopes[3] = (-ENDPOINT_STENCIL_C3 * values[0]
            - ENDPOINT_STENCIL_C2 * values[1]
            - ENDPOINT_STENCIL_C1 * values[2]
            - ENDPOINT_STENCIL_C0 * values[3])
            / (ONE_SIDED_STENCIL_DIVISOR * step);
    } else {
        let denom = CENTRAL_STENCIL_DIVISOR * step;
        slopes[0] = (FIVE_PT_END_C0 * values[0]
            + FIVE_PT_END_C1 * values[1]
            + FIVE_PT_END_C2 * values[2]
            + FIVE_PT_END_C3 * values[3]
            + FIVE_PT_END_C4 * values[4])
            / denom;
        slopes[1] = (FIVE_PT_NEAR_C0 * values[0]
            + FIVE_PT_NEAR_C1 * values[1]
            + FIVE_PT_NEAR_C2 * values[2]
            + FIVE_PT_NEAR_C3 * values[3]
            + FIVE_PT_NEAR_C4 * values[4])
            / denom;
        for i in 2..(n - 2) {
            slopes[i] = (values[i - 2] - CENTRAL_STENCIL_INNER_WEIGHT * values[i - 1]
                + CENTRAL_STENCIL_INNER_WEIGHT * values[i + 1]
                - values[i + 2])
                / denom;
        }
        slopes[n - 2] = (-FIVE_PT_NEAR_C4 * values[n - 5]
            - FIVE_PT_NEAR_C3 * values[n - 4]
            - FIVE_PT_NEAR_C2 * values[n - 3]
            - FIVE_PT_NEAR_C1 * values[n - 2]
            - FIVE_PT_NEAR_C0 * values[n - 1])
            / denom;
        slopes[n - 1] = (-FIVE_PT_END_C4 * values[n - 5]
            - FIVE_PT_END_C3 * values[n - 4]
            - FIVE_PT_END_C2 * values[n - 3]
            - FIVE_PT_END_C1 * values[n - 2]
            - FIVE_PT_END_C0 * values[n - 1])
            / denom;
    }

    slopes[0] = clamp_endpoint_slope(slopes[0], secant(0));
    slopes[n - 1] = clamp_endpoint_slope(slopes[n - 1], secant(n - 2));

    for (i, slope) in slopes.iter_mut().enumerate().take(n - 1).skip(1) {
        let s_left = secant(i - 1);
        let s_right = secant(i);
        if s_left == 0.0 || s_right == 0.0 {
            *slope = 0.0;
        } else if s_left * s_right > 0.0 {
            let max_mag = HERMITE_SLOPE_SECANT_LIMIT * s_left.abs().min(s_right.abs());
            if *slope * s_left <= 0.0 {
                *slope = 0.0;
            } else if slope.abs() > max_mag {
                *slope = max_mag.copysign(s_left);
            }
        }
    }

    slopes
}

/// Uniform-grid 1D lookup table with $O(1)$ cubic Hermite interpolation for $D_C(z)$.
///
/// Built once over $[z_{\min}, z_{\max}]$ via [`CosmologyModel::tabulate_comoving_distance`]
/// so large-catalog parameter updates evaluate in $O(1)$ per object instead of running
/// $N$ adaptive quadratures.
#[derive(Debug, Clone)]
pub struct DistanceTable {
    z_min: f64,
    z_max: f64,
    step: f64,
    distances: Vec<f64>,
    slopes: Vec<f64>,
}

impl DistanceTable {
    /// Builds a [`DistanceTable`] over $[z_{\min}, z_{\max}]$ using default `v3/config/numerics.json`.
    pub fn build(model: &dyn CosmologyModel, z_min: f64, z_max: f64) -> Result<Self, ModelError> {
        let numerics = NumericsConfig::default_preset()?;
        Self::build_with_config(model, z_min, z_max, &numerics)
    }

    /// Builds a [`DistanceTable`] over $[z_{\min}, z_{\max}]$ using an explicit [`NumericsConfig`].
    pub fn build_with_config(
        model: &dyn CosmologyModel,
        z_min: f64,
        z_max: f64,
        numerics: &NumericsConfig,
    ) -> Result<Self, ModelError> {
        numerics.validate()?;
        if !z_min.is_finite() || !z_max.is_finite() || z_min < 0.0 || z_max < z_min {
            return Err(ModelError::InvalidDomain);
        }

        if z_max == z_min {
            let d = model.comoving_distance_at(z_min)?.ok_or_else(|| {
                ModelError::numerical_with(
                    "error.diagnostics.missing_distance",
                    vec![("model_id", model.id().to_string())],
                )
            })?;
            if !d.is_finite() {
                return Err(ModelError::numerical("error.numerical.non_finite"));
            }
            return Ok(Self {
                z_min,
                z_max,
                step: 0.0,
                distances: vec![d],
                slopes: vec![0.0],
            });
        }

        let steps = numerics.distance_table_steps;
        let distances =
            model.tabulate_comoving_distance(z_min, z_max, steps, numerics.quadrature)?;
        if distances.len() != steps + 1 {
            return Err(ModelError::numerical("error.numerical.invalid_table_steps"));
        }
        for &d in &distances {
            if !d.is_finite() {
                return Err(ModelError::numerical("error.numerical.non_finite"));
            }
        }
        let step = (z_max - z_min) / steps as f64;
        let slopes = compute_cubic_hermite_slopes(&distances, step);
        Ok(Self {
            z_min,
            z_max,
            step,
            distances,
            slopes,
        })
    }

    /// Lower redshift bound of the tabulated domain.
    pub fn z_min(&self) -> f64 {
        self.z_min
    }

    /// Upper redshift bound of the tabulated domain.
    pub fn z_max(&self) -> f64 {
        self.z_max
    }

    /// Evaluates the interpolated comoving distance $D_C(z)$ (in Mpc) in $O(1)$ time.
    pub fn eval(&self, z: f64) -> Result<f64, ModelError> {
        if !z.is_finite() || z < self.z_min || z > self.z_max {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: z,
            });
        }
        if self.distances.len() == 1 || self.step == 0.0 || z == self.z_min {
            return Ok(self.distances[0]);
        }
        if z == self.z_max {
            return Ok(self.distances[self.distances.len() - 1]);
        }

        let pos = (z - self.z_min) / self.step;
        let idx = (pos.floor() as usize).min(self.distances.len() - 2);
        let t = (pos - idx as f64).clamp(0.0, 1.0);
        let one_minus_t = 1.0 - t;
        let t2 = t * t;
        let h00 = (1.0 + 2.0 * t) * one_minus_t * one_minus_t;
        let h10 = t * one_minus_t * one_minus_t;
        let h01 = t2 * (3.0 - 2.0 * t);
        let h11 = t2 * (t - 1.0);
        Ok(h00 * self.distances[idx]
            + h10 * self.step * self.slopes[idx]
            + h01 * self.distances[idx + 1]
            + h11 * self.step * self.slopes[idx + 1])
    }
}

/// Monotone lookup table $(z_i, V_C(z_i))$ for fast inversion of cumulative comoving volume.
#[derive(Debug, Clone)]
struct VolumeTable {
    samples: Vec<(f64, f64)>,
}

impl VolumeTable {
    /// Samples $V_C(z)$ uniformly over $[z_{\min}, z_{\max}]$ in `steps` intervals
    /// and verifies finiteness and monotonicity.
    fn build(
        model: &dyn CosmologyModel,
        z_min: f64,
        z_max: f64,
        steps: usize,
    ) -> Result<Self, ModelError> {
        if steps == 0 {
            return Err(ModelError::numerical("error.numerical.invalid_table_steps"));
        }
        if !z_min.is_finite() || !z_max.is_finite() || z_min < 0.0 || z_max < z_min {
            return Err(ModelError::InvalidDomain);
        }

        let mut samples = Vec::with_capacity(steps + 1);
        let span = z_max - z_min;
        for i in 0..=steps {
            let z = if i == steps {
                z_max
            } else {
                z_min + span * (i as f64 / steps as f64)
            };
            let v = model.comoving_volume_at(z)?.ok_or_else(|| {
                ModelError::numerical_with(
                    "error.numerical.missing_comoving_volume",
                    vec![("model_id", model.id().to_string())],
                )
            })?;
            if !v.is_finite() {
                return Err(ModelError::numerical_with(
                    "error.numerical.non_finite_volume",
                    vec![("z", z.to_string())],
                ));
            }
            if let Some(&(_, prev_v)) = samples.last()
                && v < prev_v
            {
                return Err(ModelError::numerical_with(
                    "error.numerical.non_monotone_volume",
                    vec![
                        ("z", z.to_string()),
                        ("volume", v.to_string()),
                        ("previous_volume", prev_v.to_string()),
                    ],
                ));
            }
            samples.push((z, v));
        }

        Ok(Self { samples })
    }

    /// Lower volume bound $V_C(z_{\min})$, in $\mathrm{Mpc}^3$.
    fn v_min(&self) -> f64 {
        self.samples[0].1
    }

    /// Upper volume bound $V_C(z_{\max})$, in $\mathrm{Mpc}^3$.
    fn v_max(&self) -> f64 {
        self.samples[self.samples.len() - 1].1
    }

    /// Inverts $V_C(z) = V_{\mathrm{target}}$ via binary search and linear interpolation.
    fn invert(&self, target_volume: f64) -> f64 {
        if target_volume <= self.v_min() {
            return self.samples[0].0;
        }
        if target_volume >= self.v_max() {
            return self.samples[self.samples.len() - 1].0;
        }

        let idx = self.samples.partition_point(|&(_, v)| v < target_volume);
        let (z0, v0) = self.samples[idx - 1];
        let (z1, v1) = self.samples[idx];
        let dv = v1 - v0;
        if dv == 0.0 {
            z0
        } else {
            z0 + (z1 - z0) * ((target_volume - v0) / dv)
        }
    }
}

/// Samples a direction uniformly in solid angle inside a spherical cap of half-angle
/// `half_angle_rad` centered on `basis.p`.
///
/// Solid angle element $d\Omega = d(\cos\gamma)\,d\phi$ is sampled via:
/// $$\cos\gamma = 1 - u \cdot 2\sin^2(\theta_{\max}/2), \quad \phi = 2\pi v, \quad u, v \sim \mathcal{U}[0, 1)$$
///
/// Using $1 - \cos\theta_{\max} = 2\sin^2(\theta_{\max}/2)$ avoids catastrophic cancellation
/// for narrow cones. Expressing the direction in the orthonormal frame $(P, Q, R)$ eliminates
/// any $1/\cos\delta$ singularity near the celestial poles.
///
/// Returns `(ra_rad, dec_rad)` with `ra_rad` $\in [0, 2\pi)$ and `dec_rad` $\in [-\pi/2, +\pi/2]$.
pub(crate) fn sample_cone_direction(
    basis: &ProjectionBasis,
    half_angle_rad: f64,
    rng: &mut SeededRng,
) -> (f64, f64) {
    let sin_half = (0.5 * half_angle_rad).sin();
    let one_minus_cos_max = 2.0 * sin_half * sin_half;
    let cos_gamma = 1.0 - rng.next_unit_f64() * one_minus_cos_max;
    let sin_gamma = (1.0 - cos_gamma * cos_gamma).max(0.0).sqrt();

    let phi = rng.next_unit_f64() * std::f64::consts::TAU;
    let (sin_phi, cos_phi) = phi.sin_cos();

    let dx = cos_gamma * basis.p.x + sin_gamma * (cos_phi * basis.q.x + sin_phi * basis.r.x);
    let dy = cos_gamma * basis.p.y + sin_gamma * (cos_phi * basis.q.y + sin_phi * basis.r.y);
    let dz = cos_gamma * basis.p.z + sin_gamma * (cos_phi * basis.q.z + sin_phi * basis.r.z);

    let dec_rad = dz.clamp(-1.0, 1.0).asin();
    let mut ra_rad = dy.atan2(dx).rem_euclid(std::f64::consts::TAU);
    if ra_rad >= std::f64::consts::TAU {
        ra_rad = 0.0;
    }
    (ra_rad, dec_rad)
}

/// Generates a homogeneous, isotropic synthetic catalog inside a cone using the default
/// runtime configuration from `v3/config/numerics.json`.
pub fn generate_isotropic_catalog(
    model: &dyn CosmologyModel,
    config: IsotropicConeConfig,
) -> Result<Vec<CatalogObject>, ModelError> {
    let numerics = NumericsConfig::default_preset()?;
    generate_isotropic_catalog_with_config(model, config, &numerics)
}

/// Generates a homogeneous, isotropic synthetic catalog inside a cone with explicit
/// [`NumericsConfig`] (allowing runtime tuning of lookup-table resolution without recompiling).
pub fn generate_isotropic_catalog_with_config(
    model: &dyn CosmologyModel,
    config: IsotropicConeConfig,
    numerics: &NumericsConfig,
) -> Result<Vec<CatalogObject>, ModelError> {
    numerics.validate()?;
    if !config.z_min.is_finite() || config.z_min < 0.0 {
        return Err(ModelError::OutOfRange {
            name: "z_min".to_string(),
            value: config.z_min,
        });
    }
    if !config.z_max.is_finite() || config.z_max < 0.0 {
        return Err(ModelError::OutOfRange {
            name: "z_max".to_string(),
            value: config.z_max,
        });
    }
    if config.z_max < config.z_min {
        return Err(ModelError::InvalidDomain);
    }
    if !config.center_ra_rad.is_finite() {
        return Err(ModelError::OutOfRange {
            name: "center_ra_rad".to_string(),
            value: config.center_ra_rad,
        });
    }
    if !config.center_dec_rad.is_finite()
        || config.center_dec_rad.abs() > std::f64::consts::FRAC_PI_2
    {
        return Err(ModelError::OutOfRange {
            name: "center_dec_rad".to_string(),
            value: config.center_dec_rad,
        });
    }
    if !config.half_angle_rad.is_finite()
        || !(0.0..=std::f64::consts::PI).contains(&config.half_angle_rad)
    {
        return Err(ModelError::OutOfRange {
            name: "half_angle_rad".to_string(),
            value: config.half_angle_rad,
        });
    }

    if config.count == 0 {
        return Ok(Vec::new());
    }

    let table = VolumeTable::build(
        model,
        config.z_min,
        config.z_max,
        numerics.volume_table_steps,
    )?;
    let v_min = table.v_min();
    let v_span = table.v_max() - v_min;
    if v_span == 0.0 && config.z_max > config.z_min {
        return Err(ModelError::InvalidDomain);
    }

    let basis = ProjectionBasis::from_observer(
        ObserverFrame {
            ra_rad: config.center_ra_rad,
            dec_rad: config.center_dec_rad,
            beta_rad: 0.0,
        },
        MetricSignature::Flat3D,
    );

    let mut rng = SeededRng::new(config.seed);
    let mut objects = Vec::with_capacity(config.count);
    for _ in 0..config.count {
        let target_v = v_min + rng.next_unit_f64() * v_span;
        let redshift = table.invert(target_v);
        let (ra_rad, dec_rad) = sample_cone_direction(&basis, config.half_angle_rad, &mut rng);
        objects.push(CatalogObject {
            id: None,
            ra_rad,
            dec_rad,
            redshift,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        });
    }

    Ok(objects)
}

/// Generates a homogeneous, isotropic synthetic cone with optional Gaussian line-of-sight
/// peculiar-velocity dispersion $\sigma_v$ (km/s) applied via radial Doppler redshift distortion:
///
/// $$1 + z_{\mathrm{obs}} = (1 + z_{\mathrm{cosmo}}) \sqrt{\frac{1 + \beta}{1 - \beta}}, \quad \beta = \frac{v_\parallel}{c} \in (-0.9, 0.9)$$
///
/// At small $\beta \ll 1$, this reduces to $z_{\mathrm{obs}} \approx (1 + z_{\mathrm{cosmo}})(1 + v_\parallel / c) - 1$,
/// illustrating radial redshift-space distortions (*Fingers of God*) without altering real catalogs.
pub fn generate_isotropic_catalog_with_rsd(
    model: &dyn CosmologyModel,
    config: IsotropicConeConfig,
    sigma_v_km_s: f64,
    numerics: &NumericsConfig,
) -> Result<Vec<CatalogObject>, ModelError> {
    if !sigma_v_km_s.is_finite() || sigma_v_km_s < 0.0 {
        return Err(ModelError::OutOfRange {
            name: "sigma_v_km_s".to_string(),
            value: sigma_v_km_s,
        });
    }
    let mut objects = generate_isotropic_catalog_with_config(model, config, numerics)?;
    if sigma_v_km_s == 0.0 || objects.is_empty() {
        return Ok(objects);
    }

    let c_km_s = PhysicalConstants::default_preset()?.speed_of_light_km_s;
    let mut rng = SeededRng::new(config.seed ^ RSD_SEED_SALT);
    let (pairs, remainder) = objects.as_chunks_mut::<2>();
    let apply_doppler = |obj: &mut CatalogObject, z_std_norm: f64| {
        let v_para = z_std_norm * sigma_v_km_s;
        let beta = (v_para / c_km_s).clamp(-MAX_PECULIAR_BETA, MAX_PECULIAR_BETA);
        let doppler = ((1.0 + beta) / (1.0 - beta)).sqrt();
        obj.redshift = ((1.0 + obj.redshift) * doppler - 1.0).max(0.0);
    };

    for pair in pairs {
        let u1 = rng.next_unit_f64().max(BOX_MULLER_U_MIN);
        let u2 = rng.next_unit_f64() * std::f64::consts::TAU;
        let mag = (-2.0 * u1.ln()).sqrt();
        apply_doppler(&mut pair[0], mag * u2.cos());
        apply_doppler(&mut pair[1], mag * u2.sin());
    }
    if let Some(last) = remainder.first_mut() {
        let u1 = rng.next_unit_f64().max(BOX_MULLER_U_MIN);
        let u2 = rng.next_unit_f64() * std::f64::consts::TAU;
        let mag = (-2.0 * u1.ln()).sqrt();
        apply_doppler(last, mag * u2.cos());
    }
    Ok(objects)
}
