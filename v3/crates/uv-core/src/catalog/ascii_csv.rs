//! Legacy whitespace ASCII and RFC 4180 CSV/TSV catalog parsers.

use std::borrow::Cow;

use super::{
    COL_DEC, COL_RA, COL_REDSHIFT, Catalog, CatalogError, CatalogObject, FORMAT_NAME_ASCII,
    FORMAT_NAME_CSV, FlexibleHeaderMapping, normalize_ra_rad, parse_locale_f64,
    resolve_flexible_header_mapping,
};

/// Parses legacy whitespace-delimited ASCII rows: `ra_rad dec_rad z [mag]`.
pub(super) fn parse_ascii_legacy(input: &str) -> Result<Catalog, CatalogError> {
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
            parallax_mas: None,
            color_index: None,
        });
    }
    objects.shrink_to_fit();

    Ok(Catalog {
        name: FORMAT_NAME_ASCII.to_string(),
        objects,
    })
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

pub(super) fn is_ascii_rule_line(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && trimmed.chars().all(|c| c == '-' || c == '\t' || c == ' ')
}

/// and optional UTF-8 BOM).
pub(super) fn parse_csv(input: &str) -> Result<Catalog, CatalogError> {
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

    let FlexibleHeaderMapping {
        ra_idx,
        ra_unit,
        dec_idx,
        dec_unit,
        z_idx,
        mag_idx,
        id_idx,
        plx_idx,
        color_idx,
    } = resolve_flexible_header_mapping(&headers)?;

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
        let parallax_mas = match plx_idx.and_then(|idx| fields.get(idx)) {
            Some(tok) if !tok.is_empty() => parse_locale_f64(tok).filter(|&p| p > 0.0),
            _ => None,
        };
        let redshift = if let Some(zi) = z_idx {
            fields
                .get(zi)
                .and_then(|s| parse_locale_f64(s))
                .ok_or_else(|| CatalogError::ParseLine {
                    line: line_no,
                    message: COL_REDSHIFT.to_string(),
                })?
        } else if parallax_mas.is_some() {
            0.0
        } else {
            // Skip stellar rows with missing or non-positive parallax.
            continue;
        };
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
        let color_index = match color_idx.and_then(|idx| fields.get(idx)) {
            Some(tok) if !tok.is_empty() => parse_locale_f64(tok),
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
            parallax_mas,
            color_index,
        });
    }
    objects.shrink_to_fit();

    Ok(Catalog {
        name: FORMAT_NAME_CSV.to_string(),
        objects,
    })
}
