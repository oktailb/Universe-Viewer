//! JSON object-array and IVOA TAP JSON (`{ metadata, data }`) catalog parsers.

use super::{
    AngleUnit, COL_DEC, COL_RA, COL_REDSHIFT, Catalog, CatalogError, CatalogObject, DEC_DEG_NAMES,
    DEC_RAD_NAMES, FORMAT_NAME_JSON, HeaderMapping, ID_NAMES, MAG_NAMES, RA_DEG_NAMES,
    RA_RAD_NAMES, Z_NAMES, normalize_ra_rad, parse_locale_f64, resolve_header_mapping,
};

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
            parallax_mas: None,
            color_index: None,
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
            parallax_mas: None,
            color_index: None,
        });
    }
    Ok(objects)
}

/// Parses a JSON catalog from either an array of object records (`[{ ra, dec, z, ... }]`),
/// a `{ "objects": [...] }` wrapper, or an IVOA TAP JSON response (`{ "metadata": [...], "data": [[...]] }`).
pub(super) fn parse_json(input: &str) -> Result<Catalog, CatalogError> {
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
