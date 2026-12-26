//! Galactic coordinate transforms and trigonometric parallax distance utilities.
//!
//! Converts ICRS/J2000 equatorial coordinates $(\alpha, \delta)$ and trigonometric
//! parallaxes $\varpi$ (mas) into heliocentric Galactic Cartesian coordinates $(X, Y, Z)$
//! measured in parsecs ($\mathrm{pc}$):
//!
//! - $+X$ points from the Sun toward the Galactic Center ($l = 0^\circ,\ b = 0^\circ$).
//! - $+Y$ points along the direction of Galactic rotation ($l = 90^\circ,\ b = 0^\circ$).
//! - $+Z$ points toward the North Galactic Pole ($b = +90^\circ$).
//!
//! # References
//! - ESA (1997), *The Hipparcos and Tycho Catalogues*, Vol. 1, Sec. 1.5.3, eq. 1.5.11.
//! - GRAVITY Collaboration (2019), *A&A* 625, L10 ($R_0 \approx 8178\ \mathrm{pc}$).

use std::f64::consts::{FRAC_PI_2, TAU};

use serde::Serialize;

use crate::catalog::CatalogObject;

/// Distance from the Sun to the Galactic Center (Sgr A*), in parsecs (GRAVITY 2019).
pub const GALACTIC_CENTER_DISTANCE_PC: f64 = 8178.0;

/// Milliarcseconds per arcsecond ($1\ \mathrm{pc} = 1000\ \mathrm{mas} \cdot \mathrm{pc} / \varpi$).
pub const MAS_PER_ARCSEC: f64 = 1000.0;

/// Orthogonal ICRS (J2000) to Galactic rotation matrix (Hipparcos/ESA Vol. 1, eq. 1.5.11).
pub const R_ICRS_TO_GAL: [[f64; 3]; 3] = [
    [
        -0.054_875_560_416_215_4,
        -0.873_437_090_234_885,
        -0.483_835_015_548_713_2,
    ],
    [
        0.494_109_427_875_583_7,
        -0.444_829_629_960_011_2,
        0.746_982_244_497_219,
    ],
    [
        -0.867_666_149_019_004_7,
        -0.198_076_373_431_201_5,
        0.455_983_776_175_066_9,
    ],
];

/// Converts a strictly positive trigonometric parallax $\varpi$ (mas) to distance in parsecs.
///
/// Returns `None` for non-finite, zero, or negative parallaxes.
pub fn parallax_mas_to_pc(parallax_mas: f64) -> Option<f64> {
    if !parallax_mas.is_finite() || parallax_mas <= 0.0 {
        return None;
    }
    let dist_pc = MAS_PER_ARCSEC / parallax_mas;
    dist_pc.is_finite().then_some(dist_pc)
}

/// Computes the heliocentric Galactic unit vector `[x, y, z]` from ICRS $(\alpha, \delta)$ (rad).
pub fn equatorial_to_galactic_unit(ra_rad: f64, dec_rad: f64) -> [f64; 3] {
    let (sin_dec, cos_dec) = dec_rad.sin_cos();
    let (sin_ra, cos_ra) = ra_rad.sin_cos();
    let eq = [cos_dec * cos_ra, cos_dec * sin_ra, sin_dec];
    [
        R_ICRS_TO_GAL[0][0] * eq[0] + R_ICRS_TO_GAL[0][1] * eq[1] + R_ICRS_TO_GAL[0][2] * eq[2],
        R_ICRS_TO_GAL[1][0] * eq[0] + R_ICRS_TO_GAL[1][1] * eq[1] + R_ICRS_TO_GAL[1][2] * eq[2],
        R_ICRS_TO_GAL[2][0] * eq[0] + R_ICRS_TO_GAL[2][1] * eq[1] + R_ICRS_TO_GAL[2][2] * eq[2],
    ]
}

/// Converts ICRS $(\alpha, \delta)$ (rad) to Galactic longitude and latitude $(l, b)$ (rad),
/// with $l \in [0, 2\pi)$ and $b \in [-\pi/2, +\pi/2]$.
pub fn equatorial_to_galactic(ra_rad: f64, dec_rad: f64) -> (f64, f64) {
    let [gx, gy, gz] = equatorial_to_galactic_unit(ra_rad, dec_rad);
    let mut l_rad = gy.atan2(gx).rem_euclid(TAU);
    if l_rad >= TAU {
        l_rad = 0.0;
    }
    let b_rad = gz.clamp(-1.0, 1.0).asin().clamp(-FRAC_PI_2, FRAC_PI_2);
    (l_rad, b_rad)
}

/// Converts ICRS $(\alpha, \delta)$ (rad) and heliocentric distance $d$ (pc) to Galactic
/// Cartesian coordinates `[X, Y, Z]` in parsecs.
pub fn star_cartesian_pc(ra_rad: f64, dec_rad: f64, distance_pc: f64) -> [f64; 3] {
    let [gx, gy, gz] = equatorial_to_galactic_unit(ra_rad, dec_rad);
    [gx * distance_pc, gy * distance_pc, gz * distance_pc]
}

/// Computes Pogson absolute magnitude $M = m - 5 \log_{10}(d / 10\ \mathrm{pc})$ for a star
/// at heliocentric distance `distance_pc` (pc) with apparent magnitude `apparent_mag`.
pub fn absolute_magnitude_from_pc(apparent_mag: f64, distance_pc: f64) -> Option<f64> {
    if !apparent_mag.is_finite() || !distance_pc.is_finite() || distance_pc <= 0.0 {
        return None;
    }
    let abs_mag = apparent_mag - 5.0 * (distance_pc / 10.0).log10();
    abs_mag.is_finite().then_some(abs_mag)
}

/// Single plotted star on a Hertzsprung–Russell diagram (`color_index`, `abs_mag`).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct HrPoint {
    /// Photometric color index (`BP-RP` or `B-V`, mag).
    pub color_index: f32,
    /// Absolute magnitude $M = m - 5\log_{10}(d / 10\ \mathrm{pc})$ (mag).
    pub abs_mag: f32,
}

/// Summary and uniformly sampled points for a stellar Hertzsprung–Russell diagram.
#[derive(Debug, Clone, Serialize)]
pub struct HrDiagramReport {
    /// Total number of objects inspected (catalog or active selection).
    pub total_count: usize,
    /// Number of objects with valid parallax, apparent magnitude, and color index.
    pub valid_count: usize,
    /// Minimum photometric color index among valid stars (mag).
    pub color_min: f64,
    /// Maximum photometric color index among valid stars (mag).
    pub color_max: f64,
    /// Minimum (brightest) absolute magnitude among valid stars (mag).
    pub abs_mag_min: f64,
    /// Maximum (faintest) absolute magnitude among valid stars (mag).
    pub abs_mag_max: f64,
    /// Uniformly strided sample of points `(color_index, abs_mag)`.
    pub points: Vec<HrPoint>,
}

/// Computes a Hertzsprung–Russell diagram (`M` vs `BP-RP` / `B-V`) from stellar objects.
pub fn compute_hr_diagram(objects: &[&CatalogObject], max_points: usize) -> HrDiagramReport {
    let cap = max_points.max(1);
    let mut valid_all: Vec<HrPoint> = Vec::new();
    let mut c_min = f64::INFINITY;
    let mut c_max = f64::NEG_INFINITY;
    let mut m_min = f64::INFINITY;
    let mut m_max = f64::NEG_INFINITY;

    for obj in objects {
        let (Some(mag), Some(ci), Some(plx)) = (obj.magnitude, obj.color_index, obj.parallax_mas)
        else {
            continue;
        };
        if !ci.is_finite() {
            continue;
        }
        let Some(d_pc) = parallax_mas_to_pc(plx) else {
            continue;
        };
        let Some(abs_m) = absolute_magnitude_from_pc(mag, d_pc) else {
            continue;
        };
        if ci < c_min {
            c_min = ci;
        }
        if ci > c_max {
            c_max = ci;
        }
        if abs_m < m_min {
            m_min = abs_m;
        }
        if abs_m > m_max {
            m_max = abs_m;
        }
        valid_all.push(HrPoint {
            color_index: ci as f32,
            abs_mag: abs_m as f32,
        });
    }

    let valid_count = valid_all.len();
    if valid_count == 0 {
        return HrDiagramReport {
            total_count: objects.len(),
            valid_count: 0,
            color_min: 0.0,
            color_max: 2.0,
            abs_mag_min: -5.0,
            abs_mag_max: 15.0,
            points: Vec::new(),
        };
    }

    let stride = (valid_count.div_ceil(cap)).max(1);
    let points: Vec<HrPoint> = valid_all.into_iter().step_by(stride).collect();
    if (c_max - c_min).abs() < 1e-4 {
        c_min -= 0.2;
        c_max += 0.2;
    }
    if (m_max - m_min).abs() < 1e-4 {
        m_min -= 0.5;
        m_max += 0.5;
    }

    HrDiagramReport {
        total_count: objects.len(),
        valid_count,
        color_min: c_min,
        color_max: c_max,
        abs_mag_min: m_min,
        abs_mag_max: m_max,
        points,
    }
}
