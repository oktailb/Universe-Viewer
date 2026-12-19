//! Géométrie 4D, métriques de plongement (S³, H³, R³), 6 projections orthogonales et hypercube.

use nalgebra::Vector4;
use serde::{Deserialize, Serialize};

/// Vecteur dans l'espace de plongement 4D (x, y, z, t).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec4 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub t: f64,
}

/// Point projeté dans le plan 2D d'une vue.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

/// Signature métrique de l'espace de plongement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MetricSignature {
    /// Courbure positive (S³ ⊂ R⁴, signature ++++).
    Euclidean4D,
    /// Courbure négative (H³ ⊂ R^{3,1}, signature +++-).
    Minkowski31,
    /// Courbure nulle (R³, composante t ignorée).
    Flat3D,
}

/// Les 6 projections orthogonales historiques d'Universe Viewer (3 Edge-on + 3 Face-on).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewKind {
    Edge1,
    Edge2,
    Edge3,
    Front1,
    Front2,
    Front3,
}

/// Repère d'observation orienté par (ascension droite, déclinaison, rotation beta).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ObserverFrame {
    pub ra_rad: f64,
    pub dec_rad: f64,
    pub beta_rad: f64,
}

/// Base orthonormée 4D (P, Q, R, T) associée à un `ObserverFrame`.
#[derive(Debug, Clone, Copy)]
pub struct ProjectionBasis {
    pub p: Vec4,
    pub q: Vec4,
    pub r: Vec4,
    pub t: Vec4,
}

/// Sélection par hypercube 4D (bornes min/max sur les 4 axes du repère de projection).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Hypercube4D {
    pub min: Vec4,
    pub max: Vec4,
}

impl Vec4 {
    pub fn dot(&self, other: Self, signature: MetricSignature) -> f64 {
        let v1: Vector4<f64>;
        let v2: Vector4<f64> = match signature {
            MetricSignature::Euclidean4D => {
                v1 = [self.x, self.y, self.z, self.t].into();
                [other.x, other.y, other.z, other.t].into()
            }
            MetricSignature::Minkowski31 => {
                v1 = [self.x, self.y, self.z, -self.t].into();
                [other.x, other.y, other.z, other.t].into()
            }
            MetricSignature::Flat3D => {
                v1 = [self.x, self.y, self.z, 0.0].into();
                [other.x, other.y, other.z, 0.0].into()
            }
        };
        v1.dot(&v2)
    }
}

impl ProjectionBasis {
    pub fn from_observer(frame: ObserverFrame, signature: MetricSignature) -> Self {
        let p: Vec4 = Vec4 {
            x: frame.dec_rad.cos() * frame.ra_rad.cos(),
            y: frame.dec_rad.cos() * frame.ra_rad.sin(),
            z: frame.dec_rad.sin(),
            t: 0.0,
        };
        let q: Vec4 = Vec4 {
            x: frame.dec_rad.sin() * frame.ra_rad.cos() * frame.beta_rad.cos()
                - frame.ra_rad.sin() * frame.beta_rad.sin(),
            y: frame.dec_rad.sin() * frame.ra_rad.sin() * frame.beta_rad.cos()
                + frame.ra_rad.cos() * frame.beta_rad.sin(),
            z: -frame.dec_rad.cos() * frame.beta_rad.cos(),
            t: 0.0,
        };
        let r: Vec4 = Vec4 {
            x: p.y * q.z - p.z * q.y,
            y: p.z * q.x - p.x * q.z,
            z: p.x * q.y - p.y * q.x,
            t: 0.0,
        };
        let mut t: Vec4 = Vec4 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            t: 0.0,
        };
        match signature {
            MetricSignature::Euclidean4D => t.t = 1.0,
            MetricSignature::Minkowski31 => t.t = 1.0,
            MetricSignature::Flat3D => t.t = 0.0,
        }

        ProjectionBasis { p, q, r, t }
    }

    pub fn project(&self, point: Vec4, view: ViewKind, signature: MetricSignature) -> Point2D {
        let d1: Vec4;
        let d2: Vec4;
        (d1, d2) = match view {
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
    pub fn contains(&self, point: Vec4) -> bool {
        // Test composante par composante (et non lexicographique).
        (self.min.x..=self.max.x).contains(&point.x)
            && (self.min.y..=self.max.y).contains(&point.y)
            && (self.min.z..=self.max.z).contains(&point.z)
            && (self.min.t..=self.max.t).contains(&point.t)
    }
}
