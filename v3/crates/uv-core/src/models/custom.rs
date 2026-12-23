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
use crate::geometry::{
    MetricSignature, Vec4, comoving_volume_full_sky, embed_spherical_comoving,
    geodesic_distance_4d, transverse_comoving_distance,
};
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
/// Embedded pure de Sitter preset loaded from `v3/config/models/de_sitter.json`.
pub const DEFAULT_DE_SITTER_JSON: &str = include_str!("../../../../config/models/de_sitter.json");
/// Embedded radiation-dominated preset loaded from `v3/config/models/radiation.json`.
pub const DEFAULT_RADIATION_JSON: &str = include_str!("../../../../config/models/radiation.json");
/// Embedded flat DGP 5D braneworld preset loaded from `v3/config/models/dgp.json`.
pub const DEFAULT_DGP_JSON: &str = include_str!("../../../../config/models/dgp.json");
/// Embedded Generalized Chaplygin Gas preset loaded from `v3/config/models/chaplygin.json`.
pub const DEFAULT_CHAPLYGIN_JSON: &str = include_str!("../../../../config/models/chaplygin.json");
/// Embedded Power-Law Cardassian preset loaded from `v3/config/models/cardassian.json`.
pub const DEFAULT_CARDASSIAN_JSON: &str = include_str!("../../../../config/models/cardassian.json");
/// Embedded Scale-Invariant Vacuum (SIV) preset loaded from `v3/config/models/siv.json`.
pub const DEFAULT_SIV_JSON: &str = include_str!("../../../../config/models/siv.json");
/// Embedded Cattoën–Visser cosmography preset loaded from `v3/config/models/cosmography.json`.
pub const DEFAULT_COSMOGRAPHY_JSON: &str =
    include_str!("../../../../config/models/cosmography.json");
/// Embedded Janus bimetric alternative preset loaded from `v3/config/models/janus.json`.
pub const DEFAULT_JANUS_JSON: &str = include_str!("../../../../config/models/janus.json");
/// Embedded Variable Speed of Light (VSL) preset loaded from `v3/config/models/vsl.json`.
pub const DEFAULT_VSL_JSON: &str = include_str!("../../../../config/models/vsl.json");
/// Embedded non-singular spin-torsion bounce preset loaded from `v3/config/models/bounce_torsion.json`.
pub const DEFAULT_BOUNCE_TORSION_JSON: &str =
    include_str!("../../../../config/models/bounce_torsion.json");
/// Embedded effective MOND cosmology preset loaded from `v3/config/models/mond_effective.json`.
pub const DEFAULT_MOND_EFFECTIVE_JSON: &str =
    include_str!("../../../../config/models/mond_effective.json");

/// Default identifier assigned when building a model directly via [`CustomEquationModel::from_program`].
pub const SANDBOX_MODEL_ID: &str = "sandbox_custom";
/// Hubble constant parameter ID exposed to user equations as `H0`.
const PARAM_H0: &str = "H0";
/// Redshift variable name bound in equation evaluation contexts.
const VAR_REDSHIFT: &str = "z";
/// Comoving distance variable name bound in observable & embedding contexts (Mpc).
const VAR_DISTANCE: &str = "d";
/// Transverse comoving distance $D_M(z)$ variable name bound in observable contexts (Mpc).
const VAR_TRANSVERSE_DISTANCE: &str = "dm";
/// Right ascension variable name bound in 4D embedding contexts (rad).
const VAR_RA: &str = "ra";
/// Declination variable name bound in 4D embedding contexts (rad).
const VAR_DEC: &str = "dec";
/// Apparent magnitude variable name bound in 4D embedding contexts (defaults to 0 when absent).
const VAR_MAG: &str = "mag";
/// Speed-of-light variable name bound in equation evaluation contexts (km/s).
const VAR_SPEED_OF_LIGHT: &str = "c";

fn map_sandbox_error(err: SandboxError) -> ModelError {
    match err {
        // Non-finite values (e.g. sqrt of negative discriminant when 1 + 2*q0*z <= 0)
        // represent leaving the model's physical domain rather than a generic detail code.
        SandboxError::Eval(ref detail) if detail == "non_finite" => ModelError::InvalidDomain,
        other => ModelError::numerical_with(other.i18n_key(), other.i18n_params()),
    }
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
    curvature_radius_mpc_override: Option<f64>,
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
            curvature_radius_mpc_override: None,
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
            speed_of_light_expr: config.speed_of_light_expr,
            etherington_eta_expr: config.etherington_eta_expr,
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
            curvature_radius_mpc_override: config.curvature_radius_mpc,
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

    fn load_embedded_preset(json: &str, name: &str) -> Self {
        Self::from_json(json).unwrap_or_else(|err| panic!("embedded {name} must be valid: {err}"))
    }

    /// Instantiates the empty open Milne preset from `v3/config/models/milne.json`.
    pub fn milne() -> Self {
        Self::load_embedded_preset(DEFAULT_MILNE_JSON, "milne.json")
    }

    /// Instantiates the flat $R_h = ct$ preset from `v3/config/models/rh_ct.json`.
    pub fn rh_ct() -> Self {
        Self::load_embedded_preset(DEFAULT_RH_CT_JSON, "rh_ct.json")
    }

    /// Instantiates the flat matter-dominated Einstein–de Sitter preset from `v3/config/models/einstein_de_sitter.json`.
    pub fn einstein_de_sitter() -> Self {
        Self::load_embedded_preset(DEFAULT_EDS_JSON, "einstein_de_sitter.json")
    }

    /// Instantiates the pure flat de Sitter ($\Omega_\Lambda = 1$) preset.
    pub fn de_sitter() -> Self {
        Self::load_embedded_preset(DEFAULT_DE_SITTER_JSON, "de_sitter.json")
    }

    /// Instantiates the pure flat radiation-dominated ($\Omega_r = 1$) preset.
    pub fn radiation() -> Self {
        Self::load_embedded_preset(DEFAULT_RADIATION_JSON, "radiation.json")
    }

    /// Instantiates the flat 5D self-accelerating DGP braneworld preset.
    pub fn dgp() -> Self {
        Self::load_embedded_preset(DEFAULT_DGP_JSON, "dgp.json")
    }

    /// Instantiates the Generalized Chaplygin Gas (GCG) preset.
    pub fn chaplygin() -> Self {
        Self::load_embedded_preset(DEFAULT_CHAPLYGIN_JSON, "chaplygin.json")
    }

    /// Instantiates the Power-Law Cardassian preset.
    pub fn cardassian() -> Self {
        Self::load_embedded_preset(DEFAULT_CARDASSIAN_JSON, "cardassian.json")
    }

    /// Instantiates the Scale-Invariant Vacuum (SIV) preset.
    pub fn siv() -> Self {
        Self::load_embedded_preset(DEFAULT_SIV_JSON, "siv.json")
    }

    /// Instantiates the kinematic Cattoën–Visser cosmography $(H_0, q_0, j_0)$ preset.
    pub fn cosmography() -> Self {
        Self::load_embedded_preset(DEFAULT_COSMOGRAPHY_JSON, "cosmography.json")
    }

    /// Instantiates the alternative bimetric Janus preset (D'Agostini & Petit 2018).
    pub fn janus() -> Self {
        Self::load_embedded_preset(DEFAULT_JANUS_JSON, "janus.json")
    }

    /// Instantiates the Variable Speed of Light $c(z) = c_0 (1+z)^{\alpha_c}$ preset.
    pub fn vsl() -> Self {
        Self::load_embedded_preset(DEFAULT_VSL_JSON, "vsl.json")
    }

    /// Instantiates the non-singular torsion bounce cosmology preset.
    pub fn bounce_torsion() -> Self {
        Self::load_embedded_preset(DEFAULT_BOUNCE_TORSION_JSON, "bounce_torsion.json")
    }

    /// Instantiates the effective MOND cosmological interpolation preset.
    pub fn mond_effective() -> Self {
        Self::load_embedded_preset(DEFAULT_MOND_EFFECTIVE_JSON, "mond_effective.json")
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
            curvature_radius_mpc: self.curvature_radius_mpc_override,
            hubble_expr: src.hubble_expr.clone(),
            distance_expr: src.distance_expr.clone(),
            luminosity_distance_expr: src.luminosity_distance_expr.clone(),
            angular_diameter_distance_expr: src.angular_diameter_distance_expr.clone(),
            lookback_time_expr: src.lookback_time_expr.clone(),
            comoving_volume_expr: src.comoving_volume_expr.clone(),
            speed_of_light_expr: src.speed_of_light_expr.clone(),
            etherington_eta_expr: src.etherington_eta_expr.clone(),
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

    /// Builds an evaluation context enriched with radial comoving distance `d` and transverse
    /// comoving distance `dm` (Mpc).
    fn eval_vars_with_distances(&self, z: f64, d_c: f64, d_m: f64) -> BTreeMap<String, f64> {
        let mut vars = self.eval_vars(z);
        vars.insert(VAR_DISTANCE.to_string(), d_c);
        vars.insert(VAR_TRANSVERSE_DISTANCE.to_string(), d_m);
        vars
    }

    /// Builds an evaluation context for 4D embedding overrides (`z`, `d`, `ra`, `dec`, `mag`, `c`, params).
    fn eval_vars_for_object(&self, obj: &CatalogObject, d_c: f64) -> BTreeMap<String, f64> {
        let mut vars = self.eval_vars(obj.redshift);
        vars.insert(VAR_DISTANCE.to_string(), d_c);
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

    /// Curvature radius $R_0$ in Mpc (`None` for flat geometry).
    ///
    /// Uses the explicit `curvature_radius_mpc` override when configured, otherwise
    /// $R_0 = D_H / \sqrt{|\Omega_k|}$.
    fn curvature_radius_mpc(&self) -> Result<Option<f64>, ModelError> {
        match self.signature {
            MetricSignature::Flat3D => Ok(None),
            MetricSignature::Euclidean4D => Ok(Some(match self.curvature_radius_mpc_override {
                Some(r0) => r0,
                None => self.hubble_distance_mpc()? / (-self.curvature_ok0).sqrt(),
            })),
            MetricSignature::Minkowski31 => Ok(Some(match self.curvature_radius_mpc_override {
                Some(r0) => r0,
                None => self.hubble_distance_mpc()? / self.curvature_ok0.sqrt(),
            })),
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

    fn eval_speed_of_light_ratio(&self, z: f64) -> Result<f64, ModelError> {
        if !self.program.has_speed_of_light() {
            return Ok(1.0);
        }
        let vars = self.eval_vars(z);
        match self
            .program
            .eval_speed_of_light(&vars)
            .map_err(map_sandbox_error)?
        {
            Some(c_z) => {
                if !c_z.is_finite() || c_z <= 0.0 {
                    return Err(ModelError::InvalidDomain);
                }
                Ok(c_z / self.constants.speed_of_light_km_s)
            }
            None => Ok(1.0),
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
                let c_ratio = self.eval_speed_of_light_ratio(zp)?;
                Ok(c_ratio / e_z)
            },
            0.0,
            z,
            self.quadrature,
        )?;
        Ok((d_h * integral, true))
    }

    fn transverse_comoving_distance_mpc(&self, d_c: f64) -> Result<f64, ModelError> {
        let r0 = self.curvature_radius_mpc()?;
        transverse_comoving_distance(d_c, self.signature, r0)
    }

    fn comoving_volume_mpc3(&self, d_c: f64) -> Result<f64, ModelError> {
        let r0 = self.curvature_radius_mpc()?;
        comoving_volume_full_sky(d_c, self.signature, r0, self.small_chi_taylor_threshold)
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
            let r0 = self.curvature_radius_mpc()?;
            embed_spherical_comoving(obj.ra_rad, obj.dec_rad, d_c, self.signature, r0)?
        } else {
            Vec4::default()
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
        let r0 = self.curvature_radius_mpc()?;
        geodesic_distance_4d(a, b, self.signature, r0)
    }

    fn observables_at(&self, z: f64) -> Result<Observables, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: VAR_REDSHIFT.to_string(),
                value: z,
            });
        }
        let (d_c, uses_hubble) = self.comoving_distance_mpc(z)?;
        let d_m = self.transverse_comoving_distance_mpc(d_c)?;
        let obs_vars = self.eval_vars_with_distances(z, d_c, d_m);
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
            None => match self
                .program
                .eval_etherington_eta(&obs_vars)
                .map_err(map_sandbox_error)?
            {
                Some(eta) => {
                    if !eta.is_finite() {
                        return Err(ModelError::InvalidDomain);
                    }
                    let v = one_plus_z.powf(1.0 + eta) * d_m;
                    if !v.is_finite() || v < 0.0 {
                        return Err(ModelError::InvalidDomain);
                    }
                    v
                }
                None => one_plus_z * d_m,
            },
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
        let d_m = self.transverse_comoving_distance_mpc(comoving_distance_mpc)?;
        let obs_vars = self.eval_vars_with_distances(z, comoving_distance_mpc, d_m);
        if let Some(v) = self
            .program
            .eval_angular_diameter_distance(&obs_vars)
            .map_err(map_sandbox_error)?
        {
            if !v.is_finite() || v < 0.0 {
                return Err(ModelError::InvalidDomain);
            }
            return Ok(Some(v));
        }
        Ok(Some(d_m / (1.0 + z)))
    }

    fn comoving_volume_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: VAR_REDSHIFT.to_string(),
                value: z,
            });
        }
        let (d_c, _) = self.comoving_distance_mpc(z)?;
        let d_m = self.transverse_comoving_distance_mpc(d_c)?;
        let obs_vars = self.eval_vars_with_distances(z, d_c, d_m);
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

    fn curvature_radius(&self) -> Option<f64> {
        self.curvature_radius_mpc().ok().flatten()
    }

    fn dimensionless_hubble_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: VAR_REDSHIFT.to_string(),
                value: z,
            });
        }
        self.eval_hubble(z)
    }

    fn hubble_time_gyr_opt(&self) -> Option<f64> {
        if self.program.has_hubble() {
            self.hubble_time_gyr().ok()
        } else {
            None
        }
    }

    fn export_custom_config(&self) -> Option<CustomModelConfig> {
        Some(self.to_config())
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
                    let c_ratio = self.eval_speed_of_light_ratio(zp)?;
                    Ok(c_ratio / e_z)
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
