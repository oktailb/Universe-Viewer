//! Outils numériques : quadrature, abaques d'accélération et générateur isotrope.

use crate::catalog::CatalogObject;
use crate::model::{CosmologyModel, ModelError};

/// Options de quadrature numérique.
#[derive(Debug, Clone, Copy)]
pub struct QuadratureConfig {
    pub abs_tol: f64,
    pub rel_tol: f64,
    pub max_depth: usize,
}

/// Paramètres d'un cône d'observation pour la génération d'un catalogue synthétique isotrope.
#[derive(Debug, Clone, Copy)]
pub struct IsotropicConeConfig {
    pub count: usize,
    pub z_min: f64,
    pub z_max: f64,
    pub center_ra_rad: f64,
    pub center_dec_rad: f64,
    pub half_angle_rad: f64,
    pub seed: u64,
}

/// Intégration numérique 1D sur `[a, b]`.
pub fn integrate<F>(_f: F, _a: f64, _b: f64, _config: QuadratureConfig) -> Result<f64, ModelError>
where
    F: Fn(f64) -> Result<f64, ModelError>,
{
    todo!("Implémenter la méthode de quadrature numérique (ex. Gauss-Kronrod / Romberg adaptatif)")
}

/// Génère un échantillon homogène et isotrope dans un cône donné pour un modèle quelconque.
pub fn generate_isotropic_catalog(
    _model: &dyn CosmologyModel,
    _config: IsotropicConeConfig,
) -> Result<Vec<CatalogObject>, ModelError> {
    todo!(
        "Générer une distribution isotrope exacte sur S² et uniforme en volume comobile du modèle"
    )
}
