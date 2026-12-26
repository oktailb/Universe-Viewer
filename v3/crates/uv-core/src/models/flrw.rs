//! Standard Friedmann-Lemaître-Robertson-Walker (FLRW) model with spatial curvature
//! and Chevallier-Polarski-Linder (CPL) dynamic dark energy ($w_0 w_a$CDM).
//!
//! # Conventions
//! - Positive curvature ($S^3$, $k > 0$): $\Omega_k < 0$, signature `++++` ([`MetricSignature::Euclidean4D`]).
//! - Negative curvature ($H^3$, $k < 0$): $\Omega_k > 0$, signature `+++-` ([`MetricSignature::Minkowski31`]).
//! - Flat space ($\mathbb{R}^3$, $k = 0$): $|\Omega_k| \le \epsilon_k$, ([`MetricSignature::Flat3D`]).
//! - Closure constraint: $\Omega_k = 1 - \Omega_m - \Omega_\Lambda - \Omega_r$.
//!
//! # References
//! - Hogg, D. W. (1999), *Distance measures in cosmology*, arXiv:astro-ph/9905116.
//! - Chevallier, M., & Polarski, D. (2001); Linder, E. V. (2003), CPL parameterization $w(a) = w_0 + w_a(1 - a)$.
//! - IAU 2012/2015 Resolution B2/B3 for astronomical constants and Julian year definition.
//! - Planck Collaboration (2020), *Planck 2018 results. VI. Cosmological parameters*, A&A 641, A6.
//! - `astropy.cosmology.FLRW` reference implementation.

use crate::catalog::CatalogObject;
use crate::config::{CustomModelConfig, FlrwConfig, PhysicalConstants};
use crate::geometry::{
    MetricSignature, Vec4, comoving_volume_full_sky, embed_spherical_comoving,
    geodesic_distance_4d, transverse_comoving_distance,
};
use crate::model::{CosmologyModel, ModelError, Observables, ParameterSpec};
use crate::numerics::{QuadratureConfig, integrate, tabulate_integral};

/// Embedded default Planck18-like FLRW preset loaded from `v3/config/models/flrw_planck18.json`.
pub const DEFAULT_FLRW_PLANCK18_JSON: &str =
    include_str!("../../../../config/models/flrw_planck18.json");

/// Constant factor in $E_{\mathrm{de}}(z)$ exponent: $3(1 + w_0 + w_a)$ from fluid equation.
const CPL_DENSITY_EXPONENT_FACTOR: f64 = 3.0;

/// Parameter ID constants shared by config lookup and `CosmologyModel` accessors.
const PARAM_H0: &str = "H0";
const PARAM_OM0: &str = "Om0";
const PARAM_ODE0: &str = "Ode0";
const PARAM_OR0: &str = "Or0";
const PARAM_OK0: &str = "Ok0";
const PARAM_W0: &str = "w0";
const PARAM_WA: &str = "wa";
const CLOSURE_PARAMS: &[&str] = &[PARAM_OM0, PARAM_ODE0, PARAM_OR0, PARAM_OK0];

/// Curved FLRW ($\Lambda$CDM / $w_0 w_a$CDM) cosmological model.
#[derive(Debug, Clone)]
pub struct FlrwModel {
    id: String,
    name_key: String,
    description_key: String,
    specs: Vec<ParameterSpec>,
    quadrature: QuadratureConfig,
    constants: PhysicalConstants,
    flat_curvature_epsilon: f64,
    small_chi_taylor_threshold: f64,
    h0: f64,
    om0: f64,
    ode0: f64,
    or0: f64,
    ok0: f64,
    w0: f64,
    wa: f64,
    closure_target: String,
    flat_locked: bool,
}

impl FlrwModel {
    /// Builds an [`FlrwModel`] from a validated runtime [`FlrwConfig`].
    ///
    /// Uses `config.constants` when provided, otherwise loads `v3/config/constants.json`.
    pub fn from_config(config: FlrwConfig) -> Result<Self, ModelError> {
        let constants = match config.constants {
            Some(c) => {
                c.validate()?;
                c
            }
            None => PhysicalConstants::default_preset()?,
        };
        Self::from_config_with_constants(config, constants)
    }

    /// Builds an [`FlrwModel`] with explicit [`PhysicalConstants`] for runtime experimentation.
    pub fn from_config_with_constants(
        config: FlrwConfig,
        constants: PhysicalConstants,
    ) -> Result<Self, ModelError> {
        config.validate()?;
        constants.validate()?;
        let h0 = config.required_default(PARAM_H0)?;
        let om0 = config.required_default(PARAM_OM0)?;
        let ode0 = config.required_default(PARAM_ODE0)?;
        let or0 = config.required_default(PARAM_OR0)?;
        let w0 = config.required_default(PARAM_W0)?;
        let wa = config.required_default(PARAM_WA)?;
        // Enforce closure constraint Ω_k = 1 - Ω_m - Ω_Λ - Ω_r on initialization.
        let ok0 = 1.0 - om0 - ode0 - or0;

        let model = Self {
            id: config.id,
            name_key: config.name_key,
            description_key: config.description_key,
            specs: config.parameters,
            quadrature: config.quadrature,
            constants,
            flat_curvature_epsilon: config.flat_curvature_epsilon,
            small_chi_taylor_threshold: config.small_chi_taylor_threshold,
            h0,
            om0,
            ode0,
            or0,
            ok0,
            w0,
            wa,
            closure_target: PARAM_OK0.to_string(),
            flat_locked: false,
        };
        model.validate_value(PARAM_OK0, ok0)?;
        Ok(model)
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

    /// Parses a JSON preset configuration at runtime without recompiling.
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        let config = FlrwConfig::from_json(json)?;
        Self::from_config(config)
    }

    /// Instantiates the default Planck18-like preset loaded from `v3/config/models/flrw_planck18.json`.
    pub fn new_planck18() -> Self {
        Self::from_json(DEFAULT_FLRW_PLANCK18_JSON)
            .expect("embedded v3/config/models/flrw_planck18.json must be valid")
    }

    /// Hubble distance $D_H = c / H_0$, in Mpc.
    fn hubble_distance_mpc(&self) -> f64 {
        self.constants.speed_of_light_km_s / self.h0
    }

    /// Hubble time $t_H = 1 / H_0$, in Julian Gyr.
    fn hubble_time_gyr(&self) -> f64 {
        (self.constants.megaparsec_in_km / self.h0) / self.constants.julian_gyr_in_seconds()
    }

    /// Comoving curvature radius $R_0 = D_H / \sqrt{|\Omega_k|}$, in Mpc (`None` if flat).
    fn curvature_radius_mpc(&self) -> Option<f64> {
        let abs_ok = self.ok0.abs();
        if abs_ok <= self.flat_curvature_epsilon {
            None
        } else {
            Some(self.hubble_distance_mpc() / abs_ok.sqrt())
        }
    }

    /// CPL dark energy density evolution factor:
    ///
    /// $$f_{\mathrm{de}}(z) = (1+z)^{3(1 + w_0 + w_a)} \exp\!\left(-3 w_a \frac{z}{1+z}\right)$$
    ///
    /// Reduces identically to `1.0` for a cosmological constant ($w_0 = -1, w_a = 0$).
    fn dark_energy_factor(&self, z: f64) -> f64 {
        if self.w0 == -1.0 && self.wa == 0.0 {
            1.0
        } else {
            let one_plus_z = 1.0 + z;
            one_plus_z.powf(CPL_DENSITY_EXPONENT_FACTOR * (1.0 + self.w0 + self.wa))
                * (-CPL_DENSITY_EXPONENT_FACTOR * self.wa * z / one_plus_z).exp()
        }
    }

    /// Dimensionless Hubble expansion rate $E(z) = H(z) / H_0$:
    ///
    /// $$E^2(z) = \Omega_r (1+z)^4 + \Omega_m (1+z)^3 + \Omega_k (1+z)^2 + \Omega_\Lambda f_{\mathrm{de}}(z)$$
    ///
    /// Returns [`ModelError::InvalidDomain`] if $E^2(z) \le 0$ (bounce or unphysical region).
    fn e_z(&self, z: f64) -> Result<f64, ModelError> {
        let one_plus_z = 1.0 + z;
        let opz2 = one_plus_z * one_plus_z;
        let e2 = self.or0 * opz2 * opz2
            + self.om0 * opz2 * one_plus_z
            + self.ok0 * opz2
            + self.ode0 * self.dark_energy_factor(z);
        if !e2.is_finite() || e2 <= 0.0 {
            return Err(ModelError::InvalidDomain);
        }
        Ok(e2.sqrt())
    }

    /// Radial comoving distance $D_C(z) = D_H \int_0^z \frac{dz'}{E(z')}$, in Mpc.
    fn comoving_distance_mpc(&self, z: f64) -> Result<f64, ModelError> {
        if z == 0.0 {
            return Ok(0.0);
        }
        let integral = integrate(|zp| Ok(1.0 / self.e_z(zp)?), 0.0, z, self.quadrature)?;
        Ok(self.hubble_distance_mpc() * integral)
    }

    /// Transverse comoving distance $D_M(z)$, in Mpc (Hogg 1999, §4).
    fn transverse_comoving_distance_mpc(&self, d_c: f64) -> Result<f64, ModelError> {
        transverse_comoving_distance(d_c, self.metric_signature(), self.curvature_radius_mpc())
    }

    /// Full-sky ($4\pi\ \mathrm{sr}$) cumulative comoving volume $V_C(z)$, in $\mathrm{Mpc}^3$.
    fn comoving_volume_mpc3(&self, d_c: f64) -> Result<f64, ModelError> {
        comoving_volume_full_sky(
            d_c,
            self.metric_signature(),
            self.curvature_radius_mpc(),
            self.small_chi_taylor_threshold,
        )
    }

    fn validate_value(&self, id: &str, value: f64) -> Result<(), ModelError> {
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
        Ok(())
    }
}

impl CosmologyModel for FlrwModel {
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
        if self.ok0 < -self.flat_curvature_epsilon {
            MetricSignature::Euclidean4D
        } else if self.ok0 > self.flat_curvature_epsilon {
            MetricSignature::Minkowski31
        } else {
            MetricSignature::Flat3D
        }
    }

    fn parameters(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn get_parameter(&self, id: &str) -> Result<f64, ModelError> {
        match id {
            PARAM_H0 => Ok(self.h0),
            PARAM_OM0 => Ok(self.om0),
            PARAM_ODE0 => Ok(self.ode0),
            PARAM_OR0 => Ok(self.or0),
            PARAM_OK0 => Ok(self.ok0),
            PARAM_W0 => Ok(self.w0),
            PARAM_WA => Ok(self.wa),
            _ => Err(ModelError::UnknownParameter(id.to_string())),
        }
    }

    fn set_parameter(&mut self, id: &str, value: f64) -> Result<(), ModelError> {
        self.validate_value(id, value)?;
        match id {
            PARAM_H0 => self.h0 = value,
            PARAM_W0 => self.w0 = value,
            PARAM_WA => self.wa = value,
            PARAM_OM0 | PARAM_ODE0 | PARAM_OR0 | PARAM_OK0 => {
                if self.flat_locked && id == PARAM_OK0 && value.abs() > self.flat_curvature_epsilon
                {
                    return Err(ModelError::OutOfRange {
                        name: PARAM_OK0.to_string(),
                        value,
                    });
                }
                let absorber = if id != self.closure_target {
                    self.closure_target.as_str()
                } else if id == PARAM_OK0 {
                    PARAM_ODE0
                } else if !self.flat_locked {
                    PARAM_OK0
                } else if id != PARAM_ODE0 {
                    PARAM_ODE0
                } else {
                    PARAM_OM0
                };
                let (mut om, mut ode, mut or0, mut ok) = (self.om0, self.ode0, self.or0, self.ok0);
                match id {
                    PARAM_OM0 => om = value,
                    PARAM_ODE0 => ode = value,
                    PARAM_OR0 => or0 = value,
                    PARAM_OK0 => ok = value,
                    _ => unreachable!(),
                }
                let new_absorber = match absorber {
                    PARAM_OM0 => 1.0 - ode - or0 - ok,
                    PARAM_ODE0 => 1.0 - om - or0 - ok,
                    PARAM_OR0 => 1.0 - om - ode - ok,
                    PARAM_OK0 => 1.0 - om - ode - or0,
                    _ => return Err(ModelError::UnknownParameter(absorber.to_string())),
                };
                self.validate_value(absorber, new_absorber)?;
                match absorber {
                    PARAM_OM0 => om = new_absorber,
                    PARAM_ODE0 => ode = new_absorber,
                    PARAM_OR0 => or0 = new_absorber,
                    PARAM_OK0 => ok = new_absorber,
                    _ => unreachable!(),
                }
                self.om0 = om;
                self.ode0 = ode;
                self.or0 = or0;
                self.ok0 = ok;
            }
            _ => return Err(ModelError::UnknownParameter(id.to_string())),
        }
        Ok(())
    }

    fn closure_parameters(&self) -> &'static [&'static str] {
        CLOSURE_PARAMS
    }

    fn closure_target(&self) -> Option<&str> {
        Some(&self.closure_target)
    }

    fn set_closure_target(&mut self, id: &str) -> Result<(), ModelError> {
        if !CLOSURE_PARAMS.contains(&id) {
            return Err(ModelError::UnknownParameter(id.to_string()));
        }
        if self.flat_locked && id == PARAM_OK0 {
            return Err(ModelError::OutOfRange {
                name: PARAM_OK0.to_string(),
                value: self.ok0,
            });
        }
        self.closure_target = id.to_string();
        Ok(())
    }

    fn is_flat_locked(&self) -> bool {
        self.flat_locked
    }

    fn set_flat_universe(&mut self, flat: bool) -> Result<(), ModelError> {
        if !flat {
            self.flat_locked = false;
            return Ok(());
        }
        let target = if self.closure_target == PARAM_OK0 {
            PARAM_ODE0
        } else {
            self.closure_target.as_str()
        };
        let (mut om, mut ode, mut or0) = (self.om0, self.ode0, self.or0);
        let new_val = match target {
            PARAM_OM0 => 1.0 - ode - or0,
            PARAM_ODE0 => 1.0 - om - or0,
            PARAM_OR0 => 1.0 - om - ode,
            _ => 1.0 - om - or0,
        };
        self.validate_value(target, new_val)?;
        match target {
            PARAM_OM0 => om = new_val,
            PARAM_ODE0 => ode = new_val,
            PARAM_OR0 => or0 = new_val,
            _ => unreachable!(),
        }
        self.om0 = om;
        self.ode0 = ode;
        self.or0 = or0;
        self.ok0 = 0.0;
        self.closure_target = target.to_string();
        self.flat_locked = true;
        Ok(())
    }

    /// Embeds $(\alpha, \delta, z)$ in the comoving 4D space (coordinates in Mpc):
    ///
    /// - Flat ($\mathbb{R}^3$): $(D_C \hat{u},\ 0)$
    /// - Closed ($S^3 \subset \mathbb{R}^4$): $(R_0 \sin\chi\,\hat{u},\ R_0 \cos\chi)$
    /// - Open ($H^3 \subset \mathbb{R}^{3,1}$): $(R_0 \sinh\chi\,\hat{u},\ R_0 \cosh\chi)$
    fn embed_object(&self, obj: &CatalogObject) -> Result<Vec4, ModelError> {
        if !obj.redshift.is_finite() || obj.redshift < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: obj.redshift,
            });
        }
        let d_c = self.comoving_distance_mpc(obj.redshift)?;
        self.embed_with_distance(obj, d_c)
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
        embed_spherical_comoving(
            obj.ra_rad,
            obj.dec_rad,
            comoving_distance_mpc,
            self.metric_signature(),
            self.curvature_radius_mpc(),
        )
    }

    /// Computes comoving geodesic distance between two embedded 4D points, in Mpc.
    fn geodesic_distance(&self, a: Vec4, b: Vec4) -> Result<f64, ModelError> {
        geodesic_distance_4d(a, b, self.metric_signature(), self.curvature_radius_mpc())
    }

    /// Evaluates cosmological observables at redshift $z \ge 0$:
    ///
    /// - $D_C(z) = D_H \int_0^z dz'/E(z')$ (Mpc)
    /// - $D_L(z) = (1+z) D_M(z)$ (Mpc)
    /// - $D_A(z) = D_M(z) / (1+z)$ (Mpc)
    /// - $t_L(z) = t_H \int_0^z \frac{dz'}{(1+z') E(z')}$ (Julian Gyr)
    /// - $V_C(z)$ (full-sky, $\mathrm{Mpc}^3$)
    fn observables_at(&self, z: f64) -> Result<Observables, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: z,
            });
        }
        if z == 0.0 {
            return Ok(Observables {
                comoving_distance_mpc: Some(0.0),
                luminosity_distance_mpc: Some(0.0),
                angular_diameter_distance_mpc: Some(0.0),
                lookback_time_gyr: Some(0.0),
                comoving_volume_mpc3: Some(0.0),
            });
        }

        let d_c = self.comoving_distance_mpc(z)?;
        let d_m = self.transverse_comoving_distance_mpc(d_c)?;
        let one_plus_z = 1.0 + z;
        let d_l = one_plus_z * d_m;
        let d_a = d_m / one_plus_z;
        let lookback = self.hubble_time_gyr()
            * integrate(
                |zp| Ok(1.0 / ((1.0 + zp) * self.e_z(zp)?)),
                0.0,
                z,
                self.quadrature,
            )?;
        let v_c = self.comoving_volume_mpc3(d_c)?;

        Ok(Observables {
            comoving_distance_mpc: Some(d_c),
            luminosity_distance_mpc: Some(d_l),
            angular_diameter_distance_mpc: Some(d_a),
            lookback_time_gyr: Some(lookback),
            comoving_volume_mpc3: Some(v_c),
        })
    }

    fn comoving_distance_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: z,
            });
        }
        Ok(Some(self.comoving_distance_mpc(z)?))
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
        Ok(Some(d_m / (1.0 + z)))
    }

    fn comoving_volume_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: z,
            });
        }
        if z == 0.0 {
            return Ok(Some(0.0));
        }
        let d_c = self.comoving_distance_mpc(z)?;
        Ok(Some(self.comoving_volume_mpc3(d_c)?))
    }

    fn curvature_radius(&self) -> Option<f64> {
        self.curvature_radius_mpc()
    }

    fn dimensionless_hubble_at(&self, z: f64) -> Result<Option<f64>, ModelError> {
        if !z.is_finite() || z < 0.0 {
            return Err(ModelError::OutOfRange {
                name: "z".to_string(),
                value: z,
            });
        }
        Ok(Some(self.e_z(z)?))
    }

    fn hubble_time_gyr_opt(&self) -> Option<f64> {
        Some(self.hubble_time_gyr())
    }

    fn export_custom_config(&self) -> Option<CustomModelConfig> {
        let signature = match self.metric_signature() {
            MetricSignature::Flat3D => "flat",
            MetricSignature::Euclidean4D => "closed",
            MetricSignature::Minkowski31 => "open",
        };
        let curvature_ok0 = match self.metric_signature() {
            MetricSignature::Flat3D => None,
            MetricSignature::Euclidean4D | MetricSignature::Minkowski31 => Some(self.ok0),
        };
        let is_pure_lambda = (self.w0 + 1.0).abs() < 1e-6 && self.wa.abs() < 1e-6;
        let de_term = if is_pure_lambda {
            "Ode0"
        } else {
            "Ode0 * (1 + z)^(3 * (1 + w0 + wa)) * exp(-3 * wa * z / (1 + z))"
        };
        let hubble_expr = format!(
            "let ok = 1 - Om0 - Ode0 - Or0; sqrt(Om0 * (1 + z)^3 + Or0 * (1 + z)^4 + ok * (1 + z)^2 + {de_term})"
        );
        let parameters = self
            .specs
            .iter()
            .filter(|spec| spec.id != PARAM_OK0)
            .map(|spec| {
                let mut cloned = spec.clone();
                if let Ok(val) = self.get_parameter(&spec.id) {
                    cloned.default_value = val;
                }
                cloned
            })
            .collect();
        Some(CustomModelConfig {
            id: self.id.clone(),
            name_key: self.name_key.clone(),
            description_key: self.description_key.clone(),
            signature: signature.to_string(),
            curvature_ok0,
            curvature_radius_mpc: None,
            hubble_expr: Some(hubble_expr),
            distance_expr: None,
            luminosity_distance_expr: None,
            angular_diameter_distance_expr: None,
            lookback_time_expr: None,
            comoving_volume_expr: None,
            speed_of_light_expr: None,
            etherington_eta_expr: None,
            embed_x_expr: None,
            embed_y_expr: None,
            embed_z_expr: None,
            embed_t_expr: None,
            quadrature: Some(self.quadrature),
            small_chi_taylor_threshold: Some(self.small_chi_taylor_threshold),
            constants: Some(self.constants),
            parameters,
        })
    }

    fn tabulate_comoving_distance(
        &self,
        z_min: f64,
        z_max: f64,
        steps: usize,
        quadrature: QuadratureConfig,
    ) -> Result<Vec<f64>, ModelError> {
        tabulate_integral(
            |zp| Ok(1.0 / self.e_z(zp)?),
            self.hubble_distance_mpc(),
            z_min,
            z_max,
            steps,
            quadrature,
        )
    }
}
