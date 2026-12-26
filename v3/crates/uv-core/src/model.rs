//! Abstract contract for pluggable cosmological models (FLRW, alternative, or sandbox).
//!
//! All user-facing labels, descriptions, units, and error messages are represented
//! exclusively as stable English i18n keys so `uv-core` remains UI- and locale-agnostic.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::catalog::CatalogObject;
use crate::geometry::{MetricSignature, Vec4};

/// Structured errors returned when configuring or evaluating a cosmological model.
///
/// Every variant maps to a stable i18n key via [`ModelError::i18n_key`] and optional
/// named interpolation arguments via [`ModelError::i18n_params`].
#[derive(Debug, Error)]
pub enum ModelError {
    /// Requested or modified parameter identifier does not exist on the model.
    #[error("error.model.unknown_parameter")]
    UnknownParameter(String),

    /// Parameter or coordinate value lies outside its valid physical/configured domain.
    #[error("error.model.out_of_range")]
    OutOfRange { name: String, value: f64 },

    /// Model is non-physical (e.g. bounce / $E^2(z) \le 0$) on the requested domain.
    #[error("error.model.invalid_domain")]
    InvalidDomain,

    /// Numerical failure identified by a stable i18n key and named parameters.
    #[error("{key}")]
    Numerical {
        key: &'static str,
        params: Vec<(&'static str, String)>,
    },

    /// Invalid runtime configuration identified by a stable i18n key and named parameters.
    #[error("{key}")]
    InvalidConfig {
        key: &'static str,
        params: Vec<(&'static str, String)>,
    },
}

impl ModelError {
    /// Creates a parameterless numerical error keyed by `key`.
    pub fn numerical(key: &'static str) -> Self {
        Self::Numerical {
            key,
            params: Vec::new(),
        }
    }

    /// Creates a numerical error keyed by `key` with named interpolation parameters.
    pub fn numerical_with(key: &'static str, params: Vec<(&'static str, String)>) -> Self {
        Self::Numerical { key, params }
    }

    /// Creates a configuration error keyed by `key` with named interpolation parameters.
    pub fn invalid_config(key: &'static str, params: Vec<(&'static str, String)>) -> Self {
        Self::InvalidConfig { key, params }
    }

    /// Returns the stable English i18n key corresponding to this error.
    pub fn i18n_key(&self) -> &'static str {
        match self {
            Self::UnknownParameter(_) => "error.model.unknown_parameter",
            Self::OutOfRange { .. } => "error.model.out_of_range",
            Self::InvalidDomain => "error.model.invalid_domain",
            Self::Numerical { key, .. } | Self::InvalidConfig { key, .. } => key,
        }
    }

    /// Returns named interpolation parameters associated with [`ModelError::i18n_key`].
    pub fn i18n_params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::UnknownParameter(name) => vec![("name", name.clone())],
            Self::OutOfRange { name, value } => {
                vec![("name", name.clone()), ("value", value.to_string())]
            }
            Self::InvalidDomain => Vec::new(),
            Self::Numerical { params, .. } | Self::InvalidConfig { params, .. } => params.clone(),
        }
    }
}

/// Declarative parameter metadata allowing UI, CLI, and WASM layers to share one schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterSpec {
    /// Stable programmatic parameter identifier (e.g. `"H0"`, `"Om0"`).
    pub id: String,
    /// Stable i18n key for the human-readable label (e.g. `"param.h0.label"`).
    pub label: String,
    /// Mathematical symbol (e.g. `"H₀"`, `"Ω_m"`).
    pub symbol: String,
    /// Optional i18n key for the physical unit (e.g. `"unit.km_s_mpc"`).
    pub unit: Option<String>,
    /// Default value (in the parameter's physical unit).
    pub default_value: f64,
    /// Inclusive lower bound.
    pub min: f64,
    /// Inclusive upper bound.
    pub max: f64,
    /// Suggested UI increment step.
    pub step: f64,
}

/// Cosmological observables evaluated at a given redshift $z$ (optional per model physics).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Observables {
    /// Radial comoving distance $D_C(z)$, in Mpc.
    pub comoving_distance_mpc: Option<f64>,
    /// Luminosity distance $D_L(z)$, in Mpc.
    pub luminosity_distance_mpc: Option<f64>,
    /// Angular diameter distance $D_A(z)$, in Mpc.
    pub angular_diameter_distance_mpc: Option<f64>,
    /// Lookback time $t_L(z)$, in Julian Gyr (`None` for static universes).
    pub lookback_time_gyr: Option<f64>,
    /// Full-sky ($4\pi\ \mathrm{sr}$) cumulative comoving volume $V_C(z)$, in $\mathrm{Mpc}^3$.
    pub comoving_volume_mpc3: Option<f64>,
}

/// Common interface implemented by all cosmological models (standard, alternative, sandbox).
pub trait CosmologyModel: Send + Sync {
    /// Unique stable model identifier (e.g. `"flrw_lcdm"`, `"tired_light"`, `"sandbox_custom"`).
    fn id(&self) -> &str;

    /// Stable i18n key for the model display name (e.g. `"model.flrw.name"`).
    fn name(&self) -> &str;

    /// Stable i18n key for the short physical description (e.g. `"model.flrw.description"`).
    fn description(&self) -> &str;

    /// Metric signature of the 4D embedding space ($S^3$, $H^3$, or $\mathbb{R}^3$).
    fn metric_signature(&self) -> MetricSignature;

    /// Declarative list of tunable model parameters.
    fn parameters(&self) -> &[ParameterSpec];

    /// Reads the current value of parameter `id`.
    fn get_parameter(&self, id: &str) -> Result<f64, ModelError>;

    /// Updates parameter `id` while preserving internal consistency constraints.
    fn set_parameter(&mut self, id: &str, value: f64) -> Result<(), ModelError>;

    /// Embeds an observed object $(\alpha, \delta, z)$ into the model's 4D comoving space.
    fn embed_object(&self, obj: &CatalogObject) -> Result<Vec4, ModelError>;

    /// Computes the geodesic distance between two embedded points, in Mpc.
    fn geodesic_distance(&self, a: Vec4, b: Vec4) -> Result<f64, ModelError>;

    /// Evaluates cosmological observables at redshift $z \ge 0$.
    fn observables_at(&self, z: f64) -> Result<Observables, ModelError>;

    /// Evaluates only the radial comoving distance $D_C(z)$ (in Mpc).
    ///
    /// Models with expensive secondary integrals (e.g. lookback time) should override this
    /// method to skip unused observables when evaluating distances over large catalogs.
    fn comoving_distance_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        Ok(self.observables_at(z)?.comoving_distance_mpc)
    }

    /// Evaluates the angular diameter distance $D_A(z)$ (in Mpc) given a precomputed
    /// radial comoving distance $D_C(z)$ (in Mpc) at redshift $z \ge 0$.
    ///
    /// Models with closed-form or precomputed $D_M(D_C)$ relations should override this
    /// to run in $O(1)$ per object across large catalogs.
    fn angular_diameter_distance_from_comoving(
        &self,
        z: f64,
        _comoving_distance_mpc: f64,
    ) -> Result<Option<f64>, ModelError> {
        Ok(self.observables_at(z)?.angular_diameter_distance_mpc)
    }

    /// Evaluates only the full-sky cumulative comoving volume $V_C(z)$ (in $\mathrm{Mpc}^3$).
    fn comoving_volume_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        Ok(self.observables_at(z)?.comoving_volume_mpc3)
    }

    /// Returns the comoving curvature radius $R_0$ (in Mpc), or `None` for flat spaces.
    fn curvature_radius(&self) -> Option<f64> {
        None
    }

    /// Evaluates the dimensionless Hubble expansion rate $E(z) = H(z)/H_0$, if defined by the model.
    fn dimensionless_hubble_at(&self, _z: f64) -> Result<Option<f64>, ModelError> {
        Ok(None)
    }

    /// Exports this model (with live parameter values) as an editable [`crate::config::CustomModelConfig`]
    /// template for the Sandbox or scientific report.
    fn export_custom_config(&self) -> Option<crate::config::CustomModelConfig> {
        None
    }

    /// Returns parameter IDs coupled by a closure relation (e.g. `["Om0", "Ode0", "Or0", "Ok0"]`).
    fn closure_parameters(&self) -> &'static [&'static str] {
        &[]
    }

    /// Returns the active absorbing parameter ID for the closure relation, if supported.
    fn closure_target(&self) -> Option<&str> {
        None
    }

    /// Selects which coupled parameter absorbs variations of the other closure parameters.
    fn set_closure_target(&mut self, id: &str) -> Result<(), ModelError> {
        Err(ModelError::UnknownParameter(id.to_string()))
    }

    /// Returns whether flat spatial geometry ($\Omega_k = 0$) is currently locked.
    fn is_flat_locked(&self) -> bool {
        false
    }

    /// Locks or unlocks flat spatial geometry ($\Omega_k = 0$) when supported by the model.
    fn set_flat_universe(&mut self, _flat: bool) -> Result<(), ModelError> {
        Ok(())
    }

    /// Returns the Hubble time $t_H = 1 / H_0$ in Julian Gyr, if the model has an expansion rate.
    fn hubble_time_gyr_opt(&self) -> Option<f64> {
        None
    }

    /// Embeds an object $(\alpha, \delta, z)$ using a precomputed radial comoving distance
    /// `comoving_distance_mpc` (in Mpc), avoiding redundant distance integration.
    fn embed_with_distance(
        &self,
        obj: &CatalogObject,
        comoving_distance_mpc: f64,
    ) -> Result<Vec4, ModelError> {
        let _ = comoving_distance_mpc;
        self.embed_object(obj)
    }

    /// Samples radial comoving distance $D_C(z)$ (in Mpc) at `steps + 1` uniform nodes
    /// across $[z_{\min}, z_{\max}]$.
    ///
    /// Integral-based models should override this to accumulate sub-interval quadratures
    /// in a single pass rather than re-integrating from $z = 0$ at every node.
    fn tabulate_comoving_distance(
        &self,
        z_min: f64,
        z_max: f64,
        steps: usize,
        _quadrature: crate::numerics::QuadratureConfig,
    ) -> Result<Vec<f64>, ModelError> {
        if steps == 0 {
            return Err(ModelError::numerical("error.numerical.invalid_table_steps"));
        }
        if !z_min.is_finite() || !z_max.is_finite() || z_min < 0.0 || z_max < z_min {
            return Err(ModelError::InvalidDomain);
        }
        let mut out = Vec::with_capacity(steps + 1);
        let span = z_max - z_min;
        for i in 0..=steps {
            let z = if i == steps {
                z_max
            } else {
                z_min + span * (i as f64 / steps as f64)
            };
            let d = self.comoving_distance_at(z)?.ok_or_else(|| {
                ModelError::numerical_with(
                    "error.diagnostics.missing_distance",
                    vec![("model_id", self.id().to_string())],
                )
            })?;
            out.push(d);
        }
        Ok(out)
    }
}

/// Registry of available cosmological models (used for A/B comparison and UI discovery).
#[derive(Default)]
pub struct ModelRegistry {
    models: Vec<Box<dyn CosmologyModel>>,
}

impl ModelRegistry {
    /// Creates an empty model registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a registry populated with all built-in standard and alternative cosmological models.
    pub fn with_default_models() -> Self {
        use crate::models::custom::CustomEquationModel;
        let mut registry = Self::new();
        registry.register(Box::new(crate::models::flrw::FlrwModel::new_planck18()));
        registry.register(Box::new(crate::models::tired_light::TiredLightModel::new()));
        registry.register(Box::new(CustomEquationModel::milne()));
        registry.register(Box::new(CustomEquationModel::rh_ct()));
        registry.register(Box::new(CustomEquationModel::einstein_de_sitter()));
        registry.register(Box::new(CustomEquationModel::de_sitter()));
        registry.register(Box::new(CustomEquationModel::radiation()));
        registry.register(Box::new(CustomEquationModel::dgp()));
        registry.register(Box::new(CustomEquationModel::chaplygin()));
        registry.register(Box::new(CustomEquationModel::cardassian()));
        registry.register(Box::new(CustomEquationModel::siv()));
        registry.register(Box::new(CustomEquationModel::cosmography()));
        registry.register(Box::new(CustomEquationModel::janus()));
        registry.register(Box::new(CustomEquationModel::vsl()));
        registry.register(Box::new(CustomEquationModel::bounce_torsion()));
        registry.register(Box::new(CustomEquationModel::mond_effective()));
        registry
    }

    /// Registers a model in the registry, replacing any existing entry with the same identifier.
    pub fn register(&mut self, model: Box<dyn CosmologyModel>) {
        if let Some(pos) = self.models.iter().position(|m| m.id() == model.id()) {
            self.models[pos] = model;
        } else {
            self.models.push(model);
        }
    }

    /// Looks up an immutable reference to a registered model by identifier.
    pub fn get(&self, id: &str) -> Option<&dyn CosmologyModel> {
        self.models.iter().find(|m| m.id() == id).map(AsRef::as_ref)
    }

    /// Looks up a mutable reference to a registered model by identifier.
    pub fn get_mut(&mut self, id: &str) -> Option<&mut (dyn CosmologyModel + 'static)> {
        self.models
            .iter_mut()
            .find(|m| m.id() == id)
            .map(AsMut::as_mut)
    }

    /// Lists all registered model identifiers in insertion order.
    pub fn list_ids(&self) -> Vec<&str> {
        self.models.iter().map(|m| m.id()).collect()
    }
}
