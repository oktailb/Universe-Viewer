//! Cosmological diagnostic curves, parameter planes, and A/B comparison metrics.
//!
//! All curve labels and error identifiers use stable English i18n keys resolved by the
//! presentation layer (`v3/config/i18n/`).

mod correlation;
mod curves;
mod histogram;
mod homogeneity;
mod omega_plane;

pub use correlation::{
    Correlation2DCell, Correlation2DReport, CorrelationBin, CorrelationOptions, CorrelationReport,
    RadialSelectionMode, compute_correlation_2d, compute_correlation_2d_with_options,
    compute_correlation_2d_with_topology, compute_correlation_xi,
    compute_correlation_xi_with_options, compute_correlation_xi_with_topology, pair_perp_para,
};
pub use curves::{
    compare_models_ab, compute_causal_cells, compute_distance_curve, compute_integrand_curve,
    compute_iso_age_curve, compute_iso_causal_cells_curve, compute_lookback_curve,
    compute_present_age_gyr, compute_scale_factor_curve, compute_spacetime_curve,
    summarize_distance_comparison,
};
pub use histogram::{RedshiftHistogram, RedshiftHistogramBin, compute_redshift_histogram};
pub use homogeneity::{
    RadialHomogeneityBin, RadialHomogeneityReport, SchmidtFluxConfig, compute_radial_homogeneity,
    compute_schmidt_v_vmax, compute_volume_distortion_curve,
};
pub use omega_plane::{
    OmegaPlaneCurves, compute_omega_plane_curves, omega_lambda_bounce, omega_lambda_recollapse,
};

use serde::{Deserialize, Serialize};

use crate::geometry::Point2D;

/// Minimum number of samples required to construct a diagnostic curve over $[0, z_{\max}]$.
const MIN_CURVE_SAMPLES: usize = 2;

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
