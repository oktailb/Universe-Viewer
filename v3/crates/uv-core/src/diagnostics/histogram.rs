//! Redshift distribution histogram $N(z)$ and isotropic comoving-volume predictions.

use serde::{Deserialize, Serialize};

use crate::model::{CosmologyModel, ModelError};

const MIN_HISTOGRAM_BINS: usize = 2;
const MAX_HISTOGRAM_BINS: usize = 200;
const DEGENERATE_Z_HALF_SPAN: f64 = 0.05;

/// Single redshift bin comparing observed counts against normalized isotropic predictions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RedshiftHistogramBin {
    /// Inclusive lower redshift edge of the bin.
    pub z_low: f64,
    /// Upper redshift edge of the bin (inclusive on the final bin).
    pub z_high: f64,
    /// Observed number of catalog objects falling in this bin.
    pub observed_count: usize,
    /// Expected count under model A assuming uniform comoving density $\propto \Delta V_C(z)$.
    pub expected_a: Option<f64>,
    /// Optional expected count under model B assuming uniform comoving density $\propto \Delta V_C(z)$.
    pub expected_b: Option<f64>,
}

/// Redshift distribution histogram $N(z)$ with homogeneous isotropic baselines.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RedshiftHistogram {
    /// Minimum redshift covered by the histogram.
    pub z_min: f64,
    /// Maximum redshift covered by the histogram.
    pub z_max: f64,
    /// Total number of finite objects included across all bins.
    pub total_count: usize,
    /// Ordered bins from `z_min` to `z_max`.
    pub bins: Vec<RedshiftHistogramBin>,
}

fn expected_counts_for_model(
    model: &dyn CosmologyModel,
    edges: &[f64],
    total_count: usize,
) -> Result<Option<Vec<f64>>, ModelError> {
    let mut volumes = Vec::with_capacity(edges.len());
    for &z in edges {
        let vc = match model.comoving_volume_at(z) {
            Ok(Some(v)) if v.is_finite() => v,
            Ok(_) | Err(ModelError::InvalidDomain) => return Ok(None),
            Err(err) => return Err(err),
        };
        volumes.push(vc);
    }
    let total_vol = volumes[volumes.len() - 1] - volumes[0];
    if !total_vol.is_finite() || total_vol <= 0.0 {
        return Ok(None);
    }
    let n = total_count as f64;
    let bin_count = edges.len() - 1;
    let mut expected = Vec::with_capacity(bin_count);
    for i in 0..bin_count {
        let dv = (volumes[i + 1] - volumes[i]).max(0.0);
        expected.push(n * (dv / total_vol));
    }
    Ok(Some(expected))
}

/// Computes the binned redshift histogram $N(z)$ and normalized isotropic predictions
/// $\propto V_C(z_{i+1}) - V_C(z_i)$ for `model_a` and optional `model_b`.
pub fn compute_redshift_histogram(
    model_a: &dyn CosmologyModel,
    model_b: Option<&dyn CosmologyModel>,
    redshifts: &[f64],
    bins: usize,
) -> Result<RedshiftHistogram, ModelError> {
    if !(MIN_HISTOGRAM_BINS..=MAX_HISTOGRAM_BINS).contains(&bins) {
        return Err(ModelError::numerical("error.diagnostics.invalid_samples"));
    }

    let valid_z: Vec<f64> = redshifts
        .iter()
        .copied()
        .filter(|z| z.is_finite() && *z >= 0.0)
        .collect();
    if valid_z.is_empty() {
        return Ok(RedshiftHistogram::default());
    }

    let raw_min = valid_z.iter().copied().fold(f64::INFINITY, f64::min);
    let raw_max = valid_z.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (z_min, z_max) = if (raw_max - raw_min) < 1e-9 {
        let lo = (raw_min - DEGENERATE_Z_HALF_SPAN).max(0.0);
        (lo, lo + 2.0 * DEGENERATE_Z_HALF_SPAN)
    } else {
        (raw_min, raw_max)
    };

    let span = z_max - z_min;
    let mut edges = Vec::with_capacity(bins + 1);
    for i in 0..=bins {
        let edge = if i == bins {
            z_max
        } else {
            z_min + span * (i as f64 / bins as f64)
        };
        edges.push(edge);
    }

    let mut counts = vec![0usize; bins];
    for &z in &valid_z {
        let raw_idx = (((z - z_min) / span) * (bins as f64)).floor() as isize;
        let idx = raw_idx.clamp(0, (bins - 1) as isize) as usize;
        counts[idx] += 1;
    }

    let total_count = valid_z.len();
    let exp_a = expected_counts_for_model(model_a, &edges, total_count)?;
    let exp_b = match model_b {
        Some(m) => expected_counts_for_model(m, &edges, total_count)?,
        None => None,
    };

    let mut out_bins = Vec::with_capacity(bins);
    for i in 0..bins {
        out_bins.push(RedshiftHistogramBin {
            z_low: edges[i],
            z_high: edges[i + 1],
            observed_count: counts[i],
            expected_a: exp_a.as_ref().map(|v| v[i]),
            expected_b: exp_b.as_ref().map(|v| v[i]),
        });
    }

    Ok(RedshiftHistogram {
        z_min,
        z_max,
        total_count,
        bins: out_bins,
    })
}
