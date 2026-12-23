//! Alternative tired-light model (static Euclidean universe without expansion).
//!
//! Designed for direct A/B comparison against expanding FLRW cosmologies.
//!
//! # Equations
//! In the classic static Euclidean tired-light model, photon energy decays exponentially
//! with propagation distance ($1 + z = e^{H_0 d / c}$):
//!
//! - Distance: $d(z) = \frac{c}{H_0} \ln(1 + z)$ (Mpc)
//! - Luminosity distance (energy loss only, no time dilation): $d_L(z) = \sqrt{1 + z}\,d(z)$ (Mpc)
//! - Angular diameter distance (static Euclidean geometry): $d_A(z) = d(z)$ (Mpc)
//! - Cumulative volume: $V_C(z) = \frac{4}{3}\pi d(z)^3$ ($\mathrm{Mpc}^3$)
//! - Lookback time: `None` (no cosmic expansion origin)
//!
//! Notice that the Etherington distance-duality relation $d_L = (1+z)^2 d_A$ is intentionally
//! broken, providing a direct observational discriminator against FLRW models.
//!
//! # References
//! - Zwicky, F. (1929), *On the Red Shift of Spectral Lines through Interstellar Space*, PNAS 15(10), 773–779.
//! - Peebles, P. J. E. (1993), *Principles of Physical Cosmology*, Princeton University Press.

use crate::catalog::CatalogObject;
use crate::config::{CustomModelConfig, PhysicalConstants, TiredLightConfig};
use crate::geometry::{
    MetricSignature, Vec4, comoving_volume_full_sky, embed_spherical_comoving, geodesic_distance_4d,
};
use crate::model::{CosmologyModel, ModelError, Observables, ParameterSpec};

/// Embedded default tired-light preset loaded from `v3/config/models/tired_light.json`.
pub const DEFAULT_TIRED_LIGHT_JSON: &str =
    include_str!("../../../../config/models/tired_light.json");

/// Hubble constant parameter ID shared by config and accessors.
const PARAM_H0: &str = "H0";

/// Static tired-light cosmological model.
#[derive(Debug, Clone)]
pub struct TiredLightModel {
    id: String,
    name_key: String,
    description_key: String,
    specs: Vec<ParameterSpec>,
    constants: PhysicalConstants,
    h0: f64,
}

impl TiredLightModel {
    /// Builds a [`TiredLightModel`] from a validated runtime [`TiredLightConfig`].
    pub fn from_config(config: TiredLightConfig) -> Result<Self, ModelError> {
        let constants = match config.constants {
            Some(c) => {
                c.validate()?;
                c
            }
            None => PhysicalConstants::default_preset()?,
        };
        Self::from_config_with_constants(config, constants)
    }

    /// Builds a [`TiredLightModel`] with explicit [`PhysicalConstants`].
    pub fn from_config_with_constants(
        config: TiredLightConfig,
        constants: PhysicalConstants,
    ) -> Result<Self, ModelError> {
        config.validate()?;
        constants.validate()?;
        let h0 = config.required_default(PARAM_H0)?;
        Ok(Self {
            id: config.id,
            name_key: config.name_key,
            description_key: config.description_key,
            specs: config.parameters,
            constants,
            h0,
        })
    }

    /// Parses a JSON preset configuration at runtime without recompiling.
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        let config = TiredLightConfig::from_json(json)?;
        Self::from_config(config)
    }

    /// Instantiates the default tired-light preset from `v3/config/models/tired_light.json`.
    pub fn new() -> Self {
        Self::from_json(DEFAULT_TIRED_LIGHT_JSON)
            .expect("embedded v3/config/models/tired_light.json must be valid")
    }

    /// Returns the physical constants currently bound to this model.
    pub fn constants(&self) -> &PhysicalConstants {
        &self.constants
    }

    /// Replaces the physical constants at runtime after validation.
    pub fn set_constants(&mut self, constants: PhysicalConstants) -> Result<(), ModelError> {
        constants.validate()?;
        self.constants = constants;
        Ok(())
    }

    /// Static distance-redshift law $d(z) = \frac{c}{H_0} \ln(1 + z)$, in Mpc.
    ///
    /// Uses `ln_1p` for numerical accuracy near $z = 0$.
    fn distance_mpc(&self, z: f64) -> f64 {
        (self.constants.speed_of_light_km_s / self.h0) * z.ln_1p()
    }
}

impl Default for TiredLightModel {
    fn default() -> Self {
        Self::new()
    }
}

impl CosmologyModel for TiredLightModel {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name_key
    }

    fn description(&self) -> &str {
        &self.description_key
    }

    fn metric_signature(&self) -> MetricSignature {
        MetricSignature::Flat3D
    }

    fn parameters(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn get_parameter(&self, id: &str) -> Result<f64, ModelError> {
        match id {
            PARAM_H0 => Ok(self.h0),
            _ => Err(ModelError::UnknownParameter(id.to_string())),
        }
    }

    fn set_parameter(&mut self, id: &str, value: f64) -> Result<(), ModelError> {
        if !value.is_finite() {
            return Err(ModelError::OutOfRange {
                name: id.to_string(),
                value,
            });
        }
        let spec = self
            .specs
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| ModelError::UnknownParameter(id.to_string()))?;
        if value < spec.min || value > spec.max {
            return Err(ModelError::OutOfRange {
                name: id.to_string(),
                value,
            });
        }
        match id {
            PARAM_H0 => {
                self.h0 = value;
                Ok(())
            }
            _ => Err(ModelError::UnknownParameter(id.to_string())),
        }
    }

    fn embed_object(&self, obj: &CatalogObject) -> Result<Vec4, ModelError> {
        if !obj.redshift.is_finite() || obj.redshift < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: obj.redshift,
            });
        }
        let d = self.distance_mpc(obj.redshift);
        self.embed_with_distance(obj, d)
    }

    fn embed_with_distance(
        &self,
        obj: &CatalogObject,
        comoving_distance_mpc: f64,
    ) -> Result<Vec4, ModelError> {
        if !obj.redshift.is_finite() || obj.redshift < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: obj.redshift,
            });
        }
        if !comoving_distance_mpc.is_finite() || comoving_distance_mpc < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "d".to_string(),
                value: comoving_distance_mpc,
            });
        }
        let d = comoving_distance_mpc;
        embed_spherical_comoving(obj.ra_rad, obj.dec_rad, d, MetricSignature::Flat3D, None)
    }

    fn geodesic_distance(&self, a: Vec4, b: Vec4) -> Result<f64, ModelError> {
        geodesic_distance_4d(a, b, MetricSignature::Flat3D, None)
    }

    fn observables_at(&self, z: f64) -> Result<Observables, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: z,
            });
        }
        let d = self.distance_mpc(z);
        let d_l = (1.0 + z).sqrt() * d;
        let d_a = d;
        let volume = comoving_volume_full_sky(d, MetricSignature::Flat3D, None, 0.0)?;
        Ok(Observables {
            comoving_distance_mpc: Some(d),
            luminosity_distance_mpc: Some(d_l),
            angular_diameter_distance_mpc: Some(d_a),
            lookback_time_gyr: None,
            comoving_volume_mpc3: Some(volume),
        })
    }

    fn comoving_distance_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: z,
            });
        }
        Ok(Some(self.distance_mpc(z)))
    }

    fn angular_diameter_distance_from_comoving(
        &self,
        z: f64,
        comoving_distance_mpc: f64,
    ) -> Result<Option<f64>, ModelError> {
        if !z.is_finite()
            || z < 0.0
            || !comoving_distance_mpc.is_finite()
            || comoving_distance_mpc < 0.0
        {
            return Err(ModelError::InvalidDomain);
        }
        Ok(Some(comoving_distance_mpc))
    }

    fn comoving_volume_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: z,
            });
        }
        let d = self.distance_mpc(z);
        Ok(Some(comoving_volume_full_sky(
            d,
            MetricSignature::Flat3D,
            None,
            0.0,
        )?))
    }

    fn export_custom_config(&self) -> Option<CustomModelConfig> {
        let mut specs = self.specs.clone();
        if let Some(h0_spec) = specs.iter_mut().find(|s| s.id == PARAM_H0) {
            h0_spec.default_value = self.h0;
        }
        Some(CustomModelConfig {
            id: self.id.clone(),
            name_key: self.name_key.clone(),
            description_key: self.description_key.clone(),
            signature: "flat".to_string(),
            curvature_ok0: None,
            curvature_radius_mpc: None,
            hubble_expr: None,
            distance_expr: Some("(c / H0) * ln(1 + z)".to_string()),
            luminosity_distance_expr: Some("sqrt(1 + z) * d".to_string()),
            angular_diameter_distance_expr: Some("d".to_string()),
            lookback_time_expr: None,
            comoving_volume_expr: Some("(4 / 3) * pi * d^3".to_string()),
            speed_of_light_expr: None,
            etherington_eta_expr: None,
            embed_x_expr: None,
            embed_y_expr: None,
            embed_z_expr: None,
            embed_t_expr: None,
            quadrature: None,
            small_chi_taylor_threshold: None,
            constants: Some(self.constants),
            parameters: specs,
        })
    }
}
