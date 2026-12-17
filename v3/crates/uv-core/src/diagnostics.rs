//! Courbes de diagnostic cosmologique, plans de paramètres et métriques de comparaison A/B.

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::geometry::Point2D;
use crate::model::{CosmologyModel, ModelError};

/// Courbe 2D échantillonnée (ex. a(t), τ(z), 1/√P(a), courbe iso-âge).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Curve2D {
    pub label: String,
    pub points: Vec<Point2D>,
}

/// Résumé quantitatif de comparaison A/B entre deux modèles sur un même catalogue.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComparisonReport {
    pub model_a_id: String,
    pub model_b_id: String,
    pub object_count: usize,
    pub mean_relative_distance_diff: Option<f64>,
    pub max_relative_distance_diff: Option<f64>,
}

/// Calcule la courbe τ(z) / d(z) sur `[0, z_max]`.
pub fn compute_distance_curve(
    _model: &dyn CosmologyModel,
    _z_max: f64,
    _samples: usize,
) -> Result<Curve2D, ModelError> {
    todo!("Échantillonner la courbe de distance du modèle")
}

/// Compare quantitativement deux modèles A et B sur un même catalogue d'observations.
pub fn compare_models_ab(
    _catalog: &Catalog,
    _model_a: &dyn CosmologyModel,
    _model_b: &dyn CosmologyModel,
) -> Result<ComparisonReport, ModelError> {
    todo!("Calculer les métriques de confrontation A/B entre deux modèles")
}
