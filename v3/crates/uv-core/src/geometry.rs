//! Géométrie 4D, métriques de plongement (S³, H³, R³), 6 projections orthogonales et hypercube.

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
    pub fn dot(&self, _other: Self, _signature: MetricSignature) -> f64 {
        todo!("Produit scalaire selon la signature métrique")
    }
}

impl ProjectionBasis {
    pub fn from_observer(_frame: ObserverFrame, _signature: MetricSignature) -> Self {
        todo!("Construire la base (P, Q, R, T) à partir de (α, δ, β)")
    }

    pub fn project(&self, _point: Vec4, _view: ViewKind, _signature: MetricSignature) -> Point2D {
        todo!("Projeter un point 4D sur l'une des 6 vues 2D")
    }
}

impl Hypercube4D {
    pub fn contains(&self, _point: Vec4) -> bool {
        todo!("Tester l'appartenance d'un point 4D à l'hypercube")
    }
}
