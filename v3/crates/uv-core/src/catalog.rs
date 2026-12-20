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
/// XML tag names used by the lightweight VOTable parser.
const XML_FIELD_OPEN: &str = "<FIELD";
const XML_TABLEDATA_OPEN: &str = "<TABLEDATA>";
const XML_TABLEDATA_CLOSE: &str = "</TABLEDATA>";
const XML_TR_OPEN: &str = "<TR>";
const XML_TR_CLOSE: &str = "</TR>";
const XML_TD_OPEN: &str = "<TD>";
const XML_TD_CLOSE: &str = "</TD>";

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
    /// Headered CSV (comma or semicolon separated; `RA`, `Dec`, `z`, optional `mag`, `id`).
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
pub fn parse_catalog(input: &str, format: CatalogFormat) -> Result<Catalog, CatalogError> {
    match format {
        CatalogFormat::AsciiLegacy => parse_ascii_legacy(input),
        CatalogFormat::Csv => parse_csv(input),
        CatalogFormat::VoTableXml => parse_votable_xml(input),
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

/// Parses a headered CSV catalog (`,` or `;` delimiter auto-detected from the header line).
///
/// Recognized column names (case-insensitive):
/// - RA: `ra_rad` (radians), `ra_deg` or `ra` (degrees)
/// - Dec: `dec_rad` (radians), `dec_deg`, `dec`, or `de` (degrees)
/// - Redshift: `z`, `redshift`
/// - Optional magnitude: `mag`, `magnitude`, `vmag`
/// - Optional identifier: `id`, `name`, `recno`
fn parse_csv(input: &str) -> Result<Catalog, CatalogError> {
    let mut lines = input
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#'));

    let Some((_, header_raw)) = lines.next() else {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_CSV.to_string()));
    };

    let delimiter = if header_raw.contains(';') && !header_raw.contains(',') {
        ';'
    } else {
        ','
    };
    let headers: Vec<String> = header_raw
        .split(delimiter)
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();

    let (ra_idx, ra_unit) = find_angle_column(
        &headers,
        &["ra_rad"],
        &["ra_deg", "ra", "_raj2000", "raj2000"],
    )
    .ok_or_else(|| CatalogError::MissingColumn(COL_RA.to_string()))?;
    let (dec_idx, dec_unit) = find_angle_column(
        &headers,
        &["dec_rad", "de_rad"],
        &["dec_deg", "dec", "de", "_dej2000", "dej2000"],
    )
    .ok_or_else(|| CatalogError::MissingColumn(COL_DEC.to_string()))?;
    let z_idx = headers
        .iter()
        .position(|h| h == "z" || h == "redshift")
        .ok_or_else(|| CatalogError::MissingColumn(COL_REDSHIFT.to_string()))?;
    let mag_idx = headers
        .iter()
        .position(|h| h == "mag" || h == "magnitude" || h == "vmag");
    let id_idx = headers
        .iter()
        .position(|h| h == "id" || h == "name" || h == "recno");

    let mut objects = Vec::new();
    for (zero_idx, raw_line) in lines {
        let line_no = zero_idx + 1;
        let fields: Vec<&str> = raw_line.split(delimiter).map(str::trim).collect();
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
            .map(|s| (*s).to_string());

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

/// Extracts an XML attribute value (`key="value"`) from an opening tag slice.
fn xml_attr(tag: &str, attr_name: &str) -> String {
    let needle = format!("{attr_name}=\"");
    let Some(start) = tag.find(&needle) else {
        return String::new();
    };
    let rest = &tag[start + needle.len()..];
    let Some(end) = rest.find('"') else {
        return String::new();
    };
    rest[..end].trim().to_ascii_lowercase()
}

fn parse_votable_fields(input: &str) -> Vec<VoField> {
    let mut fields = Vec::new();
    let mut cursor = input;
    while let Some(start) = cursor.find(XML_FIELD_OPEN) {
        let after_open = &cursor[start..];
        let Some(end) = after_open.find('>') else {
            break;
        };
        let tag = &after_open[..end];
        fields.push(VoField {
            name: xml_attr(tag, "name"),
            ucd: xml_attr(tag, "ucd"),
            datatype: xml_attr(tag, "datatype"),
            unit: xml_attr(tag, "unit"),
        });
        cursor = &after_open[end + 1..];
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
                    || f.name == "_raj2000"
                    || f.name == "ra"
                    || f.name == "ra_deg"
                    || f.name == "ra_rad")
        })
        .ok_or_else(|| CatalogError::MissingColumn(COL_RA.to_string()))?;
    let dec_idx = fields
        .iter()
        .position(|f| {
            f.is_numeric()
                && (f.ucd.contains("pos_eq_dec")
                    || f.ucd.contains("pos.eq.dec")
                    || f.name == "_dej2000"
                    || f.name == "dec"
                    || f.name == "de"
                    || f.name == "dec_deg"
                    || f.name == "dec_rad")
        })
        .ok_or_else(|| CatalogError::MissingColumn(COL_DEC.to_string()))?;
    let z_idx = fields
        .iter()
        .position(|f| {
            f.is_numeric() && (f.ucd.contains("redshift") || f.name == "z" || f.name == "redshift")
        })
        .ok_or_else(|| CatalogError::MissingColumn(COL_REDSHIFT.to_string()))?;
    let mag_idx = fields.iter().position(|f| {
        f.is_numeric()
            && (f.ucd.contains("phot_jhn")
                || f.ucd.contains("phot.mag")
                || f.name == "vmag"
                || f.name == "mag")
    });
    let id_idx = fields.iter().position(|f| {
        f.ucd == "record" || f.ucd.contains("meta.id") || f.name == "recno" || f.name == "id"
    });

    let ra_unit = fields[ra_idx].angle_unit();
    let dec_unit = fields[dec_idx].angle_unit();

    let Some(td_start) = input.find(XML_TABLEDATA_OPEN) else {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_VOTABLE.to_string()));
    };
    let table_body = &input[td_start + XML_TABLEDATA_OPEN.len()..];
    let Some(td_end) = table_body.find(XML_TABLEDATA_CLOSE) else {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_VOTABLE.to_string()));
    };
    let mut cursor = &table_body[..td_end];

    let mut objects = Vec::new();
    let mut row_no = 0usize;
    while let Some(tr_start) = cursor.find(XML_TR_OPEN) {
        let after_tr = &cursor[tr_start + XML_TR_OPEN.len()..];
        let Some(tr_end) = after_tr.find(XML_TR_CLOSE) else {
            return Err(CatalogError::InvalidFormat(FORMAT_NAME_VOTABLE.to_string()));
        };
        row_no += 1;
        let row_slice = &after_tr[..tr_end];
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

        cursor = &after_tr[tr_end + XML_TR_CLOSE.len()..];
    }

    Ok(Catalog {
        name: FORMAT_NAME_VOTABLE.to_string(),
        objects,
    })
}

fn extract_td_cells(row: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let mut cursor = row;
    while let Some(start) = cursor.find(XML_TD_OPEN) {
        let after_open = &cursor[start + XML_TD_OPEN.len()..];
        let Some(end) = after_open.find(XML_TD_CLOSE) else {
            break;
        };
        cells.push(&after_open[..end]);
        cursor = &after_open[end + XML_TD_CLOSE.len()..];
    }
    cells
}
