//! Outils numériques : quadrature, abaques d'accélération et générateur isotrope.

use crate::catalog::CatalogObject;
use crate::geometry::ProjectionBasis;
use crate::model::{CosmologyModel, ModelError};

/// Options de quadrature numérique.
#[derive(Debug, Clone, Copy)]
pub struct QuadratureConfig {
    pub abs_tol: f64,
    pub rel_tol: f64,
    pub max_depth: usize,
}

/// Paramètres d'un cône d'observation pour la génération d'un catalogue synthétique isotrope.
#[derive(Debug, Clone, Copy)]
pub struct IsotropicConeConfig {
    pub count: usize,
    pub z_min: f64,
    pub z_max: f64,
    pub center_ra_rad: f64,
    pub center_dec_rad: f64,
    pub half_angle_rad: f64,
    pub seed: u64,
}

/// Sous-intervalle déjà évalué aux bornes et au milieu pour éviter les réévaluations de `f`.
#[derive(Debug, Clone, Copy)]
struct SimpsonInterval {
    a: f64,
    b: f64,
    fa: f64,
    fm: f64,
    fb: f64,
    whole: f64,
}

/// Formule de Simpson élémentaire sur `[a, b]` à partir de `f(a)`, `f(m)` et `f(b)`.
fn simpson_rule(a: f64, b: f64, fa: f64, fm: f64, fb: f64) -> f64 {
    (b - a) / 6.0 * (fa + 4.0 * fm + fb)
}

/// Évalue `f(x)` et rejette les valeurs non finies (`NaN` / infini).
fn eval_finite<F>(f: &F, x: f64) -> Result<f64, ModelError>
where
    F: Fn(f64) -> Result<f64, ModelError>,
{
    //    todo!("Appeler f(x)? et vérifier is_finite()")
    let res: f64 = f(x)?;
    if res.is_nan() || res.is_infinite() {
        Err(ModelError::Numerical("Numerical error".to_string()))
    } else {
        Ok(res)
    }
}

/// Fonction utilitaire récursive pour la quadrature de Simpson adaptative.
///
/// Note : `f` est passé par référence (`&F`) afin de pouvoir appeler `integrate_rec`
/// sur les deux demi-intervalles sans déplacer la closure.
fn integrate_rec<F>(
    f: &F,
    interval: SimpsonInterval,
    config: QuadratureConfig,
    depth: usize,
) -> Result<f64, ModelError>
where
    F: Fn(f64) -> Result<f64, ModelError>,
{
    let m = (interval.a + interval.b) / 2.0;
    let ml = (interval.a + m) / 2.0;
    let mr = (m + interval.b) / 2.0;
    let fml = eval_finite(f, ml)?;
    let fmr = eval_finite(f, mr)?;
    let left = simpson_rule(interval.a, m, interval.fa, fml, interval.fm);
    let right = simpson_rule(m, interval.b, interval.fm, fmr, interval.fb);
    let tol = config.abs_tol.max(config.rel_tol * (left + right).abs());
    let delta = (left + right) - interval.whole;

    if delta.abs() / 15.0 <= tol {
        Ok(left + right + delta / 15.0)
    } else if depth == 0 {
        Err(ModelError::Numerical("Depth reach 0".to_string()))
    } else {
        let sil: SimpsonInterval = SimpsonInterval {
            a: interval.a,
            b: m,
            fa: interval.fa,
            fm: fml,
            fb: interval.fm,
            whole: left,
        };
        let sir: SimpsonInterval = SimpsonInterval {
            a: m,
            b: interval.b,
            fa: interval.fm,
            fm: fmr,
            fb: interval.fb,
            whole: right,
        };
        let config_rec = QuadratureConfig {
            abs_tol: config.abs_tol / 2.0,
            rel_tol: config.rel_tol,
            max_depth: config.max_depth,
        };
        Ok(integrate_rec(f, sil, config_rec, depth - 1)?
            + integrate_rec(f, sir, config_rec, depth - 1)?)
    }
}

/// Intégration numérique 1D sur `[a, b]` par méthode de Simpson adaptative.
pub fn integrate<F>(f: F, a: f64, b: f64, config: QuadratureConfig) -> Result<f64, ModelError>
where
    F: Fn(f64) -> Result<f64, ModelError>,
{
    if a == b {
        return Ok(0.0);
    }
    let m = (a + b) / 2.0;
    let fa = eval_finite(&f, a)?;
    let fm = eval_finite(&f, m)?;
    let fb = eval_finite(&f, b)?;
    if a < b {
        let whole = simpson_rule(a, b, fa, fm, fb);
        integrate_rec(
            &f,
            SimpsonInterval {
                a,
                b,
                fa,
                fm,
                fb,
                whole,
            },
            config,
            config.max_depth,
        )
    } else {
        let whole = simpson_rule(b, a, fa, fm, fb);
        Ok(-integrate_rec(
            &f,
            SimpsonInterval {
                a: b,
                b: a,
                fa: fb,
                fm,
                fb: fa,
                whole,
            },
            config,
            config.max_depth,
        )?)
    }
}

/// Petit PRNG déterministe seedé (ex. SplitMix64 ou XorShift64), sans dépendance externe.
#[derive(Debug, Clone)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed}
    }

    /// Retourne un flottant pseudo-aléatoire uniforme dans `[0, 1)`.
    pub fn next_unit_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.state;
        z ^= z >> 30;
        z = z.wrapping_mul(0xBF58476D1CE4E5B9);
        z ^= z >> 27;
        z = z.wrapping_mul(0x94D049BB133111EB);
        z ^= z >> 31;
        let mantisse = ((z >> 11) as f64) * (1.0 / (1u64 << 53) as f64);
        mantisse
    }
}

/// Abaque monotone `(z, V(z))` permettant d'inverser rapidement le volume comobile en redshift.
#[derive(Debug, Clone)]
struct VolumeTable {
    samples: Vec<(f64, f64)>,
}

#[allow(dead_code)]
impl VolumeTable {
    /// Échantillonne `V(z)` sur `[z_min, z_max]` via `model.observables_at(z)`.
    fn build(
        _model: &dyn CosmologyModel,
        _z_min: f64,
        _z_max: f64,
        _steps: usize,
    ) -> Result<Self, ModelError> {
        todo!("Construire la table (z_i, comoving_volume_mpc3) et vérifier la monotonie")
    }

    /// Borne inférieure du volume échantillonné (`V(z_min)`).
    fn v_min(&self) -> f64 {
        todo!("Retourner le volume minimal de la table")
    }

    /// Borne supérieure du volume échantillonné (`V(z_max)`).
    fn v_max(&self) -> f64 {
        todo!("Retourner le volume maximal de la table")
    }

    /// Retrouve le redshift `z` correspondant à `target_volume` par dichotomie + interpolation linéaire.
    fn invert(&self, _target_volume: f64) -> f64 {
        todo!(
            "Utiliser partition_point et interpoler linéairement entre les deux échantillons encadrants"
        )
    }
}

/// Tire une direction uniforme dans un cône d'ouverture `half_angle_rad` autour de `basis.p`.
///
/// Retourne `(ra_rad, dec_rad)` avec `ra_rad ∈ [0, 2π)` et `dec_rad ∈ [-π/2, π/2]`.
#[allow(dead_code)]
fn sample_cone_direction(
    _basis: &ProjectionBasis,
    _half_angle_rad: f64,
    _rng: &mut SeededRng,
) -> (f64, f64) {
    todo!("Tirer (cos_gamma, phi), combiner dans (p, q, r), puis convertir en (ra_rad, dec_rad)")
}

/// Génère un échantillon homogène et isotrope dans un cône donné pour un modèle quelconque.
pub fn generate_isotropic_catalog(
    _model: &dyn CosmologyModel,
    _config: IsotropicConeConfig,
) -> Result<Vec<CatalogObject>, ModelError> {
    todo!(
        "Construire VolumeTable + ProjectionBasis + SeededRng, puis tirer `config.count` CatalogObject"
    )
}
