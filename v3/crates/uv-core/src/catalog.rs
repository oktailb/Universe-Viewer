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

use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Column name constants emitted in [`CatalogError::MissingColumn`].
const COL_RA: &str = "RA";
const COL_DEC: &str = "Dec";
const COL_REDSHIFT: &str = "z";
/// Default catalog name tags matching format identifiers.
const FORMAT_NAME_ASCII: &str = "ascii_legacy";
const FORMAT_NAME_CSV: &str = "csv";
const FORMAT_NAME_VOTABLE: &str = "votable_xml";
const FORMAT_NAME_JSON: &str = "json";
const FORMAT_NAME_HTML: &str = "html";
const FORMAT_NAME_FITS: &str = "fits";
/// FITS logical record block and header card byte widths (FITS Standard 4.0).
const FITS_BLOCK_SIZE: usize = 2880;
const FITS_CARD_LEN: usize = 80;
const FITS_KEYWORD_LEN: usize = 8;
/// Canonical lowercase column aliases shared across CSV/TSV, JSON, and VOTable parsers.
const RA_RAD_NAMES: &[&str] = &["ra_rad"];
const RA_DEG_NAMES: &[&str] = &["ra_deg", "ra", "_raj2000", "raj2000"];
const DEC_RAD_NAMES: &[&str] = &["dec_rad", "de_rad"];
const DEC_DEG_NAMES: &[&str] = &["dec_deg", "dec", "de", "_dej2000", "dej2000"];
const Z_NAMES: &[&str] = &[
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
const MAG_NAMES: &[&str] = &[
    "mag",
    "magnitude",
    "vmag",
    "rmag",
    "gmag",
    "imag",
    "zmag",
    "phot_g_mean_mag",
    "psfmag_r",
];
const ID_NAMES: &[&str] = &[
    "id",
    "name",
    "recno",
    "source_id",
    "targetid",
    "objid",
    "specobjid",
    "main_id",
    "qname",
];
/// XML/HTML tag names used by the lightweight VOTable/HTML parsers.
const XML_TAG_FIELD: &str = "FIELD";
const XML_TAG_VOTABLE: &str = "VOTABLE";
const XML_TAG_TABLE: &str = "TABLE";
const XML_TAG_TABLEDATA: &str = "TABLEDATA";
const XML_TAG_TR: &str = "TR";
const XML_TAG_TD: &str = "TD";
const XML_TAG_TH: &str = "TH";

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
fn parse_locale_f64(token: &str) -> Option<f64> {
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
fn parse_numeric_prefix(token: &str) -> Option<f64> {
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
fn normalize_ra_rad(ra_rad: f64) -> f64 {
    let mut wrapped = ra_rad.rem_euclid(std::f64::consts::TAU);
    if wrapped >= std::f64::consts::TAU {
        wrapped = 0.0;
    }
    wrapped
}

/// Parses legacy whitespace-delimited ASCII rows: `ra_rad dec_rad z [mag]`.
fn parse_ascii_legacy(input: &str) -> Result<Catalog, CatalogError> {
    let est_rows = input
        .as_bytes()
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        .saturating_add(1);
    let mut objects = Vec::with_capacity(est_rows);
    for (zero_idx, raw_line) in input.lines().enumerate() {
        let line_no = zero_idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }

        let mut tokens = line.split_whitespace();
        let (Some(tok_ra), Some(tok_dec), Some(tok_z)) =
            (tokens.next(), tokens.next(), tokens.next())
        else {
            return Err(CatalogError::ParseLine {
                line: line_no,
                message: "error.catalog.invalid_format".to_string(),
            });
        };

        let ra_rad = parse_locale_f64(tok_ra).ok_or_else(|| CatalogError::ParseLine {
            line: line_no,
            message: COL_RA.to_string(),
        })?;
        let dec_rad = parse_locale_f64(tok_dec).ok_or_else(|| CatalogError::ParseLine {
            line: line_no,
            message: COL_DEC.to_string(),
        })?;
        let redshift = parse_locale_f64(tok_z).ok_or_else(|| CatalogError::ParseLine {
            line: line_no,
            message: COL_REDSHIFT.to_string(),
        })?;
        let magnitude = match tokens.next() {
            Some(tok) => Some(
                parse_locale_f64(tok).ok_or_else(|| CatalogError::ParseLine {
                    line: line_no,
                    message: "mag".to_string(),
                })?,
            ),
            None => None,
        };

        objects.push(CatalogObject {
            id: None,
            ra_rad: normalize_ra_rad(ra_rad),
            dec_rad,
            redshift,
            magnitude,
        });
    }
    objects.shrink_to_fit();

    Ok(Catalog {
        name: FORMAT_NAME_ASCII.to_string(),
        objects,
    })
}

/// Angle unit declared by a CSV column header or VOTable `FIELD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AngleUnit {
    Radians,
    Degrees,
}

impl AngleUnit {
    fn to_radians(self, value: f64) -> f64 {
        match self {
            Self::Radians => value,
            Self::Degrees => value.to_radians(),
        }
    }
}

/// Detects `\t`, `;` vs `,` outside quoted strings on a CSV/TSV header line.
fn detect_csv_delimiter(header: &str) -> char {
    let mut in_quotes = false;
    let mut seen_tab = false;
    let mut seen_comma = false;
    let mut seen_semi = false;
    let mut chars = header.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if !in_quotes {
            if c == '\t' {
                seen_tab = true;
            } else if c == ',' {
                seen_comma = true;
            } else if c == ';' {
                seen_semi = true;
            }
        }
    }
    if seen_tab {
        '\t'
    } else if seen_semi && !seen_comma {
        ';'
    } else {
        ','
    }
}

/// Splits a CSV line into `fields`, borrowing unquoted lines with zero per-cell allocations.
fn split_csv_row_into<'a>(
    line: &'a str,
    delimiter: char,
    fields: &mut Vec<Cow<'a, str>>,
) -> Result<(), &'static str> {
    fields.clear();
    if !line.contains('"') {
        fields.extend(line.split(delimiter).map(|f| Cow::Borrowed(f.trim())));
        return Ok(());
    }
    let mut current = String::new();
    let mut in_quotes = false;
    let mut quoted_field = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(c);
            }
        } else if c == '"' && current.trim().is_empty() && !quoted_field {
            current.clear();
            in_quotes = true;
            quoted_field = true;
        } else if c == delimiter {
            fields.push(Cow::Owned(current.trim().to_string()));
            current.clear();
            quoted_field = false;
        } else {
            current.push(c);
        }
    }

    if in_quotes {
        return Err("error.catalog.invalid_format");
    }
    fields.push(Cow::Owned(current.trim().to_string()));
    Ok(())
}

/// Splits a CSV line according to RFC 4180 (handles quoted fields and `""` escapes).
fn split_csv_row(line: &str, delimiter: char) -> Result<Vec<String>, &'static str> {
    let mut fields = Vec::new();
    split_csv_row_into(line, delimiter, &mut fields)?;
    Ok(fields.into_iter().map(Cow::into_owned).collect())
}

fn is_ascii_rule_line(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && trimmed.chars().all(|c| c == '-' || c == '\t' || c == ' ')
}

struct HeaderMapping {
    ra_idx: usize,
    ra_unit: AngleUnit,
    dec_idx: usize,
    dec_unit: AngleUnit,
    z_idx: usize,
    mag_idx: Option<usize>,
    id_idx: Option<usize>,
}

fn resolve_header_mapping(headers: &[String]) -> Result<HeaderMapping, CatalogError> {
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

/// Parses a headered CSV/TSV catalog (`,` / `;` / `\t` delimiter auto-detected from the header line,
/// supporting RFC 4180 quoted fields, comment lines starting with `#`, VizieR `----` rules,
/// and optional UTF-8 BOM).
fn parse_csv(input: &str) -> Result<Catalog, CatalogError> {
    let mut lines = input
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#'));

    let Some((header_line_idx, header_raw_bom)) = lines.next() else {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_CSV.to_string()));
    };
    let header_raw = header_raw_bom.trim_start_matches('\u{feff}');
    let delimiter = detect_csv_delimiter(header_raw);
    let headers: Vec<String> = split_csv_row(header_raw, delimiter)
        .map_err(|msg| CatalogError::ParseLine {
            line: header_line_idx + 1,
            message: msg.to_string(),
        })?
        .into_iter()
        .map(|h| h.to_ascii_lowercase())
        .collect();

    let HeaderMapping {
        ra_idx,
        ra_unit,
        dec_idx,
        dec_unit,
        z_idx,
        mag_idx,
        id_idx,
    } = resolve_header_mapping(&headers)?;

    let est_rows = input.as_bytes().iter().filter(|&&b| b == b'\n').count();
    let mut objects = Vec::with_capacity(est_rows);
    let mut fields: Vec<Cow<'_, str>> = Vec::with_capacity(headers.len());
    for (zero_idx, raw_line) in lines {
        if is_ascii_rule_line(raw_line) {
            continue;
        }
        let line_no = zero_idx + 1;
        split_csv_row_into(raw_line, delimiter, &mut fields).map_err(|msg| {
            CatalogError::ParseLine {
                line: line_no,
                message: msg.to_string(),
            }
        })?;
        let ra_raw = fields
            .get(ra_idx)
            .and_then(|s| parse_locale_f64(s))
            .ok_or_else(|| CatalogError::ParseLine {
                line: line_no,
                message: COL_RA.to_string(),
            })?;
        let dec_raw = fields
            .get(dec_idx)
            .and_then(|s| parse_locale_f64(s))
            .ok_or_else(|| CatalogError::ParseLine {
                line: line_no,
                message: COL_DEC.to_string(),
            })?;
        let redshift = fields
            .get(z_idx)
            .and_then(|s| parse_locale_f64(s))
            .ok_or_else(|| CatalogError::ParseLine {
                line: line_no,
                message: COL_REDSHIFT.to_string(),
            })?;
        let magnitude = match mag_idx.and_then(|idx| fields.get(idx)) {
            Some(tok) if !tok.is_empty() => {
                Some(
                    parse_locale_f64(tok).ok_or_else(|| CatalogError::ParseLine {
                        line: line_no,
                        message: "mag".to_string(),
                    })?,
                )
            }
            _ => None,
        };
        let id = id_idx
            .and_then(|idx| fields.get(idx))
            .filter(|s| !s.is_empty())
            .map(|s| s.as_ref().to_string());

        objects.push(CatalogObject {
            id,
            ra_rad: normalize_ra_rad(ra_unit.to_radians(ra_raw)),
            dec_rad: dec_unit.to_radians(dec_raw),
            redshift,
            magnitude,
        });
    }
    objects.shrink_to_fit();

    Ok(Catalog {
        name: FORMAT_NAME_CSV.to_string(),
        objects,
    })
}

fn find_angle_column(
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

/// Metadata extracted from a VOTable `<FIELD ...>` element.
#[derive(Debug, Clone)]
struct VoField {
    name: String,
    ucd: String,
    datatype: String,
    unit: String,
}

impl VoField {
    fn is_numeric(&self) -> bool {
        matches!(
            self.datatype.as_str(),
            "float" | "double" | "int" | "long" | "short" | ""
        )
    }

    fn angle_unit(&self) -> AngleUnit {
        if self.unit.contains("rad") {
            AngleUnit::Radians
        } else {
            AngleUnit::Degrees
        }
    }
}

/// Finds the next XML opening tag `<tag_name ...>` (case-insensitive ASCII),
/// respecting quoted attribute values and returning `(tag_start, after_gt, is_self_closing)`.
fn find_tag_open(input: &str, tag_name: &str) -> Option<(usize, usize, bool)> {
    let bytes = input.as_bytes();
    let tag_bytes = tag_name.as_bytes();
    let mut i = 0usize;

    while i + 1 + tag_bytes.len() < bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1..].len() > tag_bytes.len()
            && bytes[i + 1..i + 1 + tag_bytes.len()].eq_ignore_ascii_case(tag_bytes)
        {
            let delim = bytes[i + 1 + tag_bytes.len()];
            if delim.is_ascii_whitespace() || delim == b'>' || delim == b'/' {
                let mut j = i + 1 + tag_bytes.len();
                let mut quote: Option<u8> = None;
                while j < bytes.len() {
                    let b = bytes[j];
                    if let Some(q) = quote {
                        if b == q {
                            quote = None;
                        }
                    } else if b == b'"' || b == b'\'' {
                        quote = Some(b);
                    } else if b == b'>' {
                        let mut k = j;
                        while k > i + 1 && bytes[k - 1].is_ascii_whitespace() {
                            k -= 1;
                        }
                        let is_self_closing = k > i + 1 && bytes[k - 1] == b'/';
                        return Some((i, j + 1, is_self_closing));
                    }
                    j += 1;
                }
                return None;
            }
        }
        i += 1;
    }
    None
}

/// Finds the next XML closing tag `</tag_name>` (case-insensitive ASCII),
/// returning `(close_start, after_gt)`.
fn find_tag_close(input: &str, tag_name: &str) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    let tag_bytes = tag_name.as_bytes();
    let mut i = 0usize;

    while i + 2 + tag_bytes.len() < bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1] == b'/'
            && bytes[i + 2..].len() > tag_bytes.len()
            && bytes[i + 2..i + 2 + tag_bytes.len()].eq_ignore_ascii_case(tag_bytes)
        {
            let mut j = i + 2 + tag_bytes.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'>' {
                return Some((i, j + 1));
            }
        }
        i += 1;
    }
    None
}

/// Extracts an XML attribute value (`key="value"` or `key='value'`, case-insensitive key)
/// from an opening tag slice `<TAG ...>`.
fn xml_attr(tag: &str, attr_name: &str) -> String {
    let bytes = tag.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }

    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        if name_start == i {
            break;
        }
        let key = &tag[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let quote = bytes[i];
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let val = &tag[val_start..i];
        i += 1;
        if key.eq_ignore_ascii_case(attr_name) {
            return val.trim().to_ascii_lowercase();
        }
    }
    String::new()
}

fn parse_votable_fields(input: &str) -> Vec<VoField> {
    let mut fields = Vec::new();
    let mut cursor = input;
    while let Some((start, after_gt, _)) = find_tag_open(cursor, XML_TAG_FIELD) {
        let tag = &cursor[start..after_gt];
        fields.push(VoField {
            name: xml_attr(tag, "name"),
            ucd: xml_attr(tag, "ucd"),
            datatype: xml_attr(tag, "datatype"),
            unit: xml_attr(tag, "unit"),
        });
        cursor = &cursor[after_gt..];
    }
    fields
}

/// Parses an IVOA VOTable XML document (`<FIELD>` metadata + `<TABLEDATA><TR><TD>...</TD></TR>`).
fn parse_votable_xml(input: &str) -> Result<Catalog, CatalogError> {
    let fields = parse_votable_fields(input);
    if fields.is_empty() {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_VOTABLE.to_string()));
    }

    let ra_idx = fields
        .iter()
        .position(|f| {
            f.is_numeric()
                && (f.ucd.contains("pos_eq_ra")
                    || f.ucd.contains("pos.eq.ra")
                    || RA_RAD_NAMES.contains(&f.name.as_str())
                    || RA_DEG_NAMES.contains(&f.name.as_str()))
        })
        .ok_or_else(|| CatalogError::MissingColumn(COL_RA.to_string()))?;
    let dec_idx = fields
        .iter()
        .position(|f| {
            f.is_numeric()
                && (f.ucd.contains("pos_eq_dec")
                    || f.ucd.contains("pos.eq.dec")
                    || DEC_RAD_NAMES.contains(&f.name.as_str())
                    || DEC_DEG_NAMES.contains(&f.name.as_str()))
        })
        .ok_or_else(|| CatalogError::MissingColumn(COL_DEC.to_string()))?;
    let z_idx = fields
        .iter()
        .position(|f| {
            f.is_numeric() && (f.ucd.contains("redshift") || Z_NAMES.contains(&f.name.as_str()))
        })
        .ok_or_else(|| CatalogError::MissingColumn(COL_REDSHIFT.to_string()))?;
    let mag_idx = fields.iter().position(|f| {
        f.is_numeric()
            && (f.ucd.contains("phot_jhn")
                || f.ucd.contains("phot.mag")
                || MAG_NAMES.contains(&f.name.as_str()))
    });
    let id_idx = fields.iter().position(|f| {
        f.ucd == "record" || f.ucd.contains("meta.id") || ID_NAMES.contains(&f.name.as_str())
    });

    let ra_unit = fields[ra_idx].angle_unit();
    let dec_unit = fields[dec_idx].angle_unit();

    let Some((_, td_content_start, td_self_closing)) = find_tag_open(input, XML_TAG_TABLEDATA)
    else {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_VOTABLE.to_string()));
    };
    if td_self_closing {
        return Ok(Catalog {
            name: FORMAT_NAME_VOTABLE.to_string(),
            objects: Vec::new(),
        });
    }
    let table_body = &input[td_content_start..];
    let Some((td_end, _)) = find_tag_close(table_body, XML_TAG_TABLEDATA) else {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_VOTABLE.to_string()));
    };
    let mut cursor = &table_body[..td_end];

    let mut objects = Vec::with_capacity(table_body.len() / 80);
    let mut cells = Vec::with_capacity(fields.len());
    let mut row_no = 0usize;
    while let Some((_, tr_content_start, tr_self_closing)) = find_tag_open(cursor, XML_TAG_TR) {
        row_no += 1;
        let (row_slice, next_cursor) = if tr_self_closing {
            ("", &cursor[tr_content_start..])
        } else {
            let after_tr = &cursor[tr_content_start..];
            let Some((tr_end, after_close)) = find_tag_close(after_tr, XML_TAG_TR) else {
                return Err(CatalogError::InvalidFormat(FORMAT_NAME_VOTABLE.to_string()));
            };
            (&after_tr[..tr_end], &after_tr[after_close..])
        };
        extract_tag_cells_into(row_slice, XML_TAG_TD, &mut cells);

        let ra_raw = cells
            .get(ra_idx)
            .and_then(|s| parse_numeric_prefix(s))
            .ok_or_else(|| CatalogError::ParseLine {
                line: row_no,
                message: COL_RA.to_string(),
            })?;
        let dec_raw = cells
            .get(dec_idx)
            .and_then(|s| parse_numeric_prefix(s))
            .ok_or_else(|| CatalogError::ParseLine {
                line: row_no,
                message: COL_DEC.to_string(),
            })?;
        let redshift = cells
            .get(z_idx)
            .and_then(|s| parse_numeric_prefix(s))
            .ok_or_else(|| CatalogError::ParseLine {
                line: row_no,
                message: COL_REDSHIFT.to_string(),
            })?;
        let magnitude = match mag_idx.and_then(|idx| cells.get(idx)) {
            Some(tok) if !tok.trim().is_empty() => Some(parse_numeric_prefix(tok).ok_or_else(
                || CatalogError::ParseLine {
                    line: row_no,
                    message: "mag".to_string(),
                },
            )?),
            _ => None,
        };
        let id = id_idx
            .and_then(|idx| cells.get(idx))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(unescape_xml_entities);

        objects.push(CatalogObject {
            id,
            ra_rad: normalize_ra_rad(ra_unit.to_radians(ra_raw)),
            dec_rad: dec_unit.to_radians(dec_raw),
            redshift,
            magnitude,
        });

        cursor = next_cursor;
    }
    objects.shrink_to_fit();

    Ok(Catalog {
        name: FORMAT_NAME_VOTABLE.to_string(),
        objects,
    })
}

fn extract_tag_cells_into<'a>(row: &'a str, tag_name: &str, cells: &mut Vec<&'a str>) {
    cells.clear();
    let mut cursor = row;
    while let Some((_, content_start, self_closing)) = find_tag_open(cursor, tag_name) {
        if self_closing {
            cells.push("");
            cursor = &cursor[content_start..];
            continue;
        }
        let after_open = &cursor[content_start..];
        let Some((end, after_close)) = find_tag_close(after_open, tag_name) else {
            break;
        };
        cells.push(&after_open[..end]);
        cursor = &after_open[after_close..];
    }
}

fn extract_tag_cells<'a>(row: &'a str, tag_name: &str) -> Vec<&'a str> {
    let mut cells = Vec::new();
    extract_tag_cells_into(row, tag_name, &mut cells);
    cells
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .trim()
        .to_string()
}

fn parse_html_table_body(body: &str) -> Result<Option<Catalog>, CatalogError> {
    let mut cursor = body;
    let mut mapping: Option<HeaderMapping> = None;
    let mut objects = Vec::new();
    let mut data_row_no = 0usize;

    while let Some((_, tr_start, tr_self_closing)) = find_tag_open(cursor, XML_TAG_TR) {
        let (row_slice, next_cursor) = if tr_self_closing {
            ("", &cursor[tr_start..])
        } else {
            let after_tr = &cursor[tr_start..];
            let Some((tr_end, after_close)) = find_tag_close(after_tr, XML_TAG_TR) else {
                break;
            };
            (&after_tr[..tr_end], &after_tr[after_close..])
        };
        cursor = next_cursor;

        if mapping.is_none() {
            let th_cells = extract_tag_cells(row_slice, XML_TAG_TH);
            let candidate_raw = if !th_cells.is_empty() {
                th_cells
            } else {
                extract_tag_cells(row_slice, XML_TAG_TD)
            };
            if candidate_raw.is_empty() {
                continue;
            }
            let headers: Vec<String> = candidate_raw
                .into_iter()
                .map(|c| strip_html_tags(c).to_ascii_lowercase())
                .collect();
            if let Ok(resolved) = resolve_header_mapping(&headers) {
                mapping = Some(resolved);
            }
            continue;
        }

        let Some(ref map) = mapping else {
            continue;
        };
        let td_raw = extract_tag_cells(row_slice, XML_TAG_TD);
        if td_raw.is_empty() {
            continue;
        }
        let cells: Vec<String> = td_raw.into_iter().map(strip_html_tags).collect();
        if cells.iter().all(|c| c.is_empty() || is_ascii_rule_line(c)) {
            continue;
        }

        data_row_no += 1;
        let ra_raw = cells
            .get(map.ra_idx)
            .and_then(|s| parse_numeric_prefix(s))
            .ok_or_else(|| CatalogError::ParseLine {
                line: data_row_no,
                message: COL_RA.to_string(),
            })?;
        let dec_raw = cells
            .get(map.dec_idx)
            .and_then(|s| parse_numeric_prefix(s))
            .ok_or_else(|| CatalogError::ParseLine {
                line: data_row_no,
                message: COL_DEC.to_string(),
            })?;
        let redshift = cells
            .get(map.z_idx)
            .and_then(|s| parse_numeric_prefix(s))
            .ok_or_else(|| CatalogError::ParseLine {
                line: data_row_no,
                message: COL_REDSHIFT.to_string(),
            })?;
        let magnitude =
            match map.mag_idx.and_then(|idx| cells.get(idx)) {
                Some(tok) if !tok.is_empty() => Some(parse_numeric_prefix(tok).ok_or_else(
                    || CatalogError::ParseLine {
                        line: data_row_no,
                        message: "mag".to_string(),
                    },
                )?),
                _ => None,
            };
        let id = map
            .id_idx
            .and_then(|idx| cells.get(idx))
            .filter(|s| !s.is_empty())
            .cloned();

        objects.push(CatalogObject {
            id,
            ra_rad: normalize_ra_rad(map.ra_unit.to_radians(ra_raw)),
            dec_rad: map.dec_unit.to_radians(dec_raw),
            redshift,
            magnitude,
        });
    }

    Ok(mapping.map(|_| Catalog {
        name: FORMAT_NAME_HTML.to_string(),
        objects,
    }))
}

/// Parses either a VOTable XML document saved with `.html`/`.htm` extension (such as
/// VizieR `XML-VOTable(XSL)` exports `5.html`, `50.html`, `1000.html`) or a standard HTML `<table>`.
fn parse_html(input: &str) -> Result<Catalog, CatalogError> {
    if find_tag_open(input, XML_TAG_VOTABLE).is_some() {
        return parse_votable_xml(input);
    }

    let mut cursor = input;
    while let Some((_, tbl_start, tbl_self_closing)) = find_tag_open(cursor, XML_TAG_TABLE) {
        if tbl_self_closing {
            cursor = &cursor[tbl_start..];
            continue;
        }
        let after_tbl = &cursor[tbl_start..];
        let Some((tbl_end, after_close)) = find_tag_close(after_tbl, XML_TAG_TABLE) else {
            return Err(CatalogError::InvalidFormat(FORMAT_NAME_HTML.to_string()));
        };
        if let Some(catalog) = parse_html_table_body(&after_tbl[..tbl_end])? {
            return Ok(catalog);
        }
        cursor = &after_tbl[after_close..];
    }

    Err(CatalogError::InvalidFormat(FORMAT_NAME_HTML.to_string()))
}

fn json_value_to_f64(val: &serde_json::Value) -> Option<f64> {
    if let Some(n) = val.as_f64() {
        return n.is_finite().then_some(n);
    }
    val.as_str().and_then(parse_locale_f64)
}

fn json_value_to_id(val: &serde_json::Value) -> Option<String> {
    match val {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn lookup_json_field<'a>(
    map: &'a serde_json::Map<String, serde_json::Value>,
    names: &[&str],
) -> Option<&'a serde_json::Value> {
    for &alias in names {
        if let Some((_, val)) = map.iter().find(|(k, _)| k.eq_ignore_ascii_case(alias)) {
            return Some(val);
        }
    }
    None
}

fn parse_json_object_rows(rows: &[serde_json::Value]) -> Result<Vec<CatalogObject>, CatalogError> {
    let mut objects = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let row_no = idx + 1;
        let map = row.as_object().ok_or_else(|| CatalogError::ParseLine {
            line: row_no,
            message: FORMAT_NAME_JSON.to_string(),
        })?;
        let (ra_val, ra_unit) = match lookup_json_field(map, RA_RAD_NAMES) {
            Some(v) => (v, AngleUnit::Radians),
            None => (
                lookup_json_field(map, RA_DEG_NAMES)
                    .ok_or_else(|| CatalogError::MissingColumn(COL_RA.to_string()))?,
                AngleUnit::Degrees,
            ),
        };
        let (dec_val, dec_unit) = match lookup_json_field(map, DEC_RAD_NAMES) {
            Some(v) => (v, AngleUnit::Radians),
            None => (
                lookup_json_field(map, DEC_DEG_NAMES)
                    .ok_or_else(|| CatalogError::MissingColumn(COL_DEC.to_string()))?,
                AngleUnit::Degrees,
            ),
        };
        let z_val = lookup_json_field(map, Z_NAMES)
            .ok_or_else(|| CatalogError::MissingColumn(COL_REDSHIFT.to_string()))?;

        let ra_raw = json_value_to_f64(ra_val).ok_or_else(|| CatalogError::ParseLine {
            line: row_no,
            message: COL_RA.to_string(),
        })?;
        let dec_raw = json_value_to_f64(dec_val).ok_or_else(|| CatalogError::ParseLine {
            line: row_no,
            message: COL_DEC.to_string(),
        })?;
        let redshift = json_value_to_f64(z_val).ok_or_else(|| CatalogError::ParseLine {
            line: row_no,
            message: COL_REDSHIFT.to_string(),
        })?;
        let magnitude = match lookup_json_field(map, MAG_NAMES) {
            Some(v) if !v.is_null() => {
                Some(json_value_to_f64(v).ok_or_else(|| CatalogError::ParseLine {
                    line: row_no,
                    message: "mag".to_string(),
                })?)
            }
            _ => None,
        };
        let id = lookup_json_field(map, ID_NAMES).and_then(json_value_to_id);

        objects.push(CatalogObject {
            id,
            ra_rad: normalize_ra_rad(ra_unit.to_radians(ra_raw)),
            dec_rad: dec_unit.to_radians(dec_raw),
            redshift,
            magnitude,
        });
    }
    Ok(objects)
}

fn parse_tap_json(
    meta: &[serde_json::Value],
    data: &[serde_json::Value],
) -> Result<Vec<CatalogObject>, CatalogError> {
    let headers: Vec<String> = meta
        .iter()
        .map(|entry| {
            entry
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
        })
        .collect();
    let HeaderMapping {
        ra_idx,
        ra_unit,
        dec_idx,
        dec_unit,
        z_idx,
        mag_idx,
        id_idx,
    } = resolve_header_mapping(&headers)?;

    let mut objects = Vec::with_capacity(data.len());
    for (idx, row) in data.iter().enumerate() {
        let row_no = idx + 1;
        let arr = row.as_array().ok_or_else(|| CatalogError::ParseLine {
            line: row_no,
            message: FORMAT_NAME_JSON.to_string(),
        })?;
        let ra_raw =
            arr.get(ra_idx)
                .and_then(json_value_to_f64)
                .ok_or_else(|| CatalogError::ParseLine {
                    line: row_no,
                    message: COL_RA.to_string(),
                })?;
        let dec_raw = arr
            .get(dec_idx)
            .and_then(json_value_to_f64)
            .ok_or_else(|| CatalogError::ParseLine {
                line: row_no,
                message: COL_DEC.to_string(),
            })?;
        let redshift =
            arr.get(z_idx)
                .and_then(json_value_to_f64)
                .ok_or_else(|| CatalogError::ParseLine {
                    line: row_no,
                    message: COL_REDSHIFT.to_string(),
                })?;
        let magnitude = match mag_idx.and_then(|i| arr.get(i)) {
            Some(v) if !v.is_null() => {
                Some(json_value_to_f64(v).ok_or_else(|| CatalogError::ParseLine {
                    line: row_no,
                    message: "mag".to_string(),
                })?)
            }
            _ => None,
        };
        let id = id_idx.and_then(|i| arr.get(i)).and_then(json_value_to_id);
        objects.push(CatalogObject {
            id,
            ra_rad: normalize_ra_rad(ra_unit.to_radians(ra_raw)),
            dec_rad: dec_unit.to_radians(dec_raw),
            redshift,
            magnitude,
        });
    }
    Ok(objects)
}

/// Parses a JSON catalog from either an array of object records (`[{ ra, dec, z, ... }]`),
/// a `{ "objects": [...] }` wrapper, or an IVOA TAP JSON response (`{ "metadata": [...], "data": [[...]] }`).
fn parse_json(input: &str) -> Result<Catalog, CatalogError> {
    let trimmed = input.trim_start_matches('\u{feff}').trim();
    let root: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|_| CatalogError::InvalidFormat(FORMAT_NAME_JSON.to_string()))?;

    let objects = match root {
        serde_json::Value::Array(rows) => parse_json_object_rows(&rows)?,
        serde_json::Value::Object(ref obj) => {
            if let (Some(meta), Some(data)) = (
                obj.get("metadata").and_then(|v| v.as_array()),
                obj.get("data").and_then(|v| v.as_array()),
            ) {
                parse_tap_json(meta, data)?
            } else if let Some(rows) = obj
                .get("objects")
                .or_else(|| obj.get("data"))
                .and_then(|v| v.as_array())
            {
                parse_json_object_rows(rows)?
            } else {
                return Err(CatalogError::InvalidFormat(FORMAT_NAME_JSON.to_string()));
            }
        }
        _ => return Err(CatalogError::InvalidFormat(FORMAT_NAME_JSON.to_string())),
    };

    Ok(Catalog {
        name: FORMAT_NAME_JSON.to_string(),
        objects,
    })
}

/// Binary layout kind decoded from a FITS `BINTABLE` `TFORMn` specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FitsBinKind {
    Logical,
    Bits,
    U8,
    I16,
    I32,
    I64,
    Ascii,
    F32,
    F64,
    ComplexF32,
    ComplexF64,
    Heap32,
    Heap64,
}

#[derive(Debug, Clone)]
struct FitsColumnHeader {
    name: String,
    tform: String,
    tunit: Option<String>,
    tbcol: Option<usize>,
    tscal: f64,
    tzero: f64,
    tnull: Option<i64>,
}

impl Default for FitsColumnHeader {
    fn default() -> Self {
        Self {
            name: String::new(),
            tform: String::new(),
            tunit: None,
            tbcol: None,
            tscal: 1.0,
            tzero: 0.0,
            tnull: None,
        }
    }
}

#[derive(Debug, Default)]
struct FitsHduHeader {
    xtension: String,
    bitpix: i64,
    naxis: usize,
    axes: Vec<usize>,
    pcount: usize,
    gcount: usize,
    tfields: usize,
    columns: Vec<FitsColumnHeader>,
}

fn ensure_fits_column(
    columns: &mut Vec<FitsColumnHeader>,
    one_based: usize,
) -> Option<&mut FitsColumnHeader> {
    if one_based == 0 || one_based > 4096 {
        return None;
    }
    if columns.len() < one_based {
        columns.resize_with(one_based, FitsColumnHeader::default);
    }
    Some(&mut columns[one_based - 1])
}

fn parse_indexed_fits_keyword(keyword: &str) -> Option<(&str, usize)> {
    let split = keyword
        .bytes()
        .rposition(|b| !b.is_ascii_digit())
        .map(|i| i + 1)
        .unwrap_or(0);
    if split == 0 || split == keyword.len() {
        return None;
    }
    let idx = keyword[split..].parse::<usize>().ok()?;
    Some((&keyword[..split], idx))
}

fn extract_fits_card_value(card_str: &str) -> &str {
    let after_eq = card_str[10..].trim_start();
    if let Some(rest) = after_eq.strip_prefix('\'') {
        let mut close_end = after_eq.len();
        let bytes = rest.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                close_end = i + 2;
                break;
            }
            i += 1;
        }
        return after_eq[..close_end].trim();
    }
    after_eq.split('/').next().unwrap_or(after_eq).trim()
}

fn parse_fits_string_value(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
    {
        inner.replace("''", "'").trim_end().to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_fits_header(bytes: &[u8], offset: usize) -> Result<(FitsHduHeader, usize), CatalogError> {
    let mut header = FitsHduHeader {
        gcount: 1,
        ..FitsHduHeader::default()
    };
    let mut pos = offset;
    let mut found_end = false;

    while pos + FITS_BLOCK_SIZE <= bytes.len() {
        let block = &bytes[pos..pos + FITS_BLOCK_SIZE];
        pos += FITS_BLOCK_SIZE;

        for card in block.as_chunks::<FITS_CARD_LEN>().0 {
            let keyword = std::str::from_utf8(&card[..FITS_KEYWORD_LEN])
                .unwrap_or_default()
                .trim();
            if keyword == "END" {
                found_end = true;
                break;
            }
            if card.get(8..10) != Some(b"= ") {
                continue;
            }
            let card_str = match std::str::from_utf8(card) {
                Ok(s) => s,
                Err(_) => continue,
            };
            let raw_val = extract_fits_card_value(card_str);

            match keyword {
                "XTENSION" => {
                    header.xtension = parse_fits_string_value(raw_val).to_ascii_uppercase()
                }
                "BITPIX" => header.bitpix = raw_val.parse::<i64>().unwrap_or(0),
                "NAXIS" => header.naxis = raw_val.parse::<usize>().unwrap_or(0),
                "PCOUNT" => header.pcount = raw_val.parse::<usize>().unwrap_or(0),
                "GCOUNT" => header.gcount = raw_val.parse::<usize>().unwrap_or(1).max(1),
                "TFIELDS" => header.tfields = raw_val.parse::<usize>().unwrap_or(0),
                _ => {
                    if let Some((prefix, idx)) = parse_indexed_fits_keyword(keyword) {
                        match prefix {
                            "NAXIS" if (1..=64).contains(&idx) => {
                                if header.axes.len() < idx {
                                    header.axes.resize(idx, 0);
                                }
                                header.axes[idx - 1] = raw_val.parse::<usize>().unwrap_or(0);
                            }
                            "TTYPE" => {
                                if let Some(col) = ensure_fits_column(&mut header.columns, idx) {
                                    col.name = parse_fits_string_value(raw_val);
                                }
                            }
                            "TFORM" => {
                                if let Some(col) = ensure_fits_column(&mut header.columns, idx) {
                                    col.tform =
                                        parse_fits_string_value(raw_val).to_ascii_uppercase();
                                }
                            }
                            "TUNIT" => {
                                if let Some(col) = ensure_fits_column(&mut header.columns, idx) {
                                    col.tunit = Some(parse_fits_string_value(raw_val));
                                }
                            }
                            "TBCOL" => {
                                if let Some(col) = ensure_fits_column(&mut header.columns, idx) {
                                    col.tbcol = raw_val.parse::<usize>().ok();
                                }
                            }
                            "TSCAL" => {
                                if let Some(col) = ensure_fits_column(&mut header.columns, idx)
                                    && let Some(v) = parse_locale_f64(raw_val)
                                {
                                    col.tscal = v;
                                }
                            }
                            "TZERO" => {
                                if let Some(col) = ensure_fits_column(&mut header.columns, idx)
                                    && let Some(v) = parse_locale_f64(raw_val)
                                {
                                    col.tzero = v;
                                }
                            }
                            "TNULL" => {
                                if let Some(col) = ensure_fits_column(&mut header.columns, idx) {
                                    col.tnull = raw_val.parse::<i64>().ok();
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        if found_end {
            break;
        }
    }

    if !found_end {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()));
    }
    Ok((header, pos))
}

fn fits_hdu_data_len(header: &FitsHduHeader) -> Option<usize> {
    if header.naxis == 0 {
        return Some(0);
    }
    let elem_bytes = usize::try_from(header.bitpix.unsigned_abs() / 8).ok()?;
    let mut axis_prod = 1usize;
    for i in 0..header.naxis {
        let ax = *header.axes.get(i).unwrap_or(&0);
        axis_prod = axis_prod.checked_mul(ax)?;
    }
    let total_elems = axis_prod.checked_add(header.pcount)?;
    elem_bytes
        .checked_mul(header.gcount)?
        .checked_mul(total_elems)
}

fn apply_fits_unit_override(unit: &mut AngleUnit, tunit: Option<&str>) {
    if let Some(u) = tunit.map(|s| s.trim().to_ascii_lowercase()) {
        if u == "rad" || u == "radian" || u == "radians" {
            *unit = AngleUnit::Radians;
        } else if u == "deg" || u == "degree" || u == "degrees" {
            *unit = AngleUnit::Degrees;
        }
    }
}

fn parse_bintable_tform(tform: &str) -> Option<(FitsBinKind, usize, usize)> {
    let trimmed = tform.trim();
    let digit_end = trimmed
        .bytes()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(trimmed.len());
    let repeat = if digit_end == 0 {
        1usize
    } else {
        trimmed[..digit_end].parse::<usize>().ok()?
    };
    let code = trimmed[digit_end..].bytes().next()?;
    let (kind, byte_size) = match code {
        b'L' => (FitsBinKind::Logical, repeat),
        b'X' => (FitsBinKind::Bits, repeat.div_ceil(8)),
        b'B' => (FitsBinKind::U8, repeat),
        b'I' => (FitsBinKind::I16, repeat.checked_mul(2)?),
        b'J' => (FitsBinKind::I32, repeat.checked_mul(4)?),
        b'K' => (FitsBinKind::I64, repeat.checked_mul(8)?),
        b'A' => (FitsBinKind::Ascii, repeat),
        b'E' => (FitsBinKind::F32, repeat.checked_mul(4)?),
        b'D' => (FitsBinKind::F64, repeat.checked_mul(8)?),
        b'C' => (FitsBinKind::ComplexF32, repeat.checked_mul(8)?),
        b'M' => (FitsBinKind::ComplexF64, repeat.checked_mul(16)?),
        b'P' => (FitsBinKind::Heap32, repeat.checked_mul(8)?),
        b'Q' => (FitsBinKind::Heap64, repeat.checked_mul(16)?),
        _ => return None,
    };
    Some((kind, byte_size, digit_end))
}

fn decode_bintable_f64(slice: &[u8], kind: FitsBinKind, col: &FitsColumnHeader) -> Option<f64> {
    let raw = match kind {
        FitsBinKind::U8 => {
            let v = i64::from(*slice.first()?);
            if col.tnull == Some(v) {
                return None;
            }
            (v as f64) * col.tscal + col.tzero
        }
        FitsBinKind::I16 => {
            let v = i64::from(i16::from_be_bytes(slice.get(..2)?.try_into().ok()?));
            if col.tnull == Some(v) {
                return None;
            }
            (v as f64) * col.tscal + col.tzero
        }
        FitsBinKind::I32 => {
            let v = i64::from(i32::from_be_bytes(slice.get(..4)?.try_into().ok()?));
            if col.tnull == Some(v) {
                return None;
            }
            (v as f64) * col.tscal + col.tzero
        }
        FitsBinKind::I64 => {
            let v = i64::from_be_bytes(slice.get(..8)?.try_into().ok()?);
            if col.tnull == Some(v) {
                return None;
            }
            (v as f64) * col.tscal + col.tzero
        }
        FitsBinKind::F32 => {
            let v = f64::from(f32::from_be_bytes(slice.get(..4)?.try_into().ok()?));
            if !v.is_finite() {
                return None;
            }
            v * col.tscal + col.tzero
        }
        FitsBinKind::F64 => {
            let v = f64::from_be_bytes(slice.get(..8)?.try_into().ok()?);
            if !v.is_finite() {
                return None;
            }
            v * col.tscal + col.tzero
        }
        FitsBinKind::Ascii => {
            let s = std::str::from_utf8(slice)
                .ok()?
                .trim_matches(|c: char| c == ' ' || c == '\0');
            let v = parse_fits_ascii_f64(s)?;
            v * col.tscal + col.tzero
        }
        _ => return None,
    };
    raw.is_finite().then_some(raw)
}

fn decode_bintable_id(slice: &[u8], kind: FitsBinKind, col: &FitsColumnHeader) -> Option<String> {
    match kind {
        FitsBinKind::Ascii => {
            let text = String::from_utf8_lossy(slice);
            let trimmed = text.trim_matches(|c: char| c == ' ' || c == '\0');
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        FitsBinKind::U8 | FitsBinKind::I16 | FitsBinKind::I32 | FitsBinKind::I64 => {
            let v = match kind {
                FitsBinKind::U8 => i64::from(*slice.first()?),
                FitsBinKind::I16 => i64::from(i16::from_be_bytes(slice.get(..2)?.try_into().ok()?)),
                FitsBinKind::I32 => i64::from(i32::from_be_bytes(slice.get(..4)?.try_into().ok()?)),
                FitsBinKind::I64 => i64::from_be_bytes(slice.get(..8)?.try_into().ok()?),
                _ => unreachable!(),
            };
            if col.tnull == Some(v) {
                return None;
            }
            if col.tzero == 0.0 && (col.tscal - 1.0).abs() < f64::EPSILON {
                Some(v.to_string())
            } else {
                Some(format!("{:.0}", (v as f64) * col.tscal + col.tzero))
            }
        }
        _ => None,
    }
}

fn parse_fits_ascii_f64(token: &str) -> Option<f64> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains(['D', 'd']) {
        parse_locale_f64(&trimmed.replace(['D', 'd'], "e"))
    } else {
        parse_locale_f64(trimmed)
    }
}

fn parse_fits_ascii_width(tform: &str) -> Option<usize> {
    let trimmed = tform.trim();
    let mut chars = trimmed.chars();
    let _code = chars.next()?;
    let rest: String = chars.take_while(|c| c.is_ascii_digit()).collect();
    rest.parse::<usize>().ok()
}

fn parse_fits_bintable(
    header: &FitsHduHeader,
    data: &[u8],
) -> Result<Vec<CatalogObject>, CatalogError> {
    let col_count = header.tfields.min(header.columns.len());
    if col_count == 0 {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()));
    }
    let headers: Vec<String> = header.columns[..col_count]
        .iter()
        .map(|c| c.name.trim().to_ascii_lowercase())
        .collect();
    let mut mapping = resolve_header_mapping(&headers)?;
    apply_fits_unit_override(
        &mut mapping.ra_unit,
        header.columns[mapping.ra_idx].tunit.as_deref(),
    );
    apply_fits_unit_override(
        &mut mapping.dec_unit,
        header.columns[mapping.dec_idx].tunit.as_deref(),
    );

    let mut offsets = Vec::with_capacity(col_count);
    let mut cursor = 0usize;
    for col in &header.columns[..col_count] {
        let (kind, size, _) = parse_bintable_tform(&col.tform)
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()))?;
        offsets.push((kind, cursor, size));
        cursor = cursor
            .checked_add(size)
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()))?;
    }

    let row_len = *header.axes.first().unwrap_or(&0);
    let n_rows = *header.axes.get(1).unwrap_or(&0);
    if row_len < cursor || data.len() < row_len.saturating_mul(n_rows) {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()));
    }

    let mut objects = Vec::with_capacity(n_rows);
    for row_idx in 0..n_rows {
        let row_no = row_idx + 1;
        let row = &data[row_idx * row_len..(row_idx + 1) * row_len];

        let (ra_kind, ra_off, ra_sz) = offsets[mapping.ra_idx];
        let ra_raw = decode_bintable_f64(
            &row[ra_off..ra_off + ra_sz],
            ra_kind,
            &header.columns[mapping.ra_idx],
        )
        .ok_or_else(|| CatalogError::ParseLine {
            line: row_no,
            message: COL_RA.to_string(),
        })?;

        let (dec_kind, dec_off, dec_sz) = offsets[mapping.dec_idx];
        let dec_raw = decode_bintable_f64(
            &row[dec_off..dec_off + dec_sz],
            dec_kind,
            &header.columns[mapping.dec_idx],
        )
        .ok_or_else(|| CatalogError::ParseLine {
            line: row_no,
            message: COL_DEC.to_string(),
        })?;

        let (z_kind, z_off, z_sz) = offsets[mapping.z_idx];
        let redshift = decode_bintable_f64(
            &row[z_off..z_off + z_sz],
            z_kind,
            &header.columns[mapping.z_idx],
        )
        .ok_or_else(|| CatalogError::ParseLine {
            line: row_no,
            message: COL_REDSHIFT.to_string(),
        })?;

        let magnitude = mapping.mag_idx.and_then(|idx| {
            let (kind, off, sz) = offsets[idx];
            decode_bintable_f64(&row[off..off + sz], kind, &header.columns[idx])
        });
        let id = mapping.id_idx.and_then(|idx| {
            let (kind, off, sz) = offsets[idx];
            decode_bintable_id(&row[off..off + sz], kind, &header.columns[idx])
        });

        objects.push(CatalogObject {
            id,
            ra_rad: normalize_ra_rad(mapping.ra_unit.to_radians(ra_raw)),
            dec_rad: mapping.dec_unit.to_radians(dec_raw),
            redshift,
            magnitude,
        });
    }
    Ok(objects)
}

fn fits_ascii_cell<'a>(row: &'a [u8], spans: &[(usize, usize)], idx: usize) -> &'a str {
    let (s, e) = spans[idx];
    std::str::from_utf8(&row[s..e]).unwrap_or_default().trim()
}

fn parse_fits_ascii_table(
    header: &FitsHduHeader,
    data: &[u8],
) -> Result<Vec<CatalogObject>, CatalogError> {
    let col_count = header.tfields.min(header.columns.len());
    if col_count == 0 {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()));
    }
    let headers: Vec<String> = header.columns[..col_count]
        .iter()
        .map(|c| c.name.trim().to_ascii_lowercase())
        .collect();
    let mut mapping = resolve_header_mapping(&headers)?;
    apply_fits_unit_override(
        &mut mapping.ra_unit,
        header.columns[mapping.ra_idx].tunit.as_deref(),
    );
    apply_fits_unit_override(
        &mut mapping.dec_unit,
        header.columns[mapping.dec_idx].tunit.as_deref(),
    );

    let row_len = *header.axes.first().unwrap_or(&0);
    let n_rows = *header.axes.get(1).unwrap_or(&0);
    if data.len() < row_len.saturating_mul(n_rows) {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()));
    }

    let mut spans = Vec::with_capacity(col_count);
    for col in &header.columns[..col_count] {
        let start = col
            .tbcol
            .and_then(|c| c.checked_sub(1))
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()))?;
        let width = parse_fits_ascii_width(&col.tform)
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()))?;
        if start + width > row_len {
            return Err(CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()));
        }
        spans.push((start, start + width));
    }

    let mut objects = Vec::with_capacity(n_rows);
    for row_idx in 0..n_rows {
        let row_no = row_idx + 1;
        let row = &data[row_idx * row_len..(row_idx + 1) * row_len];

        let ra_col = &header.columns[mapping.ra_idx];
        let ra_raw = parse_fits_ascii_f64(fits_ascii_cell(row, &spans, mapping.ra_idx))
            .map(|v| v * ra_col.tscal + ra_col.tzero)
            .ok_or_else(|| CatalogError::ParseLine {
                line: row_no,
                message: COL_RA.to_string(),
            })?;

        let dec_col = &header.columns[mapping.dec_idx];
        let dec_raw = parse_fits_ascii_f64(fits_ascii_cell(row, &spans, mapping.dec_idx))
            .map(|v| v * dec_col.tscal + dec_col.tzero)
            .ok_or_else(|| CatalogError::ParseLine {
                line: row_no,
                message: COL_DEC.to_string(),
            })?;

        let z_col = &header.columns[mapping.z_idx];
        let redshift = parse_fits_ascii_f64(fits_ascii_cell(row, &spans, mapping.z_idx))
            .map(|v| v * z_col.tscal + z_col.tzero)
            .ok_or_else(|| CatalogError::ParseLine {
                line: row_no,
                message: COL_REDSHIFT.to_string(),
            })?;

        let magnitude = mapping.mag_idx.and_then(|idx| {
            let col = &header.columns[idx];
            parse_fits_ascii_f64(fits_ascii_cell(row, &spans, idx))
                .map(|v| v * col.tscal + col.tzero)
        });
        let id = mapping.id_idx.and_then(|idx| {
            let s = fits_ascii_cell(row, &spans, idx);
            (!s.is_empty()).then(|| s.to_string())
        });

        objects.push(CatalogObject {
            id,
            ra_rad: normalize_ra_rad(mapping.ra_unit.to_radians(ra_raw)),
            dec_rad: mapping.dec_unit.to_radians(dec_raw),
            redshift,
            magnitude,
        });
    }
    Ok(objects)
}

/// Parses a FITS catalog from raw binary bytes, selecting the first `BINTABLE` or `TABLE` HDU.
///
/// Supports FITS 4.0 big-endian binary tables (`BINTABLE`: `B`/`I`/`J`/`K`/`E`/`D`/`A`,
/// `TSCALn`/`TZEROn`/`TNULLn`) and fixed-width ASCII tables (`TABLE`), reusing canonical
/// survey column aliases and `TUNITn` angle unit overrides (`rad` vs `deg`).
pub fn parse_fits_bytes(bytes: &[u8]) -> Result<Catalog, CatalogError> {
    if bytes.len() < FITS_BLOCK_SIZE || !bytes.starts_with(b"SIMPLE  ") {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()));
    }

    let mut offset = 0usize;
    let mut found_empty_table = false;
    while offset < bytes.len() {
        let (header, data_start) = parse_fits_header(bytes, offset)?;
        let data_len = fits_hdu_data_len(&header)
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()))?;
        let data_end = data_start
            .checked_add(data_len)
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()))?;
        let data_slice = &bytes[data_start..data_end];

        if header.xtension == "BINTABLE" || header.xtension == "TABLE" {
            let objects = if header.xtension == "BINTABLE" {
                parse_fits_bintable(&header, data_slice)?
            } else {
                parse_fits_ascii_table(&header, data_slice)?
            };
            if !objects.is_empty() {
                return Ok(Catalog {
                    name: FORMAT_NAME_FITS.to_string(),
                    objects,
                });
            }
            found_empty_table = true;
        }

        let padded_data = data_len.div_ceil(FITS_BLOCK_SIZE) * FITS_BLOCK_SIZE;
        offset = data_start
            .checked_add(padded_data)
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()))?;
    }

    if found_empty_table {
        Ok(Catalog {
            name: FORMAT_NAME_FITS.to_string(),
            objects: Vec::new(),
        })
    } else {
        Err(CatalogError::InvalidFormat(FORMAT_NAME_FITS.to_string()))
    }
}

fn unescape_xml_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn push_xml_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
}

/// Serializes a slice of astronomical objects into an IVOA VOTable 1.3 XML document.
///
/// Coordinates are written in ICRS degrees (`RA` in `[0, 360)`, `Dec` in `[-90, 90]`)
/// alongside dimensionless redshift `z` and optional apparent magnitude `mag`.
pub fn export_objects_votable_xml(table_name: &str, objects: &[&CatalogObject]) -> String {
    use std::fmt::Write as _;

    let safe_name = if table_name.trim().is_empty() {
        "universe_viewer_catalog"
    } else {
        table_name.trim()
    };
    let mut out = String::with_capacity(objects.len() * 96 + 512);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<VOTABLE version=\"1.3\" xmlns=\"http://www.ivoa.net/xml/VOTable/v1.3\">\n");
    out.push_str("  <RESOURCE type=\"results\">\n");
    out.push_str("    <TABLE name=\"");
    push_xml_escaped(&mut out, safe_name);
    out.push_str("\">\n");
    out.push_str(
        "      <FIELD ID=\"id\" name=\"id\" ucd=\"meta.id;meta.main\" datatype=\"char\" arraysize=\"*\"/>\n",
    );
    out.push_str(
        "      <FIELD ID=\"ra\" name=\"ra\" ucd=\"pos.eq.ra;meta.main\" unit=\"deg\" datatype=\"double\"/>\n",
    );
    out.push_str(
        "      <FIELD ID=\"dec\" name=\"dec\" ucd=\"pos.eq.dec;meta.main\" unit=\"deg\" datatype=\"double\"/>\n",
    );
    out.push_str("      <FIELD ID=\"z\" name=\"z\" ucd=\"src.redshift\" datatype=\"double\"/>\n");
    out.push_str(
        "      <FIELD ID=\"mag\" name=\"mag\" ucd=\"phot.mag\" unit=\"mag\" datatype=\"double\"/>\n",
    );
    out.push_str("      <DATA>\n        <TABLEDATA>\n");
    for obj in objects {
        out.push_str("          <TR>");
        if let Some(id) = obj.id.as_deref() {
            out.push_str("<TD>");
            push_xml_escaped(&mut out, id);
            out.push_str("</TD>");
        } else {
            out.push_str("<TD/>");
        }
        let ra_deg = obj.ra_rad.to_degrees().rem_euclid(360.0);
        let dec_deg = obj.dec_rad.to_degrees();
        let _ = write!(
            out,
            "<TD>{ra_deg}</TD><TD>{dec_deg}</TD><TD>{}</TD>",
            obj.redshift
        );
        if let Some(mag) = obj.magnitude {
            let _ = write!(out, "<TD>{mag}</TD>");
        } else {
            out.push_str("<TD/>");
        }
        out.push_str("</TR>\n");
    }
    out.push_str("        </TABLEDATA>\n      </DATA>\n    </TABLE>\n  </RESOURCE>\n</VOTABLE>\n");
    out
}

/// Serializes an entire [`Catalog`] into an IVOA VOTable 1.3 XML document.
pub fn export_catalog_votable_xml(catalog: &Catalog) -> String {
    let refs: Vec<&CatalogObject> = catalog.objects.iter().collect();
    export_objects_votable_xml(&catalog.name, &refs)
}

/// Active model metadata recorded alongside exported catalog JSON selections.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogJsonModelMetadata {
    /// Active cosmological model identifier.
    pub id: String,
    /// Metric geometry tag (`"flat"`, `"closed"`, or `"open"`).
    pub geometry: String,
    /// Active radial distance convention (`"comoving"` or `"angular_diameter"`).
    pub radial_mode: String,
    /// Active compact quotient topology (`"none"`, `"flat_torus"`, `"poincare_s3"`).
    pub topology: String,
    /// Live scalar parameters mapped by ID.
    pub parameters: std::collections::BTreeMap<String, f64>,
}

/// Serializes selected [`CatalogObject`] entries plus active model metadata into pretty JSON.
pub fn export_objects_json(
    catalog_name: &str,
    total_count: usize,
    model: CatalogJsonModelMetadata,
    objects: &[&CatalogObject],
) -> Result<String, serde_json::Error> {
    #[derive(Serialize)]
    struct JsonCatalogObject {
        id: Option<String>,
        ra_deg: f64,
        dec_deg: f64,
        redshift: f64,
        magnitude: Option<f64>,
    }

    #[derive(Serialize)]
    struct JsonCatalogExport<'a> {
        catalog_name: &'a str,
        selected_count: usize,
        total_count: usize,
        model: CatalogJsonModelMetadata,
        objects: Vec<JsonCatalogObject>,
    }

    let payload = JsonCatalogExport {
        catalog_name,
        selected_count: objects.len(),
        total_count,
        model,
        objects: objects
            .iter()
            .map(|obj| JsonCatalogObject {
                id: obj.id.clone(),
                ra_deg: obj.ra_rad.to_degrees().rem_euclid(360.0),
                dec_deg: obj.dec_rad.to_degrees(),
                redshift: obj.redshift,
                magnitude: obj.magnitude,
            })
            .collect(),
    };
    serde_json::to_string_pretty(&payload)
}
