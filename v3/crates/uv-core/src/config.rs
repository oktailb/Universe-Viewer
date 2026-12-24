//! External runtime configuration schemas and validation for `uv-core`.
//!
//! Configuration files live under `v3/config/` as human-readable JSON so defaults,
//! numerical tolerances, and cosmological presets can be changed without recompiling.
//! All validation errors emit stable English i18n keys with named parameters.

use serde::{Deserialize, Serialize};

use crate::model::{ModelError, ParameterSpec};
use crate::numerics::QuadratureConfig;
use crate::tiles::TileConfig;

/// Embedded default numerical configuration sourced from `v3/config/numerics.json`.
pub const DEFAULT_NUMERICS_CONFIG_JSON: &str = include_str!("../../../config/numerics.json");

/// Embedded default SI/IAU physical constants sourced from `v3/config/constants.json`.
pub const DEFAULT_PHYSICAL_CONSTANTS_JSON: &str = include_str!("../../../config/constants.json");

/// Configurable SI and astronomical constants (loaded at runtime from `v3/config/constants.json`).
///
/// Externalizing these values keeps standard cosmology aligned with SI/IAU definitions while
/// allowing pedagogical experiments (e.g. varying $c$ to inspect its scaling on $D_C(z)$)
/// without recompiling.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PhysicalConstants {
    /// Speed of light in vacuum $c$, in $\mathrm{km\,s^{-1}}$ (SI exact default: `299792.458`).
    pub speed_of_light_km_s: f64,
    /// Number of kilometers per megaparsec (IAU 2012/2015 default), in km.
    pub megaparsec_in_km: f64,
    /// Seconds per Julian year ($365.25 \times 86\,400\ \mathrm{s}$, Astropy convention), in s.
    pub julian_year_in_seconds: f64,
    /// Number of years per gigayear, dimensionless (default: `1e9`).
    pub years_per_gyr: f64,
}

impl PhysicalConstants {
    /// Parses and validates [`PhysicalConstants`] from a JSON string.
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        let constants: Self = serde_json::from_str(json).map_err(|err| {
            ModelError::invalid_config("error.config.parse", vec![("detail", err.to_string())])
        })?;
        constants.validate()?;
        Ok(constants)
    }

    /// Loads and validates the embedded default constants from `v3/config/constants.json`.
    pub fn default_preset() -> Result<Self, ModelError> {
        Self::from_json(DEFAULT_PHYSICAL_CONSTANTS_JSON)
    }

    /// Validates that every constant is finite and strictly positive.
    pub fn validate(&self) -> Result<(), ModelError> {
        validate_positive_finite("speed_of_light_km_s", self.speed_of_light_km_s)?;
        validate_positive_finite("megaparsec_in_km", self.megaparsec_in_km)?;
        validate_positive_finite("julian_year_in_seconds", self.julian_year_in_seconds)?;
        validate_positive_finite("years_per_gyr", self.years_per_gyr)?;
        Ok(())
    }

    /// Seconds per Julian gigayear: `julian_year_in_seconds * years_per_gyr`, in s.
    pub fn julian_gyr_in_seconds(&self) -> f64 {
        self.julian_year_in_seconds * self.years_per_gyr
    }
}

/// Runtime configuration for numerical integration and volume-table sampling.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NumericsConfig {
    /// Adaptive Simpson quadrature settings.
    pub quadrature: QuadratureConfig,
    /// Number of uniform redshift intervals used to tabulate $V_C(z)$ (dimensionless, $\ge 1$).
    pub volume_table_steps: usize,
    /// Number of uniform redshift intervals used to tabulate $D_C(z)$ for batch catalogs ($\ge 1$).
    pub distance_table_steps: usize,
    /// Threshold $|\Omega_k| \le \epsilon_k$ below which spatial curvature is treated as flat.
    pub flat_curvature_epsilon: f64,
    /// Threshold $\chi < \chi_{\mathrm{eps}}$ below which Taylor series are used for $V_C(z)$.
    pub small_chi_taylor_threshold: f64,
    /// Camera-driven HEALPix $\times$ redshift tiling and LRU hysteresis parameters.
    #[serde(default)]
    pub tiling: TileConfig,
}

impl NumericsConfig {
    /// Parses and validates a [`NumericsConfig`] from a JSON string.
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        let cfg: Self = serde_json::from_str(json).map_err(|err| {
            ModelError::invalid_config("error.config.parse", vec![("detail", err.to_string())])
        })?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Loads and validates the embedded default configuration from `v3/config/numerics.json`.
    pub fn default_preset() -> Result<Self, ModelError> {
        Self::from_json(DEFAULT_NUMERICS_CONFIG_JSON)
    }

    /// Validates numerical invariants on all fields.
    pub fn validate(&self) -> Result<(), ModelError> {
        validate_quadrature(&self.quadrature)?;
        if self.volume_table_steps == 0 {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "volume_table_steps".to_string()),
                    ("value", self.volume_table_steps.to_string()),
                ],
            ));
        }
        if self.distance_table_steps == 0 {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "distance_table_steps".to_string()),
                    ("value", self.distance_table_steps.to_string()),
                ],
            ));
        }
        validate_positive_finite("flat_curvature_epsilon", self.flat_curvature_epsilon)?;
        validate_positive_finite(
            "small_chi_taylor_threshold",
            self.small_chi_taylor_threshold,
        )?;
        self.tiling.validate()?;
        Ok(())
    }
}

/// Validates adaptive quadrature tolerances and recursion depth.
pub fn validate_quadrature(quad: &QuadratureConfig) -> Result<(), ModelError> {
    validate_positive_finite("quadrature.abs_tol", quad.abs_tol)?;
    validate_positive_finite("quadrature.rel_tol", quad.rel_tol)?;
    if quad.max_depth == 0 {
        return Err(ModelError::invalid_config(
            "error.config.invalid_value",
            vec![
                ("name", "quadrature.max_depth".to_string()),
                ("value", quad.max_depth.to_string()),
            ],
        ));
    }
    Ok(())
}

/// Validates declarative parameter specs (`min <= default_value <= max`, finite bounds).
pub fn validate_parameter_specs(specs: &[ParameterSpec]) -> Result<(), ModelError> {
    for spec in specs {
        if !spec.min.is_finite()
            || !spec.max.is_finite()
            || !spec.default_value.is_finite()
            || !spec.step.is_finite()
            || spec.min > spec.max
            || spec.step <= 0.0
        {
            return Err(ModelError::invalid_config(
                "error.config.invalid_bounds",
                vec![
                    ("name", spec.id.clone()),
                    ("min", spec.min.to_string()),
                    ("max", spec.max.to_string()),
                ],
            ));
        }
        if spec.default_value < spec.min || spec.default_value > spec.max {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", spec.id.clone()),
                    ("value", spec.default_value.to_string()),
                ],
            ));
        }
    }
    Ok(())
}

/// Ensures a floating-point threshold is finite and strictly positive.
pub fn validate_positive_finite(name: &str, value: f64) -> Result<(), ModelError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(ModelError::invalid_config(
            "error.config.invalid_value",
            vec![("name", name.to_string()), ("value", value.to_string())],
        ));
    }
    Ok(())
}

/// Runtime preset configuration for an FLRW cosmological model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlrwConfig {
    /// Stable model identifier (e.g. `"flrw_lcdm"`).
    pub id: String,
    /// i18n key for the model display name.
    pub name_key: String,
    /// i18n key for the model scientific description.
    pub description_key: String,
    /// Threshold $|\Omega_k| \le \epsilon_k$ below which curvature is treated as flat.
    pub flat_curvature_epsilon: f64,
    /// Threshold $\chi < \chi_{\mathrm{eps}}$ below which Taylor expansions are used for $V_C(z)$.
    pub small_chi_taylor_threshold: f64,
    /// Adaptive Simpson quadrature settings for $D_C(z)$ and $t_L(z)$.
    pub quadrature: QuadratureConfig,
    /// Optional override of SI/IAU physical constants (defaults to `v3/config/constants.json`).
    #[serde(default)]
    pub constants: Option<PhysicalConstants>,
    /// Declarative parameter specifications and default values.
    pub parameters: Vec<ParameterSpec>,
}

impl FlrwConfig {
    /// Parses and validates an [`FlrwConfig`] from a JSON string.
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        let cfg: Self = serde_json::from_str(json).map_err(|err| {
            ModelError::invalid_config("error.config.parse", vec![("detail", err.to_string())])
        })?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Validates numerical thresholds, quadrature settings, optional constants, and parameter specs.
    pub fn validate(&self) -> Result<(), ModelError> {
        validate_positive_finite("flat_curvature_epsilon", self.flat_curvature_epsilon)?;
        validate_positive_finite(
            "small_chi_taylor_threshold",
            self.small_chi_taylor_threshold,
        )?;
        validate_quadrature(&self.quadrature)?;
        if let Some(constants) = &self.constants {
            constants.validate()?;
        }
        validate_parameter_specs(&self.parameters)
    }

    /// Looks up the default value of a required parameter by ID.
    pub fn required_default(&self, id: &str) -> Result<f64, ModelError> {
        find_required_default(&self.parameters, id)
    }
}

/// Shared lookup for a required parameter's default value in declarative specs.
fn find_required_default(parameters: &[ParameterSpec], id: &str) -> Result<f64, ModelError> {
    parameters
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.default_value)
        .ok_or_else(|| {
            ModelError::invalid_config(
                "error.config.missing_parameter",
                vec![("name", id.to_string())],
            )
        })
}

/// Runtime preset configuration for an equation-driven Sandbox or analytical model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomModelConfig {
    /// Stable model identifier (e.g. `"milne"`, `"rh_ct"`, `"einstein_de_sitter"`).
    pub id: String,
    /// i18n key for the model display name.
    pub name_key: String,
    /// i18n key for the model scientific description.
    pub description_key: String,
    /// Metric signature name: `"flat"`, `"closed"`, or `"open"`.
    pub signature: String,
    /// Spatial curvature density parameter $\Omega_k$ (negative for `"closed"`, positive for `"open"`).
    #[serde(default)]
    pub curvature_ok0: Option<f64>,
    /// Optional explicit comoving curvature radius $R_0$ in Mpc for `"open"`/`"closed"` models
    /// (allows curved direct-distance models without declaring `H0`).
    #[serde(default)]
    pub curvature_radius_mpc: Option<f64>,
    /// Optional expression for the dimensionless Hubble rate $E(z) = H(z)/H_0$.
    #[serde(default)]
    pub hubble_expr: Option<String>,
    /// Optional closed-form expression for radial comoving distance $d(z)$, in Mpc.
    #[serde(default)]
    pub distance_expr: Option<String>,
    /// Optional override for luminosity distance $d_L(z)$, in Mpc.
    #[serde(default)]
    pub luminosity_distance_expr: Option<String>,
    /// Optional override for angular diameter distance $d_A(z)$, in Mpc.
    #[serde(default)]
    pub angular_diameter_distance_expr: Option<String>,
    /// Optional override for lookback time $t_L(z)$, in Gyr.
    #[serde(default)]
    pub lookback_time_expr: Option<String>,
    /// Optional override for full-sky comoving volume $V_C(z)$, in $\mathrm{Mpc}^3$.
    #[serde(default)]
    pub comoving_volume_expr: Option<String>,
    /// Optional local speed-of-light law $c(z)$ in km/s coupling only into radial distance integrals.
    #[serde(default)]
    pub speed_of_light_expr: Option<String>,
    /// Optional Etherington duality violation exponent $\eta(z)$ yielding $D_L = (1+z)^{1+\eta(z)} D_M$.
    #[serde(default)]
    pub etherington_eta_expr: Option<String>,
    /// Optional override for the 4D embedding $x$ coordinate, in Mpc.
    #[serde(default)]
    pub embed_x_expr: Option<String>,
    /// Optional override for the 4D embedding $y$ coordinate, in Mpc.
    #[serde(default)]
    pub embed_y_expr: Option<String>,
    /// Optional override for the 4D embedding $z$ coordinate, in Mpc.
    #[serde(default)]
    pub embed_z_expr: Option<String>,
    /// Optional override for the 4D embedding $t$ coordinate, in Mpc.
    #[serde(default)]
    pub embed_t_expr: Option<String>,
    /// Optional quadrature override (defaults to `v3/config/numerics.json`).
    #[serde(default)]
    pub quadrature: Option<QuadratureConfig>,
    /// Optional small-$\chi$ Taylor threshold override (defaults to `v3/config/numerics.json`).
    #[serde(default)]
    pub small_chi_taylor_threshold: Option<f64>,
    /// Optional override of SI/IAU physical constants (defaults to `v3/config/constants.json`).
    #[serde(default)]
    pub constants: Option<PhysicalConstants>,
    /// Declarative parameter specifications and default values.
    pub parameters: Vec<ParameterSpec>,
}

impl CustomModelConfig {
    /// Parses and validates a [`CustomModelConfig`] from a JSON string.
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        let cfg: Self = serde_json::from_str(json).map_err(|err| {
            ModelError::invalid_config("error.config.parse", vec![("detail", err.to_string())])
        })?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Serializes this [`CustomModelConfig`] as human-readable JSON for export and sharing.
    pub fn to_json_pretty(&self) -> Result<String, ModelError> {
        serde_json::to_string_pretty(self).map_err(|err| {
            ModelError::invalid_config("error.config.parse", vec![("detail", err.to_string())])
        })
    }

    /// Validates signature, curvature sign, expression presence, optional numerics/constants, and parameters.
    pub fn validate(&self) -> Result<(), ModelError> {
        match self.signature.as_str() {
            "flat" => {
                if let Some(ok0) = self.curvature_ok0
                    && (!ok0.is_finite() || ok0 != 0.0)
                {
                    return Err(ModelError::invalid_config(
                        "error.config.invalid_value",
                        vec![
                            ("name", "curvature_ok0".to_string()),
                            ("value", ok0.to_string()),
                        ],
                    ));
                }
                if let Some(r0) = self.curvature_radius_mpc {
                    return Err(ModelError::invalid_config(
                        "error.config.invalid_value",
                        vec![
                            ("name", "curvature_radius_mpc".to_string()),
                            ("value", r0.to_string()),
                        ],
                    ));
                }
            }
            "closed" => {
                let ok0 = self.curvature_ok0.unwrap_or(-1.0);
                if !ok0.is_finite() || ok0 >= 0.0 {
                    return Err(ModelError::invalid_config(
                        "error.config.invalid_value",
                        vec![
                            ("name", "curvature_ok0".to_string()),
                            ("value", ok0.to_string()),
                        ],
                    ));
                }
                if let Some(r0) = self.curvature_radius_mpc {
                    validate_positive_finite("curvature_radius_mpc", r0)?;
                }
            }
            "open" => {
                let ok0 = self.curvature_ok0.unwrap_or(1.0);
                if !ok0.is_finite() || ok0 <= 0.0 {
                    return Err(ModelError::invalid_config(
                        "error.config.invalid_value",
                        vec![
                            ("name", "curvature_ok0".to_string()),
                            ("value", ok0.to_string()),
                        ],
                    ));
                }
                if let Some(r0) = self.curvature_radius_mpc {
                    validate_positive_finite("curvature_radius_mpc", r0)?;
                }
            }
            other => {
                return Err(ModelError::invalid_config(
                    "error.config.invalid_value",
                    vec![
                        ("name", "signature".to_string()),
                        ("value", other.to_string()),
                    ],
                ));
            }
        }
        let is_present =
            |expr: &Option<String>| expr.as_deref().is_some_and(|s| !s.trim().is_empty());
        let has_any_primary = is_present(&self.hubble_expr)
            || is_present(&self.distance_expr)
            || is_present(&self.embed_x_expr)
            || is_present(&self.embed_y_expr)
            || is_present(&self.embed_z_expr)
            || is_present(&self.embed_t_expr);
        if !has_any_primary {
            return Err(ModelError::invalid_config(
                "error.config.invalid_value",
                vec![
                    ("name", "hubble_expr".to_string()),
                    ("value", "empty".to_string()),
                ],
            ));
        }
        if let Some(quad) = &self.quadrature {
            validate_quadrature(quad)?;
        }
        if let Some(threshold) = self.small_chi_taylor_threshold {
            validate_positive_finite("small_chi_taylor_threshold", threshold)?;
        }
        if let Some(constants) = &self.constants {
            constants.validate()?;
        }
        validate_parameter_specs(&self.parameters)?;
        let needs_h0 = is_present(&self.hubble_expr)
            || (self.signature != "flat" && self.curvature_radius_mpc.is_none());
        if needs_h0 {
            let _ = find_required_default(&self.parameters, "H0")?;
        }
        Ok(())
    }

    /// Looks up the default value of a required parameter by ID.
    pub fn required_default(&self, id: &str) -> Result<f64, ModelError> {
        find_required_default(&self.parameters, id)
    }
}

/// Runtime preset configuration for a static tired-light cosmological model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TiredLightConfig {
    /// Stable model identifier (e.g. `"tired_light"`).
    pub id: String,
    /// i18n key for the model display name.
    pub name_key: String,
    /// i18n key for the model scientific description.
    pub description_key: String,
    /// Optional override of SI/IAU physical constants (defaults to `v3/config/constants.json`).
    #[serde(default)]
    pub constants: Option<PhysicalConstants>,
    /// Declarative parameter specifications and default values.
    pub parameters: Vec<ParameterSpec>,
}

impl TiredLightConfig {
    /// Parses and validates a [`TiredLightConfig`] from a JSON string.
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        let cfg: Self = serde_json::from_str(json).map_err(|err| {
            ModelError::invalid_config("error.config.parse", vec![("detail", err.to_string())])
        })?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Validates optional physical constants and parameter specifications.
    pub fn validate(&self) -> Result<(), ModelError> {
        if let Some(constants) = &self.constants {
            constants.validate()?;
        }
        validate_parameter_specs(&self.parameters)
    }

    /// Looks up the default value of a required parameter by ID.
    pub fn required_default(&self, id: &str) -> Result<f64, ModelError> {
        find_required_default(&self.parameters, id)
    }
}
