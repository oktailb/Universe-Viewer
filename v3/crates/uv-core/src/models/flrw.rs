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
use crate::config::{FlrwConfig, PhysicalConstants};
use crate::geometry::{MetricSignature, Vec4};
use crate::model::{CosmologyModel, ModelError, Observables, ParameterSpec};
use crate::numerics::{QuadratureConfig, integrate, tabulate_integral};

/// Embedded default Planck18-like FLRW preset loaded from `v3/config/models/flrw_planck18.json`.
pub const DEFAULT_FLRW_PLANCK18_JSON: &str =
    include_str!("../../../../config/models/flrw_planck18.json");

/// Constant factor in $E_{\mathrm{de}}(z)$ exponent: $3(1 + w_0 + w_a)$ from fluid equation.
const CPL_DENSITY_EXPONENT_FACTOR: f64 = 3.0;
/// Full-sky volume coefficient for Euclidean sphere: $V_C = \frac{4}{3}\pi D_C^3$.
const FLAT_VOLUME_SPHERE_FACTOR: f64 = 4.0 / 3.0;
/// Full-sky coefficient for curved comoving volume: $V_C = 2\pi R_0^3 \cdot [\dots]$.
const CURVED_VOLUME_FACTOR: f64 = 2.0 * std::f64::consts::PI;

/// Coefficient of $\chi^3$ in $\frac{1}{2}\sinh(2\chi) - \chi$ and $\chi - \frac{1}{2}\sin(2\chi)$: $2^2 / 3! = 2/3$.
const VOLUME_TAYLOR_C3: f64 = 2.0 / 3.0;
/// Coefficient of $\chi^5$: $2^4 / 5! = 2/15$.
const VOLUME_TAYLOR_C5: f64 = 2.0 / 15.0;
/// Coefficient of $\chi^7$: $2^6 / 7! = 4/315$.
const VOLUME_TAYLOR_C7: f64 = 4.0 / 315.0;
/// Coefficient of $\chi^9$: $2^8 / 9! = 2/2835$.
const VOLUME_TAYLOR_C9: f64 = 2.0 / 2835.0;

/// Parameter ID constants shared by config lookup and `CosmologyModel` accessors.
const PARAM_H0: &str = "H0";
const PARAM_OM0: &str = "Om0";
const PARAM_ODE0: &str = "Ode0";
const PARAM_OR0: &str = "Or0";
const PARAM_OK0: &str = "Ok0";
const PARAM_W0: &str = "w0";
const PARAM_WA: &str = "wa";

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

        Ok(Self {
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
        })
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
    ///
    /// - Flat ($\Omega_k = 0$): $D_M = D_C$
    /// - Open ($\Omega_k > 0$): $D_M = \frac{D_H}{\sqrt{\Omega_k}} \sinh(\sqrt{\Omega_k} D_C / D_H)$
    /// - Closed ($\Omega_k < 0$): $D_M = \frac{D_H}{\sqrt{|\Omega_k|}} \sin(\sqrt{|\Omega_k|} D_C / D_H)$
    fn transverse_comoving_distance_mpc(&self, d_c: f64) -> f64 {
        let d_h = self.hubble_distance_mpc();
        match self.metric_signature() {
            MetricSignature::Flat3D => d_c,
            MetricSignature::Minkowski31 => {
                let s = self.ok0.sqrt();
                (d_h / s) * (s * d_c / d_h).sinh()
            }
            MetricSignature::Euclidean4D => {
                let s = (-self.ok0).sqrt();
                (d_h / s) * (s * d_c / d_h).sin()
            }
        }
    }

    /// Full-sky ($4\pi\ \mathrm{sr}$) cumulative comoving volume $V_C(z)$, in $\mathrm{Mpc}^3$.
    ///
    /// With $R_0 = D_H / \sqrt{|\Omega_k|}$ and $\chi = D_C(z) / R_0$:
    /// - Flat: $V_C = \frac{4}{3}\pi D_C^3$
    /// - Open ($k < 0, \Omega_k > 0$): $V_C = 2\pi R_0^3 (\sinh\chi\cosh\chi - \chi)$
    /// - Closed ($k > 0, \Omega_k < 0$): $V_C = 2\pi R_0^3 (\chi - \sin\chi\cos\chi)$
    ///
    /// Uses a 9th-order Taylor expansion for $\chi < \chi_{\mathrm{eps}}$ to prevent
    /// catastrophic cancellation near spatial flatness.
    ///
    /// # References
    /// - Hogg, D. W. (1999), *Distance measures in cosmology*, arXiv:astro-ph/9905116, §7.
    /// - `astropy.cosmology.FLRW.comoving_volume`.
    fn comoving_volume_mpc3(&self, d_c: f64) -> f64 {
        let d_h = self.hubble_distance_mpc();
        match self.metric_signature() {
            MetricSignature::Flat3D => {
                FLAT_VOLUME_SPHERE_FACTOR * std::f64::consts::PI * d_c.powi(3)
            }
            MetricSignature::Minkowski31 => {
                let s = self.ok0.sqrt();
                let r0 = d_h / s;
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
                CURVED_VOLUME_FACTOR * r0.powi(3) * bracket
            }
            MetricSignature::Euclidean4D => {
                let s = (-self.ok0).sqrt();
                let r0 = d_h / s;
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
                CURVED_VOLUME_FACTOR * r0.powi(3) * bracket
            }
        }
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
            PARAM_OM0 => {
                self.om0 = value;
                self.ok0 = 1.0 - self.om0 - self.ode0 - self.or0;
            }
            PARAM_ODE0 => {
                self.ode0 = value;
                self.ok0 = 1.0 - self.om0 - self.ode0 - self.or0;
            }
            PARAM_OR0 => {
                self.or0 = value;
                self.ok0 = 1.0 - self.om0 - self.ode0 - self.or0;
            }
            PARAM_OK0 => {
                self.ok0 = value;
                self.ode0 = 1.0 - self.om0 - self.or0 - self.ok0;
            }
            PARAM_W0 => self.w0 = value,
            PARAM_WA => self.wa = value,
            _ => return Err(ModelError::UnknownParameter(id.to_string())),
        }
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
        let d_c = comoving_distance_mpc;
        let (sin_dec, cos_dec) = obj.dec_rad.sin_cos();
        let (sin_ra, cos_ra) = obj.ra_rad.sin_cos();
        let ux = cos_dec * cos_ra;
        let uy = cos_dec * sin_ra;
        let uz = sin_dec;

        Ok(match self.metric_signature() {
            MetricSignature::Flat3D => Vec4 {
                x: d_c * ux,
                y: d_c * uy,
                z: d_c * uz,
                t: 0.0,
            },
            MetricSignature::Euclidean4D => {
                let r0 = self
                    .curvature_radius_mpc()
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                let (sin_chi, cos_chi) = (d_c / r0).sin_cos();
                Vec4 {
                    x: r0 * sin_chi * ux,
                    y: r0 * sin_chi * uy,
                    z: r0 * sin_chi * uz,
                    t: r0 * cos_chi,
                }
            }
            MetricSignature::Minkowski31 => {
                let r0 = self
                    .curvature_radius_mpc()
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                let chi = d_c / r0;
                let sinh_chi = chi.sinh();
                Vec4 {
                    x: r0 * sinh_chi * ux,
                    y: r0 * sinh_chi * uy,
                    z: r0 * sinh_chi * uz,
                    t: r0 * chi.cosh(),
                }
            }
        })
    }

    /// Computes comoving geodesic distance between two embedded 4D points, in Mpc:
    ///
    /// - Flat: $\|a - b\|_2$
    /// - Closed ($S^3$): $R_0 \arccos(\operatorname{clamp}(\langle a, b \rangle_{++++} / R_0^2, -1, 1))$
    /// - Open ($H^3$): $R_0 \operatorname{acosh}(\max(-\langle a, b \rangle_{+++} / R_0^2, 1))$
    fn geodesic_distance(&self, a: Vec4, b: Vec4) -> Result<f64, ModelError> {
        let sig = self.metric_signature();
        let dist = match sig {
            MetricSignature::Flat3D => {
                let dx = a.x - b.x;
                let dy = a.y - b.y;
                let dz = a.z - b.z;
                (dx * dx + dy * dy + dz * dz).sqrt()
            }
            MetricSignature::Euclidean4D => {
                let r0 = self
                    .curvature_radius_mpc()
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                let cos_chi = (a.dot(b, sig) / (r0 * r0)).clamp(-1.0, 1.0);
                r0 * cos_chi.acos()
            }
            MetricSignature::Minkowski31 => {
                let r0 = self
                    .curvature_radius_mpc()
                    .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))?;
                let cosh_chi = (-a.dot(b, sig) / (r0 * r0)).max(1.0);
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
        let d_m = self.transverse_comoving_distance_mpc(d_c);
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
        let v_c = self.comoving_volume_mpc3(d_c);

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
        Ok(Some(self.comoving_volume_mpc3(d_c)))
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
