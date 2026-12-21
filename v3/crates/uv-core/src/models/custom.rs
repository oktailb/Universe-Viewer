//! Dynamic cosmological model driven by sandbox-compiled equations.
//!
//! Supports both:
//! - Expansion-rate expressions $E(z) = H(z)/H_0$, integrated numerically via adaptive Simpson
//!   quadrature to obtain $D_C(z) = D_H \int_0^z \frac{dz'}{E(z')}$ and
//!   $t_L(z) = t_H \int_0^z \frac{dz'}{(1+z') E(z')}$ (with $D_H = c / H_0$).
//! - Closed-form distance expressions $d(z)$ (in Mpc), for static or phenomenological models
//!   (e.g. tired light), where lookback time is `None`.
//!
//! Spatial curvature is selected through [`MetricSignature`] and $\Omega_k$:
//! - Flat ($\mathbb{R}^3$, $\Omega_k = 0$): $D_M = D_C$, $V_C = \frac{4}{3}\pi D_C^3$.
//! - Open ($H^3 \subset \mathbb{R}^{3,1}$, $\Omega_k > 0$):
//!   $R_0 = D_H / \sqrt{\Omega_k}$, $D_M = R_0 \sinh(D_C / R_0)$,
//!   $V_C = 2\pi R_0^3 (\sinh\chi\cosh\chi - \chi)$.
//! - Closed ($S^3 \subset \mathbb{R}^4$, $\Omega_k < 0$):
//!   $R_0 = D_H / \sqrt{|\Omega_k|}$, $D_M = R_0 \sin(D_C / R_0)$,
//!   $V_C = 2\pi R_0^3 (\chi - \sin\chi\cos\chi)$.
//!
//! For $\chi < \chi_{\mathrm{eps}}$, a 9th-order Taylor expansion prevents catastrophic cancellation
//! in $V_C(z)$ near spatial flatness.
//!
//! # References
//! - Hogg, D. W. (1999), *Distance measures in cosmology*, arXiv:astro-ph/9905116, §4, §7.
//! - Milne, E. A. (1935), *Relativity, Gravitation and World-Structure*, Oxford University Press.
//! - Melia, F. & Shevchuk, A. S. H. (2012), *The $R_h = ct$ universe*, MNRAS 419(3), 2579–2586.

use std::collections::BTreeMap;

use crate::catalog::CatalogObject;
use crate::config::{CustomModelConfig, NumericsConfig, PhysicalConstants};
use crate::geometry::{MetricSignature, Vec4};
use crate::model::{CosmologyModel, ModelError, Observables, ParameterSpec};
use crate::numerics::{QuadratureConfig, integrate, tabulate_integral};
use crate::sandbox::{EquationProgram, EquationSource, SandboxError};

/// Embedded Milne preset loaded from `v3/config/models/milne.json`.
pub const DEFAULT_MILNE_JSON: &str = include_str!("../../../../config/models/milne.json");
/// Embedded $R_h = ct$ preset loaded from `v3/config/models/rh_ct.json`.
pub const DEFAULT_RH_CT_JSON: &str = include_str!("../../../../config/models/rh_ct.json");
/// Embedded Einstein–de Sitter preset loaded from `v3/config/models/einstein_de_sitter.json`.
pub const DEFAULT_EDS_JSON: &str =
    include_str!("../../../../config/models/einstein_de_sitter.json");

/// Default identifier assigned when building a model directly via [`CustomEquationModel::from_program`].
pub const SANDBOX_MODEL_ID: &str = "sandbox_custom";
/// Hubble constant parameter ID exposed to user equations as `H0`.
const PARAM_H0: &str = "H0";
/// Redshift variable name bound in equation evaluation contexts.
const VAR_REDSHIFT: &str = "z";
/// Comoving distance variable name bound in observable & embedding contexts (Mpc).
const VAR_DISTANCE: &str = "d";
/// Right ascension variable name bound in 4D embedding contexts (rad).
const VAR_RA: &str = "ra";
/// Declination variable name bound in 4D embedding contexts (rad).
const VAR_DEC: &str = "dec";
/// Apparent magnitude variable name bound in 4D embedding contexts (defaults to 0 when absent).
const VAR_MAG: &str = "mag";
/// Speed-of-light variable name bound in equation evaluation contexts (km/s).
const VAR_SPEED_OF_LIGHT: &str = "c";

/// Volume factor for a flat Euclidean sphere: $V = \frac{4}{3}\pi D_C^3$.
const FLAT_VOLUME_SPHERE_FACTOR: f64 = 4.0 / 3.0;
/// Full-sky volume prefactor for curved FLRW manifolds: $V = 2\pi R_0^3 (\dots)$.
const CURVED_VOLUME_FACTOR: f64 = 2.0 * std::f64::consts::PI;
/// Taylor coefficient $c_3 = 2/3$ of $\sinh\chi\cosh\chi - \chi = \sum_{n\ge 1} \frac{2^{2n}}{(2n+1)!}\chi^{2n+1}$.
const VOLUME_TAYLOR_C3: f64 = 2.0 / 3.0;
/// Taylor coefficient $c_5 = 2/15$ (3rd-to-5th-order curvature correction).
const VOLUME_TAYLOR_C5: f64 = 2.0 / 15.0;
/// Taylor coefficient $c_7 = 4/315$.
const VOLUME_TAYLOR_C7: f64 = 4.0 / 315.0;
/// Taylor coefficient $c_9 = 2/2835$.
const VOLUME_TAYLOR_C9: f64 = 2.0 / 2835.0;

fn map_sandbox_error(err: SandboxError) -> ModelError {
    ModelError::numerical_with(err.i18n_key(), err.i18n_params())
}

fn parse_signature(name: &str) -> Result<MetricSignature, ModelError> {
    match name {
        "flat" => Ok(MetricSignature::Flat3D),
        "closed" => Ok(MetricSignature::Euclidean4D),
        "open" => Ok(MetricSignature::Minkowski31),
        other => Err(ModelError::invalid_config(
            "error.config.invalid_value",
            vec![
                ("name", "signature".to_string()),
                ("value", other.to_string()),
            ],
        )),
    }
}

/// Dynamic cosmological model backed by a compiled [`EquationProgram`].
#[derive(Debug, Clone)]
pub struct CustomEquationModel {
    id: String,
    name_key: String,
    description_key: String,
    signature: MetricSignature,
    curvature_ok0: f64,
    specs: Vec<ParameterSpec>,
    values: BTreeMap<String, f64>,
    program: EquationProgram,
    quadrature: QuadratureConfig,
    small_chi_taylor_threshold: f64,
    constants: PhysicalConstants,
}

impl CustomEquationModel {
    /// Constructs a dynamic model from a compiled [`EquationProgram`] using default constants and quadrature.
    pub fn from_program(
        name_key: String,
        signature: MetricSignature,
        specs: Vec<ParameterSpec>,
        program: EquationProgram,
    ) -> Self {
        let numerics = NumericsConfig::default_preset()
            .expect("embedded v3/config/numerics.json must be valid");
        let constants = PhysicalConstants::default_preset()
            .expect("embedded v3/config/constants.json must be valid");
        let curvature_ok0 = match signature {
            MetricSignature::Flat3D => 0.0,
            MetricSignature::Euclidean4D => -1.0,
            MetricSignature::Minkowski31 => 1.0,
        };
        let values = specs
            .iter()
            .map(|spec| (spec.id.clone(), spec.default_value))
            .collect();
        Self {
            id: SANDBOX_MODEL_ID.to_string(),
            name_key,
            description_key: "model.sandbox.description".to_string(),
            signature,
            curvature_ok0,
            specs,
            values,
            program,
            quadrature: numerics.quadrature,
            small_chi_taylor_threshold: numerics.small_chi_taylor_threshold,
            constants,
        }
    }

    /// Builds a [`CustomEquationModel`] from a validated runtime [`CustomModelConfig`].
    pub fn from_config(config: CustomModelConfig) -> Result<Self, ModelError> {
        config.validate()?;
        let signature = parse_signature(&config.signature)?;
        let numerics = NumericsConfig::default_preset()?;
        let constants = match config.constants {
            Some(c) => c,
            None => PhysicalConstants::default_preset()?,
        };
        let curvature_ok0 = match signature {
            MetricSignature::Flat3D => 0.0,
            MetricSignature::Euclidean4D => config.curvature_ok0.unwrap_or(-1.0),
            MetricSignature::Minkowski31 => config.curvature_ok0.unwrap_or(1.0),
        };
        let program = EquationProgram::compile(EquationSource {
            hubble_expr: config.hubble_expr,
            distance_expr: config.distance_expr,
            luminosity_distance_expr: config.luminosity_distance_expr,
            angular_diameter_distance_expr: config.angular_diameter_distance_expr,
            lookback_time_expr: config.lookback_time_expr,
            comoving_volume_expr: config.comoving_volume_expr,
            embed_x_expr: config.embed_x_expr,
            embed_y_expr: config.embed_y_expr,
            embed_z_expr: config.embed_z_expr,
            embed_t_expr: config.embed_t_expr,
        })
        .map_err(map_sandbox_error)?;
        let values = config
            .parameters
            .iter()
            .map(|spec| (spec.id.clone(), spec.default_value))
            .collect();
        Ok(Self {
            id: config.id,
            name_key: config.name_key,
            description_key: config.description_key,
            signature,
            curvature_ok0,
            specs: config.parameters,
            values,
            program,
            quadrature: config.quadrature.unwrap_or(numerics.quadrature),
            small_chi_taylor_threshold: config
                .small_chi_taylor_threshold
                .unwrap_or(numerics.small_chi_taylor_threshold),
            constants,
        })
    }

    /// Parses a JSON preset configuration at runtime without recompiling.
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        let config = CustomModelConfig::from_json(json)?;
        Self::from_config(config)
    }

    /// Instantiates the empty open Milne preset from `v3/config/models/milne.json`.
    pub fn milne() -> Self {
        Self::from_json(DEFAULT_MILNE_JSON)
            .expect("embedded v3/config/models/milne.json must be valid")
    }

    /// Instantiates the flat $R_h = ct$ preset from `v3/config/models/rh_ct.json`.
    pub fn rh_ct() -> Self {
        Self::from_json(DEFAULT_RH_CT_JSON)
            .expect("embedded v3/config/models/rh_ct.json must be valid")
    }

    /// Instantiates the flat matter-dominated Einstein–de Sitter preset from `v3/config/models/einstein_de_sitter.json`.
    pub fn einstein_de_sitter() -> Self {
        Self::from_json(DEFAULT_EDS_JSON)
            .expect("embedded v3/config/models/einstein_de_sitter.json must be valid")
    }

    /// Returns the compiled equation program backing this model.
    pub fn program(&self) -> &EquationProgram {
        &self.program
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

    /// Exports the live model (including updated parameter values) as a [`CustomModelConfig`].
    pub fn to_config(&self) -> CustomModelConfig {
        let signature = match self.signature {
            MetricSignature::Flat3D => "flat",
            MetricSignature::Euclidean4D => "closed",
            MetricSignature::Minkowski31 => "open",
        };
        let curvature_ok0 = match self.signature {
            MetricSignature::Flat3D => None,
            MetricSignature::Euclidean4D | MetricSignature::Minkowski31 => Some(self.curvature_ok0),
        };
        let src = self.program.source();
        let parameters = self
            .specs
            .iter()
            .map(|spec| {
                let mut cloned = spec.clone();
                if let Some(&val) = self.values.get(&spec.id) {
                    cloned.default_value = val;
                }
                cloned
            })
            .collect();
        CustomModelConfig {
            id: self.id.clone(),
            name_key: self.name_key.clone(),
            description_key: self.description_key.clone(),
            signature: signature.to_string(),
            curvature_ok0,
            hubble_expr: src.hubble_expr.clone(),
            distance_expr: src.distance_expr.clone(),
            luminosity_distance_expr: src.luminosity_distance_expr.clone(),
            angular_diameter_distance_expr: src.angular_diameter_distance_expr.clone(),
            lookback_time_expr: src.lookback_time_expr.clone(),
            comoving_volume_expr: src.comoving_volume_expr.clone(),
            embed_x_expr: src.embed_x_expr.clone(),
            embed_y_expr: src.embed_y_expr.clone(),
            embed_z_expr: src.embed_z_expr.clone(),
            embed_t_expr: src.embed_t_expr.clone(),
            quadrature: Some(self.quadrature),
            small_chi_taylor_threshold: Some(self.small_chi_taylor_threshold),
            constants: Some(self.constants),
            parameters,
        }
    }

    /// Builds the runtime evaluation variable map containing `z`, `c`, and all model parameters.
    fn eval_vars(&self, z: f64) -> BTreeMap<String, f64> {
        let mut vars = self.values.clone();
        vars.insert(
            VAR_SPEED_OF_LIGHT.to_string(),
            self.constants.speed_of_light_km_s,
        );
        vars.insert(VAR_REDSHIFT.to_string(), z);
        vars
    }

    /// Builds an evaluation context enriched with radial comoving distance `d` (Mpc).
    fn eval_vars_with_distance(&self, z: f64, d_c: f64) -> BTreeMap<String, f64> {
        let mut vars = self.eval_vars(z);
        vars.insert(VAR_DISTANCE.to_string(), d_c);
        vars
    }

    /// Builds an evaluation context for 4D embedding overrides (`z`, `d`, `ra`, `dec`, `mag`, `c`, params).
    fn eval_vars_for_object(&self, obj: &CatalogObject, d_c: f64) -> BTreeMap<String, f64> {
        let mut vars = self.eval_vars_with_distance(obj.redshift, d_c);
        vars.insert(VAR_RA.to_string(), obj.ra_rad);
        vars.insert(VAR_DEC.to_string(), obj.dec_rad);
        vars.insert(VAR_MAG.to_string(), obj.magnitude.unwrap_or(0.0));
        vars
    }

    fn require_h0(&self) -> Result<f64, ModelError> {
        let h0 = self.values.get(PARAM_H0).copied().ok_or_else(|| {
            ModelError::invalid_config(
                "error.config.missing_parameter",
                vec![("name", PARAM_H0.to_string())],
            )
        })?;
        if !h0.is_finite() || h0 <= 0.0 {
            return Err(ModelError::OutOfRange {
                name: PARAM_H0.to_string(),
                value: h0,
            });
        }
        Ok(h0)
    }

    /// Hubble distance $D_H = c / H_0$, in Mpc.
    fn hubble_distance_mpc(&self) -> Result<f64, ModelError> {
        Ok(self.constants.speed_of_light_km_s / self.require_h0()?)
    }

    /// Hubble time $t_H = 1/H_0$, converted from $\mathrm{Mpc\,s\,km^{-1}}$ to Julian Gyr.
    fn hubble_time_gyr(&self) -> Result<f64, ModelError> {
        let h0 = self.require_h0()?;
        let seconds_per_hubble = self.constants.megaparsec_in_km / h0;
        Ok(seconds_per_hubble / self.constants.julian_gyr_in_seconds())
    }

    /// Curvature radius $R_0 = D_H / \sqrt{|\Omega_k|}$, in Mpc (`None` for flat geometry).
    fn curvature_radius_mpc(&self) -> Result<Option<f64>, ModelError> {
        match self.signature {
            MetricSignature::Flat3D => Ok(None),
            MetricSignature::Euclidean4D => Ok(Some(
                self.hubble_distance_mpc()? / (-self.curvature_ok0).sqrt(),
            )),
            MetricSignature::Minkowski31 => Ok(Some(
                self.hubble_distance_mpc()? / self.curvature_ok0.sqrt(),
            )),
        }
    }

    fn eval_hubble(&self, z: f64) -> Result<Option<f64>, ModelError> {
        let vars = self.eval_vars(z);
        match self.program.eval_hubble(&vars).map_err(map_sandbox_error)? {
            Some(e_z) => {
                if !e_z.is_finite() || e_z <= 0.0 {
                    return Err(ModelError::InvalidDomain);
                }
                Ok(Some(e_z))
            }
            None => Ok(None),
        }
    }

    /// Evaluates radial comoving distance $D_C(z)$, in Mpc, returning `(d_c, uses_hubble)`.
    fn comoving_distance_mpc(&self, z: f64) -> Result<(f64, bool), ModelError> {
        let vars = self.eval_vars(z);
        if let Some(d_c) = self
            .program
            .eval_distance(&vars)
            .map_err(map_sandbox_error)?
        {
            if !d_c.is_finite() || d_c < 0.0 {
                return Err(ModelError::InvalidDomain);
            }
            return Ok((d_c, false));
        }
        if !self.program.has_hubble() {
            return Ok((0.0, false));
        }
        if z == 0.0 {
            return Ok((0.0, true));
        }
        let d_h = self.hubble_distance_mpc()?;
        let integral = integrate(
            |zp| {
                let e_z = self.eval_hubble(zp)?.ok_or(ModelError::InvalidDomain)?;
                Ok(1.0 / e_z)
            },
            0.0,
            z,
            self.quadrature,
        )?;
        Ok((d_h * integral, true))
    }

    fn transverse_comoving_distance_mpc(&self, d_c: f64) -> Result<f64, ModelError> {
        match self.signature {
            MetricSignature::Flat3D => Ok(d_c),
            MetricSignature::Minkowski31 => {
                let r0 = self
                    .curvature_radius_mpc()?
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                Ok(r0 * (d_c / r0).sinh())
            }
            MetricSignature::Euclidean4D => {
                let r0 = self
                    .curvature_radius_mpc()?
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                Ok(r0 * (d_c / r0).sin())
            }
        }
    }

    fn comoving_volume_mpc3(&self, d_c: f64) -> Result<f64, ModelError> {
        match self.signature {
            MetricSignature::Flat3D => {
                Ok(FLAT_VOLUME_SPHERE_FACTOR * std::f64::consts::PI * d_c.powi(3))
            }
            MetricSignature::Minkowski31 => {
                let r0 = self
                    .curvature_radius_mpc()?
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                let chi = d_c / r0;
                let bracket = if chi < self.small_chi_taylor_threshold {
                    let c2 = chi * chi;
                    chi * c2
                        * (VOLUME_TAYLOR_C3
                            + c2 * (VOLUME_TAYLOR_C5
                                + c2 * (VOLUME_TAYLOR_C7 + c2 * VOLUME_TAYLOR_C9)))
                } else {
                    chi.sinh() * chi.cosh() - chi
                };
                Ok(CURVED_VOLUME_FACTOR * r0.powi(3) * bracket)
            }
            MetricSignature::Euclidean4D => {
                let r0 = self
                    .curvature_radius_mpc()?
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                let chi = d_c / r0;
                let bracket = if chi < self.small_chi_taylor_threshold {
                    let c2 = chi * chi;
                    chi * c2
                        * (VOLUME_TAYLOR_C3
                            - c2 * (VOLUME_TAYLOR_C5
                                - c2 * (VOLUME_TAYLOR_C7 - c2 * VOLUME_TAYLOR_C9)))
                } else {
                    chi - chi.sin() * chi.cos()
                };
                Ok(CURVED_VOLUME_FACTOR * r0.powi(3) * bracket)
            }
        }
    }
}

impl CosmologyModel for CustomEquationModel {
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
        self.signature
    }

    fn parameters(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn get_parameter(&self, id: &str) -> Result<f64, ModelError> {
        self.values
            .get(id)
            .copied()
            .ok_or_else(|| ModelError::UnknownParameter(id.to_string()))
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
        self.values.insert(id.to_string(), value);
        Ok(())
    }

    fn embed_object(&self, obj: &CatalogObject) -> Result<Vec4, ModelError> {
        if !obj.redshift.is_finite() || obj.redshift < 0.0 {
            return Err(ModelError::OutOfRange {
                name: VAR_REDSHIFT.to_string(),
                value: obj.redshift,
            });
        }
        let (d_c, _) = self.comoving_distance_mpc(obj.redshift)?;
        self.embed_with_distance(obj, d_c)
    }

    fn embed_with_distance(
        &self,
        obj: &CatalogObject,
        comoving_distance_mpc: f64,
    ) -> Result<Vec4, ModelError> {
        if !obj.redshift.is_finite() || obj.redshift < 0.0 {
            return Err(ModelError::OutOfRange {
                name: VAR_REDSHIFT.to_string(),
                value: obj.redshift,
            });
        }
        if !comoving_distance_mpc.is_finite() || comoving_distance_mpc < 0.0 {
            return Err(ModelError::OutOfRange {
                name: VAR_DISTANCE.to_string(),
                value: comoving_distance_mpc,
            });
        }
        let d_c = comoving_distance_mpc;
        let mut point = if self.program.has_hubble() || self.program.has_distance() {
            let (sin_dec, cos_dec) = obj.dec_rad.sin_cos();
            let (sin_ra, cos_ra) = obj.ra_rad.sin_cos();
            let ux = cos_dec * cos_ra;
            let uy = cos_dec * sin_ra;
            let uz = sin_dec;

            match self.signature {
                MetricSignature::Flat3D => Vec4 {
                    x: d_c * ux,
                    y: d_c * uy,
                    z: d_c * uz,
                    t: 0.0,
                },
                MetricSignature::Euclidean4D => {
                    let r0 = self.curvature_radius_mpc()?.ok_or_else(|| {
                        ModelError::numerical("error.model.missing_curvature_radius")
                    })?;
                    let (sin_chi, cos_chi) = (d_c / r0).sin_cos();
                    Vec4 {
                        x: r0 * sin_chi * ux,
                        y: r0 * sin_chi * uy,
                        z: r0 * sin_chi * uz,
                        t: r0 * cos_chi,
                    }
                }
                MetricSignature::Minkowski31 => {
                    let r0 = self.curvature_radius_mpc()?.ok_or_else(|| {
                        ModelError::numerical("error.model.missing_curvature_radius")
                    })?;
                    let chi = d_c / r0;
                    let sinh_chi = chi.sinh();
                    Vec4 {
                        x: r0 * sinh_chi * ux,
                        y: r0 * sinh_chi * uy,
                        z: r0 * sinh_chi * uz,
                        t: r0 * chi.cosh(),
                    }
                }
            }
        } else {
            Vec4 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                t: 0.0,
            }
        };

        if self.program.has_any_embed() {
            let vars = self.eval_vars_for_object(obj, d_c);
            if let Some(x) = self
                .program
                .eval_embed_x(&vars)
                .map_err(map_sandbox_error)?
            {
                point.x = x;
            }
            if let Some(y) = self
                .program
                .eval_embed_y(&vars)
                .map_err(map_sandbox_error)?
            {
                point.y = y;
            }
            if let Some(z_coord) = self
                .program
                .eval_embed_z(&vars)
                .map_err(map_sandbox_error)?
            {
                point.z = z_coord;
            }
            if let Some(t) = self
                .program
                .eval_embed_t(&vars)
                .map_err(map_sandbox_error)?
            {
                point.t = t;
            }
        }

        Ok(point)
    }

    fn geodesic_distance(&self, a: Vec4, b: Vec4) -> Result<f64, ModelError> {
        let dist = match self.signature {
            MetricSignature::Flat3D => {
                let dx = a.x - b.x;
                let dy = a.y - b.y;
                let dz = a.z - b.z;
                (dx * dx + dy * dy + dz * dz).sqrt()
            }
            MetricSignature::Euclidean4D => {
                let r0 = self
                    .curvature_radius_mpc()?
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                let cos_chi = (a.dot(b, self.signature) / (r0 * r0)).clamp(-1.0, 1.0);
                r0 * cos_chi.acos()
            }
            MetricSignature::Minkowski31 => {
                let r0 = self
                    .curvature_radius_mpc()?
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                let cosh_chi = (-a.dot(b, self.signature) / (r0 * r0)).max(1.0);
                r0 * cosh_chi.acosh()
            }
        };
        if !dist.is_finite() {
            return Err(ModelError::numerical(
                "error.numerical.non_finite_geodesic_distance",
            ));
        }
        Ok(dist)
    }

    fn observables_at(&self, z: f64) -> Result<Observables, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: VAR_REDSHIFT.to_string(),
                value: z,
            });
        }
        let (d_c, uses_hubble) = self.comoving_distance_mpc(z)?;
        let obs_vars = self.eval_vars_with_distance(z, d_c);
        let d_m = self.transverse_comoving_distance_mpc(d_c)?;
        let one_plus_z = 1.0 + z;
        let d_l = match self
            .program
            .eval_luminosity_distance(&obs_vars)
            .map_err(map_sandbox_error)?
        {
            Some(v) => {
                if !v.is_finite() || v < 0.0 {
                    return Err(ModelError::InvalidDomain);
                }
                v
            }
            None => one_plus_z * d_m,
        };
        let d_a = match self
            .program
            .eval_angular_diameter_distance(&obs_vars)
            .map_err(map_sandbox_error)?
        {
            Some(v) => {
                if !v.is_finite() || v < 0.0 {
                    return Err(ModelError::InvalidDomain);
                }
                v
            }
            None => d_m / one_plus_z,
        };
        let lookback_time_gyr = match self
            .program
            .eval_lookback_time(&obs_vars)
            .map_err(map_sandbox_error)?
        {
            Some(v) => Some(v),
            None if uses_hubble => {
                if z == 0.0 {
                    Some(0.0)
                } else {
                    let integral = integrate(
                        |zp| {
                            let e_z = self.eval_hubble(zp)?.ok_or(ModelError::InvalidDomain)?;
                            Ok(1.0 / ((1.0 + zp) * e_z))
                        },
                        0.0,
                        z,
                        self.quadrature,
                    )?;
                    Some(self.hubble_time_gyr()? * integral)
                }
            }
            None => None,
        };
        let comoving_volume_mpc3 = match self
            .program
            .eval_comoving_volume(&obs_vars)
            .map_err(map_sandbox_error)?
        {
            Some(v) => {
                if !v.is_finite() || v < 0.0 {
                    return Err(ModelError::InvalidDomain);
                }
                v
            }
            None => self.comoving_volume_mpc3(d_c)?,
        };

        Ok(Observables {
            comoving_distance_mpc: Some(d_c),
            luminosity_distance_mpc: Some(d_l),
            angular_diameter_distance_mpc: Some(d_a),
            lookback_time_gyr,
            comoving_volume_mpc3: Some(comoving_volume_mpc3),
        })
    }

    fn comoving_distance_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: VAR_REDSHIFT.to_string(),
                value: z,
            });
        }
        Ok(Some(self.comoving_distance_mpc(z)?.0))
    }

    fn comoving_volume_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: VAR_REDSHIFT.to_string(),
                value: z,
            });
        }
        let (d_c, _) = self.comoving_distance_mpc(z)?;
        let obs_vars = self.eval_vars_with_distance(z, d_c);
        let comoving_volume_mpc3 = match self
            .program
            .eval_comoving_volume(&obs_vars)
            .map_err(map_sandbox_error)?
        {
            Some(v) => {
                if !v.is_finite() || v < 0.0 {
                    return Err(ModelError::InvalidDomain);
                }
                v
            }
            None => self.comoving_volume_mpc3(d_c)?,
        };
        Ok(Some(comoving_volume_mpc3))
    }

    fn tabulate_comoving_distance(
        &self,
        z_min: f64,
        z_max: f64,
        steps: usize,
        quadrature: QuadratureConfig,
    ) -> Result<Vec<f64>, ModelError> {
        if !self.program.has_distance() && self.program.has_hubble() {
            return tabulate_integral(
                |zp| {
                    let e_z = self.eval_hubble(zp)?.ok_or(ModelError::InvalidDomain)?;
                    Ok(1.0 / e_z)
                },
                self.hubble_distance_mpc()?,
                z_min,
                z_max,
                steps,
                quadrature,
            );
        }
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
            out.push(self.comoving_distance_mpc(z)?.0);
        }
        Ok(out)
    }
}
