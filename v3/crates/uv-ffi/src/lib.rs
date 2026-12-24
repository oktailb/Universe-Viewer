//! `uv-ffi` — Native C-ABI shared library bridge exposing [`uv_core`] without Python dev headers.
//!
//! Used both directly via Python `ctypes` fallback in `v3/python/universe_viewer` and by any
//! native host (`C`, `C++`, `Julia`, `R`). Error messages store stable `uv-core` English i18n keys
//! in thread-local storage retrievable with [`uv_last_error_len`] and [`uv_last_error_copy`].

use std::cell::RefCell;
use std::ffi::{CStr, c_char};
use std::slice;

use serde::Serialize;
use uv_core::catalog::{Catalog, CatalogFormat, CatalogObject, parse_catalog, parse_fits_bytes};
use uv_core::columnar::{
    export_objects_arrow_ipc, export_objects_uvcol, is_columnar_magic, parse_columnar_bytes,
};
use uv_core::config::CustomModelConfig;
use uv_core::model::{CosmologyModel, ModelError, ModelRegistry};
use uv_core::models::custom::CustomEquationModel;
use uv_core::tiles::{MAX_SUPPORTED_HEALPIX_ORDER, ang2pix_ring, pix2ang_ring, query_disc_ring};

const FFI_OK: i32 = 0;
const FFI_ERR: i32 = -1;
const VERSION_CSTR: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();
const FITS_HEADER_MAGIC: &[u8; 9] = b"SIMPLE  =";

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn clear_last_error() {
    LAST_ERROR.with(|cell| cell.borrow_mut().clear());
}

fn set_last_error(msg: impl Into<String>) -> i32 {
    let text = msg.into();
    LAST_ERROR.with(|cell| *cell.borrow_mut() = text);
    FFI_ERR
}

fn set_model_error(err: ModelError) -> i32 {
    set_last_error(err.i18n_key())
}

fn parse_c_str<'a>(ptr: *const c_char) -> Result<&'a str, i32> {
    if ptr.is_null() {
        return Err(set_last_error("error.ffi.null_pointer"));
    }
    // SAFETY: Caller guarantees a valid NUL-terminated UTF-8 C string for non-null pointers.
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| set_last_error("error.ffi.invalid_utf8"))
}

/// Heap-owned byte buffer returned across the C ABI (must be freed with [`uv_free_byte_buffer`]).
#[repr(C)]
pub struct UvByteBuffer {
    pub data: *mut u8,
    pub len: usize,
    pub cap: usize,
}

impl UvByteBuffer {
    fn empty() -> Self {
        Self {
            data: std::ptr::null_mut(),
            len: 0,
            cap: 0,
        }
    }

    fn from_vec(mut vec: Vec<u8>) -> Self {
        let len = vec.len();
        let cap = vec.capacity();
        let data = vec.as_mut_ptr();
        std::mem::forget(vec);
        Self { data, len, cap }
    }
}

/// Heap-owned `u64` buffer returned across the C ABI (must be freed with [`uv_free_u64_buffer`]).
#[repr(C)]
pub struct UvU64Buffer {
    pub data: *mut u64,
    pub len: usize,
    pub cap: usize,
}

impl UvU64Buffer {
    fn empty() -> Self {
        Self {
            data: std::ptr::null_mut(),
            len: 0,
            cap: 0,
        }
    }

    fn from_vec(mut vec: Vec<u64>) -> Self {
        let len = vec.len();
        let cap = vec.capacity();
        let data = vec.as_mut_ptr();
        std::mem::forget(vec);
        Self { data, len, cap }
    }
}

/// POD C-ABI representation of [`uv_core::model::Observables`] plus $E(z) = H(z)/H_0$.
///
/// Missing optional observables (e.g. lookback time on non-expanding models) are encoded as `f64::NAN`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct UvObservablesC {
    pub z: f64,
    pub comoving_distance_mpc: f64,
    pub luminosity_distance_mpc: f64,
    pub angular_diameter_distance_mpc: f64,
    pub lookback_time_gyr: f64,
    pub comoving_volume_mpc3: f64,
    pub e_z: f64,
}

/// Opaque handle owning a populated [`ModelRegistry`] and the selected active model identifier.
pub struct UvModelHandle {
    registry: ModelRegistry,
    active_id: String,
}

impl UvModelHandle {
    fn active(&self) -> Option<&dyn CosmologyModel> {
        self.registry.get(&self.active_id)
    }

    fn active_mut(&mut self) -> Option<&mut (dyn CosmologyModel + 'static)> {
        self.registry.get_mut(&self.active_id)
    }
}

#[derive(Serialize)]
struct CatalogSummaryDto {
    name: String,
    count: usize,
    z_min: Option<f64>,
    z_max: Option<f64>,
    has_magnitude: bool,
}

fn parse_catalog_with_format(bytes: &[u8], format: &str) -> Result<Catalog, String> {
    let lower = format.trim().to_ascii_lowercase();
    if (lower == "auto" && is_columnar_magic(bytes))
        || lower == "uvcol"
        || lower == "arrow"
        || lower == "arrow_ipc"
    {
        return parse_columnar_bytes(bytes).map_err(|e| e.i18n_key().to_string());
    }
    if (lower == "auto" && bytes.starts_with(FITS_HEADER_MAGIC)) || lower == "fits" {
        return parse_fits_bytes(bytes).map_err(|e| e.i18n_key().to_string());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "error.ffi.invalid_utf8".to_string())?;
    let cat_fmt = match lower.as_str() {
        "csv" | "tsv" | "auto" => CatalogFormat::Csv,
        "ascii" | "ascii_legacy" => CatalogFormat::AsciiLegacy,
        "votable" | "votable_xml" | "xml" => CatalogFormat::VoTableXml,
        "json" => CatalogFormat::Json,
        "html" | "htm" => CatalogFormat::Html,
        _ => return Err("error.catalog.unknown_format".to_string()),
    };
    parse_catalog(text, cat_fmt).map_err(|e| e.i18n_key().to_string())
}

/// Returns a static pointer to the NUL-terminated crate version string.
#[unsafe(no_mangle)]
pub extern "C" fn uv_ffi_version() -> *const c_char {
    VERSION_CSTR.as_ptr().cast::<c_char>()
}

/// Frees a [`UvByteBuffer`] allocated by `uv-ffi`.
#[unsafe(no_mangle)]
pub extern "C" fn uv_free_byte_buffer(buf: UvByteBuffer) {
    if !buf.data.is_null() && buf.cap > 0 {
        // SAFETY: Buffer originated exclusively from `UvByteBuffer::from_vec`.
        unsafe { drop(Vec::from_raw_parts(buf.data, buf.len, buf.cap)) };
    }
}

/// Frees a [`UvU64Buffer`] allocated by `uv-ffi`.
#[unsafe(no_mangle)]
pub extern "C" fn uv_free_u64_buffer(buf: UvU64Buffer) {
    if !buf.data.is_null() && buf.cap > 0 {
        // SAFETY: Buffer originated exclusively from `UvU64Buffer::from_vec`.
        unsafe { drop(Vec::from_raw_parts(buf.data, buf.len, buf.cap)) };
    }
}

/// Returns the byte length (excluding NUL) of the last thread-local error key.
#[unsafe(no_mangle)]
pub extern "C" fn uv_last_error_len() -> usize {
    LAST_ERROR.with(|cell| cell.borrow().len())
}

/// Copies up to `cap` bytes (NUL-terminated when `cap > 0`) of the last error key into `buf`.
///
/// # Safety
/// `buf` must be null or point to at least `cap` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_last_error_copy(buf: *mut u8, cap: usize) -> usize {
    if buf.is_null() || cap == 0 {
        return 0;
    }
    LAST_ERROR.with(|cell| {
        let err = cell.borrow();
        let bytes = err.as_bytes();
        let copy_len = bytes.len().min(cap - 1);
        // SAFETY: Caller supplies a valid writable buffer of at least `cap` bytes.
        let dst = unsafe { slice::from_raw_parts_mut(buf, cap) };
        dst[..copy_len].copy_from_slice(&bytes[..copy_len]);
        dst[copy_len] = 0;
        copy_len
    })
}

/// Returns a UTF-8 JSON array of built-in cosmological model identifiers.
#[unsafe(no_mangle)]
pub extern "C" fn uv_list_model_ids_json() -> UvByteBuffer {
    clear_last_error();
    let reg = ModelRegistry::with_default_models();
    match serde_json::to_vec(&reg.list_ids()) {
        Ok(bytes) => UvByteBuffer::from_vec(bytes),
        Err(_) => {
            set_last_error("error.ffi.serialize");
            UvByteBuffer::empty()
        }
    }
}

/// Instantiates a registered cosmological model by identifier (e.g. `"flrw_lcdm"`).
///
/// # Safety
/// `model_id_ptr` must be a valid NUL-terminated UTF-8 C string or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_model_new(model_id_ptr: *const c_char) -> *mut UvModelHandle {
    clear_last_error();
    let Ok(model_id) = parse_c_str(model_id_ptr) else {
        return std::ptr::null_mut();
    };
    let registry = ModelRegistry::with_default_models();
    if registry.get(model_id).is_none() {
        set_last_error("error.wasm.unknown_model");
        return std::ptr::null_mut();
    }
    Box::into_raw(Box::new(UvModelHandle {
        registry,
        active_id: model_id.to_string(),
    }))
}

/// Instantiates a Sandbox [`CustomEquationModel`] from a JSON [`CustomModelConfig`] payload.
///
/// # Safety
/// `json_ptr` must be a valid NUL-terminated UTF-8 C string or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_model_from_custom_json(json_ptr: *const c_char) -> *mut UvModelHandle {
    clear_last_error();
    let Ok(json_str) = parse_c_str(json_ptr) else {
        return std::ptr::null_mut();
    };
    let cfg = match CustomModelConfig::from_json(json_str) {
        Ok(c) => c,
        Err(e) => {
            set_model_error(e);
            return std::ptr::null_mut();
        }
    };
    let model = match CustomEquationModel::from_config(cfg) {
        Ok(m) => m,
        Err(e) => {
            set_model_error(e);
            return std::ptr::null_mut();
        }
    };
    let active_id = model.id().to_string();
    let mut registry = ModelRegistry::new();
    registry.register(Box::new(model));
    Box::into_raw(Box::new(UvModelHandle {
        registry,
        active_id,
    }))
}

/// Releases a [`UvModelHandle`] created with [`uv_model_new`] or [`uv_model_from_custom_json`].
///
/// # Safety
/// `handle` must be null or an unfreed pointer returned by `uv_model_new` / `uv_model_from_custom_json`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_model_free(handle: *mut UvModelHandle) {
    if !handle.is_null() {
        // SAFETY: Pointer was allocated via `Box::into_raw` by `uv_model_*`.
        unsafe { drop(Box::from_raw(handle)) };
    }
}

/// Updates parameter `param_id` on `handle` (returns `0` on success, `-1` on error).
///
/// # Safety
/// `handle` must be a valid live pointer and `param_id_ptr` a valid NUL-terminated C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_model_set_parameter(
    handle: *mut UvModelHandle,
    param_id_ptr: *const c_char,
    value: f64,
) -> i32 {
    clear_last_error();
    if handle.is_null() {
        return set_last_error("error.ffi.null_pointer");
    }
    let Ok(param_id) = parse_c_str(param_id_ptr) else {
        return FFI_ERR;
    };
    // SAFETY: Non-null handle owned by caller and uniquely accessed per call.
    let h = unsafe { &mut *handle };
    let Some(model) = h.active_mut() else {
        return set_last_error("error.wasm.unknown_model");
    };
    match model.set_parameter(param_id, value) {
        Ok(()) => FFI_OK,
        Err(e) => set_model_error(e),
    }
}

/// Reads parameter `param_id` on `handle` into `out_value` (returns `0` on success, `-1` on error).
///
/// # Safety
/// `handle`, `param_id_ptr`, and `out_value` must point to valid memory (or null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_model_get_parameter(
    handle: *const UvModelHandle,
    param_id_ptr: *const c_char,
    out_value: *mut f64,
) -> i32 {
    clear_last_error();
    if handle.is_null() || out_value.is_null() {
        return set_last_error("error.ffi.null_pointer");
    }
    let Ok(param_id) = parse_c_str(param_id_ptr) else {
        return FFI_ERR;
    };
    // SAFETY: Non-null handle and output pointer provided by caller.
    let h = unsafe { &*handle };
    let Some(model) = h.active() else {
        return set_last_error("error.wasm.unknown_model");
    };
    match model.get_parameter(param_id) {
        Ok(v) => {
            // SAFETY: Caller guarantees valid writable `out_value`.
            unsafe { *out_value = v };
            FFI_OK
        }
        Err(e) => set_model_error(e),
    }
}

/// Evaluates all cosmological observables at redshift `z` into `out`.
///
/// # Safety
/// `handle` and `out` must be aligned, valid pointers (or null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_model_observables_at(
    handle: *const UvModelHandle,
    z: f64,
    out: *mut UvObservablesC,
) -> i32 {
    clear_last_error();
    if handle.is_null() || out.is_null() {
        return set_last_error("error.ffi.null_pointer");
    }
    // SAFETY: Valid non-null handle and output struct pointer supplied by caller.
    let h = unsafe { &*handle };
    let Some(model) = h.active() else {
        return set_last_error("error.wasm.unknown_model");
    };
    match model.observables_at(z) {
        Ok(obs) => {
            let e_z = model
                .dimensionless_hubble_at(z)
                .ok()
                .flatten()
                .unwrap_or(f64::NAN);
            let c_obs = UvObservablesC {
                z,
                comoving_distance_mpc: obs.comoving_distance_mpc.unwrap_or(f64::NAN),
                luminosity_distance_mpc: obs.luminosity_distance_mpc.unwrap_or(f64::NAN),
                angular_diameter_distance_mpc: obs
                    .angular_diameter_distance_mpc
                    .unwrap_or(f64::NAN),
                lookback_time_gyr: obs.lookback_time_gyr.unwrap_or(f64::NAN),
                comoving_volume_mpc3: obs.comoving_volume_mpc3.unwrap_or(f64::NAN),
                e_z,
            };
            // SAFETY: `out` is aligned and writable for one `UvObservablesC`.
            unsafe { *out = c_obs };
            FFI_OK
        }
        Err(e) => set_model_error(e),
    }
}

/// Vectorized evaluation of comoving distance $D_C(z)$ (in Mpc) for `len` input redshifts.
///
/// # Safety
/// `z_ptr` and `out_ptr` must be valid for `len` `f64` elements when `len > 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_model_comoving_distance_batch(
    handle: *const UvModelHandle,
    z_ptr: *const f64,
    len: usize,
    out_ptr: *mut f64,
) -> i32 {
    clear_last_error();
    if len == 0 {
        return FFI_OK;
    }
    if handle.is_null() || z_ptr.is_null() || out_ptr.is_null() {
        return set_last_error("error.ffi.null_pointer");
    }
    // SAFETY: Caller provides valid readable `z_ptr` and writable `out_ptr` of `len` f64 elements.
    let h = unsafe { &*handle };
    let z_slice = unsafe { slice::from_raw_parts(z_ptr, len) };
    let out_slice = unsafe { slice::from_raw_parts_mut(out_ptr, len) };
    let Some(model) = h.active() else {
        return set_last_error("error.wasm.unknown_model");
    };
    for (i, &z) in z_slice.iter().enumerate() {
        match model.comoving_distance_at(z) {
            Ok(Some(dc)) => out_slice[i] = dc,
            Ok(None) => out_slice[i] = f64::NAN,
            Err(e) => return set_model_error(e),
        }
    }
    FFI_OK
}

/// Maps equatorial coordinates $(\alpha, \delta)$ in radians to HEALPix RING pixel index.
///
/// # Safety
/// `out_pix` must be null or point to a writable `u64`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_healpix_ang2pix_ring(
    order: u8,
    ra_rad: f64,
    dec_rad: f64,
    out_pix: *mut u64,
) -> i32 {
    clear_last_error();
    if out_pix.is_null() {
        return set_last_error("error.ffi.null_pointer");
    }
    if order > MAX_SUPPORTED_HEALPIX_ORDER {
        return set_last_error("error.tiles.invalid_healpix_order");
    }
    let nside = 1u64 << order;
    match ang2pix_ring(nside, ra_rad, dec_rad) {
        Ok(pix) => {
            // SAFETY: Valid non-null pointer supplied by caller.
            unsafe { *out_pix = pix };
            FFI_OK
        }
        Err(key) => set_last_error(key),
    }
}

/// Maps a HEALPix RING pixel index back to its pixel center $(\alpha, \delta)$ in radians.
///
/// # Safety
/// `out_ra_rad` and `out_dec_rad` must be null or point to writable `f64` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_healpix_pix2ang_ring(
    order: u8,
    pix: u64,
    out_ra_rad: *mut f64,
    out_dec_rad: *mut f64,
) -> i32 {
    clear_last_error();
    if out_ra_rad.is_null() || out_dec_rad.is_null() {
        return set_last_error("error.ffi.null_pointer");
    }
    if order > MAX_SUPPORTED_HEALPIX_ORDER {
        return set_last_error("error.tiles.invalid_healpix_order");
    }
    let nside = 1u64 << order;
    match pix2ang_ring(nside, pix) {
        Ok((ra, dec)) => {
            // SAFETY: Valid writable output pointers supplied by caller.
            unsafe {
                *out_ra_rad = ra;
                *out_dec_rad = dec;
            }
            FFI_OK
        }
        Err(key) => set_last_error(key),
    }
}

/// Queries all HEALPix RING pixels overlapping a spherical cone `(ra_rad, dec_rad, radius_rad)`.
#[unsafe(no_mangle)]
pub extern "C" fn uv_healpix_query_disc(
    order: u8,
    ra_rad: f64,
    dec_rad: f64,
    radius_rad: f64,
) -> UvU64Buffer {
    clear_last_error();
    if order > MAX_SUPPORTED_HEALPIX_ORDER {
        set_last_error("error.tiles.invalid_healpix_order");
        return UvU64Buffer::empty();
    }
    let nside = 1u64 << order;
    match query_disc_ring(nside, ra_rad, dec_rad, radius_rad) {
        Ok(pixels) => UvU64Buffer::from_vec(pixels),
        Err(key) => {
            set_last_error(key);
            UvU64Buffer::empty()
        }
    }
}

/// Parses an input catalog buffer (`auto`, `csv`, `votable_xml`, `fits`, `uvcol`, `arrow`)
/// and returns a UTF-8 JSON summary (`{ name, count, z_min, z_max, has_magnitude }`).
///
/// # Safety
/// `data_ptr` must be null or readable for `len` bytes; `format_ptr` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_parse_catalog_summary_json(
    data_ptr: *const u8,
    len: usize,
    format_ptr: *const c_char,
) -> UvByteBuffer {
    clear_last_error();
    if data_ptr.is_null() {
        set_last_error("error.ffi.null_pointer");
        return UvByteBuffer::empty();
    }
    let Ok(fmt) = parse_c_str(format_ptr) else {
        return UvByteBuffer::empty();
    };
    // SAFETY: Non-null input buffer of `len` bytes supplied by caller.
    let bytes = unsafe { slice::from_raw_parts(data_ptr, len) };
    let catalog = match parse_catalog_with_format(bytes, fmt) {
        Ok(cat) => cat,
        Err(key) => {
            set_last_error(key);
            return UvByteBuffer::empty();
        }
    };
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    let mut has_magnitude = false;
    for obj in &catalog.objects {
        if obj.redshift < z_min {
            z_min = obj.redshift;
        }
        if obj.redshift > z_max {
            z_max = obj.redshift;
        }
        if obj.magnitude.is_some() {
            has_magnitude = true;
        }
    }
    let dto = CatalogSummaryDto {
        name: catalog.name,
        count: catalog.objects.len(),
        z_min: z_min.is_finite().then_some(z_min),
        z_max: z_max.is_finite().then_some(z_max),
        has_magnitude,
    };
    match serde_json::to_vec(&dto) {
        Ok(out) => UvByteBuffer::from_vec(out),
        Err(_) => {
            set_last_error("error.ffi.serialize");
            UvByteBuffer::empty()
        }
    }
}

/// Converts any parsed catalog buffer (`in_format`) to `UVC1` (`"uvcol"`) or Apache Arrow IPC (`"arrow"`).
///
/// # Safety
/// `data_ptr` must be null or readable for `len` bytes; format pointers must be valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn uv_convert_catalog_columnar(
    data_ptr: *const u8,
    len: usize,
    in_format_ptr: *const c_char,
    out_format_ptr: *const c_char,
    compact_f32: u8,
) -> UvByteBuffer {
    clear_last_error();
    if data_ptr.is_null() {
        set_last_error("error.ffi.null_pointer");
        return UvByteBuffer::empty();
    }
    let Ok(in_fmt) = parse_c_str(in_format_ptr) else {
        return UvByteBuffer::empty();
    };
    let Ok(out_fmt) = parse_c_str(out_format_ptr) else {
        return UvByteBuffer::empty();
    };
    // SAFETY: Non-null input buffer of `len` bytes supplied by caller.
    let bytes = unsafe { slice::from_raw_parts(data_ptr, len) };
    let catalog = match parse_catalog_with_format(bytes, in_fmt) {
        Ok(cat) => cat,
        Err(key) => {
            set_last_error(key);
            return UvByteBuffer::empty();
        }
    };
    let refs: Vec<&CatalogObject> = catalog.objects.iter().collect();
    match out_fmt.trim().to_ascii_lowercase().as_str() {
        "uvcol" | "uvc1" => UvByteBuffer::from_vec(export_objects_uvcol(&refs, compact_f32 != 0)),
        "arrow" | "arrow_ipc" => UvByteBuffer::from_vec(export_objects_arrow_ipc(&refs)),
        _ => {
            set_last_error("error.catalog.unknown_format");
            UvByteBuffer::empty()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn ffi_flrw_observables_and_batch_match_analytical_eds() {
        let model_id = CString::new("flrw_lcdm").unwrap();
        // SAFETY: Test owns local buffers and valid C strings.
        unsafe {
            let handle = uv_model_new(model_id.as_ptr());
            assert!(!handle.is_null());

            let om = CString::new("Om0").unwrap();
            let ode = CString::new("Ode0").unwrap();
            let or0 = CString::new("Or0").unwrap();
            let h0 = CString::new("H0").unwrap();
            assert_eq!(uv_model_set_parameter(handle, h0.as_ptr(), 70.0), FFI_OK);
            assert_eq!(uv_model_set_parameter(handle, or0.as_ptr(), 0.0), FFI_OK);
            assert_eq!(uv_model_set_parameter(handle, ode.as_ptr(), 0.0), FFI_OK);
            assert_eq!(uv_model_set_parameter(handle, om.as_ptr(), 1.0), FFI_OK);

            let mut obs = UvObservablesC {
                z: 0.0,
                comoving_distance_mpc: 0.0,
                luminosity_distance_mpc: 0.0,
                angular_diameter_distance_mpc: 0.0,
                lookback_time_gyr: 0.0,
                comoving_volume_mpc3: 0.0,
                e_z: 0.0,
            };
            assert_eq!(uv_model_observables_at(handle, 1.0, &mut obs), FFI_OK);
            let expected_dc = (2.0 * 299_792.458 / 70.0) * (1.0 - 1.0 / 2.0_f64.sqrt());
            assert!((obs.comoving_distance_mpc - expected_dc).abs() < 1e-3);

            let zs = [0.0, 0.5, 1.0];
            let mut dcs = [0.0; 3];
            assert_eq!(
                uv_model_comoving_distance_batch(handle, zs.as_ptr(), zs.len(), dcs.as_mut_ptr()),
                FFI_OK
            );
            assert!(dcs[0].abs() < 1e-12);
            assert!((dcs[2] - obs.comoving_distance_mpc).abs() < 1e-9);

            uv_model_free(handle);
        }
    }

    #[test]
    fn ffi_healpix_and_columnar_conversion_roundtrip() {
        // SAFETY: Test owns all local buffers and valid C strings.
        unsafe {
            let mut pix = 0u64;
            assert_eq!(uv_healpix_ang2pix_ring(2, 1.1, -0.35, &mut pix), FFI_OK);
            let mut ra = 0.0;
            let mut dec = 0.0;
            assert_eq!(uv_healpix_pix2ang_ring(2, pix, &mut ra, &mut dec), FFI_OK);
            let mut pix2 = 0u64;
            assert_eq!(uv_healpix_ang2pix_ring(2, ra, dec, &mut pix2), FFI_OK);
            assert_eq!(pix, pix2);

            let disc = uv_healpix_query_disc(2, 0.0, 0.0, 0.35);
            assert!(disc.len >= 4);
            uv_free_u64_buffer(disc);

            let csv = b"id,ra_deg,dec_deg,z,mag\nG1,12.5,-4.0,0.25,18.4\nG2,130.0,22.0,1.2,20.1\n";
            let in_fmt = CString::new("csv").unwrap();
            let out_uvc = CString::new("uvcol").unwrap();
            let auto_fmt = CString::new("auto").unwrap();

            let uvc_buf = uv_convert_catalog_columnar(
                csv.as_ptr(),
                csv.len(),
                in_fmt.as_ptr(),
                out_uvc.as_ptr(),
                0,
            );
            assert!(uvc_buf.len > 32);
            let uvc_slice = slice::from_raw_parts(uvc_buf.data, uvc_buf.len);
            let summary_buf = uv_parse_catalog_summary_json(
                uvc_slice.as_ptr(),
                uvc_slice.len(),
                auto_fmt.as_ptr(),
            );
            assert!(summary_buf.len > 0);
            let summary_json =
                std::str::from_utf8(slice::from_raw_parts(summary_buf.data, summary_buf.len))
                    .unwrap();
            assert!(summary_json.contains("\"count\":2"));

            uv_free_byte_buffer(summary_buf);
            uv_free_byte_buffer(uvc_buf);
        }
    }
}
