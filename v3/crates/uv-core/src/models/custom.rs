//! Experimental cosmological model driven by user-supplied sandbox equations.

use crate::catalog::CatalogObject;
use crate::geometry::{MetricSignature, Vec4};
use crate::model::{CosmologyModel, ModelError, Observables, ParameterSpec};
use crate::sandbox::EquationProgram;

/// Dynamic model backed by a compiled [`EquationProgram`].
#[derive(Debug, Clone)]
pub struct CustomEquationModel {
    name_key: String,
    signature: MetricSignature,
    specs: Vec<ParameterSpec>,
    program: EquationProgram,
}

impl CustomEquationModel {
    pub fn from_program(
        _name_key: String,
        _signature: MetricSignature,
        _specs: Vec<ParameterSpec>,
        _program: EquationProgram,
    ) -> Self {
        todo!("Construct a dynamic model from an EquationProgram")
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
        &self.name_key
    }

    fn description(&self) -> &str {
        "model.sandbox.description"
    }

    fn metric_signature(&self) -> MetricSignature {
        self.signature
    }

    fn parameters(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn get_parameter(&self, _id: &str) -> Result<f64, ModelError> {
        todo!("Read a custom parameter")
    }

    fn set_parameter(&mut self, _id: &str, _value: f64) -> Result<(), ModelError> {
        todo!("Update a custom parameter")
    }

    fn embed_object(&self, _obj: &CatalogObject) -> Result<Vec4, ModelError> {
        todo!("Evaluate sandbox program to embed the object")
    }

    fn geodesic_distance(&self, _a: Vec4, _b: Vec4) -> Result<f64, ModelError> {
        todo!("Compute distance according to the chosen metric signature")
    }

    fn observables_at(&self, _z: f64) -> Result<Observables, ModelError> {
        todo!("Evaluate user-defined observables")
    }
}
