//! Alternative tired-light model (static Euclidean universe without expansion).
//!
//! Designed for direct A/B comparison against expanding FLRW cosmologies.
//! In classic tired light, $d(z) = \frac{c}{H_0} \ln(1+z)$ and the Etherington
//! distance-duality relation is intentionally broken.

use crate::catalog::CatalogObject;
use crate::geometry::{MetricSignature, Vec4};
use crate::model::{CosmologyModel, ModelError, Observables, ParameterSpec};

/// Static tired-light cosmological model.
#[derive(Debug, Clone)]
pub struct TiredLightModel {
    specs: Vec<ParameterSpec>,
}

impl TiredLightModel {
    pub fn new() -> Self {
        todo!("Initialize tired-light parameters from external config")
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
        "model.tired_light.name"
    }

    fn description(&self) -> &str {
        "model.tired_light.description"
    }

    fn metric_signature(&self) -> MetricSignature {
        MetricSignature::Flat3D
    }

    fn parameters(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn get_parameter(&self, _id: &str) -> Result<f64, ModelError> {
        todo!("Read a tired-light parameter")
    }

    fn set_parameter(&mut self, _id: &str, _value: f64) -> Result<(), ModelError> {
        todo!("Update a tired-light parameter")
    }

    fn embed_object(&self, _obj: &CatalogObject) -> Result<Vec4, ModelError> {
        todo!("Embed (ra, dec, z) into R^3 using d(z)")
    }

    fn geodesic_distance(&self, _a: Vec4, _b: Vec4) -> Result<f64, ModelError> {
        todo!("Compute Euclidean distance in R^3")
    }

    fn observables_at(&self, _z: f64) -> Result<Observables, ModelError> {
        todo!("Compute d(z), d_L(z), d_A(z); lookback_time = None")
    }
}
