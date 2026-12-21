//! Astronomical catalog data structures and parsers (ASCII, CSV, IVOA VOTable).
//!
//! Pure Rust implementation with zero external XML/CSV crates to keep WebAssembly
//! bundle size minimal.
//!
//! # References
//! - IVOA VOTable Format Definition, Version 1.4.
//! - ICRS / J2000 equatorial coordinate convention: $\alpha \in [0, 2\pi)\ \mathrm{rad}$,
//!   $\delta \in [-\pi/2, +\pi/2]\ \mathrm{rad}$.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum number of numeric tokens required on an `AsciiLegacy` row (`RA Dec z`).
const ASCII_MIN_COLUMNS: usize = 3;
/// Optional 4th numeric column index in `AsciiLegacy` rows (`magnitude`).
const ASCII_MAG_COLUMN_INDEX: usize = 3;
/// Column name constants emitted in [`CatalogError::MissingColumn`].
const COL_RA: &str = "RA";
const COL_DEC: &str = "Dec";
const COL_REDSHIFT: &str = "z";
/// Default catalog name tags matching format identifiers.
const FORMAT_NAME_ASCII: &str = "ascii_legacy";
const FORMAT_NAME_CSV: &str = "csv";
const FORMAT_NAME_VOTABLE: &str = "votable_xml";
const FORMAT_NAME_JSON: &str = "json";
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
/// XML tag names used by the lightweight VOTable parser.
const XML_TAG_FIELD: &str = "FIELD";
const XML_TAG_TABLEDATA: &str = "TABLEDATA";
const XML_TAG_TR: &str = "TR";
const XML_TAG_TD: &str = "TD";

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
    let mut objects = Vec::new();
    for (zero_idx, raw_line) in input.lines().enumerate() {
        let line_no = zero_idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }

        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < ASCII_MIN_COLUMNS {
            return Err(CatalogError::ParseLine {
                line: line_no,
                message: "error.catalog.invalid_format".to_string(),
            });
        }

        let ra_rad = parse_locale_f64(tokens[0]).ok_or_else(|| CatalogError::ParseLine {
            line: line_no,
            message: COL_RA.to_string(),
        })?;
        let dec_rad = parse_locale_f64(tokens[1]).ok_or_else(|| CatalogError::ParseLine {
            line: line_no,
            message: COL_DEC.to_string(),
        })?;
        let redshift = parse_locale_f64(tokens[2]).ok_or_else(|| CatalogError::ParseLine {
            line: line_no,
            message: COL_REDSHIFT.to_string(),
        })?;
        let magnitude = match tokens.get(ASCII_MAG_COLUMN_INDEX) {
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

/// Splits a CSV line according to RFC 4180 (handles quoted fields and `""` escapes).
fn split_csv_row(line: &str, delimiter: char) -> Result<Vec<String>, &'static str> {
    let mut fields = Vec::new();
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
            fields.push(current.trim().to_string());
            current.clear();
            quoted_field = false;
        } else {
            current.push(c);
        }
    }

    if in_quotes {
        return Err("error.catalog.invalid_format");
    }
    fields.push(current.trim().to_string());
    Ok(fields)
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

    let mut objects = Vec::new();
    for (zero_idx, raw_line) in lines {
        if is_ascii_rule_line(raw_line) {
            continue;
        }
        let line_no = zero_idx + 1;
        let fields = split_csv_row(raw_line, delimiter).map_err(|msg| CatalogError::ParseLine {
            line: line_no,
            message: msg.to_string(),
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
            .cloned();

        objects.push(CatalogObject {
            id,
            ra_rad: normalize_ra_rad(ra_unit.to_radians(ra_raw)),
            dec_rad: dec_unit.to_radians(dec_raw),
            redshift,
            magnitude,
        });
    }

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

    let mut objects = Vec::new();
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
        let cells = extract_td_cells(row_slice);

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
            .map(ToString::to_string);

        objects.push(CatalogObject {
            id,
            ra_rad: normalize_ra_rad(ra_unit.to_radians(ra_raw)),
            dec_rad: dec_unit.to_radians(dec_raw),
            redshift,
            magnitude,
        });

        cursor = next_cursor;
    }

    Ok(Catalog {
        name: FORMAT_NAME_VOTABLE.to_string(),
        objects,
    })
}

fn extract_td_cells(row: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let mut cursor = row;
    while let Some((_, content_start, self_closing)) = find_tag_open(cursor, XML_TAG_TD) {
        if self_closing {
            cells.push("");
            cursor = &cursor[content_start..];
            continue;
        }
        let after_open = &cursor[content_start..];
        let Some((end, after_close)) = find_tag_close(after_open, XML_TAG_TD) else {
            break;
        };
        cells.push(&after_open[..end]);
        cursor = &after_open[after_close..];
    }
    cells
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
