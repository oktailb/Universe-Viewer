//! Two-point correlation functions $\xi(r)$ and anisotropic $\xi(r_\perp, r_\parallel)$ (Landy–Szalay).

use serde::{Deserialize, Serialize};

use crate::catalog::CatalogObject;
use crate::config::NumericsConfig;
use crate::geometry::{
    CompactTopologyConfig, MetricSignature, ObserverFrame, ProjectionBasis, UnitQuaternion, Vec4,
    binary_icosahedral_group, geodesic_distance_4d,
};
use crate::model::{CosmologyModel, ModelError};
use crate::numerics::{
    DistanceTable, IsotropicConeConfig, SeededRng, generate_isotropic_catalog_with_config,
    sample_cone_direction,
};

const MIN_CORR_BINS: usize = 2;
const MAX_CORR_BINS: usize = 80;
const MIN_CORR2D_BINS: usize = 2;
const MAX_CORR2D_BINS: usize = 32;
const MAX_CORR_DATA_SAMPLES: usize = 1000;
const MAX_CORR_TOPO_DATA_SAMPLES: usize = 600;
const MIN_CORR_RANDOM_SAMPLES: usize = 200;
const MAX_CORR_RANDOM_SAMPLES: usize = 1200;
const MAX_CORR_TOPO_RANDOM_SAMPLES: usize = 800;
const CORR_RANDOM_MULTIPLIER: usize = 2;
const JACKKNIFE_SECTORS: usize = 8;
const RADIAL_PRUNE_EPS_MPC: f64 = 1e-6;
const AUTO_RMAX_PROBE_POINTS: usize = 48;
const AUTO_RMAX_FRACTION: f64 = 0.75;
const MIN_AUTO_RMAX_MPC: f64 = 10.0;
const BOUNDING_CONE_MIN_HALF_ANGLE_RAD: f64 = 1e-4;
const BOUNDING_CENTROID_EPS: f64 = 1e-6;
const FULL_SKY_HALF_ANGLE_EPS: f64 = 1e-3;
const DEFAULT_RANDOM_SEED: u64 = 42;

/// Radial selection prescription $S(z)$ used when synthesizing or supplying the Landy-Szalay
/// random baseline catalog $R$.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RadialSelectionMode {
    /// Homogeneous comoving-volume baseline $dN_R \propto dV_C(z)$ predicted by each model.
    #[default]
    IsotropicVolume,
    /// Empirical smoothed survey selection $S(z) \propto n_{\mathrm{obs}}(z)$ estimated via
    /// Gaussian-kernel smoothing with reflecting redshift boundaries.
    EmpiricalSmoothedNz,
    /// User-supplied external random catalog $R$ capturing arbitrary sky masks and $n(z)$.
    ExternalCatalog,
}

/// Optional topology, radial selection, and external random catalog configuration for two-point
/// correlation diagnostics.
#[derive(Debug, Clone, Copy, Default)]
pub struct CorrelationOptions<'a> {
    /// Compact quotient topology for model A.
    pub topology_a: CompactTopologyConfig,
    /// Compact quotient topology for model B.
    pub topology_b: CompactTopologyConfig,
    /// Radial selection prescription when synthesizing random catalog $R$.
    pub radial_selection: RadialSelectionMode,
    /// Optional external random catalog $R$ overriding synthetic cone/selection generation.
    pub external_randoms: Option<&'a [CatalogObject]>,
}

/// Single comoving-separation bin of the Landy-Szalay two-point correlation function $\xi(r)$.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CorrelationBin {
    /// Inclusive lower comoving separation edge $r_{\mathrm{low}}$ (Mpc).
    pub r_low_mpc: f64,
    /// Upper comoving separation edge $r_{\mathrm{high}}$ (Mpc).
    pub r_high_mpc: f64,
    /// Separation bin center $r_{\mathrm{mid}}$ (Mpc).
    pub r_mid_mpc: f64,
    /// Raw data-data pair count $DD(r)$ under model A.
    pub dd_count: usize,
    /// Raw data-random pair count $DR(r)$ under model A.
    pub dr_count: usize,
    /// Raw random-random pair count $RR(r)$ under model A.
    pub rr_count: usize,
    /// Landy-Szalay correlation $\xi_A(r) = (\widehat{DD} - 2\widehat{DR} + \widehat{RR}) / \widehat{RR}$.
    pub xi_a: Option<f64>,
    /// Optional Landy-Szalay correlation $\xi_B(r)$ under comparison model B.
    pub xi_b: Option<f64>,
    /// Poisson pair uncertainty estimate $\sigma_\xi \approx (1 + \xi_A) / \sqrt{\max(DD, 1)}$.
    pub sigma_a: Option<f64>,
    /// Spatial azimuthal-wedge Jackknife uncertainty estimate $\sigma_{\mathrm{JK}}(r)$ across up to 8 sky sectors.
    pub jackknife_sigma_a: Option<f64>,
}

/// Pair distance statistics and Landy-Szalay two-point correlation function $\xi(r)$.
///
/// Compares the 3D/4D geodesic pair separation distribution of an observed sample $D$
/// against a homogeneous isotropic Poisson catalog $R$ bounded by the same sky cone and
/// redshift span:
///
/// $$\xi_{\mathrm{LS}}(r) = \frac{\widehat{DD}(r) - 2\widehat{DR}(r) + \widehat{RR}(r)}{\widehat{RR}(r)}$$
///
/// # References
/// - Landy, S. D., & Szalay, A. S. (1993), *ApJ* 412, 64–71.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CorrelationReport {
    /// Total valid objects in the input sample (full catalog or active selection).
    pub total_count: usize,
    /// Number of observed objects included in $O(N^2)$ pair counting.
    pub sampled_count: usize,
    /// Number of isotropic random objects generated for the baseline.
    pub random_count: usize,
    /// Maximum comoving separation $r_{\max}$ covered by the bins (Mpc).
    pub r_max_mpc: f64,
    /// Ordered comoving separation bins over $[0, r_{\max}]$.
    pub bins: Vec<CorrelationBin>,
    /// Mean $\xi_A(r)$ across populated bins ($> 0$ indicates clustering excess).
    pub mean_xi_a: Option<f64>,
    /// Peak positive clustering excess $\max_r (\xi_A(r) / \sigma_\xi(r))$, in units of $\sigma$.
    pub peak_significance: Option<f64>,
    /// Radial selection prescription applied to generate the random baseline $R$.
    #[serde(default)]
    pub radial_selection: RadialSelectionMode,
}

/// Single $(r_\perp, r_\parallel)$ cell of the 2D anisotropic correlation function $\xi(r_\perp, r_\parallel)$.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Correlation2DCell {
    /// Transverse separation bin index (`0..bins_perp`).
    pub rp_bin: usize,
    /// Line-of-sight separation bin index (`0..bins_para`).
    pub pi_bin: usize,
    /// Raw data-data pair count $DD(r_\perp, r_\parallel)$ under model A.
    pub dd_count: usize,
    /// Raw data-random pair count $DR(r_\perp, r_\parallel)$ under model A.
    pub dr_count: usize,
    /// Raw random-random pair count $RR(r_\perp, r_\parallel)$ under model A.
    pub rr_count: usize,
    /// Landy-Szalay correlation $\xi_A(r_\perp, r_\parallel)$.
    pub xi_a: Option<f64>,
    /// Optional Landy-Szalay correlation $\xi_B(r_\perp, r_\parallel)$ under model B.
    pub xi_b: Option<f64>,
}

/// 2D anisotropic pair correlation $\xi(r_\perp, r_\parallel)$ probing redshift-space distortions
/// (transverse $r_\perp$ vs line-of-sight $r_\parallel$, e.g. *Fingers of God* & Kaiser squashing).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Correlation2DReport {
    /// Total valid objects in the input sample (full catalog or active selection).
    pub total_count: usize,
    /// Number of observed objects included in pair counting.
    pub sampled_count: usize,
    /// Number of isotropic random objects generated for the baseline.
    pub random_count: usize,
    /// Upper transverse separation bound $r_{\perp,\max}$ (Mpc).
    pub r_perp_max_mpc: f64,
    /// Upper line-of-sight separation bound $r_{\parallel,\max}$ (Mpc).
    pub r_para_max_mpc: f64,
    /// Number of transverse bins $N_\perp$.
    pub bins_perp: usize,
    /// Number of line-of-sight bins $N_\parallel$.
    pub bins_para: usize,
    /// Flattened row-major grid (`pi_bin * bins_perp + rp_bin`).
    pub cells: Vec<Correlation2DCell>,
    /// Peak absolute correlation magnitude $\max |\xi_A|$ across populated cells.
    pub max_abs_xi_a: Option<f64>,
    /// Radial selection prescription applied to generate the random baseline $R$.
    #[serde(default)]
    pub radial_selection: RadialSelectionMode,
}

fn sample_uniform_strided<'a>(
    objects: &[&'a CatalogObject],
    max_len: usize,
) -> Vec<&'a CatalogObject> {
    if objects.len() <= max_len {
        return objects.to_vec();
    }
    let n = objects.len();
    (0..max_len)
        .map(|i| {
            let idx = (i * n) / max_len;
            objects[idx]
        })
        .collect()
}

fn bounding_cone_config(
    objects: &[&CatalogObject],
    random_count: usize,
    seed: u64,
) -> IsotropicConeConfig {
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut sz = 0.0;
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;

    let mut dirs = Vec::with_capacity(objects.len());
    for obj in objects {
        let (sin_dec, cos_dec) = obj.dec_rad.sin_cos();
        let (sin_ra, cos_ra) = obj.ra_rad.sin_cos();
        let ux = cos_dec * cos_ra;
        let uy = cos_dec * sin_ra;
        let uz = sin_dec;
        sx += ux;
        sy += uy;
        sz += uz;
        dirs.push((ux, uy, uz));
        z_min = z_min.min(obj.redshift);
        z_max = z_max.max(obj.redshift);
    }

    let norm = (sx * sx + sy * sy + sz * sz).sqrt();
    let (center_ra_rad, center_dec_rad, half_angle_rad) = if norm < BOUNDING_CENTROID_EPS {
        (0.0, 0.0, std::f64::consts::PI)
    } else {
        let cx = sx / norm;
        let cy = sy / norm;
        let cz = sz / norm;
        let c_dec = cz.clamp(-1.0, 1.0).asin();
        let c_ra = cy.atan2(cx).rem_euclid(std::f64::consts::TAU);
        let mut max_ang = 0.0f64;
        for &(ux, uy, uz) in &dirs {
            let dot = (ux * cx + uy * cy + uz * cz).clamp(-1.0, 1.0);
            max_ang = max_ang.max(dot.acos());
        }
        let capped = if max_ang >= std::f64::consts::PI - FULL_SKY_HALF_ANGLE_EPS {
            std::f64::consts::PI
        } else {
            max_ang.max(BOUNDING_CONE_MIN_HALF_ANGLE_RAD)
        };
        (c_ra, c_dec, capped)
    };

    IsotropicConeConfig {
        count: random_count,
        z_min,
        z_max,
        center_ra_rad,
        center_dec_rad,
        half_angle_rad,
        seed,
    }
}

/// Grid resolution for Gaussian KDE smoothing of empirical survey selection $n(z)$.
const EMPIRICAL_NZ_GRID_BINS: usize = 128;

/// Draws `count` redshifts from a Gaussian-kernel smoothed empirical distribution $n_{\mathrm{obs}}(z)$
/// with reflecting boundaries at $[z_{\min}, z_{\max}]$.
///
/// Uses Silverman's robust bandwidth $h = 0.9 \min(\sigma_z, \mathrm{IQR}/1.34) N^{-1/5}$
/// clamped to $[0.02\,\Delta z, 0.25\,\Delta z]$ so small-scale radial BAO/shot-noise spikes are
/// smoothed out while large-scale survey selection envelopes $S(z)$ (e.g. magnitude limits or
/// Gaussian shells) are preserved strictly within $[z_{\min}, z_{\max}]$.
fn sample_empirical_smoothed_nz(redshifts: &[f64], count: usize, seed: u64) -> Vec<f64> {
    let mut sorted: Vec<f64> = redshifts
        .iter()
        .copied()
        .filter(|z| z.is_finite() && *z >= 0.0)
        .collect();
    if sorted.is_empty() || count == 0 {
        return Vec::new();
    }
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let z_min = sorted[0];
    let z_max = sorted[n - 1];
    let z_span = z_max - z_min;
    if z_span <= 1e-12 {
        return vec![z_min; count];
    }

    let mean = sorted.iter().sum::<f64>() / n as f64;
    let var = sorted
        .iter()
        .map(|&z| {
            let d = z - mean;
            d * d
        })
        .sum::<f64>()
        / n as f64;
    let std_dev = var.sqrt();
    let q25 = sorted[(n - 1) / 4];
    let q75 = sorted[((n - 1) * 3) / 4];
    let iqr_scale = (q75 - q25) / 1.34;
    let scale = if iqr_scale > 0.0 {
        std_dev.min(iqr_scale)
    } else {
        std_dev
    };
    let silverman = 0.9 * scale * (n as f64).powf(-0.2);
    let bandwidth = silverman.clamp(0.02 * z_span, 0.25 * z_span);
    let inv_h2 = 0.5 / (bandwidth * bandwidth);

    let m = EMPIRICAL_NZ_GRID_BINS;
    let dz_bin = z_span / m as f64;
    let mut hist = vec![0.0_f64; m];
    for &z in &sorted {
        let bin = (((z - z_min) / dz_bin).floor() as usize).min(m - 1);
        hist[bin] += 1.0;
    }

    let mut cdf = Vec::with_capacity(m + 1);
    cdf.push(0.0);
    let mut accum = 0.0;
    for k in 0..m {
        let ck = z_min + (k as f64 + 0.5) * dz_bin;
        let mut density = 0.0;
        for (j, &w) in hist.iter().enumerate() {
            if w <= 0.0 {
                continue;
            }
            let cj = z_min + (j as f64 + 0.5) * dz_bin;
            let d_direct = ck - cj;
            let d_low = ck + cj - 2.0 * z_min;
            let d_high = ck + cj - 2.0 * z_max;
            let kern = (-d_direct * d_direct * inv_h2).exp()
                + (-d_low * d_low * inv_h2).exp()
                + (-d_high * d_high * inv_h2).exp();
            density += w * kern;
        }
        accum += density.max(0.0);
        cdf.push(accum);
    }

    if accum <= 0.0 || !accum.is_finite() {
        let mut rng = SeededRng::new(seed);
        return (0..count)
            .map(|_| z_min + rng.next_unit_f64() * z_span)
            .collect();
    }
    for v in &mut cdf {
        *v /= accum;
    }
    cdf[m] = 1.0;

    let mut rng = SeededRng::new(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let u = rng.next_unit_f64().clamp(0.0, 1.0 - f64::EPSILON);
        let idx = cdf
            .partition_point(|&c| c <= u)
            .saturating_sub(1)
            .min(m - 1);
        let c0 = cdf[idx];
        let c1 = cdf[idx + 1];
        let frac = if c1 > c0 {
            ((u - c0) / (c1 - c0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let z = (z_min + (idx as f64 + frac) * dz_bin).clamp(z_min, z_max);
        out.push(z);
    }
    out
}

fn generate_empirical_nz_baseline(
    objects: &[&CatalogObject],
    cone: IsotropicConeConfig,
) -> Vec<CatalogObject> {
    let redshifts_obs: Vec<f64> = objects.iter().map(|o| o.redshift).collect();
    let sampled_z = sample_empirical_smoothed_nz(&redshifts_obs, cone.count, cone.seed);
    let basis = cone_basis_from_config(&cone);
    // Decorrelate angular RNG stream from redshift inversion RNG stream.
    let mut angle_rng = SeededRng::new(cone.seed ^ 0x9E37_79B9_7F4A_7C15);
    sampled_z
        .into_iter()
        .map(|redshift| {
            let (ra_rad, dec_rad) =
                sample_cone_direction(&basis, cone.half_angle_rad, &mut angle_rng);
            CatalogObject {
                id: None,
                ra_rad,
                dec_rad,
                redshift,
                magnitude: None,
                parallax_mas: None,
                color_index: None,
            }
        })
        .collect()
}

enum PreparedRandomBaselines {
    Shared(Vec<CatalogObject>),
    PerSlot {
        a: Vec<CatalogObject>,
        b: Option<Vec<CatalogObject>>,
    },
}

fn prepare_correlation_randoms(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    sampled: &[&CatalogObject],
    cone: IsotropicConeConfig,
    max_rand: usize,
    numerics: &NumericsConfig,
    options: &CorrelationOptions<'_>,
) -> Result<(RadialSelectionMode, PreparedRandomBaselines), ModelError> {
    if let Some(ext) = options.external_randoms {
        let valid_ext: Vec<&CatalogObject> = ext
            .iter()
            .filter(|o| {
                o.ra_rad.is_finite()
                    && o.dec_rad.is_finite()
                    && o.redshift.is_finite()
                    && o.redshift >= 0.0
            })
            .collect();
        if valid_ext.len() < 2 {
            return Err(ModelError::numerical(
                "error.diagnostics.invalid_external_randoms",
            ));
        }
        let randoms: Vec<CatalogObject> = sample_uniform_strided(&valid_ext, max_rand)
            .into_iter()
            .cloned()
            .collect();
        return Ok((
            RadialSelectionMode::ExternalCatalog,
            PreparedRandomBaselines::Shared(randoms),
        ));
    }

    match options.radial_selection {
        RadialSelectionMode::ExternalCatalog => Err(ModelError::numerical(
            "error.diagnostics.invalid_external_randoms",
        )),
        RadialSelectionMode::EmpiricalSmoothedNz => Ok((
            RadialSelectionMode::EmpiricalSmoothedNz,
            PreparedRandomBaselines::Shared(generate_empirical_nz_baseline(sampled, cone)),
        )),
        RadialSelectionMode::IsotropicVolume => {
            let a = generate_random_baseline(
                model_a,
                sampled,
                cone,
                numerics,
                RadialSelectionMode::IsotropicVolume,
            )?;
            let b = match model_b {
                Some(mb) => Some(generate_random_baseline(
                    mb,
                    sampled,
                    cone,
                    numerics,
                    RadialSelectionMode::IsotropicVolume,
                )?),
                None => None,
            };
            Ok((
                RadialSelectionMode::IsotropicVolume,
                PreparedRandomBaselines::PerSlot { a, b },
            ))
        }
    }
}

fn generate_random_baseline(
    model: &dyn CosmologyModel,
    objects: &[&CatalogObject],
    cone: IsotropicConeConfig,
    numerics: &NumericsConfig,
    radial_selection: RadialSelectionMode,
) -> Result<Vec<CatalogObject>, ModelError> {
    if radial_selection == RadialSelectionMode::EmpiricalSmoothedNz {
        return Ok(generate_empirical_nz_baseline(objects, cone));
    }
    match generate_isotropic_catalog_with_config(model, cone, numerics) {
        Ok(randoms) => Ok(randoms),
        Err(_) => {
            // Fallback for custom equation models without a comoving-volume override:
            // preserve exact empirical redshift distribution and uniform cone directions.
            let basis = cone_basis_from_config(&cone);
            let mut rng = SeededRng::new(cone.seed);
            let mut out = Vec::with_capacity(cone.count);
            for _ in 0..cone.count {
                let z_idx = (rng.next_unit_f64() * objects.len() as f64).floor() as usize;
                let redshift = objects[z_idx.min(objects.len() - 1)].redshift;
                let (ra_rad, dec_rad) =
                    sample_cone_direction(&basis, cone.half_angle_rad, &mut rng);
                out.push(CatalogObject {
                    id: None,
                    ra_rad,
                    dec_rad,
                    redshift,
                    magnitude: None,
                    parallax_mas: None,
                    color_index: None,
                });
            }
            Ok(out)
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct CorrPoint {
    pt: Vec4,
    dc: f64,
    sector: usize,
}

fn cone_basis_from_config(cone: &IsotropicConeConfig) -> ProjectionBasis {
    ProjectionBasis::from_observer(
        ObserverFrame {
            ra_rad: cone.center_ra_rad,
            dec_rad: cone.center_dec_rad,
            beta_rad: 0.0,
        },
        MetricSignature::Flat3D,
    )
}

fn sky_sector(basis: &ProjectionBasis, obj: &CatalogObject) -> usize {
    let (sin_dec, cos_dec) = obj.dec_rad.sin_cos();
    let (sin_ra, cos_ra) = obj.ra_rad.sin_cos();
    let ux = cos_dec * cos_ra;
    let uy = cos_dec * sin_ra;
    let uz = sin_dec;
    let proj_q = ux * basis.q.x + uy * basis.q.y + uz * basis.q.z;
    let proj_r = ux * basis.r.x + uy * basis.r.y + uz * basis.r.z;
    if proj_q == 0.0 && proj_r == 0.0 {
        return 0;
    }
    let phi = proj_r.atan2(proj_q) + std::f64::consts::PI;
    let wedge_width = std::f64::consts::TAU / JACKKNIFE_SECTORS as f64;
    ((phi / wedge_width).floor() as isize).clamp(0, (JACKKNIFE_SECTORS - 1) as isize) as usize
}

fn prepare_corr_points(
    model: &dyn CosmologyModel,
    objects: &[&CatalogObject],
    cone_basis: &ProjectionBasis,
    topology: CompactTopologyConfig,
    numerics: &NumericsConfig,
) -> Result<Vec<CorrPoint>, ModelError> {
    if objects.is_empty() {
        return Ok(Vec::new());
    }
    let sig = model.metric_signature();
    let r0 = model.curvature_radius();
    let z_min = objects
        .iter()
        .map(|o| o.redshift)
        .fold(f64::INFINITY, f64::min);
    let z_max = objects
        .iter()
        .map(|o| o.redshift)
        .fold(f64::NEG_INFINITY, f64::max);

    let mut out = Vec::with_capacity(objects.len());
    let mut push_point = |obj: &CatalogObject, dc: f64| -> Result<(), ModelError> {
        let embedded = model.embed_with_distance(obj, dc)?;
        let pt = if matches!(topology, CompactTopologyConfig::None) {
            embedded
        } else {
            topology.fold_point(embedded, sig, r0)?
        };
        out.push(CorrPoint {
            pt,
            dc,
            sector: sky_sector(cone_basis, obj),
        });
        Ok(())
    };

    if objects.len() > 64
        && let Ok(table) = DistanceTable::build_with_config(model, z_min, z_max, numerics)
    {
        for obj in objects {
            let dc = table.eval(obj.redshift)?;
            push_point(obj, dc)?;
        }
    } else {
        for obj in objects {
            match model.comoving_distance_at(obj.redshift) {
                Ok(Some(dc)) if dc.is_finite() => push_point(obj, dc)?,
                Ok(Some(_)) | Err(ModelError::InvalidDomain) => continue,
                Ok(None) => {
                    return Err(ModelError::numerical_with(
                        "error.diagnostics.missing_distance",
                        vec![("model_id", model.id().to_string())],
                    ));
                }
                Err(err) => return Err(err),
            }
        }
    }

    if matches!(topology, CompactTopologyConfig::None) {
        out.sort_by(|a, b| a.dc.total_cmp(&b.dc));
    }
    Ok(out)
}

fn can_prune_radially(
    data_pts: &[CorrPoint],
    rand_pts: &[CorrPoint],
    sig: MetricSignature,
    r0: Option<f64>,
    topology: CompactTopologyConfig,
) -> bool {
    if !matches!(topology, CompactTopologyConfig::None) {
        return false;
    }
    if sig != MetricSignature::Euclidean4D {
        return true;
    }
    let max_dc = data_pts
        .last()
        .map_or(0.0, |p| p.dc)
        .max(rand_pts.last().map_or(0.0, |p| p.dc));
    r0.is_some_and(|r| max_dc <= std::f64::consts::PI * r)
}

fn corr_sample_caps(
    topology_a: CompactTopologyConfig,
    topology_b: Option<CompactTopologyConfig>,
    r_max_mpc: Option<f64>,
) -> (usize, usize) {
    let uses_compact = !matches!(topology_a, CompactTopologyConfig::None)
        || topology_b.is_some_and(|t| !matches!(t, CompactTopologyConfig::None));
    if uses_compact || r_max_mpc.is_none() {
        (MAX_CORR_TOPO_DATA_SAMPLES, MAX_CORR_TOPO_RANDOM_SAMPLES)
    } else {
        (MAX_CORR_DATA_SAMPLES, MAX_CORR_RANDOM_SAMPLES)
    }
}

fn estimate_auto_r_max(
    embedded: &[CorrPoint],
    signature: MetricSignature,
    curvature_radius: Option<f64>,
    topology: CompactTopologyConfig,
    poincare_group: Option<&[UnitQuaternion]>,
) -> Result<f64, ModelError> {
    let n = embedded.len();
    let step = (n / AUTO_RMAX_PROBE_POINTS).max(1);
    let mut probe = Vec::new();
    for i in (0..n).step_by(step) {
        probe.push(embedded[i].pt);
    }
    let mut max_d = 0.0f64;
    for i in 0..probe.len() {
        for j in (i + 1)..probe.len() {
            let d = if matches!(topology, CompactTopologyConfig::None) {
                geodesic_distance_4d(probe[i], probe[j], signature, curvature_radius)?
            } else {
                topology
                    .closest_image_pair(
                        probe[i],
                        probe[j],
                        signature,
                        curvature_radius,
                        poincare_group,
                    )?
                    .2
            };
            if d > max_d {
                max_d = d;
            }
        }
    }
    Ok((max_d * AUTO_RMAX_FRACTION).max(MIN_AUTO_RMAX_MPC))
}

fn prepare_topology_group(
    topology: CompactTopologyConfig,
    signature: MetricSignature,
) -> Result<Option<Vec<UnitQuaternion>>, ModelError> {
    topology.validate()?;
    if matches!(topology, CompactTopologyConfig::PoincareDodecahedron)
        && signature != MetricSignature::Euclidean4D
    {
        return Err(ModelError::numerical(
            "error.geometry.poincare_requires_closed",
        ));
    }
    Ok(
        matches!(topology, CompactTopologyConfig::PoincareDodecahedron)
            .then(binary_icosahedral_group),
    )
}

fn separation_to_chord_sq(
    r_mpc: f64,
    signature: MetricSignature,
    curvature_radius: Option<f64>,
) -> f64 {
    match signature {
        MetricSignature::Flat3D => r_mpc * r_mpc,
        MetricSignature::Euclidean4D => {
            let r0 = curvature_radius.unwrap_or(1.0);
            let half_chi = (0.5 * r_mpc / r0).min(std::f64::consts::FRAC_PI_2);
            let chord = 2.0 * r0 * half_chi.sin();
            chord * chord
        }
        MetricSignature::Minkowski31 => {
            let r0 = curvature_radius.unwrap_or(1.0);
            let half_chi = 0.5 * r_mpc / r0;
            let chord = 2.0 * r0 * half_chi.sinh();
            chord * chord
        }
    }
}

#[inline]
fn pair_chord_sq(a: Vec4, b: Vec4, signature: MetricSignature) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    let dz = a.z - b.z;
    let spatial = dx * dx + dy * dy + dz * dz;
    match signature {
        MetricSignature::Flat3D => spatial,
        MetricSignature::Euclidean4D => {
            let dt = a.t - b.t;
            spatial + dt * dt
        }
        MetricSignature::Minkowski31 => {
            let dt = a.t - b.t;
            (spatial - dt * dt).max(0.0)
        }
    }
}

#[inline]
fn landy_szalay_xi(
    dd: usize,
    dr: usize,
    rr: usize,
    norm_dd: f64,
    norm_dr: f64,
    norm_rr: f64,
) -> Option<f64> {
    if rr == 0 || norm_rr <= 0.0 || norm_dd <= 0.0 || norm_dr <= 0.0 {
        return None;
    }
    let dd_hat = dd as f64 / norm_dd;
    let dr_hat = dr as f64 / norm_dr;
    let rr_hat = rr as f64 / norm_rr;
    Some((dd_hat - 2.0 * dr_hat + rr_hat) / rr_hat)
}

struct SlotPairCounts {
    dd: Vec<usize>,
    dr: Vec<usize>,
    rr: Vec<usize>,
    xi: Vec<Option<f64>>,
    sigma: Vec<Option<f64>>,
    jackknife_sigma: Vec<Option<f64>>,
}

#[allow(clippy::too_many_arguments)]
fn count_slot_correlation(
    model: &dyn CosmologyModel,
    sampled: &[&CatalogObject],
    randoms: &[CatalogObject],
    r_edges: &[f64],
    cone_basis: &ProjectionBasis,
    numerics: &NumericsConfig,
    pre_embedded_data: Option<Vec<CorrPoint>>,
    topology: CompactTopologyConfig,
    compute_jackknife: bool,
) -> Result<SlotPairCounts, ModelError> {
    let bins = r_edges.len() - 1;
    let sig = model.metric_signature();
    let r0 = model.curvature_radius();
    let poincare_group = prepare_topology_group(topology, sig)?;

    let data_pts = match pre_embedded_data {
        Some(v) => v,
        None => prepare_corr_points(model, sampled, cone_basis, topology, numerics)?,
    };
    let rand_refs: Vec<&CatalogObject> = randoms.iter().collect();
    let rand_pts = prepare_corr_points(model, &rand_refs, cone_basis, topology, numerics)?;

    let mut sector_d_counts = [0usize; JACKKNIFE_SECTORS];
    for p in &data_pts {
        sector_d_counts[p.sector] += 1;
    }
    let mut sector_r_counts = [0usize; JACKKNIFE_SECTORS];
    for p in &rand_pts {
        sector_r_counts[p.sector] += 1;
    }

    let mut dd = vec![0usize; bins];
    let mut dr = vec![0usize; bins];
    let mut rr = vec![0usize; bins];
    let mut dd_drop = if compute_jackknife {
        vec![0usize; JACKKNIFE_SECTORS * bins]
    } else {
        Vec::new()
    };
    let mut dr_drop = if compute_jackknife {
        vec![0usize; JACKKNIFE_SECTORS * bins]
    } else {
        Vec::new()
    };
    let mut rr_drop = if compute_jackknife {
        vec![0usize; JACKKNIFE_SECTORS * bins]
    } else {
        Vec::new()
    };

    let record_pair =
        |counts: &mut [usize], drop: &mut [usize], s1: usize, s2: usize, bin: usize| {
            counts[bin] += 1;
            if compute_jackknife {
                drop[s1 * bins + bin] += 1;
                if s2 != s1 {
                    drop[s2 * bins + bin] += 1;
                }
            }
        };

    let max_dist_guard = r_edges[bins] + RADIAL_PRUNE_EPS_MPC;
    let prune_radial = can_prune_radially(&data_pts, &rand_pts, sig, r0, topology);

    if matches!(topology, CompactTopologyConfig::None) {
        let inner_edges: Vec<f64> = r_edges[1..bins]
            .iter()
            .map(|&r| separation_to_chord_sq(r, sig, r0))
            .collect();
        let max_edge_sq = separation_to_chord_sq(r_edges[bins], sig, r0);

        let bin_pair = |a: Vec4, b: Vec4| -> Option<usize> {
            let m = pair_chord_sq(a, b, sig);
            if m > max_edge_sq {
                return None;
            }
            Some(inner_edges.partition_point(|&edge| edge <= m))
        };

        for i in 0..data_pts.len() {
            let pi = data_pts[i];
            for &pj in &data_pts[(i + 1)..] {
                if prune_radial && pj.dc - pi.dc > max_dist_guard {
                    break;
                }
                if let Some(idx) = bin_pair(pi.pt, pj.pt) {
                    record_pair(&mut dd, &mut dd_drop, pi.sector, pj.sector, idx);
                }
            }
        }
        for &pi in &data_pts {
            let start = if prune_radial {
                rand_pts.partition_point(|r| r.dc < pi.dc - max_dist_guard)
            } else {
                0
            };
            for &rj in &rand_pts[start..] {
                if prune_radial && rj.dc - pi.dc > max_dist_guard {
                    break;
                }
                if let Some(idx) = bin_pair(pi.pt, rj.pt) {
                    record_pair(&mut dr, &mut dr_drop, pi.sector, rj.sector, idx);
                }
            }
        }
        for i in 0..rand_pts.len() {
            let ri = rand_pts[i];
            for &rj in &rand_pts[(i + 1)..] {
                if prune_radial && rj.dc - ri.dc > max_dist_guard {
                    break;
                }
                if let Some(idx) = bin_pair(ri.pt, rj.pt) {
                    record_pair(&mut rr, &mut rr_drop, ri.sector, rj.sector, idx);
                }
            }
        }
    } else {
        let r_max = r_edges[bins];
        let inner_r = &r_edges[1..bins];
        let bin_pair_topo = |a: Vec4, b: Vec4| -> Result<Option<usize>, ModelError> {
            let (_, _, dist) =
                topology.closest_image_pair(a, b, sig, r0, poincare_group.as_deref())?;
            if dist > r_max {
                return Ok(None);
            }
            Ok(Some(inner_r.partition_point(|&edge| edge <= dist)))
        };

        for i in 0..data_pts.len() {
            let pi = data_pts[i];
            for &pj in &data_pts[(i + 1)..] {
                if let Some(idx) = bin_pair_topo(pi.pt, pj.pt)? {
                    record_pair(&mut dd, &mut dd_drop, pi.sector, pj.sector, idx);
                }
            }
        }
        for &pi in &data_pts {
            for &rj in &rand_pts {
                if let Some(idx) = bin_pair_topo(pi.pt, rj.pt)? {
                    record_pair(&mut dr, &mut dr_drop, pi.sector, rj.sector, idx);
                }
            }
        }
        for i in 0..rand_pts.len() {
            let ri = rand_pts[i];
            for &rj in &rand_pts[(i + 1)..] {
                if let Some(idx) = bin_pair_topo(ri.pt, rj.pt)? {
                    record_pair(&mut rr, &mut rr_drop, ri.sector, rj.sector, idx);
                }
            }
        }
    }

    let nd = data_pts.len() as f64;
    let nr = rand_pts.len() as f64;
    let norm_dd = 0.5 * nd * (nd - 1.0);
    let norm_dr = nd * nr;
    let norm_rr = 0.5 * nr * (nr - 1.0);

    let mut xi = Vec::with_capacity(bins);
    let mut sigma = Vec::with_capacity(bins);
    let mut jackknife_sigma = Vec::with_capacity(bins);
    let mut jk_vals = Vec::with_capacity(JACKKNIFE_SECTORS);

    for b in 0..bins {
        let Some(val) = landy_szalay_xi(dd[b], dr[b], rr[b], norm_dd, norm_dr, norm_rr) else {
            xi.push(None);
            sigma.push(None);
            jackknife_sigma.push(None);
            continue;
        };
        let sig_est = (1.0 + val.max(-0.99)) / (dd[b].max(1) as f64).sqrt();
        xi.push(Some(val));
        sigma.push(Some(sig_est));

        if !compute_jackknife {
            jackknife_sigma.push(None);
            continue;
        }
        jk_vals.clear();
        for s in 0..JACKKNIFE_SECTORS {
            if sector_d_counts[s] == 0 && sector_r_counts[s] == 0 {
                continue;
            }
            let nd_s = (data_pts.len() - sector_d_counts[s]) as f64;
            let nr_s = (rand_pts.len() - sector_r_counts[s]) as f64;
            let norm_dd_s = 0.5 * nd_s * (nd_s - 1.0);
            let norm_dr_s = nd_s * nr_s;
            let norm_rr_s = 0.5 * nr_s * (nr_s - 1.0);
            if let Some(jk_xi) = landy_szalay_xi(
                dd[b] - dd_drop[s * bins + b],
                dr[b] - dr_drop[s * bins + b],
                rr[b] - rr_drop[s * bins + b],
                norm_dd_s,
                norm_dr_s,
                norm_rr_s,
            ) {
                jk_vals.push(jk_xi);
            }
        }
        let jk_sig = if jk_vals.len() >= 2 {
            let k = jk_vals.len() as f64;
            let mean_jk = jk_vals.iter().sum::<f64>() / k;
            let var = ((k - 1.0) / k)
                * jk_vals
                    .iter()
                    .map(|v| (v - mean_jk) * (v - mean_jk))
                    .sum::<f64>();
            Some(var.sqrt())
        } else {
            None
        };
        jackknife_sigma.push(jk_sig);
    }

    Ok(SlotPairCounts {
        dd,
        dr,
        rr,
        xi,
        sigma,
        jackknife_sigma,
    })
}

/// Computes the Landy-Szalay two-point spatial correlation function $\xi(r)$ for a set of
/// catalog objects (full catalog or active selection) compared to an isotropic random catalog.
///
/// - When `r_max_mpc` is `None`, automatically chooses an informative scale from the sample diameter.
/// - Samples above the configured correlation cap (`1000` in standard geometry, `600` in compact
///   topologies) are uniformly strided to bound runtime in WASM.
pub fn compute_correlation_xi(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
) -> Result<CorrelationReport, ModelError> {
    compute_correlation_xi_with_topology(
        model_a,
        model_b,
        objects,
        bins,
        r_max_mpc,
        seed,
        numerics,
        CompactTopologyConfig::None,
        CompactTopologyConfig::None,
    )
}

/// Computes the Landy-Szalay two-point spatial correlation function $\xi(r)$ under optional
/// compact quotient topologies (`topology_a`, `topology_b`) for models A and B.
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_xi_with_topology(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
    topology_a: CompactTopologyConfig,
    topology_b: CompactTopologyConfig,
) -> Result<CorrelationReport, ModelError> {
    compute_correlation_xi_with_options(
        model_a,
        model_b,
        objects,
        bins,
        r_max_mpc,
        seed,
        numerics,
        CorrelationOptions {
            topology_a,
            topology_b,
            radial_selection: RadialSelectionMode::IsotropicVolume,
            external_randoms: None,
        },
    )
}

/// Computes the Landy-Szalay two-point spatial correlation function $\xi(r)$ with full
/// topology, radial selection, and external random catalog configuration [`CorrelationOptions`].
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_xi_with_options(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
    options: CorrelationOptions<'_>,
) -> Result<CorrelationReport, ModelError> {
    let topology_a = options.topology_a;
    let topology_b = options.topology_b;
    if !(MIN_CORR_BINS..=MAX_CORR_BINS).contains(&bins) {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }
    if let Some(rmax) = r_max_mpc
        && (!rmax.is_finite() || rmax <= 0.0)
    {
        return Err(ModelError::OutOfRange {
            name: "r_max_mpc".to_string(),
            value: rmax,
        });
    }
    let poincare_a = prepare_topology_group(topology_a, model_a.metric_signature())?;
    if let Some(mb) = model_b {
        let _ = prepare_topology_group(topology_b, mb.metric_signature())?;
    }

    let valid: Vec<&CatalogObject> = objects
        .iter()
        .copied()
        .filter(|o| o.redshift.is_finite() && o.redshift >= 0.0)
        .collect();
    if valid.len() < 2 {
        let reported_mode = if options.external_randoms.is_some() {
            RadialSelectionMode::ExternalCatalog
        } else {
            options.radial_selection
        };
        return Ok(CorrelationReport {
            total_count: valid.len(),
            radial_selection: reported_mode,
            ..CorrelationReport::default()
        });
    }

    let (max_data, max_rand) = corr_sample_caps(topology_a, model_b.map(|_| topology_b), r_max_mpc);
    let sampled = sample_uniform_strided(&valid, max_data);
    let random_count =
        (sampled.len() * CORR_RANDOM_MULTIPLIER).clamp(MIN_CORR_RANDOM_SAMPLES, max_rand);
    let cone = bounding_cone_config(&sampled, random_count, seed.unwrap_or(DEFAULT_RANDOM_SEED));
    let cone_basis = cone_basis_from_config(&cone);

    let embedded_a = prepare_corr_points(model_a, &sampled, &cone_basis, topology_a, numerics)?;
    let r_max = match r_max_mpc {
        Some(v) => v,
        None => estimate_auto_r_max(
            &embedded_a,
            model_a.metric_signature(),
            model_a.curvature_radius(),
            topology_a,
            poincare_a.as_deref(),
        )?,
    };

    let mut r_edges = Vec::with_capacity(bins + 1);
    for i in 0..=bins {
        let edge = if i == bins {
            r_max
        } else {
            r_max * (i as f64 / bins as f64)
        };
        r_edges.push(edge);
    }

    let (radial_selection, prepared_randoms) = prepare_correlation_randoms(
        model_a, model_b, &sampled, cone, max_rand, numerics, &options,
    )?;
    let (randoms_a_ref, randoms_b_opt_ref): (&[CatalogObject], Option<&[CatalogObject]>) =
        match &prepared_randoms {
            PreparedRandomBaselines::Shared(shared) => (shared.as_slice(), Some(shared.as_slice())),
            PreparedRandomBaselines::PerSlot { a, b } => (a.as_slice(), b.as_deref()),
        };

    let counts_a = count_slot_correlation(
        model_a,
        &sampled,
        randoms_a_ref,
        &r_edges,
        &cone_basis,
        numerics,
        Some(embedded_a),
        topology_a,
        true,
    )?;

    let counts_b = match model_b {
        Some(mb) => {
            let randoms_b_ref = randoms_b_opt_ref.unwrap_or(randoms_a_ref);
            Some(count_slot_correlation(
                mb,
                &sampled,
                randoms_b_ref,
                &r_edges,
                &cone_basis,
                numerics,
                None,
                topology_b,
                false,
            )?)
        }
        None => None,
    };

    let mut out_bins = Vec::with_capacity(bins);
    let mut xi_sum = 0.0;
    let mut xi_count = 0usize;
    let mut peak_sig: Option<f64> = None;

    for b in 0..bins {
        let xi_a = counts_a.xi[b];
        let sigma_a = counts_a.sigma[b];
        if let (Some(xv), Some(sv)) = (xi_a, sigma_a) {
            xi_sum += xv;
            xi_count += 1;
            if sv > 0.0 {
                let z_score = xv / sv;
                peak_sig = Some(peak_sig.map_or(z_score, |prev| prev.max(z_score)));
            }
        }
        out_bins.push(CorrelationBin {
            r_low_mpc: r_edges[b],
            r_high_mpc: r_edges[b + 1],
            r_mid_mpc: 0.5 * (r_edges[b] + r_edges[b + 1]),
            dd_count: counts_a.dd[b],
            dr_count: counts_a.dr[b],
            rr_count: counts_a.rr[b],
            xi_a,
            xi_b: counts_b.as_ref().and_then(|cb| cb.xi[b]),
            sigma_a,
            jackknife_sigma_a: counts_a.jackknife_sigma[b],
        });
    }

    Ok(CorrelationReport {
        total_count: valid.len(),
        sampled_count: sampled.len(),
        random_count: randoms_a_ref.len(),
        r_max_mpc: r_max,
        bins: out_bins,
        mean_xi_a: (xi_count > 0).then_some(xi_sum / xi_count as f64),
        peak_significance: peak_sig,
        radial_selection,
    })
}

/// Decomposes pair separation `(a, b)` into `(r_perp, r_parallel)` along the midpoint line of sight.
///
/// In flat $\mathbb{R}^3$, projects $\vec{s} = b - a$ onto the midpoint direction $\frac{1}{2}(a + b)$.
/// In curved spaces ($S^3 \subset \mathbb{R}^4$ and $H^3 \subset \mathbb{R}^{3,1}$), projects the exact
/// geodesic tangent $\hat{e}_{ab} \propto b - a$ at the manifold midpoint $M \propto a + b$ onto the
/// unit radial geodesic tangent $\hat{\ell}_M \in T_M \mathcal{M}$ pointing away from the observer
/// $O = (0, 0, 0, R_0)$, guaranteeing $r_\perp^2 + r_\parallel^2 = d_{\mathrm{geod}}(a, b)^2$ even near
/// or beyond the hyperspherical equator ($\chi \ge \pi/2$).
pub fn pair_perp_para(
    a: Vec4,
    b: Vec4,
    sig: MetricSignature,
    r0: Option<f64>,
) -> Result<(f64, f64), ModelError> {
    if sig == MetricSignature::Flat3D {
        let sx = b.x - a.x;
        let sy = b.y - a.y;
        let sz = b.z - a.z;
        let s_sq = sx * sx + sy * sy + sz * sz;
        if s_sq <= 0.0 {
            return Ok((0.0, 0.0));
        }
        let s_norm = s_sq.sqrt();

        let mut mx = 0.5 * (a.x + b.x);
        let mut my = 0.5 * (a.y + b.y);
        let mut mz = 0.5 * (a.z + b.z);
        let mut m_norm = (mx * mx + my * my + mz * mz).sqrt();
        if m_norm <= 1e-12 {
            mx = a.x;
            my = a.y;
            mz = a.z;
            m_norm = (mx * mx + my * my + mz * mz).sqrt();
        }
        let (pi_flat, rp_flat) = if m_norm > 1e-12 {
            let inv_m = 1.0 / m_norm;
            let ux = mx * inv_m;
            let uy = my * inv_m;
            let uz = mz * inv_m;
            let s_para = sx * ux + sy * uy + sz * uz;
            // Compute orthogonal residual vector directly to avoid sqrt(s^2 - s_para^2) cancellation on radial pairs.
            let px = sx - s_para * ux;
            let py = sy - s_para * uy;
            let pz = sz - s_para * uz;
            let rp = (px * px + py * py + pz * pz).sqrt();
            (s_para.abs(), rp)
        } else {
            (s_norm, 0.0)
        };
        return Ok((rp_flat, pi_flat));
    }

    let d_geod = geodesic_distance_4d(a, b, sig, r0)?;
    if d_geod <= 0.0 {
        return Ok((0.0, 0.0));
    }
    let Some(r0_val) = r0 else {
        return Err(ModelError::numerical(
            "error.model.missing_curvature_radius",
        ));
    };

    let diff = Vec4 {
        x: b.x - a.x,
        y: b.y - a.y,
        z: b.z - a.z,
        t: b.t - a.t,
    };
    let diff_norm_sq = diff.dot(diff, sig);
    if diff_norm_sq <= 0.0 {
        return Ok((0.0, 0.0));
    }

    let sum = Vec4 {
        x: a.x + b.x,
        y: a.y + b.y,
        z: a.z + b.z,
        t: a.t + b.t,
    };
    let sum_norm_sq = match sig {
        MetricSignature::Euclidean4D => sum.dot(sum, sig),
        MetricSignature::Minkowski31 => -sum.dot(sum, sig),
        MetricSignature::Flat3D => unreachable!(),
    };
    let eps_sq = 1e-24 * r0_val * r0_val;
    if sum_norm_sq <= eps_sq {
        // Antipodal pair on S^3 (a + b = 0): minimizing geodesic passes through the observer plane.
        return Ok((0.0, d_geod));
    }

    let sum_spatial_sq = sum.x * sum.x + sum.y * sum.y + sum.z * sum.z;
    if sum_spatial_sq <= eps_sq {
        // Symmetric pair whose manifold midpoint lies at the observer (or antipode) O.
        return Ok((0.0, d_geod));
    }

    // Radial geodesic tangent at midpoint M proportional to sum, avoiding t^2 - R0^2 cancellation:
    // scale-invariant form (sum.t * sum_xyz, +/- sum_spatial_sq) orthogonal to M in both S^3 and H^3.
    let v_los_t = match sig {
        MetricSignature::Euclidean4D => -sum_spatial_sq,
        MetricSignature::Minkowski31 => sum_spatial_sq,
        MetricSignature::Flat3D => unreachable!(),
    };
    let v_los = Vec4 {
        x: sum.t * sum.x,
        y: sum.t * sum.y,
        z: sum.t * sum.z,
        t: v_los_t,
    };
    let los_norm_sq = v_los.dot(v_los, sig);
    if los_norm_sq <= 0.0 {
        return Ok((0.0, d_geod));
    }

    let inv_d = 1.0 / diff_norm_sq.sqrt();
    let inv_l = 1.0 / los_norm_sq.sqrt();
    let u_delta = Vec4 {
        x: diff.x * inv_d,
        y: diff.y * inv_d,
        z: diff.z * inv_d,
        t: diff.t * inv_d,
    };
    let u_los = Vec4 {
        x: v_los.x * inv_l,
        y: v_los.y * inv_l,
        z: v_los.z * inv_l,
        t: v_los.t * inv_l,
    };
    let cos_theta = u_delta.dot(u_los, sig).clamp(-1.0, 1.0);
    // Project orthogonal tangent residual directly in T_M M to avoid sqrt(1 - cos^2) cancellation near theta = 0.
    let perp = Vec4 {
        x: u_delta.x - cos_theta * u_los.x,
        y: u_delta.y - cos_theta * u_los.y,
        z: u_delta.z - cos_theta * u_los.z,
        t: u_delta.t - cos_theta * u_los.t,
    };
    let sin_theta = perp.dot(perp, sig).max(0.0).sqrt().min(1.0);
    let pi = d_geod * cos_theta.abs();
    let rp = d_geod * sin_theta;
    Ok((rp, pi))
}

struct SlotPairCounts2D {
    dd: Vec<usize>,
    dr: Vec<usize>,
    rr: Vec<usize>,
    xi: Vec<Option<f64>>,
}

#[allow(clippy::too_many_arguments)]
fn count_slot_correlation_2d(
    model: &dyn CosmologyModel,
    sampled: &[&CatalogObject],
    randoms: &[CatalogObject],
    bins_perp: usize,
    bins_para: usize,
    r_perp_max: f64,
    r_para_max: f64,
    cone_basis: &ProjectionBasis,
    numerics: &NumericsConfig,
    pre_embedded_data: Option<Vec<CorrPoint>>,
    topology: CompactTopologyConfig,
) -> Result<SlotPairCounts2D, ModelError> {
    let total_cells = bins_perp * bins_para;
    let sig = model.metric_signature();
    let r0 = model.curvature_radius();
    let poincare_group = prepare_topology_group(topology, sig)?;

    let data_pts = match pre_embedded_data {
        Some(v) => v,
        None => prepare_corr_points(model, sampled, cone_basis, topology, numerics)?,
    };
    let rand_refs: Vec<&CatalogObject> = randoms.iter().collect();
    let rand_pts = prepare_corr_points(model, &rand_refs, cone_basis, topology, numerics)?;

    let pair_sig = match topology {
        CompactTopologyConfig::FlatTorus3 { .. } => MetricSignature::Flat3D,
        CompactTopologyConfig::None | CompactTopologyConfig::PoincareDodecahedron => sig,
    };
    let pair_r0 = match topology {
        CompactTopologyConfig::FlatTorus3 { .. } => None,
        CompactTopologyConfig::None | CompactTopologyConfig::PoincareDodecahedron => r0,
    };

    let bin_pair = |a: Vec4, b: Vec4| -> Result<Option<usize>, ModelError> {
        let (a_rep, b_rep) = if matches!(topology, CompactTopologyConfig::None) {
            (a, b)
        } else {
            let (ar, br, _) =
                topology.closest_image_pair(a, b, sig, r0, poincare_group.as_deref())?;
            (ar, br)
        };
        let (rp, pi) = pair_perp_para(a_rep, b_rep, pair_sig, pair_r0)?;
        if rp > r_perp_max || pi > r_para_max {
            return Ok(None);
        }
        let rp_idx = ((rp / r_perp_max) * bins_perp as f64)
            .floor()
            .clamp(0.0, (bins_perp - 1) as f64) as usize;
        let pi_idx = ((pi / r_para_max) * bins_para as f64)
            .floor()
            .clamp(0.0, (bins_para - 1) as f64) as usize;
        Ok(Some(pi_idx * bins_perp + rp_idx))
    };

    let max_dist_guard = r_perp_max.hypot(r_para_max) + RADIAL_PRUNE_EPS_MPC;
    let prune_radial = can_prune_radially(&data_pts, &rand_pts, sig, r0, topology);

    let mut dd = vec![0usize; total_cells];
    for i in 0..data_pts.len() {
        let pi = data_pts[i];
        for &pj in &data_pts[(i + 1)..] {
            if prune_radial && pj.dc - pi.dc > max_dist_guard {
                break;
            }
            if let Some(idx) = bin_pair(pi.pt, pj.pt)? {
                dd[idx] += 1;
            }
        }
    }

    let mut dr = vec![0usize; total_cells];
    for &pi in &data_pts {
        let start = if prune_radial {
            rand_pts.partition_point(|r| r.dc < pi.dc - max_dist_guard)
        } else {
            0
        };
        for &rj in &rand_pts[start..] {
            if prune_radial && rj.dc - pi.dc > max_dist_guard {
                break;
            }
            if let Some(idx) = bin_pair(pi.pt, rj.pt)? {
                dr[idx] += 1;
            }
        }
    }

    let mut rr = vec![0usize; total_cells];
    for i in 0..rand_pts.len() {
        let ri = rand_pts[i];
        for &rj in &rand_pts[(i + 1)..] {
            if prune_radial && rj.dc - ri.dc > max_dist_guard {
                break;
            }
            if let Some(idx) = bin_pair(ri.pt, rj.pt)? {
                rr[idx] += 1;
            }
        }
    }

    let nd = data_pts.len() as f64;
    let nr = rand_pts.len() as f64;
    let norm_dd = 0.5 * nd * (nd - 1.0);
    let norm_dr = nd * nr;
    let norm_rr = 0.5 * nr * (nr - 1.0);

    let xi = (0..total_cells)
        .map(|k| landy_szalay_xi(dd[k], dr[k], rr[k], norm_dd, norm_dr, norm_rr))
        .collect();

    Ok(SlotPairCounts2D { dd, dr, rr, xi })
}

/// Computes the 2D anisotropic Landy-Szalay correlation $\xi(r_\perp, r_\parallel)$
/// decomposing pair separations into transverse $r_\perp$ and line-of-sight $r_\parallel$ bins.
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_2d(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins_perp: usize,
    bins_para: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
) -> Result<Correlation2DReport, ModelError> {
    compute_correlation_2d_with_topology(
        model_a,
        model_b,
        objects,
        bins_perp,
        bins_para,
        r_max_mpc,
        seed,
        numerics,
        CompactTopologyConfig::None,
        CompactTopologyConfig::None,
    )
}

/// Computes the 2D anisotropic Landy-Szalay correlation $\xi(r_\perp, r_\parallel)$ under
/// optional compact quotient topologies (`topology_a`, `topology_b`) for models A and B.
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_2d_with_topology(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins_perp: usize,
    bins_para: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
    topology_a: CompactTopologyConfig,
    topology_b: CompactTopologyConfig,
) -> Result<Correlation2DReport, ModelError> {
    compute_correlation_2d_with_options(
        model_a,
        model_b,
        objects,
        bins_perp,
        bins_para,
        r_max_mpc,
        seed,
        numerics,
        CorrelationOptions {
            topology_a,
            topology_b,
            radial_selection: RadialSelectionMode::IsotropicVolume,
            external_randoms: None,
        },
    )
}

/// Computes the 2D anisotropic Landy-Szalay correlation $\xi(r_\perp, r_\parallel)$ with full
/// topology, radial selection, and external random catalog configuration [`CorrelationOptions`].
#[allow(clippy::too_many_arguments)]
pub fn compute_correlation_2d_with_options(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    objects: &[&CatalogObject],
    bins_perp: usize,
    bins_para: usize,
    r_max_mpc: Option<f64>,
    seed: Option<u64>,
    numerics: &NumericsConfig,
    options: CorrelationOptions<'_>,
) -> Result<Correlation2DReport, ModelError> {
    let topology_a = options.topology_a;
    let topology_b = options.topology_b;
    if !(MIN_CORR2D_BINS..=MAX_CORR2D_BINS).contains(&bins_perp)
        || !(MIN_CORR2D_BINS..=MAX_CORR2D_BINS).contains(&bins_para)
    {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }
    if let Some(rmax) = r_max_mpc
        && (!rmax.is_finite() || rmax <= 0.0)
    {
        return Err(ModelError::OutOfRange {
            name: "r_max_mpc".to_string(),
            value: rmax,
        });
    }
    let poincare_a = prepare_topology_group(topology_a, model_a.metric_signature())?;
    if let Some(mb) = model_b {
        let _ = prepare_topology_group(topology_b, mb.metric_signature())?;
    }

    let valid: Vec<&CatalogObject> = objects
        .iter()
        .copied()
        .filter(|o| o.redshift.is_finite() && o.redshift >= 0.0)
        .collect();
    if valid.len() < 2 {
        let reported_mode = if options.external_randoms.is_some() {
            RadialSelectionMode::ExternalCatalog
        } else {
            options.radial_selection
        };
        return Ok(Correlation2DReport {
            total_count: valid.len(),
            radial_selection: reported_mode,
            ..Correlation2DReport::default()
        });
    }

    let (max_data, max_rand) = corr_sample_caps(topology_a, model_b.map(|_| topology_b), r_max_mpc);
    let sampled = sample_uniform_strided(&valid, max_data);
    let random_count =
        (sampled.len() * CORR_RANDOM_MULTIPLIER).clamp(MIN_CORR_RANDOM_SAMPLES, max_rand);
    let cone = bounding_cone_config(&sampled, random_count, seed.unwrap_or(DEFAULT_RANDOM_SEED));
    let cone_basis = cone_basis_from_config(&cone);

    let embedded_a = prepare_corr_points(model_a, &sampled, &cone_basis, topology_a, numerics)?;
    let r_max = match r_max_mpc {
        Some(v) => v,
        None => estimate_auto_r_max(
            &embedded_a,
            model_a.metric_signature(),
            model_a.curvature_radius(),
            topology_a,
            poincare_a.as_deref(),
        )?,
    };

    let (radial_selection, prepared_randoms) = prepare_correlation_randoms(
        model_a, model_b, &sampled, cone, max_rand, numerics, &options,
    )?;
    let (randoms_a_ref, randoms_b_opt_ref): (&[CatalogObject], Option<&[CatalogObject]>) =
        match &prepared_randoms {
            PreparedRandomBaselines::Shared(shared) => (shared.as_slice(), Some(shared.as_slice())),
            PreparedRandomBaselines::PerSlot { a, b } => (a.as_slice(), b.as_deref()),
        };

    let counts_a = count_slot_correlation_2d(
        model_a,
        &sampled,
        randoms_a_ref,
        bins_perp,
        bins_para,
        r_max,
        r_max,
        &cone_basis,
        numerics,
        Some(embedded_a),
        topology_a,
    )?;

    let counts_b = match model_b {
        Some(mb) => {
            let randoms_b_ref = randoms_b_opt_ref.unwrap_or(randoms_a_ref);
            Some(count_slot_correlation_2d(
                mb,
                &sampled,
                randoms_b_ref,
                bins_perp,
                bins_para,
                r_max,
                r_max,
                &cone_basis,
                numerics,
                None,
                topology_b,
            )?)
        }
        None => None,
    };

    let mut cells = Vec::with_capacity(bins_perp * bins_para);
    let mut max_abs_xi_a: Option<f64> = None;
    for pi_bin in 0..bins_para {
        for rp_bin in 0..bins_perp {
            let idx = pi_bin * bins_perp + rp_bin;
            let xi_a = counts_a.xi[idx];
            if let Some(xv) = xi_a {
                max_abs_xi_a = Some(max_abs_xi_a.map_or(xv.abs(), |m| m.max(xv.abs())));
            }
            cells.push(Correlation2DCell {
                rp_bin,
                pi_bin,
                dd_count: counts_a.dd[idx],
                dr_count: counts_a.dr[idx],
                rr_count: counts_a.rr[idx],
                xi_a,
                xi_b: counts_b.as_ref().and_then(|cb| cb.xi[idx]),
            });
        }
    }

    Ok(Correlation2DReport {
        total_count: valid.len(),
        sampled_count: sampled.len(),
        random_count: randoms_a_ref.len(),
        r_perp_max_mpc: r_max,
        r_para_max_mpc: r_max,
        bins_perp,
        bins_para,
        cells,
        max_abs_xi_a,
        radial_selection,
    })
}
