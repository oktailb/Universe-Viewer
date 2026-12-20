//! Astronomical catalog data structures and parsers (ASCII, CSV, IVOA VOTable).
//!
//! # References
//! - IVOA VOTable Format Definition, Version 1.4.
//! - ICRS / J2000 equatorial coordinate convention: $\alpha \in [0, 2\pi)\ \mathrm{rad}$,
//!   $\delta \in [-\pi/2, +\pi/2]\ \mathrm{rad}$.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Structured catalog parsing errors exposing stable English i18n keys.
#[derive(Debug, Error)]
pub enum CatalogError {
    /// Input does not conform to the selected catalog format.
    #[error("error.catalog.invalid_format")]
    InvalidFormat(String),

    /// A required column header or VOTable `FIELD` is missing.
    #[error("error.catalog.missing_column")]
    MissingColumn(String),

    /// Parsing failed on a specific 1-based line number.
    #[error("error.catalog.parse_line")]
    ParseLine { line: usize, message: String },
}

impl CatalogError {
    /// Returns the stable English i18n key corresponding to this error.
    pub fn i18n_key(&self) -> &'static str {
        match self {
            Self::InvalidFormat(_) => "error.catalog.invalid_format",
            Self::MissingColumn(_) => "error.catalog.missing_column",
            Self::ParseLine { .. } => "error.catalog.parse_line",
        }
    }

    /// Returns named interpolation parameters associated with [`CatalogError::i18n_key`].
    pub fn i18n_params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::InvalidFormat(detail) => vec![("detail", detail.clone())],
            Self::MissingColumn(name) => vec![("name", name.clone())],
            Self::ParseLine { line, message } => {
                vec![("line", line.to_string()), ("detail", message.clone())]
            }
        }
    }
}

/// Supported input catalog formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CatalogFormat {
    /// Legacy ASCII table (`RA Dec z`, dot or locale comma decimal separator).
    AsciiLegacy,
    /// Headered CSV (`RA`, `Dec`, `z`, optional `mag`).
    Csv,
    /// IVOA VOTable XML standard (VizieR, SDSS, DESI, Gaia).
    VoTableXml,
}

/// Minimal astronomical object in ICRS/J2000 equatorial coordinates plus redshift.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogObject {
    /// Optional catalog identifier.
    pub id: Option<String>,
    /// Right ascension $\alpha$, in radians in $[0, 2\pi)$.
    pub ra_rad: f64,
    /// Declination $\delta$, in radians in $[-\pi/2, +\pi/2]$.
    pub dec_rad: f64,
    /// Spectral redshift $z$ (dimensionless).
    pub redshift: f64,
    /// Optional apparent magnitude (mag).
    pub magnitude: Option<f64>,
}

/// In-memory astronomical catalog.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalog {
    /// Catalog name or dataset identifier.
    pub name: String,
    /// Ordered collection of catalog entries.
    pub objects: Vec<CatalogObject>,
}

/// Parses a catalog from raw text according to `format`.
pub fn parse_catalog(_input: &str, _format: CatalogFormat) -> Result<Catalog, CatalogError> {
    todo!("Implement ASCII, CSV, and IVOA VOTable XML parsers")
}
