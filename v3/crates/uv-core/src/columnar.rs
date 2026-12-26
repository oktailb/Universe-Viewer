//! Binary columnar catalog serialization and parsing (`UVC1` & Apache Arrow IPC).
//!
//! Designed for zero-overhead out-of-core streaming (`Range: bytes=start-end`) without text
//! tokenization overhead while compiling cleanly to both native targets and `wasm32`.
//!
//! # Layout `UVC1` (32-byte little-endian header + Structure-of-Arrays)
//! - Bytes `0..4`   : magic `b"UVC1"`
//! - Bytes `4..8`   : bitflags `u32` (`1 = f32 coords`, `2 = has mag f32`, `4 = deg`, `8 = has ids`)
//! - Bytes `8..16`  : `row_count: u64`
//! - Bytes `16..24` : `reserved_stride: u64` (`0` = contiguous SoA)
//! - Bytes `24..32` : `ids_offset: u64` (`0` = no ID table)
//!
//! Followed by contiguous columns `ra`, `dec`, `z`, optional `mag` (`f32`), optional `ids`.
//!
//! # Apache Arrow IPC (`ARROW1`)
//! Pure-Rust FlatBuffers encoder/decoder for `ARROW1` IPC Files & encapsulated streams
//! carrying standard `(ra, dec, z[, mag, id])` fields (`Float64` / `Float32` / `Utf8`),
//! readable by PyArrow (`pyarrow.ipc.open_file`) and Arrow JS.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, CatalogError, CatalogObject};

/// Magic 4-byte signature of the compact Universe Viewer columnar SoA binary format.
pub const UVCOL_MAGIC: &[u8; 4] = b"UVC1";
/// Fixed header length in bytes (retrievable via a single HTTP `Range: bytes=0-31`).
pub const UVCOL_HEADER_BYTES: usize = 32;
/// Magic 6-byte signature of Apache Arrow IPC files (`ARROW1` + `\0\0`).
pub const ARROW_FILE_MAGIC: &[u8; 6] = b"ARROW1";
/// Arrow IPC continuation marker preceding encapsulated FlatBuffers message lengths.
const ARROW_CONTINUATION: u32 = 0xFFFF_FFFF;

const FLAG_F32_COORDS: u32 = 1 << 0;
const FLAG_HAS_MAG: u32 = 1 << 1;
const FLAG_DEGREES: u32 = 1 << 2;
const FLAG_HAS_IDS: u32 = 1 << 3;

const FORMAT_NAME_UVCOL: &str = "uvcol";
const FORMAT_NAME_ARROW: &str = "arrow_ipc";

/// Decoded 32-byte header of a `UVC1` binary catalog enabling HTTP Byte-Range slicing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UvColHeader {
    pub row_count: usize,
    pub f32_coords: bool,
    pub has_magnitude: bool,
    pub degrees: bool,
    pub has_ids: bool,
    pub ids_offset: usize,
    pub ra_offset: usize,
    pub dec_offset: usize,
    pub z_offset: usize,
    pub mag_offset: Option<usize>,
    pub total_column_bytes: usize,
}

#[inline]
fn normalize_ra_rad(ra_rad: f64) -> f64 {
    let wrapped = ra_rad.rem_euclid(TAU);
    if wrapped >= TAU { 0.0 } else { wrapped }
}

/// Parses the 32-byte `UVC1` header and returns exact byte offsets for each column.
pub fn parse_uvcol_header(bytes: &[u8]) -> Result<UvColHeader, CatalogError> {
    if bytes.len() < UVCOL_HEADER_BYTES || &bytes[0..4] != UVCOL_MAGIC {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()));
    }
    let flags = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let row_count_u64 = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
    let row_count = usize::try_from(row_count_u64)
        .map_err(|_| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?;
    let ids_offset_u64 = u64::from_le_bytes(bytes[24..32].try_into().unwrap());
    let ids_offset = usize::try_from(ids_offset_u64)
        .map_err(|_| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?;

    let f32_coords = (flags & FLAG_F32_COORDS) != 0;
    let has_magnitude = (flags & FLAG_HAS_MAG) != 0;
    let degrees = (flags & FLAG_DEGREES) != 0;
    let has_ids = (flags & FLAG_HAS_IDS) != 0;

    let coord_width = if f32_coords { 4 } else { 8 };
    let coord_bytes = row_count
        .checked_mul(coord_width)
        .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?;
    let ra_offset = UVCOL_HEADER_BYTES;
    let dec_offset = ra_offset
        .checked_add(coord_bytes)
        .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?;
    let z_offset = dec_offset
        .checked_add(coord_bytes)
        .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?;
    let after_z = z_offset
        .checked_add(coord_bytes)
        .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?;
    let (mag_offset, total_column_bytes) = if has_magnitude {
        let mag_bytes = row_count
            .checked_mul(4)
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?;
        (
            Some(after_z),
            after_z
                .checked_add(mag_bytes)
                .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?,
        )
    } else {
        (None, after_z)
    };

    Ok(UvColHeader {
        row_count,
        f32_coords,
        has_magnitude,
        degrees,
        has_ids,
        ids_offset,
        ra_offset,
        dec_offset,
        z_offset,
        mag_offset,
        total_column_bytes,
    })
}

/// Parses a `UVC1` binary columnar payload into a [`Catalog`].
pub fn parse_uvcol_bytes(bytes: &[u8]) -> Result<Catalog, CatalogError> {
    let hdr = parse_uvcol_header(bytes)?;
    if bytes.len() < hdr.total_column_bytes {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()));
    }
    let read_coord = |col_off: usize, idx: usize| -> f64 {
        if hdr.f32_coords {
            let p = col_off + idx * 4;
            f32::from_le_bytes(bytes[p..p + 4].try_into().unwrap()) as f64
        } else {
            let p = col_off + idx * 8;
            f64::from_le_bytes(bytes[p..p + 8].try_into().unwrap())
        }
    };

    let mut id_cursor = if hdr.has_ids && hdr.ids_offset >= hdr.total_column_bytes {
        hdr.ids_offset
    } else {
        bytes.len()
    };

    let mut objects = Vec::with_capacity(hdr.row_count);
    for i in 0..hdr.row_count {
        let ra_val = read_coord(hdr.ra_offset, i);
        let dec_val = read_coord(hdr.dec_offset, i);
        let z = read_coord(hdr.z_offset, i);
        if !ra_val.is_finite() || !dec_val.is_finite() || !z.is_finite() {
            return Err(CatalogError::ParseLine {
                line: i + 1,
                message: "error.catalog.invalid_format".to_string(),
            });
        }
        let ra_rad = normalize_ra_rad(if hdr.degrees {
            ra_val.to_radians()
        } else {
            ra_val
        });
        let dec_rad = if hdr.degrees {
            dec_val.to_radians()
        } else {
            dec_val
        };
        let magnitude = hdr.mag_offset.and_then(|off| {
            let p = off + i * 4;
            let v = f32::from_le_bytes(bytes[p..p + 4].try_into().unwrap()) as f64;
            v.is_finite().then_some(v)
        });
        let id = if hdr.has_ids && bytes.len().saturating_sub(id_cursor) >= 4 {
            let len_end = id_cursor
                .checked_add(4)
                .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?;
            let len = u32::from_le_bytes(bytes[id_cursor..len_end].try_into().unwrap()) as usize;
            let str_end = len_end
                .checked_add(len)
                .filter(|&end| end <= bytes.len())
                .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))?;
            id_cursor = str_end;
            if len > 0 {
                let s = String::from_utf8_lossy(&bytes[len_end..str_end]).into_owned();
                Some(s)
            } else {
                None
            }
        } else {
            None
        };
        objects.push(CatalogObject {
            id,
            ra_rad,
            dec_rad,
            redshift: z,
            magnitude,
            parallax_mas: None,
            color_index: None,
        });
    }

    Ok(Catalog {
        name: FORMAT_NAME_UVCOL.to_string(),
        objects,
    })
}

/// Serializes catalog objects into the contiguous SoA `UVC1` binary columnar format.
pub fn export_objects_uvcol(objects: &[&CatalogObject], compact_f32: bool) -> Vec<u8> {
    let n = objects.len();
    let has_mag = objects.iter().any(|o| o.magnitude.is_some());
    let has_ids = objects
        .iter()
        .any(|o| o.id.as_deref().is_some_and(|s| !s.is_empty()));
    let coord_w = if compact_f32 { 4 } else { 8 };
    let mut flags = 0u32;
    if compact_f32 {
        flags |= FLAG_F32_COORDS;
    }
    if has_mag {
        flags |= FLAG_HAS_MAG;
    }
    if has_ids {
        flags |= FLAG_HAS_IDS;
    }

    let col_bytes = n * 3 * coord_w + if has_mag { n * 4 } else { 0 };
    let ids_offset = if has_ids {
        UVCOL_HEADER_BYTES + col_bytes
    } else {
        0
    };
    let mut out =
        Vec::with_capacity(UVCOL_HEADER_BYTES + col_bytes + if has_ids { n * 16 } else { 0 });
    out.extend_from_slice(UVCOL_MAGIC);
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&(n as u64).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&(ids_offset as u64).to_le_bytes());

    let push_coord = |buf: &mut Vec<u8>, v: f64| {
        if compact_f32 {
            buf.extend_from_slice(&(v as f32).to_le_bytes());
        } else {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    };
    for obj in objects {
        push_coord(&mut out, obj.ra_rad);
    }
    for obj in objects {
        push_coord(&mut out, obj.dec_rad);
    }
    for obj in objects {
        push_coord(&mut out, obj.redshift);
    }
    if has_mag {
        for obj in objects {
            let m = obj.magnitude.map_or(f32::NAN, |v| v as f32);
            out.extend_from_slice(&m.to_le_bytes());
        }
    }
    if has_ids {
        for obj in objects {
            let bytes = obj.id.as_deref().unwrap_or("").as_bytes();
            let len = bytes.len() as u32;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(bytes);
        }
    }
    out
}

/// Checks if raw bytes start with a known binary columnar magic (`UVC1`, `ARROW1`, or Arrow IPC stream).
pub fn is_columnar_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(UVCOL_MAGIC)
        || bytes.starts_with(ARROW_FILE_MAGIC)
        || (bytes.len() >= 8
            && u32::from_le_bytes(bytes[0..4].try_into().unwrap()) == ARROW_CONTINUATION)
}

/// Auto-detects `UVC1` or `ARROW1` / Arrow IPC Stream and decodes to a [`Catalog`].
pub fn parse_columnar_bytes(bytes: &[u8]) -> Result<Catalog, CatalogError> {
    if bytes.starts_with(UVCOL_MAGIC) {
        return parse_uvcol_bytes(bytes);
    }
    if bytes.starts_with(ARROW_FILE_MAGIC)
        || (bytes.len() >= 8
            && u32::from_le_bytes(bytes[0..4].try_into().unwrap()) == ARROW_CONTINUATION)
    {
        return parse_arrow_ipc_bytes(bytes);
    }
    Err(CatalogError::InvalidFormat(FORMAT_NAME_UVCOL.to_string()))
}

// ---------------------------------------------------------------------------
// Minimal zero-dependency Apache Arrow IPC File / Stream codec (`ARROW1`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArrowColKind {
    RaDeg,
    RaRad,
    DecDeg,
    DecRad,
    Redshift,
    Magnitude,
}

#[derive(Debug, Clone)]
struct ArrowFieldMeta {
    kind: Option<ArrowColKind>,
    is_f32: bool,
    buf_count: usize,
}

/// Number of IPC body buffers emitted per column for standard non-nested Arrow types.
fn arrow_type_buffer_count(type_id: u8) -> Option<usize> {
    match type_id {
        1 => Some(0),                                         // Null
        2 | 3 | 6 | 7 | 8 | 9 | 10 | 11 | 15 | 18 => Some(2), // Fixed-width primitives [validity, data]
        4 | 5 | 19 | 20 => Some(3), // Binary, Utf8, LargeBinary, LargeUtf8 [validity, offsets, data]
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
struct FlatTable<'a> {
    buf: &'a [u8],
    pos: usize,
    vtable: usize,
}

impl<'a> FlatTable<'a> {
    fn from_offset(buf: &'a [u8], pos: usize) -> Option<Self> {
        let pos_end = pos.checked_add(4)?;
        let voff = i32::from_le_bytes(buf.get(pos..pos_end)?.try_into().ok()?);
        let vtable = isize::try_from(pos).ok()?.checked_sub(voff as isize)?;
        let vt = usize::try_from(vtable).ok()?;
        let vt_end = vt.checked_add(4)?;
        if vt_end > buf.len() {
            return None;
        }
        Some(Self {
            buf,
            pos,
            vtable: vt,
        })
    }

    fn field_offset(&self, field_idx: usize) -> Option<usize> {
        let vt_len_end = self.vtable.checked_add(2)?;
        let vt_bytes =
            u16::from_le_bytes(self.buf.get(self.vtable..vt_len_end)?.try_into().ok()?) as usize;
        let slot = field_idx.checked_mul(2)?.checked_add(4)?;
        let slot_end = slot.checked_add(2)?;
        if slot_end > vt_bytes {
            return None;
        }
        let abs_slot = self.vtable.checked_add(slot)?;
        let abs_slot_end = abs_slot.checked_add(2)?;
        let rel =
            u16::from_le_bytes(self.buf.get(abs_slot..abs_slot_end)?.try_into().ok()?) as usize;
        if rel == 0 {
            return None;
        }
        let abs = self.pos.checked_add(rel)?;
        (abs <= self.buf.len()).then_some(abs)
    }

    fn read_u8(&self, field_idx: usize, default: u8) -> u8 {
        self.field_offset(field_idx)
            .and_then(|p| self.buf.get(p).copied())
            .unwrap_or(default)
    }

    fn read_i64(&self, field_idx: usize, default: i64) -> i64 {
        self.field_offset(field_idx)
            .and_then(|p| p.checked_add(8).and_then(|end| self.buf.get(p..end)))
            .and_then(|s| s.try_into().ok())
            .map_or(default, i64::from_le_bytes)
    }

    fn read_table(&self, field_idx: usize) -> Option<FlatTable<'a>> {
        let p = self.field_offset(field_idx)?;
        let rel = u32::from_le_bytes(self.buf.get(p..p.checked_add(4)?)?.try_into().ok()?) as usize;
        Self::from_offset(self.buf, p.checked_add(rel)?)
    }

    fn read_str(&self, field_idx: usize) -> Option<&'a str> {
        let p = self.field_offset(field_idx)?;
        let rel = u32::from_le_bytes(self.buf.get(p..p.checked_add(4)?)?.try_into().ok()?) as usize;
        let sp = p.checked_add(rel)?;
        let data_start = sp.checked_add(4)?;
        let len = u32::from_le_bytes(self.buf.get(sp..data_start)?.try_into().ok()?) as usize;
        let data_end = data_start.checked_add(len)?;
        let slice = self.buf.get(data_start..data_end)?;
        std::str::from_utf8(slice).ok()
    }

    fn read_vec_offsets(&self, field_idx: usize) -> Option<Vec<usize>> {
        let p = self.field_offset(field_idx)?;
        let rel = u32::from_le_bytes(self.buf.get(p..p.checked_add(4)?)?.try_into().ok()?) as usize;
        let vp = p.checked_add(rel)?;
        let start = vp.checked_add(4)?;
        let count = u32::from_le_bytes(self.buf.get(vp..start)?.try_into().ok()?) as usize;
        let total_bytes = count.checked_mul(4)?;
        if start.checked_add(total_bytes)? > self.buf.len() {
            return None;
        }
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let elem_pos = start + i * 4;
            let elem_rel =
                u32::from_le_bytes(self.buf.get(elem_pos..elem_pos + 4)?.try_into().ok()?) as usize;
            out.push(elem_pos.checked_add(elem_rel)?);
        }
        Some(out)
    }

    fn read_struct_vec(&self, field_idx: usize, elem_size: usize) -> Option<(usize, usize)> {
        let p = self.field_offset(field_idx)?;
        let rel = u32::from_le_bytes(self.buf.get(p..p.checked_add(4)?)?.try_into().ok()?) as usize;
        let vp = p.checked_add(rel)?;
        let start = vp.checked_add(4)?;
        let count = u32::from_le_bytes(self.buf.get(vp..start)?.try_into().ok()?) as usize;
        if start.checked_add(count.checked_mul(elem_size)?)? > self.buf.len() {
            return None;
        }
        Some((start, count))
    }
}

fn classify_arrow_field(name: &str) -> Option<ArrowColKind> {
    match name.trim().to_ascii_lowercase().as_str() {
        "ra_rad" => Some(ArrowColKind::RaRad),
        "ra_deg" | "ra" | "_raj2000" | "raj2000" => Some(ArrowColKind::RaDeg),
        "dec_rad" | "de_rad" => Some(ArrowColKind::DecRad),
        "dec_deg" | "dec" | "de" | "_dej2000" | "dej2000" => Some(ArrowColKind::DecDeg),
        "z" | "redshift" | "zspec" | "z_spec" | "specz" | "zbest" => Some(ArrowColKind::Redshift),
        "mag" | "magnitude" | "vmag" | "rmag" | "phot_g_mean_mag" => Some(ArrowColKind::Magnitude),
        _ => None,
    }
}

fn parse_arrow_schema(header: FlatTable<'_>) -> Option<Vec<ArrowFieldMeta>> {
    // Message table: field 1 = header_type (1=Schema, 3=RecordBatch), field 2 = header table.
    let schema = header.read_table(2)?;
    let field_offsets = schema.read_vec_offsets(1)?;
    let mut cols = Vec::with_capacity(field_offsets.len());
    for off in field_offsets {
        let field_tbl = FlatTable::from_offset(schema.buf, off)?;
        let name = field_tbl.read_str(0).unwrap_or("");
        let type_id = field_tbl.read_u8(2, 0);
        // Arrow FlatBuffer Type union: 3 = FloatingPoint { precision: i16 (0=Half,1=Single,2=Double) }.
        let is_f32 = if type_id == 3 {
            field_tbl
                .read_table(3)
                .is_some_and(|fp| fp.read_u8(0, 2) == 1)
        } else {
            false
        };
        cols.push(ArrowFieldMeta {
            kind: (type_id == 3).then(|| classify_arrow_field(name)).flatten(),
            is_f32,
            buf_count: arrow_type_buffer_count(type_id)?,
        });
    }
    Some(cols)
}

/// Parses an uncompressed Apache Arrow IPC File (`ARROW1`) or Stream (`0xFFFFFFFF` framed).
pub fn parse_arrow_ipc_bytes(bytes: &[u8]) -> Result<Catalog, CatalogError> {
    let mut cursor = if bytes.starts_with(ARROW_FILE_MAGIC) {
        if bytes.len() < 8 {
            return Err(CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()));
        }
        8usize
    } else {
        0usize
    };

    let mut schema: Option<Vec<ArrowFieldMeta>> = None;
    let mut objects = Vec::new();

    while bytes.len().saturating_sub(cursor) >= 8 {
        let marker = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
        let meta_len = if marker == ARROW_CONTINUATION {
            cursor += 4;
            if bytes.len().saturating_sub(cursor) < 4 {
                break;
            }
            let len = i32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap());
            cursor += 4;
            len
        } else {
            let len = marker as i32;
            cursor += 4;
            len
        };
        if meta_len <= 0 {
            break;
        }
        let meta_len_u = meta_len as usize;
        if meta_len_u < 4 {
            return Err(CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()));
        }
        let meta_end = cursor
            .checked_add(meta_len_u)
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
        let meta_slice = &bytes[cursor..meta_end];
        cursor = meta_end;

        let root_off = u32::from_le_bytes(meta_slice[0..4].try_into().unwrap()) as usize;
        let msg = FlatTable::from_offset(meta_slice, root_off)
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
        let header_type = msg.read_u8(1, 0);
        let raw_body_len = msg.read_i64(3, 0);
        if raw_body_len < 0 {
            return Err(CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()));
        }
        let body_len = usize::try_from(raw_body_len)
            .map_err(|_| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
        let body_end = cursor
            .checked_add(body_len)
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
        let body = &bytes[cursor..body_end];
        cursor = body_end;

        if header_type == 1 {
            schema = Some(
                parse_arrow_schema(msg)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?,
            );
        } else if header_type == 3
            && let Some(cols) = schema.as_ref()
            && let Some(rb) = msg.read_table(2)
        {
            let raw_row_count = rb.read_i64(0, 0);
            if raw_row_count < 0 {
                return Err(CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()));
            }
            let row_count = usize::try_from(raw_row_count)
                .map_err(|_| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
            let (nodes_start, nodes_count) = rb
                .read_struct_vec(1, 16)
                .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
            let (bufs_start, bufs_count) = rb
                .read_struct_vec(2, 16)
                .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
            let _ = nodes_start;
            let _ = nodes_count;

            let mut ra_col = None;
            let mut dec_col = None;
            let mut z_col = None;
            let mut mag_col = None;

            let mut next_buf_idx = 0usize;
            for field in cols {
                let col_buf_start = next_buf_idx;
                next_buf_idx = next_buf_idx
                    .checked_add(field.buf_count)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let Some(kind) = field.kind else { continue };
                // Fixed-width primitive columns always store [validity, data] at +1.
                let data_buf_idx = col_buf_start
                    .checked_add(1)
                    .filter(|&idx| field.buf_count >= 2 && idx < bufs_count)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let bp = data_buf_idx
                    .checked_mul(16)
                    .and_then(|o| bufs_start.checked_add(o))
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let bp_end = bp
                    .checked_add(16)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let buf_entry = rb
                    .buf
                    .get(bp..bp_end)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let raw_off = i64::from_le_bytes(buf_entry[0..8].try_into().unwrap());
                let raw_len = i64::from_le_bytes(buf_entry[8..16].try_into().unwrap());
                if raw_off < 0 || raw_len < 0 {
                    return Err(CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()));
                }
                let off = usize::try_from(raw_off)
                    .map_err(|_| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let len = usize::try_from(raw_len)
                    .map_err(|_| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let spec = (off, len, field.is_f32, kind);
                match kind {
                    ArrowColKind::RaDeg | ArrowColKind::RaRad => ra_col = Some(spec),
                    ArrowColKind::DecDeg | ArrowColKind::DecRad => dec_col = Some(spec),
                    ArrowColKind::Redshift => z_col = Some(spec),
                    ArrowColKind::Magnitude => mag_col = Some(spec),
                }
            }

            let (Some(rc), Some(dc), Some(zc)) = (ra_col, dec_col, z_col) else {
                return Err(CatalogError::MissingColumn("RA/Dec/z".to_string()));
            };

            // Reject forged row_count before reserving memory.
            for spec in [rc, dc, zc] {
                let width = if spec.2 { 4usize } else { 8usize };
                let needed = row_count
                    .checked_mul(width)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let end = spec
                    .0
                    .checked_add(needed)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                if needed > spec.1 || end > body.len() {
                    return Err(CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()));
                }
            }

            let read_arrow_f64 =
                |spec: (usize, usize, bool, ArrowColKind), idx: usize| -> Option<f64> {
                    let (off, len, is_f32, _) = spec;
                    let width = if is_f32 { 4usize } else { 8usize };
                    let pos = idx.checked_mul(width)?;
                    let pos_end = pos.checked_add(width)?;
                    if pos_end > len {
                        return None;
                    }
                    let start = off.checked_add(pos)?;
                    let end = start.checked_add(width)?;
                    let slice = body.get(start..end)?;
                    Some(if is_f32 {
                        f32::from_le_bytes(slice.try_into().ok()?) as f64
                    } else {
                        f64::from_le_bytes(slice.try_into().ok()?)
                    })
                };

            objects.reserve(row_count);
            for r in 0..row_count {
                let ra_raw = read_arrow_f64(rc, r)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let dec_raw = read_arrow_f64(dc, r)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                let z = read_arrow_f64(zc, r)
                    .ok_or_else(|| CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()))?;
                if !ra_raw.is_finite() || !dec_raw.is_finite() || !z.is_finite() {
                    return Err(CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()));
                }
                let ra_rad = normalize_ra_rad(if rc.3 == ArrowColKind::RaDeg {
                    ra_raw.to_radians()
                } else {
                    ra_raw
                });
                let dec_rad = if dc.3 == ArrowColKind::DecDeg {
                    dec_raw.to_radians()
                } else {
                    dec_raw
                };
                let magnitude = mag_col
                    .and_then(|mc| read_arrow_f64(mc, r))
                    .filter(|v| v.is_finite());
                objects.push(CatalogObject {
                    id: None,
                    ra_rad,
                    dec_rad,
                    redshift: z,
                    magnitude,
                    parallax_mas: None,
                    color_index: None,
                });
            }
        }
    }

    if schema.is_none() {
        return Err(CatalogError::InvalidFormat(FORMAT_NAME_ARROW.to_string()));
    }
    Ok(Catalog {
        name: FORMAT_NAME_ARROW.to_string(),
        objects,
    })
}

/// Minimal FlatBuffers builder supporting aligned tables/vectors for zero-dependency Arrow IPC export.
struct FbBuilder {
    buf: Vec<u8>,
}

impl FbBuilder {
    fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn align8(&mut self) {
        while !self.buf.len().is_multiple_of(8) {
            self.buf.push(0);
        }
    }

    fn push_u32_vec_bytes(&mut self, bytes: &[u8]) -> usize {
        let len_pos = self.buf.len();
        self.buf
            .extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        self.buf.extend_from_slice(bytes);
        self.buf.push(0);
        while !self.buf.len().is_multiple_of(4) {
            self.buf.push(0);
        }
        len_pos
    }

    fn push_vtable(&mut self, vtable: &[u16]) -> usize {
        let pos = self.buf.len();
        for &w in vtable {
            self.buf.extend_from_slice(&w.to_le_bytes());
        }
        while !self.buf.len().is_multiple_of(4) {
            self.buf.push(0);
        }
        pos
    }

    fn patch_u32_rel(&mut self, slot_pos: usize, target_pos: usize) {
        let rel = (target_pos - slot_pos) as u32;
        self.buf[slot_pos..slot_pos + 4].copy_from_slice(&rel.to_le_bytes());
    }
}

/// Serializes catalog objects into a standards-compliant Apache Arrow IPC File (`ARROW1`)
/// with Float64 `(ra_deg, dec_deg, z, mag)` columns readable by PyArrow and Arrow JS.
pub fn export_objects_arrow_ipc(objects: &[&CatalogObject]) -> Vec<u8> {
    let n = objects.len();
    let has_mag = objects.iter().any(|o| o.magnitude.is_some());
    let col_count = if has_mag { 4 } else { 3 };
    let col_names = if has_mag {
        &["ra_deg", "dec_deg", "z", "mag"][..]
    } else {
        &["ra_deg", "dec_deg", "z"][..]
    };

    // Build Schema IPC Message FlatBuffer with forward UOffsetT references (`target > slot`).
    let mut sb = FbBuilder::new();
    sb.buf.extend_from_slice(&[0; 4]); // root offset
    let msg_vt = sb.push_vtable(&[12, 20, 0, 4, 8, 12]);
    let schema_vt = sb.push_vtable(&[8, 8, 0, 4]);
    let field_vt = sb.push_vtable(&[12, 16, 4, 0, 8, 12]);
    let fp_vt = sb.push_vtable(&[6, 8, 4]);

    let msg_pos = sb.buf.len();
    sb.buf[0..4].copy_from_slice(&(msg_pos as u32).to_le_bytes());
    sb.buf
        .extend_from_slice(&((msg_pos as i32) - (msg_vt as i32)).to_le_bytes());
    sb.buf.push(1); // MessageHeader::Schema at offset 4
    sb.buf.extend_from_slice(&[0u8; 3]);
    let msg_header_slot = sb.buf.len(); // offset 8
    sb.buf.extend_from_slice(&[0u8; 4]);
    sb.buf.extend_from_slice(&0i64.to_le_bytes()); // bodyLength = 0 at offset 12

    let schema_pos = sb.buf.len();
    sb.patch_u32_rel(msg_header_slot, schema_pos);
    sb.buf
        .extend_from_slice(&((schema_pos as i32) - (schema_vt as i32)).to_le_bytes());
    let schema_fields_slot = sb.buf.len(); // offset 4
    sb.buf.extend_from_slice(&[0u8; 4]);

    let fields_vec_pos = sb.buf.len();
    sb.patch_u32_rel(schema_fields_slot, fields_vec_pos);
    sb.buf.extend_from_slice(&(col_count as u32).to_le_bytes());
    let fields_elem_base = sb.buf.len();
    sb.buf.resize(fields_elem_base + col_count * 4, 0);

    let fp_pos = sb.buf.len();
    sb.buf
        .extend_from_slice(&((fp_pos as i32) - (fp_vt as i32)).to_le_bytes());
    sb.buf.extend_from_slice(&2u16.to_le_bytes()); // Precision::Double = 2
    sb.buf.extend_from_slice(&[0u8; 2]);

    for (idx, &name) in col_names.iter().enumerate() {
        let fpos = sb.buf.len();
        sb.patch_u32_rel(fields_elem_base + idx * 4, fpos);
        sb.buf
            .extend_from_slice(&((fpos as i32) - (field_vt as i32)).to_le_bytes());
        let name_slot = sb.buf.len();
        sb.buf.extend_from_slice(&[0u8; 4]);
        sb.buf.push(3); // Type::FloatingPoint
        sb.buf.extend_from_slice(&[0u8; 3]);
        let type_slot = sb.buf.len();
        sb.buf.extend_from_slice(&[0u8; 4]);

        // Both name_slot and fp_pos can resolve forward, or put fp_pos after or per-field.
        let type_pos = sb.buf.len();
        sb.patch_u32_rel(type_slot, type_pos);
        sb.buf
            .extend_from_slice(&((type_pos as i32) - (fp_vt as i32)).to_le_bytes());
        sb.buf.extend_from_slice(&2u16.to_le_bytes());
        sb.buf.extend_from_slice(&[0u8; 2]);

        let name_pos = sb.push_u32_vec_bytes(name.as_bytes());
        sb.patch_u32_rel(name_slot, name_pos);
    }
    sb.align8();
    let schema_msg = sb.buf;

    // Build RecordBatch IPC Message FlatBuffer with forward UOffsetT references.
    let col_bytes = n * 8;
    let body_len = col_count * col_bytes;
    let mut rb = FbBuilder::new();
    rb.buf.extend_from_slice(&[0; 4]); // root offset
    let rb_msg_vt = rb.push_vtable(&[12, 20, 0, 4, 8, 12]);
    let rb_vt = rb.push_vtable(&[10, 20, 4, 12, 16]);

    let rb_msg_pos = rb.buf.len();
    rb.buf[0..4].copy_from_slice(&(rb_msg_pos as u32).to_le_bytes());
    rb.buf
        .extend_from_slice(&((rb_msg_pos as i32) - (rb_msg_vt as i32)).to_le_bytes());
    rb.buf.push(3); // MessageHeader::RecordBatch at offset 4
    rb.buf.extend_from_slice(&[0u8; 3]);
    let rb_header_slot = rb.buf.len();
    rb.buf.extend_from_slice(&[0u8; 4]);
    rb.buf.extend_from_slice(&(body_len as i64).to_le_bytes());

    let rb_pos = rb.buf.len();
    rb.patch_u32_rel(rb_header_slot, rb_pos);
    rb.buf
        .extend_from_slice(&((rb_pos as i32) - (rb_vt as i32)).to_le_bytes());
    rb.buf.extend_from_slice(&(n as i64).to_le_bytes());
    let nodes_slot = rb.buf.len();
    rb.buf.extend_from_slice(&[0u8; 4]);
    let bufs_slot = rb.buf.len();
    rb.buf.extend_from_slice(&[0u8; 4]);

    let nodes_vec_pos = rb.buf.len();
    rb.patch_u32_rel(nodes_slot, nodes_vec_pos);
    rb.buf.extend_from_slice(&(col_count as u32).to_le_bytes());
    for _ in 0..col_count {
        rb.buf.extend_from_slice(&(n as i64).to_le_bytes());
        rb.buf.extend_from_slice(&0i64.to_le_bytes());
    }
    let bufs_vec_pos = rb.buf.len();
    rb.patch_u32_rel(bufs_slot, bufs_vec_pos);
    rb.buf
        .extend_from_slice(&((col_count * 2) as u32).to_le_bytes());
    for c in 0..col_count {
        rb.buf.extend_from_slice(&0i64.to_le_bytes());
        rb.buf.extend_from_slice(&0i64.to_le_bytes());
        rb.buf
            .extend_from_slice(&((c * col_bytes) as i64).to_le_bytes());
        rb.buf.extend_from_slice(&(col_bytes as i64).to_le_bytes());
    }
    rb.align8();
    let rb_msg = rb.buf;

    // Assemble complete Arrow IPC Stream wrapped inside ARROW1 File magic.
    let total_size = 8 + 8 + schema_msg.len() + 8 + rb_msg.len() + body_len + 8;
    let mut out = Vec::with_capacity(total_size);
    out.extend_from_slice(ARROW_FILE_MAGIC);
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&ARROW_CONTINUATION.to_le_bytes());
    out.extend_from_slice(&(schema_msg.len() as i32).to_le_bytes());
    out.extend_from_slice(&schema_msg);

    out.extend_from_slice(&ARROW_CONTINUATION.to_le_bytes());
    out.extend_from_slice(&(rb_msg.len() as i32).to_le_bytes());
    out.extend_from_slice(&rb_msg);

    for obj in objects {
        out.extend_from_slice(&(obj.ra_rad.to_degrees().rem_euclid(360.0)).to_le_bytes());
    }
    for obj in objects {
        out.extend_from_slice(&obj.dec_rad.to_degrees().to_le_bytes());
    }
    for obj in objects {
        out.extend_from_slice(&obj.redshift.to_le_bytes());
    }
    if has_mag {
        for obj in objects {
            out.extend_from_slice(&obj.magnitude.unwrap_or(f64::NAN).to_le_bytes());
        }
    }
    out.extend_from_slice(&ARROW_CONTINUATION.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out
}
