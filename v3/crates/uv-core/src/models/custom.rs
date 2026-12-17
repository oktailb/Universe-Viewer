//! Modèle expérimental piloté par des équations définies par l'utilisateur (mode Sandbox).

use crate::catalog::CatalogObject;
use crate::geometry::{MetricSignature, Vec4};
use crate::model::{CosmologyModel, ModelError, Observables, ParameterSpec};
use crate::sandbox::EquationProgram;

#[derive(Debug, Clone)]
pub struct CustomEquationModel {
    name: String,
    signature: MetricSignature,
    specs: Vec<ParameterSpec>,
    program: EquationProgram,
}

impl CustomEquationModel {
    pub fn from_program(
        _name: String,
        _signature: MetricSignature,
        _specs: Vec<ParameterSpec>,
        _program: EquationProgram,
    ) -> Self {
        todo!("Construire un modèle dynamique à partir d'un EquationProgram")
    }

    pub fn program(&self) -> &EquationProgram {
        &self.program
    }
}

impl CosmologyModel for CustomEquationModel {
    fn id(&self) -> &str {
        "sandbox_custom"
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        "Modèle cosmologique expérimental défini dynamiquement via des équations utilisateur."
    }

    fn metric_signature(&self) -> MetricSignature {
        self.signature
    }

    fn parameters(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn get_parameter(&self, _id: &str) -> Result<f64, ModelError> {
        todo!("Lire un paramètre personnalisé")
    }

    fn set_parameter(&mut self, _id: &str, _value: f64) -> Result<(), ModelError> {
        todo!("Modifier un paramètre personnalisé")
    }

    fn embed_object(&self, _obj: &CatalogObject) -> Result<Vec4, ModelError> {
        todo!("Évaluer le programme sandbox pour plonger l'objet")
    }

    fn geodesic_distance(&self, _a: Vec4, _b: Vec4) -> Result<f64, ModelError> {
        todo!("Calculer la distance selon la signature choisie")
    }

    fn observables_at(&self, _z: f64) -> Result<Observables, ModelError> {
        todo!("Évaluer les observables définis par l'utilisateur")
    }
}
