//! Modèle alternatif de lumière fatiguée (univers statique, sans expansion).
//!
//! Exemple de modèle non-FLRW destiné à la confrontation A/B avec les observations.

use crate::catalog::CatalogObject;
use crate::geometry::{MetricSignature, Vec4};
use crate::model::{CosmologyModel, ModelError, Observables, ParameterSpec};

#[derive(Debug, Clone)]
pub struct TiredLightModel {
    specs: Vec<ParameterSpec>,
}

impl TiredLightModel {
    pub fn new() -> Self {
        todo!("Initialiser les paramètres du modèle de lumière fatiguée")
    }
}

impl Default for TiredLightModel {
    fn default() -> Self {
        Self::new()
    }
}

impl CosmologyModel for TiredLightModel {
    fn id(&self) -> &str {
        "tired_light"
    }

    fn name(&self) -> &str {
        "Lumière fatiguée (statique)"
    }

    fn description(&self) -> &str {
        "Univers euclidien statique avec perte d'énergie des photons en fonction de la distance."
    }

    fn metric_signature(&self) -> MetricSignature {
        MetricSignature::Flat3D
    }

    fn parameters(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn get_parameter(&self, _id: &str) -> Result<f64, ModelError> {
        todo!("Lire un paramètre du modèle lumière fatiguée")
    }

    fn set_parameter(&mut self, _id: &str, _value: f64) -> Result<(), ModelError> {
        todo!("Modifier un paramètre du modèle lumière fatiguée")
    }

    fn embed_object(&self, _obj: &CatalogObject) -> Result<Vec4, ModelError> {
        todo!("Projeter (α, δ, z) dans R³ selon d(z)")
    }

    fn geodesic_distance(&self, _a: Vec4, _b: Vec4) -> Result<f64, ModelError> {
        todo!("Distance euclidienne dans R³")
    }

    fn observables_at(&self, _z: f64) -> Result<Observables, ModelError> {
        todo!("Calculer d(z), d_L(z), d_A(z) ; lookback_time = None")
    }
}
