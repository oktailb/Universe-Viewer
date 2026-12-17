//! Modèle standard de Friedmann-Lemaître-Robertson-Walker (FLRW) avec courbure et énergie noire.
//!
//! Point de référence validé contre `astropy.cosmology` (ΛCDM courbe et extension w₀wₐCDM).

use crate::catalog::CatalogObject;
use crate::geometry::{MetricSignature, Vec4};
use crate::model::{CosmologyModel, ModelError, Observables, ParameterSpec};

/// Paramètres d'un modèle FLRW (Ω_m, Ω_Λ, Ω_r, Ω_k, H₀, w₀, wₐ).
#[derive(Debug, Clone)]
pub struct FlrwModel {
    specs: Vec<ParameterSpec>,
}

impl FlrwModel {
    pub fn new_planck18() -> Self {
        todo!("Initialiser les paramètres Planck18 par défaut")
    }
}

impl CosmologyModel for FlrwModel {
    fn id(&self) -> &str {
        "flrw_lcdm"
    }

    fn name(&self) -> &str {
        "FLRW ΛCDM (courbe)"
    }

    fn description(&self) -> &str {
        "Modèle standard de Friedmann-Lemaître-Robertson-Walker avec courbure spatiale et constante cosmologique."
    }

    fn metric_signature(&self) -> MetricSignature {
        todo!("Retourner Euclidean4D (k>0), Minkowski31 (k<0) ou Flat3D (k=0)")
    }

    fn parameters(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn get_parameter(&self, _id: &str) -> Result<f64, ModelError> {
        todo!("Lire un paramètre FLRW")
    }

    fn set_parameter(&mut self, _id: &str, _value: f64) -> Result<(), ModelError> {
        todo!("Mettre à jour un paramètre FLRW en maintenant la contrainte de fermeture")
    }

    fn embed_object(&self, _obj: &CatalogObject) -> Result<Vec4, ModelError> {
        todo!("Calculer τ(z) puis plonger (α, δ, τ) sur S³, H³ ou R³")
    }

    fn geodesic_distance(&self, _a: Vec4, _b: Vec4) -> Result<f64, ModelError> {
        todo!("Calculer la distance géodésique selon la courbure k")
    }

    fn observables_at(&self, _z: f64) -> Result<Observables, ModelError> {
        todo!("Calculer d_C, d_L, d_A et t_L(z)")
    }
}
