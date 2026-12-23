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
/// Subdivision segments per geodesic edge when drawing a spherical Poincaré dodecahedron in $S^3$.
const POINCARE_EDGE_SUBDIVISIONS: usize = 4;
/// Squared edge-length cutoff separating dodecahedron edges ($4/\phi^2 \approx 1.528$) from face diagonals ($4$).
const DODECAHEDRON_EDGE_DIST2_CUTOFF: f64 = 1.8;
/// Scalar part range selecting the 12 nearest face-pairing elements ($\cos(\pi/5) = \phi/2 \approx 0.809$) of $I^*$,
/// excluding the identity element ($w = 1$).
const POINCARE_NEIGHBOR_W_MIN: f64 = 0.8;
const POINCARE_IDENTITY_W_MAX: f64 = 0.999;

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

/// Spatial compact (multi-connected) quotient topology for cosmographic visualization and geodesics.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum CompactTopologyConfig {
    /// Simply connected universal cover ($\mathbb{R}^3$, $S^3$, or $H^3$).
    #[default]
    None,
    /// Flat 3-torus $T^3 = \mathbb{R}^3 / (L_x \mathbb{Z} \times L_y \mathbb{Z} \times L_z \mathbb{Z})$
    /// with fundamental domain $[-L_x/2, L_x/2) \times [-L_y/2, L_y/2) \times [-L_z/2, L_z/2)$.
    FlatTorus3 {
        /// Periodicity length along comoving $x$, in Mpc ($> 0$).
        lx_mpc: f64,
        /// Periodicity length along comoving $y$, in Mpc ($> 0$).
        ly_mpc: f64,
        /// Periodicity length along comoving $z$, in Mpc ($> 0$).
        lz_mpc: f64,
    },
    /// Poincaré dodecahedral space $S^3 / I^*$ defined on closed 3-sphere spatial geometries
    /// ([`MetricSignature::Euclidean4D`]), generated by the 120-element binary icosahedral group $I^*$.
    PoincareDodecahedron,
}

/// Unit quaternion `[w, x, y, z]` representing an element of $SU(2) \cong S^3$.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitQuaternion {
    /// Real/time component $w = t / R_0$.
    pub w: f64,
    /// Pure imaginary components $(x, y, z) / R_0$.
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl UnitQuaternion {
    /// Multiplies (composes) two unit quaternions in $SU(2)$.
    pub fn compose(self, rhs: Self) -> Self {
        Self {
            w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
            x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
        }
    }

    fn dot4(self, rhs: Self) -> f64 {
        self.w * rhs.w + self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    /// Computes the $S^3$ geodesic angle $\theta \in [0, \pi]$ between two unit quaternions,
    /// using the chord half-angle formula $2\arcsin(\|q_a - q_b\|/2)$ when $\langle q_a, q_b\rangle \ge 0$
    /// to avoid $\arccos(1 - \epsilon)$ precision loss near $\theta = 0$.
    fn geodesic_angle(self, other: Self, dot: f64) -> f64 {
        if dot >= 0.0 {
            let dw = self.w - other.w;
            let dx = self.x - other.x;
            let dy = self.y - other.y;
            let dz = self.z - other.z;
            let half_chord = 0.5 * (dw * dw + dx * dx + dy * dy + dz * dz).sqrt();
            2.0 * half_chord.min(1.0).asin()
        } else {
            dot.clamp(-1.0, 1.0).acos()
        }
    }

    fn from_vec4(point: Vec4, r0: f64) -> Self {
        Self {
            w: point.t / r0,
            x: point.x / r0,
            y: point.y / r0,
            z: point.z / r0,
        }
    }

    fn to_vec4(self, r0: f64) -> Vec4 {
        Vec4 {
            x: self.x * r0,
            y: self.y * r0,
            z: self.z * r0,
            t: self.w * r0,
        }
    }
}

fn wrap_torus_coord(val: f64, period: f64) -> f64 {
    val - period * (val / period + 0.5).floor()
}

/// Generates all 120 unit quaternions of the binary icosahedral group $I^* \subset SU(2)$.
///
/// Consists of:
/// - 8 signed coordinate axes $(\pm 1, 0, 0, 0)$ and permutations,
/// - 16 half-integer combinations $(\pm \frac{1}{2}, \pm \frac{1}{2}, \pm \frac{1}{2}, \pm \frac{1}{2})$,
/// - 96 even ($A_4$) permutations of $(\pm \frac{\phi}{2}, \pm \frac{1}{2}, \pm \frac{1}{2\phi}, 0)$
///   with $\phi = (1 + \sqrt{5}) / 2$.
pub fn binary_icosahedral_group() -> Vec<UnitQuaternion> {
    let phi = 0.5 * (1.0 + 5.0_f64.sqrt());
    let b = 0.5 * phi;
    let a = 0.5;
    let c = 0.5 / phi;

    let mut group = Vec::with_capacity(120);

    for axis in 0..4 {
        for &sign in &[-1.0_f64, 1.0_f64] {
            let mut q = [0.0; 4];
            q[axis] = sign;
            group.push(UnitQuaternion {
                w: q[0],
                x: q[1],
                y: q[2],
                z: q[3],
            });
        }
    }

    for mask in 0..16 {
        let s = |bit: usize| if (mask & (1 << bit)) != 0 { 0.5 } else { -0.5 };
        group.push(UnitQuaternion {
            w: s(0),
            x: s(1),
            y: s(2),
            z: s(3),
        });
    }

    let base = [b, a, c, 0.0];
    for p0 in 0..4 {
        for p1 in 0..4 {
            if p1 == p0 {
                continue;
            }
            for p2 in 0..4 {
                if p2 == p0 || p2 == p1 {
                    continue;
                }
                let p3 = 6 - p0 - p1 - p2;
                let perm = [p0, p1, p2, p3];
                let mut inv = 0usize;
                for i in 0..4 {
                    for j in (i + 1)..4 {
                        if perm[i] > perm[j] {
                            inv += 1;
                        }
                    }
                }
                if !inv.is_multiple_of(2) {
                    continue;
                }
                let zero_slot = perm
                    .iter()
                    .position(|&idx| idx == 3)
                    .expect("index 3 present");
                for smask in 0..8 {
                    let mut q = [0.0; 4];
                    let mut bit = 0usize;
                    for slot in 0..4 {
                        let val = base[perm[slot]];
                        if slot == zero_slot {
                            q[slot] = 0.0;
                        } else {
                            let sign = if (smask & (1 << bit)) != 0 { 1.0 } else { -1.0 };
                            bit += 1;
                            q[slot] = sign * val;
                        }
                    }
                    group.push(UnitQuaternion {
                        w: q[0],
                        x: q[1],
                        y: q[2],
                        z: q[3],
                    });
                }
            }
        }
    }

    group
}

/// Returns the 12 face-pairing nearest-neighbor holonomies of the Poincaré dodecahedral space
/// (elements of $I^*$ with scalar part $w = \cos(\pi/5) = \phi/2$).
pub fn poincare_adjacent_holonomies() -> Vec<UnitQuaternion> {
    binary_icosahedral_group()
        .into_iter()
        .filter(|q| q.w > POINCARE_NEIGHBOR_W_MIN && q.w < POINCARE_IDENTITY_W_MAX)
        .collect()
}

fn poincare_fundamental_vertices() -> Vec<[f64; 3]> {
    let phi = 0.5 * (1.0 + 5.0_f64.sqrt());
    let inv_phi = 1.0 / phi;
    let mut verts = Vec::with_capacity(20);
    for &sx in &[-1.0, 1.0] {
        for &sy in &[-1.0, 1.0] {
            for &sz in &[-1.0, 1.0] {
                verts.push([sx, sy, sz]);
            }
        }
    }
    for &s1 in &[-1.0, 1.0] {
        for &s2 in &[-1.0, 1.0] {
            verts.push([0.0, s1 * phi, s2 * inv_phi]);
            verts.push([s2 * inv_phi, 0.0, s1 * phi]);
            verts.push([s1 * phi, s2 * inv_phi, 0.0]);
        }
    }
    verts
}

fn closest_poincare_image(
    qa: UnitQuaternion,
    qb: UnitQuaternion,
    group: &[UnitQuaternion],
) -> (UnitQuaternion, f64) {
    let mut best = qb;
    let mut max_dot = -1.0_f64;
    for g in group {
        let cand = g.compose(qb);
        let dot = qa.dot4(cand);
        if dot > max_dot {
            max_dot = dot;
            best = cand;
        }
    }
    (best, max_dot)
}

impl CompactTopologyConfig {
    /// Validates periodicity lengths and topology parameters.
    pub fn validate(&self) -> Result<(), ModelError> {
        if let Self::FlatTorus3 {
            lx_mpc,
            ly_mpc,
            lz_mpc,
        } = *self
        {
            for (name, val) in [("lx_mpc", lx_mpc), ("ly_mpc", ly_mpc), ("lz_mpc", lz_mpc)] {
                if !val.is_finite() || val <= 0.0 {
                    return Err(ModelError::OutOfRange {
                        name: name.to_string(),
                        value: val,
                    });
                }
            }
        }
        Ok(())
    }

    /// Folds an embedded 4D point into the fundamental Dirichlet domain of this topology.
    pub fn fold_point(
        &self,
        point: Vec4,
        signature: MetricSignature,
        curvature_radius_mpc: Option<f64>,
    ) -> Result<Vec4, ModelError> {
        self.validate()?;
        match *self {
            Self::None => Ok(point),
            Self::FlatTorus3 {
                lx_mpc,
                ly_mpc,
                lz_mpc,
            } => Ok(Vec4 {
                x: wrap_torus_coord(point.x, lx_mpc),
                y: wrap_torus_coord(point.y, ly_mpc),
                z: wrap_torus_coord(point.z, lz_mpc),
                t: point.t,
            }),
            Self::PoincareDodecahedron => {
                if signature != MetricSignature::Euclidean4D {
                    return Err(ModelError::numerical(
                        "error.geometry.poincare_requires_closed",
                    ));
                }
                let r0 = require_r0(curvature_radius_mpc)?;
                let q = UnitQuaternion::from_vec4(point, r0);
                let mut best = q;
                let mut best_w = f64::NEG_INFINITY;
                for g in binary_icosahedral_group() {
                    let cand = g.compose(q);
                    if cand.w > best_w {
                        best_w = cand.w;
                        best = cand;
                    }
                }
                Ok(best.to_vec4(r0))
            }
        }
    }

    /// Computes the minimal geodesic distance (Mpc) between `a` and `b` across quotient holonomies.
    pub fn minimal_geodesic_distance(
        &self,
        a: Vec4,
        b: Vec4,
        signature: MetricSignature,
        curvature_radius_mpc: Option<f64>,
    ) -> Result<f64, ModelError> {
        self.validate()?;
        match *self {
            Self::None => geodesic_distance_4d(a, b, signature, curvature_radius_mpc),
            Self::FlatTorus3 {
                lx_mpc,
                ly_mpc,
                lz_mpc,
            } => {
                let dx = wrap_torus_coord(a.x - b.x, lx_mpc);
                let dy = wrap_torus_coord(a.y - b.y, ly_mpc);
                let dz = wrap_torus_coord(a.z - b.z, lz_mpc);
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if !dist.is_finite() {
                    return Err(ModelError::numerical(
                        "error.numerical.non_finite_geodesic_distance",
                    ));
                }
                Ok(dist)
            }
            Self::PoincareDodecahedron => {
                if signature != MetricSignature::Euclidean4D {
                    return Err(ModelError::numerical(
                        "error.geometry.poincare_requires_closed",
                    ));
                }
                let r0 = require_r0(curvature_radius_mpc)?;
                let qa = UnitQuaternion::from_vec4(a, r0);
                let qb = UnitQuaternion::from_vec4(b, r0);
                let group = binary_icosahedral_group();
                let (best_b, max_dot) = closest_poincare_image(qa, qb, &group);
                Ok(r0 * qa.geodesic_angle(best_b, max_dot))
            }
        }
    }

    /// Resolves `(a_rep, b_rep, d_min)` where `a_rep` and `b_rep` are quotient representatives
    /// realizing the minimal geodesic separation `d_min` (Mpc), avoiding repeated $I^*$ group
    /// allocations when `poincare_group` is precomputed.
    pub fn closest_image_pair(
        &self,
        a: Vec4,
        b: Vec4,
        signature: MetricSignature,
        curvature_radius_mpc: Option<f64>,
        poincare_group: Option<&[UnitQuaternion]>,
    ) -> Result<(Vec4, Vec4, f64), ModelError> {
        self.validate()?;
        match *self {
            Self::None => {
                let d = geodesic_distance_4d(a, b, signature, curvature_radius_mpc)?;
                Ok((a, b, d))
            }
            Self::FlatTorus3 {
                lx_mpc,
                ly_mpc,
                lz_mpc,
            } => {
                let dx = wrap_torus_coord(b.x - a.x, lx_mpc);
                let dy = wrap_torus_coord(b.y - a.y, ly_mpc);
                let dz = wrap_torus_coord(b.z - a.z, lz_mpc);
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if !dist.is_finite() {
                    return Err(ModelError::numerical(
                        "error.numerical.non_finite_geodesic_distance",
                    ));
                }
                let b_near = Vec4 {
                    x: a.x + dx,
                    y: a.y + dy,
                    z: a.z + dz,
                    t: a.t,
                };
                Ok((a, b_near, dist))
            }
            Self::PoincareDodecahedron => {
                if signature != MetricSignature::Euclidean4D {
                    return Err(ModelError::numerical(
                        "error.geometry.poincare_requires_closed",
                    ));
                }
                let r0 = require_r0(curvature_radius_mpc)?;
                let qa = UnitQuaternion::from_vec4(a, r0);
                let qb = UnitQuaternion::from_vec4(b, r0);
                let owned_group;
                let group = match poincare_group {
                    Some(g) => g,
                    None => {
                        owned_group = binary_icosahedral_group();
                        &owned_group
                    }
                };
                let (best_b, max_dot) = closest_poincare_image(qa, qb, group);
                let dist = r0 * qa.geodesic_angle(best_b, max_dot);
                if !dist.is_finite() {
                    return Err(ModelError::numerical(
                        "error.numerical.non_finite_geodesic_distance",
                    ));
                }
                Ok((a, best_b.to_vec4(r0), dist))
            }
        }
    }

    /// Generates nearest-neighbor ghost replicas of `points` (sampled every `stride` points):
    ///
    /// - [`CompactTopologyConfig::FlatTorus3`]: the 26 shifts in $\{-1, 0, 1\}^3 \setminus \{(0,0,0)\}$.
    /// - [`CompactTopologyConfig::PoincareDodecahedron`]: the 12 adjacent pentagonal face neighbors.
    pub fn adjacent_replicas(
        &self,
        points: &[Vec4],
        signature: MetricSignature,
        curvature_radius_mpc: Option<f64>,
        stride: usize,
    ) -> Result<Vec<Vec4>, ModelError> {
        self.validate()?;
        let step = stride.max(1);
        match *self {
            Self::None => Ok(Vec::new()),
            Self::FlatTorus3 {
                lx_mpc,
                ly_mpc,
                lz_mpc,
            } => {
                let sample_count = points.len().div_ceil(step);
                let mut out = Vec::with_capacity(sample_count * 26);
                for ix in -1_i8..=1 {
                    for iy in -1_i8..=1 {
                        for iz in -1_i8..=1 {
                            if ix == 0 && iy == 0 && iz == 0 {
                                continue;
                            }
                            let sx = f64::from(ix) * lx_mpc;
                            let sy = f64::from(iy) * ly_mpc;
                            let sz = f64::from(iz) * lz_mpc;
                            for p in points.iter().step_by(step) {
                                out.push(Vec4 {
                                    x: p.x + sx,
                                    y: p.y + sy,
                                    z: p.z + sz,
                                    t: p.t,
                                });
                            }
                        }
                    }
                }
                Ok(out)
            }
            Self::PoincareDodecahedron => {
                if signature != MetricSignature::Euclidean4D {
                    return Err(ModelError::numerical(
                        "error.geometry.poincare_requires_closed",
                    ));
                }
                let r0 = require_r0(curvature_radius_mpc)?;
                let holonomies = poincare_adjacent_holonomies();
                let sample_count = points.len().div_ceil(step);
                let mut out = Vec::with_capacity(sample_count * holonomies.len());
                for g in holonomies {
                    for p in points.iter().step_by(step) {
                        let q = UnitQuaternion::from_vec4(*p, r0);
                        out.push(g.compose(q).to_vec4(r0));
                    }
                }
                Ok(out)
            }
        }
    }

    /// Returns line-segment endpoints representing the fundamental domain boundary.
    pub fn wireframe_segments(
        &self,
        signature: MetricSignature,
        curvature_radius_mpc: Option<f64>,
    ) -> Result<Vec<(Vec4, Vec4)>, ModelError> {
        self.validate()?;
        match *self {
            Self::None => Ok(Vec::new()),
            Self::FlatTorus3 {
                lx_mpc,
                ly_mpc,
                lz_mpc,
            } => {
                let hx = 0.5 * lx_mpc;
                let hy = 0.5 * ly_mpc;
                let hz = 0.5 * lz_mpc;
                let corners = [
                    Vec4 {
                        x: -hx,
                        y: -hy,
                        z: -hz,
                        t: 0.0,
                    },
                    Vec4 {
                        x: hx,
                        y: -hy,
                        z: -hz,
                        t: 0.0,
                    },
                    Vec4 {
                        x: hx,
                        y: hy,
                        z: -hz,
                        t: 0.0,
                    },
                    Vec4 {
                        x: -hx,
                        y: hy,
                        z: -hz,
                        t: 0.0,
                    },
                    Vec4 {
                        x: -hx,
                        y: -hy,
                        z: hz,
                        t: 0.0,
                    },
                    Vec4 {
                        x: hx,
                        y: -hy,
                        z: hz,
                        t: 0.0,
                    },
                    Vec4 {
                        x: hx,
                        y: hy,
                        z: hz,
                        t: 0.0,
                    },
                    Vec4 {
                        x: -hx,
                        y: hy,
                        z: hz,
                        t: 0.0,
                    },
                ];
                let edge_idx = [
                    (0, 1),
                    (1, 2),
                    (2, 3),
                    (3, 0),
                    (4, 5),
                    (5, 6),
                    (6, 7),
                    (7, 4),
                    (0, 4),
                    (1, 5),
                    (2, 6),
                    (3, 7),
                ];
                Ok(edge_idx
                    .into_iter()
                    .map(|(a, b)| (corners[a], corners[b]))
                    .collect())
            }
            Self::PoincareDodecahedron => {
                if signature != MetricSignature::Euclidean4D {
                    return Err(ModelError::numerical(
                        "error.geometry.poincare_requires_closed",
                    ));
                }
                let r0 = require_r0(curvature_radius_mpc)?;
                let phi = 0.5 * (1.0 + 5.0_f64.sqrt());
                // Exact S³ circumradius: tan(chi_v) = tan(pi/10) / ((1+phi)/sqrt(3*(1+phi^2))).
                let cos_in_vert = (1.0 + phi) / (3.0 * (1.0 + phi * phi)).sqrt();
                let chi_v = ((std::f64::consts::PI / 10.0).tan() / cos_in_vert).atan();
                let (sin_v, cos_v) = chi_v.sin_cos();

                let raw_verts = poincare_fundamental_vertices();
                let s3_verts: Vec<UnitQuaternion> = raw_verts
                    .iter()
                    .map(|v| {
                        let norm = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                        UnitQuaternion {
                            w: cos_v,
                            x: sin_v * (v[0] / norm),
                            y: sin_v * (v[1] / norm),
                            z: sin_v * (v[2] / norm),
                        }
                    })
                    .collect();

                let mut segments = Vec::with_capacity(30 * POINCARE_EDGE_SUBDIVISIONS);
                for i in 0..raw_verts.len() {
                    for j in (i + 1)..raw_verts.len() {
                        let dx = raw_verts[i][0] - raw_verts[j][0];
                        let dy = raw_verts[i][1] - raw_verts[j][1];
                        let dz = raw_verts[i][2] - raw_verts[j][2];
                        if dx * dx + dy * dy + dz * dz >= DODECAHEDRON_EDGE_DIST2_CUTOFF {
                            continue;
                        }
                        let a = s3_verts[i];
                        let b = s3_verts[j];
                        let omega = a.dot4(b).clamp(-1.0, 1.0).acos();
                        let sin_omega = omega.sin();
                        let slerp = |t_frac: f64| -> Vec4 {
                            let c0 = ((1.0 - t_frac) * omega).sin() / sin_omega;
                            let c1 = (t_frac * omega).sin() / sin_omega;
                            UnitQuaternion {
                                w: c0 * a.w + c1 * b.w,
                                x: c0 * a.x + c1 * b.x,
                                y: c0 * a.y + c1 * b.y,
                                z: c0 * a.z + c1 * b.z,
                            }
                            .to_vec4(r0)
                        };
                        let mut prev = slerp(0.0);
                        for step in 1..=POINCARE_EDGE_SUBDIVISIONS {
                            let curr = slerp(step as f64 / POINCARE_EDGE_SUBDIVISIONS as f64);
                            segments.push((prev, curr));
                            prev = curr;
                        }
                    }
                }
                Ok(segments)
            }
        }
    }
}
