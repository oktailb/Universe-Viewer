//! Contrat abstrait pour un modèle cosmologique pluggable (FLRW ou alternatif).

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::catalog::CatalogObject;
use crate::geometry::{MetricSignature, Vec4};

/// Erreurs possibles lors de l'évaluation ou de la configuration d'un modèle.
#[derive(Debug, Error)]
pub enum ModelError {
    #[error("paramètre inconnu : {0}")]
    UnknownParameter(String),

    #[error("paramètre hors domaine : {name} = {value}")]
    OutOfRange { name: String, value: f64 },

    #[error("modèle non physique ou univers à rebond sur le domaine demandé")]
    InvalidDomain,

    #[error("erreur numérique : {0}")]
    Numerical(String),
}

/// Spécification déclarative d'un paramètre (permet à l'UI de générer les contrôles).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParameterSpec {
    pub id: String,
    pub label: String,
    pub symbol: String,
    pub unit: Option<String>,
    pub default_value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

/// Observables dérivés d'un objet à un redshift donné (optionnels selon la physique du modèle).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Observables {
    /// Distance comobile radiale (ou distance équivalente du modèle), en Mpc.
    pub comoving_distance_mpc: Option<f64>,
    /// Distance de luminosité d_L(z), en Mpc.
    pub luminosity_distance_mpc: Option<f64>,
    /// Distance de diamètre angulaire d_A(z), en Mpc.
    pub angular_diameter_distance_mpc: Option<f64>,
    /// Temps de regard en arrière t_L(z), en Gyr (None pour un univers statique).
    pub lookback_time_gyr: Option<f64>,
    /// Volume comobile cumulé V_C(z) à l'intérieur du redshift z, en Mpc³.
    pub comoving_volume_mpc3: Option<f64>,
}

/// Interface commune à tous les modèles d'univers (standards, alternatifs ou sandbox).
pub trait CosmologyModel: Send + Sync {
    /// Identifiant unique du modèle (ex. `"flrw_lcdm"`, `"tired_light"`, `"sandbox"`).
    fn id(&self) -> &str;

    /// Nom lisible pour l'interface.
    fn name(&self) -> &str;

    /// Description courte de la physique et des hypothèses du modèle.
    fn description(&self) -> &str;

    /// Signature métrique de l'espace de plongement 4D (S³, H³ ou R³).
    fn metric_signature(&self) -> MetricSignature;

    /// Liste déclarative des paramètres ajustables.
    fn parameters(&self) -> &[ParameterSpec];

    /// Lit la valeur courante d'un paramètre.
    fn get_parameter(&self, id: &str) -> Result<f64, ModelError>;

    /// Modifie un paramètre (et applique les contraintes internes éventuelles).
    fn set_parameter(&mut self, id: &str, value: f64) -> Result<(), ModelError>;

    /// Plonge un objet observé (RA, Dec, z) dans l'espace 4D du modèle.
    fn embed_object(&self, obj: &CatalogObject) -> Result<Vec4, ModelError>;

    /// Distance géodésique entre deux points plongés dans l'espace du modèle.
    fn geodesic_distance(&self, a: Vec4, b: Vec4) -> Result<f64, ModelError>;

    /// Calcule les observables cosmologiques à un redshift z.
    fn observables_at(&self, z: f64) -> Result<Observables, ModelError>;
}

/// Registre de modèles disponibles (utilisé par le mode A/B et l'UI).
#[derive(Default)]
pub struct ModelRegistry {
    models: Vec<Box<dyn CosmologyModel>>,
}

impl ModelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, _model: Box<dyn CosmologyModel>) {
        todo!("Enregistrer un modèle dans le registre")
    }

    pub fn get(&self, _id: &str) -> Option<&dyn CosmologyModel> {
        todo!("Récupérer un modèle par identifiant")
    }

    pub fn list_ids(&self) -> Vec<&str> {
        self.models.iter().map(|m| m.id()).collect()
    }
}
