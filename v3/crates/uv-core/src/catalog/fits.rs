//! Zero-dependency FITS 4.0 ASCII `TABLE` and binary `BINTABLE` parser.

use super::{
    AngleUnit, COL_DEC, COL_RA, COL_REDSHIFT, Catalog, CatalogError, CatalogObject,
    FITS_BLOCK_SIZE, FITS_CARD_LEN, FITS_KEYWORD_LEN, FORMAT_NAME_FITS, normalize_ra_rad,
    parse_locale_f64, resolve_header_mapping,
};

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
            parallax_mas: None,
            color_index: None,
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
            parallax_mas: None,
            color_index: None,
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
