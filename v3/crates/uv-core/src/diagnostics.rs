//! Cosmological diagnostic curves, parameter planes, and A/B comparison metrics.

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::geometry::Point2D;
use crate::model::{CosmologyModel, ModelError};

/// Sampled 2D diagnostic curve (e.g. $a(t)$, $\tau(z)$, $1/\sqrt{P(a)}$, iso-age contour).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Curve2D {
    /// Stable i18n key or curve identifier.
    pub label: String,
    /// Ordered curve samples in plot coordinates.
    pub points: Vec<Point2D>,
}

/// Quantitative A/B comparison summary between two models evaluated on the same catalog.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComparisonReport {
    /// Identifier of model A.
    pub model_a_id: String,
    /// Identifier of model B.
    pub model_b_id: String,
    /// Number of catalog objects compared.
    pub object_count: usize,
    /// Mean relative distance discrepancy $\langle |d_A - d_B| / d_{\mathrm{ref}} \rangle$ (dimensionless).
    pub mean_relative_distance_diff: Option<f64>,
    /// Maximum relative distance discrepancy across the catalog (dimensionless).
    pub max_relative_distance_diff: Option<f64>,
}

/// Samples the distance curve $d(z)$ (in Mpc) over $[0, z_{\max}]$.
pub fn compute_distance_curve(
    _model: &dyn CosmologyModel,
    _z_max: f64,
    _samples: usize,
) -> Result<Curve2D, ModelError> {
    todo!("Sample the model distance curve")
}

/// Quantitatively compares two models A and B on the same observed catalog.
pub fn compare_models_ab(
    _catalog: &Catalog,
    _model_a: &dyn CosmologyModel,
    _model_b: &dyn CosmologyModel,
) -> Result<ComparisonReport, ModelError> {
    todo!("Compute A/B comparison metrics between two models")
}
