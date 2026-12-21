//! 4D embedding geometry ($S^3$, $H^3$, $\mathbb{R}^3$), orthogonal projections, and hypercube selection.
//!
//! # References
//! - Triay, R., Spinelli, L., & Lafaye, R. (1995), *Framework for cosmography at high redshift*,
//!   CPT-94/P.3138.

use nalgebra::Vector4;
use serde::{Deserialize, Serialize};

use crate::model::ModelError;

/// Stereographic equatorial scale factor ($2 R_0 \tan(\chi/2) \approx R_0 \chi$ at small $\chi$).
const STEREO_EQUATORIAL_SCALE: f64 = 2.0;
/// Guard floor preventing division by zero near the antipodal pole ($t \to -R_0$) or equator ($t \to 0$).
const PROJECTION_POLE_EPSILON: f64 = 1e-6;

/// Full-sky volume coefficient for a flat Euclidean sphere: $V_C = \frac{4}{3}\pi D_C^3$.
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

/// Position or basis vector in the 4D comoving embedding space $(x, y, z, t)$.
///
/// Coordinates are expressed in Mpc for embedded objects, or dimensionless for
/// orthonormal basis vectors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec4 {
    /// Cartesian $x$ component.
    pub x: f64,
    /// Cartesian $y$ component.
    pub y: f64,
    /// Cartesian $z$ component.
    pub z: f64,
    /// Fourth embedding component $t$ (unused in [`MetricSignature::Flat3D`]).
    pub t: f64,
}

/// Projected point in a 2D view plane.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point2D {
    /// Horizontal view coordinate.
    pub x: f64,
    /// Vertical view coordinate.
    pub y: f64,
}

/// Metric signature of the 4D embedding space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MetricSignature {
    /// Positive spatial curvature ($S^3 \subset \mathbb{R}^4$, signature `++++`, $k > 0$, $\Omega_k < 0$).
    Euclidean4D,
    /// Negative spatial curvature ($H^3 \subset \mathbb{R}^{3,1}$, signature `+++-`, $k < 0$, $\Omega_k > 0$).
    Minkowski31,
    /// Zero spatial curvature ($\mathbb{R}^3$, $t$ component ignored, $k = 0$, $\Omega_k = 0$).
    Flat3D,
}

/// The six historical orthogonal projections of Universe Viewer (3 edge-on, 3 face-on).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewKind {
    /// Projection onto the $(P, T)$ plane.
    Edge1,
    /// Projection onto the $(Q, T)$ plane.
    Edge2,
    /// Projection onto the $(R, T)$ plane.
    Edge3,
    /// Projection onto the $(P, R)$ plane.
    Front1,
    /// Projection onto the $(P, Q)$ plane.
    Front2,
    /// Projection onto the $(Q, R)$ plane.
    Front3,
}

/// Observer orientation frame parameterized by equatorial angles and roll angle $\beta$.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ObserverFrame {
    /// Right ascension $\alpha$ of the line of sight, in radians.
    pub ra_rad: f64,
    /// Declination $\delta$ of the line of sight, in radians in $[-\pi/2, +\pi/2]$.
    pub dec_rad: f64,
    /// Roll rotation angle $\beta$ around the line of sight, in radians.
    pub beta_rad: f64,
}

/// Orthonormal 4D basis $(P, Q, R, T)$ associated with an [`ObserverFrame`].
///
/// The spatial triad $(P, Q, R)$ is right-handed with $t = 0$.
#[derive(Debug, Clone, Copy)]
pub struct ProjectionBasis {
    /// Unit line-of-sight vector $P(\alpha, \delta)$.
    pub p: Vec4,
    /// Unit transverse vector $Q(\alpha, \delta, \beta)$ orthogonal to $P$.
    pub q: Vec4,
    /// Unit transverse vector $R = P \times Q$.
    pub r: Vec4,
    /// Embedding time-axis vector $T = (0, 0, 0, 1)$ for curved spaces, $(0, 0, 0, 0)$ for flat space.
    pub t: Vec4,
}

/// Axis-aligned 4D selection hypercube $[x_{\min}, x_{\max}] \times \dots \times [t_{\min}, t_{\max}]$.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Hypercube4D {
    /// Inclusive lower bounds on all four coordinates.
    pub min: Vec4,
    /// Inclusive upper bounds on all four coordinates.
    pub max: Vec4,
}

impl Vec4 {
    /// Computes the bilinear inner product $\langle u, v \rangle$ under `signature`.
    ///
    /// - [`MetricSignature::Euclidean4D`]: $u_x v_x + u_y v_y + u_z v_z + u_t v_t$
    /// - [`MetricSignature::Minkowski31`]: $u_x v_x + u_y v_y + u_z v_z - u_t v_t$
    /// - [`MetricSignature::Flat3D`]: $u_x v_x + u_y v_y + u_z v_z$
    pub fn dot(&self, other: Self, signature: MetricSignature) -> f64 {
        let (v1, v2): (Vector4<f64>, Vector4<f64>) = match signature {
            MetricSignature::Euclidean4D => (
                [self.x, self.y, self.z, self.t].into(),
                [other.x, other.y, other.z, other.t].into(),
            ),
            MetricSignature::Minkowski31 => (
                [self.x, self.y, self.z, -self.t].into(),
                [other.x, other.y, other.z, other.t].into(),
            ),
            MetricSignature::Flat3D => (
                [self.x, self.y, self.z, 0.0].into(),
                [other.x, other.y, other.z, 0.0].into(),
            ),
        };
        v1.dot(&v2)
    }
}

impl ProjectionBasis {
    /// Constructs the orthonormal basis $(P, Q, R, T)$ from observer spherical angles $(\alpha, \delta, \beta)$.
    ///
    /// $$P = (\cos\delta\cos\alpha,\ \cos\delta\sin\alpha,\ \sin\delta,\ 0)$$
    /// $$Q = (\sin\delta\cos\alpha\cos\beta - \sin\alpha\sin\beta,\ \sin\delta\sin\alpha\cos\beta + \cos\alpha\sin\beta,\ -\cos\delta\cos\beta,\ 0)$$
    /// $$R = P \times Q$$
    ///
    /// Proof of orthonormality: $\|P\|_2 = \|Q\|_2 = 1$ and $P \cdot Q = 0$ identically for all
    /// $(\alpha, \delta, \beta) \in \mathbb{R}^3$, avoiding any $1/\cos\delta$ polar singularity.
    pub fn from_observer(frame: ObserverFrame, signature: MetricSignature) -> Self {
        let (sin_dec, cos_dec) = frame.dec_rad.sin_cos();
        let (sin_ra, cos_ra) = frame.ra_rad.sin_cos();
        let (sin_beta, cos_beta) = frame.beta_rad.sin_cos();

        let p = Vec4 {
            x: cos_dec * cos_ra,
            y: cos_dec * sin_ra,
            z: sin_dec,
            t: 0.0,
        };
        let q = Vec4 {
            x: sin_dec * cos_ra * cos_beta - sin_ra * sin_beta,
            y: sin_dec * sin_ra * cos_beta + cos_ra * sin_beta,
            z: -cos_dec * cos_beta,
            t: 0.0,
        };
        let r = Vec4 {
            x: p.y * q.z - p.z * q.y,
            y: p.z * q.x - p.x * q.z,
            z: p.x * q.y - p.y * q.x,
            t: 0.0,
        };
        let t_axis = match signature {
            MetricSignature::Euclidean4D | MetricSignature::Minkowski31 => 1.0,
            MetricSignature::Flat3D => 0.0,
        };
        let t = Vec4 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            t: t_axis,
        };

        ProjectionBasis { p, q, r, t }
    }

    /// Projects a 4D point onto the plane selected by `view` using `signature`.
    ///
    /// # Sign convention
    /// For [`MetricSignature::Minkowski31`] (`+++-`), edge views evaluate
    /// `point.dot(self.t, Minkowski31) = -point.t`, directly reflecting the metric signature.
    pub fn project(&self, point: Vec4, view: ViewKind, signature: MetricSignature) -> Point2D {
        let (d1, d2) = match view {
            ViewKind::Edge1 => (self.p, self.t),
            ViewKind::Edge2 => (self.q, self.t),
            ViewKind::Edge3 => (self.r, self.t),
            ViewKind::Front1 => (self.p, self.r),
            ViewKind::Front2 => (self.p, self.q),
            ViewKind::Front3 => (self.q, self.r),
        };

        Point2D {
            x: point.dot(d1, signature),
            y: point.dot(d2, signature),
        }
    }
}

impl Hypercube4D {
    /// Returns `true` if `point` lies inside the closed 4D hypercube component-wise.
    pub fn contains(&self, point: Vec4) -> bool {
        (self.min.x..=self.max.x).contains(&point.x)
            && (self.min.y..=self.max.y).contains(&point.y)
            && (self.min.z..=self.max.z).contains(&point.z)
            && (self.min.t..=self.max.t).contains(&point.t)
    }
}

fn require_r0(curvature_radius_mpc: Option<f64>) -> Result<f64, ModelError> {
    curvature_radius_mpc
        .filter(|r| r.is_finite() && *r > 0.0)
        .ok_or_else(|| ModelError::numerical("error.model.missing_curvature_radius"))
}

/// Embeds sky coordinates $(\alpha, \delta)$ and radial comoving distance $D_C$ (in Mpc)
/// into the 4D comoving manifold selected by `signature`:
///
/// - Flat ($\mathbb{R}^3$): $(D_C \hat{u},\ 0)$
/// - Closed ($S^3 \subset \mathbb{R}^4$): $(R_0 \sin\chi\,\hat{u},\ R_0 \cos\chi)$
/// - Open ($H^3 \subset \mathbb{R}^{3,1}$): $(R_0 \sinh\chi\,\hat{u},\ R_0 \cosh\chi)$
pub fn embed_spherical_comoving(
    ra_rad: f64,
    dec_rad: f64,
    comoving_distance_mpc: f64,
    signature: MetricSignature,
    curvature_radius_mpc: Option<f64>,
) -> Result<Vec4, ModelError> {
    let (sin_dec, cos_dec) = dec_rad.sin_cos();
    let (sin_ra, cos_ra) = ra_rad.sin_cos();
    let ux = cos_dec * cos_ra;
    let uy = cos_dec * sin_ra;
    let uz = sin_dec;

    Ok(match signature {
        MetricSignature::Flat3D => Vec4 {
            x: comoving_distance_mpc * ux,
            y: comoving_distance_mpc * uy,
            z: comoving_distance_mpc * uz,
            t: 0.0,
        },
        MetricSignature::Euclidean4D => {
            let r0 = require_r0(curvature_radius_mpc)?;
            let (sin_chi, cos_chi) = (comoving_distance_mpc / r0).sin_cos();
            Vec4 {
                x: r0 * sin_chi * ux,
                y: r0 * sin_chi * uy,
                z: r0 * sin_chi * uz,
                t: r0 * cos_chi,
            }
        }
        MetricSignature::Minkowski31 => {
            let r0 = require_r0(curvature_radius_mpc)?;
            let chi = comoving_distance_mpc / r0;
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

/// Computes the comoving geodesic distance between two embedded 4D points, in Mpc:
///
/// - Flat: $\|a - b\|_2$
/// - Closed ($S^3$): $R_0 \arccos(\operatorname{clamp}(\langle a, b \rangle_{++++} / R_0^2, -1, 1))$
/// - Open ($H^3$): $R_0 \operatorname{acosh}(\max(-\langle a, b \rangle_{+++-} / R_0^2, 1))$
pub fn geodesic_distance_4d(
    a: Vec4,
    b: Vec4,
    signature: MetricSignature,
    curvature_radius_mpc: Option<f64>,
) -> Result<f64, ModelError> {
    let dist = match signature {
        MetricSignature::Flat3D => {
            let dx = a.x - b.x;
            let dy = a.y - b.y;
            let dz = a.z - b.z;
            (dx * dx + dy * dy + dz * dz).sqrt()
        }
        MetricSignature::Euclidean4D => {
            let r0 = require_r0(curvature_radius_mpc)?;
            let cos_chi = (a.dot(b, signature) / (r0 * r0)).clamp(-1.0, 1.0);
            r0 * cos_chi.acos()
        }
        MetricSignature::Minkowski31 => {
            let r0 = require_r0(curvature_radius_mpc)?;
            let cosh_chi = (-a.dot(b, signature) / (r0 * r0)).max(1.0);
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

/// Computes transverse comoving distance $D_M$ (in Mpc) from radial comoving distance $D_C$.
pub fn transverse_comoving_distance(
    comoving_distance_mpc: f64,
    signature: MetricSignature,
    curvature_radius_mpc: Option<f64>,
) -> Result<f64, ModelError> {
    Ok(match signature {
        MetricSignature::Flat3D => comoving_distance_mpc,
        MetricSignature::Minkowski31 => {
            let r0 = require_r0(curvature_radius_mpc)?;
            r0 * (comoving_distance_mpc / r0).sinh()
        }
        MetricSignature::Euclidean4D => {
            let r0 = require_r0(curvature_radius_mpc)?;
            r0 * (comoving_distance_mpc / r0).sin()
        }
    })
}

/// 3D projection mode used when mapping 4D comoving embeddings ($S^3$, $H^3$, $\mathbb{R}^3$)
/// into the interactive 3D WebGL viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Projection3D {
    /// Drops the 4th coordinate $t$: $(x, y, z)$.
    #[default]
    Orthogonal,
    /// Conformal stereographic projection from the antipodal pole $(0, 0, 0, -R_0)$ onto $t = 0$,
    /// scaled by $2 R_0 / (R_0 + t)$ so small distances match Euclidean $D_C$ smoothly.
    Stereographic,
    /// Central gnomonic (Beltrami-Klein) projection onto the tangent hyperplane $t = R_0$,
    /// mapping spatial geodesics to straight lines.
    Gnomonic,
}

/// Projects a 4D embedded point $(x, y, z, t)$ into 3D coordinates `[x, y, z]` (in Mpc)
/// according to `signature` and `mode`.
pub fn project_4d_to_3d(
    point: Vec4,
    signature: MetricSignature,
    curvature_radius_mpc: Option<f64>,
    mode: Projection3D,
) -> Result<[f64; 3], ModelError> {
    if signature == MetricSignature::Flat3D || mode == Projection3D::Orthogonal {
        return Ok([point.x, point.y, point.z]);
    }
    let r0 = require_r0(curvature_radius_mpc)?;
    let floor = PROJECTION_POLE_EPSILON * r0;
    let scale = match mode {
        Projection3D::Orthogonal => 1.0,
        Projection3D::Stereographic => {
            let denom = (r0 + point.t).max(floor);
            (STEREO_EQUATORIAL_SCALE * r0) / denom
        }
        Projection3D::Gnomonic => {
            let denom = point.t.max(floor);
            r0 / denom
        }
    };
    Ok([point.x * scale, point.y * scale, point.z * scale])
}

/// Computes full-sky ($4\pi\ \mathrm{sr}$) cumulative comoving volume $V_C$ (in $\mathrm{Mpc}^3$),
/// switching to a 9th-order Taylor expansion for $\chi < \chi_{\mathrm{eps}}$ near flatness
/// to avoid catastrophic cancellation.
pub fn comoving_volume_full_sky(
    comoving_distance_mpc: f64,
    signature: MetricSignature,
    curvature_radius_mpc: Option<f64>,
    small_chi_taylor_threshold: f64,
) -> Result<f64, ModelError> {
    Ok(match signature {
        MetricSignature::Flat3D => {
            FLAT_VOLUME_SPHERE_FACTOR * std::f64::consts::PI * comoving_distance_mpc.powi(3)
        }
        MetricSignature::Minkowski31 => {
            let r0 = require_r0(curvature_radius_mpc)?;
            let chi = comoving_distance_mpc / r0;
            let bracket = if chi < small_chi_taylor_threshold {
                let c2 = chi * chi;
                chi * c2
                    * (VOLUME_TAYLOR_C3
                        + c2 * (VOLUME_TAYLOR_C5 + c2 * (VOLUME_TAYLOR_C7 + c2 * VOLUME_TAYLOR_C9)))
            } else {
                chi.sinh() * chi.cosh() - chi
            };
            CURVED_VOLUME_FACTOR * r0.powi(3) * bracket
        }
        MetricSignature::Euclidean4D => {
            let r0 = require_r0(curvature_radius_mpc)?;
            let chi = comoving_distance_mpc / r0;
            let bracket = if chi < small_chi_taylor_threshold {
                let c2 = chi * chi;
                chi * c2
                    * (VOLUME_TAYLOR_C3
                        - c2 * (VOLUME_TAYLOR_C5 - c2 * (VOLUME_TAYLOR_C7 - c2 * VOLUME_TAYLOR_C9)))
            } else {
                chi - chi.sin() * chi.cos()
            };
            CURVED_VOLUME_FACTOR * r0.powi(3) * bracket
        }
    })
}
