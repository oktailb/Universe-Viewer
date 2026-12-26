//! Astronomical catalog data structures and parsers (ASCII, CSV/TSV, JSON/TAP, VOTable, FITS).
//!
//! Pure Rust implementation with zero external XML/CSV/FITS crates to keep
//! WebAssembly bundle size minimal.
//!
//! # References
//! - IVOA VOTable Format Definition, Version 1.4.
//! - FITS Standard, Version 4.0 (Primary HDU, ASCII `TABLE` and binary `BINTABLE`).
//! - ICRS / J2000 equatorial coordinate convention: $\alpha \in [0, 2\pi)\ \mathrm{rad}$,
//!   $\delta \in [-\pi/2, +\pi/2]\ \mathrm{rad}$.

use serde::{Deserialize, Serialize};
use thiserror::Error;

mod ascii_csv;
mod export;
mod fits;
mod json;
mod votable_html;

use ascii_csv::{parse_ascii_legacy, parse_csv};
use export::unescape_xml_entities;
pub use export::{
    CatalogJsonModelMetadata, export_catalog_votable_xml, export_objects_json,
    export_objects_votable_xml,
};
pub use fits::parse_fits_bytes;
use json::parse_json;
use votable_html::{parse_html, parse_votable_xml};

/// Column name constants emitted in [`CatalogError::MissingColumn`].
pub(super) const COL_RA: &str = "RA";
pub(super) const COL_DEC: &str = "Dec";
pub(super) const COL_REDSHIFT: &str = "z";
/// Default catalog name tags matching format identifiers.
pub(super) const FORMAT_NAME_ASCII: &str = "ascii_legacy";
pub(super) const FORMAT_NAME_CSV: &str = "csv";
pub(super) const FORMAT_NAME_VOTABLE: &str = "votable_xml";
pub(super) const FORMAT_NAME_JSON: &str = "json";
pub(super) const FORMAT_NAME_HTML: &str = "html";
pub(super) const FORMAT_NAME_FITS: &str = "fits";
/// FITS logical record block and header card byte widths (FITS Standard 4.0).
pub(super) const FITS_BLOCK_SIZE: usize = 2880;
pub(super) const FITS_CARD_LEN: usize = 80;
pub(super) const FITS_KEYWORD_LEN: usize = 8;
/// Canonical lowercase column aliases shared across CSV/TSV, JSON, and VOTable parsers.
pub(super) const RA_RAD_NAMES: &[&str] = &["ra_rad"];
pub(super) const RA_DEG_NAMES: &[&str] =
    &["ra_deg", "ra", "_raj2000", "raj2000", "ra_icrs", "raicrs"];
pub(super) const DEC_RAD_NAMES: &[&str] = &["dec_rad", "de_rad"];
pub(super) const DEC_DEG_NAMES: &[&str] = &[
    "dec_deg", "dec", "de", "_dej2000", "dej2000", "de_icrs", "deicrs",
];
pub(super) const Z_NAMES: &[&str] = &[
    "z",
    "redshift",
    "zspec",
    "z_spec",
    "specz",
    "zbest",
    "z_vi",
    "redshift_qsoc",
    "rvz_redshift",
    "zph",
];
pub(super) const MAG_NAMES: &[&str] = &[
    "mag",
    "magnitude",
    "vmag",
    "rmag",
    "gmag",
    "bmag",
    "imag",
    "zmag",
    "ktmag",
    "bjmag",
    "phot_g_mean_mag",
    "psfmag_r",
];
pub(super) const PARALLAX_MAS_NAMES: &[&str] = &["plx", "parallax", "plx_mas"];
pub(super) const COLOR_INDEX_NAMES: &[&str] =
    &["bp-rp", "bp_rp", "b-v", "b_v", "bv", "color_index"];
pub(super) const ID_NAMES: &[&str] = &[
    "id",
    "name",
    "recno",
    "source",
    "source_id",
    "hip",
    "targetid",
    "targetname",
    "objid",
    "specobjid",
    "main_id",
    "qname",
];
/// XML/HTML tag names used by the lightweight VOTable/HTML parsers.
pub(super) const XML_TAG_FIELD: &str = "FIELD";
pub(super) const XML_TAG_VOTABLE: &str = "VOTABLE";
pub(super) const XML_TAG_TABLE: &str = "TABLE";
pub(super) const XML_TAG_TABLEDATA: &str = "TABLEDATA";
pub(super) const XML_TAG_TR: &str = "TR";
pub(super) const XML_TAG_TD: &str = "TD";
pub(super) const XML_TAG_TH: &str = "TH";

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
    /// Legacy ASCII table (`RA Dec z [mag]`, coordinates in radians, dot or comma decimal separator).
    AsciiLegacy,
    /// Headered CSV/TSV (`,` / `;` / `\t` separated; `RA`, `Dec`, `z`, optional `mag`, `id`).
    Csv,
    /// IVOA VOTable XML standard (VizieR, SDSS, DESI, Gaia).
    VoTableXml,
    /// JSON array of object records or IVOA TAP JSON (`{ metadata, data }`).
    Json,
    /// HTML document embedding a VOTable (`5.html`, `1000.html`) or HTML `<table>`.
    Html,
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
    /// Optional trigonometric parallax $\varpi$, in milliarcseconds (mas), for stellar catalogs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallax_mas: Option<f64>,
    /// Optional photometric color index (`BP-RP` or `B-V`, mag) for stellar HR rendering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_index: Option<f64>,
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
pub fn parse_catalog(input: &str, format: CatalogFormat) -> Result<Catalog, CatalogError> {
    match format {
        CatalogFormat::AsciiLegacy => parse_ascii_legacy(input),
        CatalogFormat::Csv => parse_csv(input),
        CatalogFormat::VoTableXml => parse_votable_xml(input),
        CatalogFormat::Json => parse_json(input),
        CatalogFormat::Html => parse_html(input),
    }
}

/// Parses a floating-point token accepting both `.` and `,` as decimal separator.
pub(super) fn parse_locale_f64(token: &str) -> Option<f64> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.replace(',', ".");
    let val = normalized.parse::<f64>().ok()?;
    val.is_finite().then_some(val)
}

/// Extracts and parses a leading signed floating-point number (`.` or `,` decimal),
/// tolerating trailing flag characters present in legacy VizieR exports (e.g. `000,0003el`).
pub(super) fn parse_numeric_prefix(token: &str) -> Option<f64> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut end = 0usize;
    let mut seen_digit = false;
    let mut seen_sep = false;
    let mut seen_exp = false;
    let bytes = trimmed.as_bytes();
    let mut idx = 0usize;

    while idx < bytes.len() {
        match bytes[idx] {
            b'0'..=b'9' => {
                seen_digit = true;
                idx += 1;
                end = idx;
            }
            b'+' | b'-' if idx == 0 => {
                idx += 1;
            }
            b'.' | b',' if !seen_sep && !seen_exp => {
                seen_sep = true;
                idx += 1;
                end = idx;
            }
            b'e' | b'E' if seen_digit && !seen_exp => {
                // Only treat 'e'/'E' as a scientific exponent if followed by digits (avoids
                // consuming VizieR flag suffixes such as "000,0003el").
                let mut exp_idx = idx + 1;
                if matches!(bytes.get(exp_idx), Some(b'+' | b'-')) {
                    exp_idx += 1;
                }
                if matches!(bytes.get(exp_idx), Some(b'0'..=b'9')) {
                    seen_exp = true;
                    idx = exp_idx + 1;
                    end = idx;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }

    if !seen_digit {
        return None;
    }
    parse_locale_f64(&trimmed[..end])
}

/// Wraps right ascension $\alpha$ into $[0, 2\pi)$ while guarding against rounding up to `TAU`.
pub(super) fn normalize_ra_rad(ra_rad: f64) -> f64 {
    let mut wrapped = ra_rad.rem_euclid(std::f64::consts::TAU);
    if wrapped >= std::f64::consts::TAU {
        wrapped = 0.0;
    }
    wrapped
}

/// Angle unit declared by a CSV column header or VOTable `FIELD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AngleUnit {
    Radians,
    Degrees,
}

impl AngleUnit {
    pub(super) fn to_radians(self, value: f64) -> f64 {
        match self {
            Self::Radians => value,
            Self::Degrees => value.to_radians(),
        }
    }
}

pub(super) struct HeaderMapping {
    pub(super) ra_idx: usize,
    pub(super) ra_unit: AngleUnit,
    pub(super) dec_idx: usize,
    pub(super) dec_unit: AngleUnit,
    pub(super) z_idx: usize,
    pub(super) mag_idx: Option<usize>,
    pub(super) id_idx: Option<usize>,
}

pub(super) fn resolve_header_mapping(headers: &[String]) -> Result<HeaderMapping, CatalogError> {
    let (ra_idx, ra_unit) = find_angle_column(headers, RA_RAD_NAMES, RA_DEG_NAMES)
        .ok_or_else(|| CatalogError::MissingColumn(COL_RA.to_string()))?;
    let (dec_idx, dec_unit) = find_angle_column(headers, DEC_RAD_NAMES, DEC_DEG_NAMES)
        .ok_or_else(|| CatalogError::MissingColumn(COL_DEC.to_string()))?;
    let z_idx = headers
        .iter()
        .position(|h| Z_NAMES.iter().any(|alias| h == alias))
        .ok_or_else(|| CatalogError::MissingColumn(COL_REDSHIFT.to_string()))?;
    let mag_idx = headers
        .iter()
        .position(|h| MAG_NAMES.iter().any(|alias| h == alias));
    let id_idx = headers
        .iter()
        .position(|h| ID_NAMES.iter().any(|alias| h == alias));
    Ok(HeaderMapping {
        ra_idx,
        ra_unit,
        dec_idx,
        dec_unit,
        z_idx,
        mag_idx,
        id_idx,
    })
}

pub(super) fn resolve_optional_stellar_columns(
    headers: &[String],
) -> (Option<usize>, Option<usize>) {
    let plx_idx = headers
        .iter()
        .position(|h| PARALLAX_MAS_NAMES.iter().any(|alias| h == alias));
    let color_idx = headers
        .iter()
        .position(|h| COLOR_INDEX_NAMES.iter().any(|alias| h == alias));
    (plx_idx, color_idx)
}

pub(super) struct FlexibleHeaderMapping {
    pub(super) ra_idx: usize,
    pub(super) ra_unit: AngleUnit,
    pub(super) dec_idx: usize,
    pub(super) dec_unit: AngleUnit,
    pub(super) z_idx: Option<usize>,
    pub(super) mag_idx: Option<usize>,
    pub(super) id_idx: Option<usize>,
    pub(super) plx_idx: Option<usize>,
    pub(super) color_idx: Option<usize>,
}

pub(super) fn resolve_flexible_header_mapping(
    headers: &[String],
) -> Result<FlexibleHeaderMapping, CatalogError> {
    let (ra_idx, ra_unit) = find_angle_column(headers, RA_RAD_NAMES, RA_DEG_NAMES)
        .ok_or_else(|| CatalogError::MissingColumn(COL_RA.to_string()))?;
    let (dec_idx, dec_unit) = find_angle_column(headers, DEC_RAD_NAMES, DEC_DEG_NAMES)
        .ok_or_else(|| CatalogError::MissingColumn(COL_DEC.to_string()))?;
    let z_idx = headers
        .iter()
        .position(|h| Z_NAMES.iter().any(|alias| h == alias));
    let (plx_idx, color_idx) = resolve_optional_stellar_columns(headers);
    if z_idx.is_none() && plx_idx.is_none() {
        return Err(CatalogError::MissingColumn(COL_REDSHIFT.to_string()));
    }
    let mag_idx = headers
        .iter()
        .position(|h| MAG_NAMES.iter().any(|alias| h == alias));
    let id_idx = headers
        .iter()
        .position(|h| ID_NAMES.iter().any(|alias| h == alias));
    Ok(FlexibleHeaderMapping {
        ra_idx,
        ra_unit,
        dec_idx,
        dec_unit,
        z_idx,
        mag_idx,
        id_idx,
        plx_idx,
        color_idx,
    })
}

pub(super) fn find_angle_column(
    headers: &[String],
    rad_names: &[&str],
    deg_names: &[&str],
) -> Option<(usize, AngleUnit)> {
    if let Some(idx) = headers
        .iter()
        .position(|h| rad_names.iter().any(|name| h == name))
    {
        return Some((idx, AngleUnit::Radians));
    }
    headers
        .iter()
        .position(|h| deg_names.iter().any(|name| h == name))
        .map(|idx| (idx, AngleUnit::Degrees))
}
