//! IVOA VOTable XML and HTML `<table>` catalog parsers.

use super::ascii_csv::is_ascii_rule_line;
use super::{
    AngleUnit, COL_DEC, COL_RA, COL_REDSHIFT, Catalog, CatalogError, CatalogObject, DEC_DEG_NAMES,
    DEC_RAD_NAMES, FORMAT_NAME_HTML, FORMAT_NAME_VOTABLE, HeaderMapping, ID_NAMES, MAG_NAMES,
    RA_DEG_NAMES, RA_RAD_NAMES, XML_TAG_FIELD, XML_TAG_TABLE, XML_TAG_TABLEDATA, XML_TAG_TD,
    XML_TAG_TH, XML_TAG_TR, XML_TAG_VOTABLE, Z_NAMES, normalize_ra_rad, parse_numeric_prefix,
    resolve_header_mapping, unescape_xml_entities,
};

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
pub(super) fn parse_votable_xml(input: &str) -> Result<Catalog, CatalogError> {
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
            parallax_mas: None,
            color_index: None,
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
            parallax_mas: None,
            color_index: None,
        });
    }

    Ok(mapping.map(|_| Catalog {
        name: FORMAT_NAME_HTML.to_string(),
        objects,
    }))
}

/// Parses either a VOTable XML document saved with `.html`/`.htm` extension (such as
/// VizieR `XML-VOTable(XSL)` exports `5.html`, `50.html`, `1000.html`) or a standard HTML `<table>`.
pub(super) fn parse_html(input: &str) -> Result<Catalog, CatalogError> {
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
