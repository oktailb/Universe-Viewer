"""Python bindings for Universe Viewer V3 (`uv-core`).

Uses the native PyO3 extension (`universe_viewer._uv_core`) when installed, or
automatically falls back to `uv-ffi` (`uv_ffi.dll` / `libuv_ffi.so` / `libuv_ffi.dylib`)
via Python `ctypes` with zero external runtime dependencies.
"""

from __future__ import annotations

import ctypes
from dataclasses import dataclass
import json
import math
import os
from pathlib import Path
import sys
from typing import Iterable, List, Optional, Tuple

try:
    from . import _uv_core as _pyo3_ext  # type: ignore[attr-defined]
except ImportError:
    _pyo3_ext = None


@dataclass(frozen=True)
class Observables:
    """Cosmological observables evaluated at redshift ``z``."""

    z: float
    comoving_distance_mpc: Optional[float]
    luminosity_distance_mpc: Optional[float]
    angular_diameter_distance_mpc: Optional[float]
    lookback_time_gyr: Optional[float]
    comoving_volume_mpc3: Optional[float]
    e_z: Optional[float]


class _UvByteBufferC(ctypes.Structure):
    _fields_ = [
        ("data", ctypes.POINTER(ctypes.c_uint8)),
        ("len", ctypes.c_size_t),
        ("cap", ctypes.c_size_t),
    ]


class _UvU64BufferC(ctypes.Structure):
    _fields_ = [
        ("data", ctypes.POINTER(ctypes.c_uint64)),
        ("len", ctypes.c_size_t),
        ("cap", ctypes.c_size_t),
    ]


class _UvObservablesC(ctypes.Structure):
    _fields_ = [
        ("z", ctypes.c_double),
        ("comoving_distance_mpc", ctypes.c_double),
        ("luminosity_distance_mpc", ctypes.c_double),
        ("angular_diameter_distance_mpc", ctypes.c_double),
        ("lookback_time_gyr", ctypes.c_double),
        ("comoving_volume_mpc3", ctypes.c_double),
        ("e_z", ctypes.c_double),
    ]


_FFI_LIB: Optional[ctypes.CDLL] = None


def _shared_lib_filenames() -> Tuple[str, ...]:
    if sys.platform.startswith("win"):
        return ("uv_ffi.dll",)
    if sys.platform == "darwin":
        return ("libuv_ffi.dylib",)
    return ("libuv_ffi.so",)


def _find_ffi_library() -> Path:
    env_path = os.environ.get("UV_FFI_LIB")
    if env_path:
        p = Path(env_path)
        if p.exists():
            return p
    v3_root = Path(__file__).resolve().parents[2]
    names = _shared_lib_filenames()
    candidates = [
        v3_root / "target" / profile / name
        for profile in ("release", "debug")
        for name in names
    ]
    for cand in candidates:
        if cand.exists():
            return cand
    raise FileNotFoundError(
        "Unable to locate uv-ffi shared library; build with `cargo build --release -p uv-ffi` "
        "or set UV_FFI_LIB."
    )


def _load_ffi() -> ctypes.CDLL:
    global _FFI_LIB
    if _FFI_LIB is not None:
        return _FFI_LIB
    lib = ctypes.CDLL(str(_find_ffi_library()))

    lib.uv_ffi_version.argtypes = []
    lib.uv_ffi_version.restype = ctypes.c_char_p

    lib.uv_free_byte_buffer.argtypes = [_UvByteBufferC]
    lib.uv_free_byte_buffer.restype = None

    lib.uv_free_u64_buffer.argtypes = [_UvU64BufferC]
    lib.uv_free_u64_buffer.restype = None

    lib.uv_last_error_len.argtypes = []
    lib.uv_last_error_len.restype = ctypes.c_size_t

    lib.uv_last_error_copy.argtypes = [ctypes.c_char_p, ctypes.c_size_t]
    lib.uv_last_error_copy.restype = ctypes.c_size_t

    lib.uv_list_model_ids_json.argtypes = []
    lib.uv_list_model_ids_json.restype = _UvByteBufferC

    lib.uv_model_new.argtypes = [ctypes.c_char_p]
    lib.uv_model_new.restype = ctypes.c_void_p

    lib.uv_model_from_custom_json.argtypes = [ctypes.c_char_p]
    lib.uv_model_from_custom_json.restype = ctypes.c_void_p

    lib.uv_model_free.argtypes = [ctypes.c_void_p]
    lib.uv_model_free.restype = None

    lib.uv_model_set_parameter.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_double]
    lib.uv_model_set_parameter.restype = ctypes.c_int32

    lib.uv_model_get_parameter.argtypes = [
        ctypes.c_void_p,
        ctypes.c_char_p,
        ctypes.POINTER(ctypes.c_double),
    ]
    lib.uv_model_get_parameter.restype = ctypes.c_int32

    lib.uv_model_observables_at.argtypes = [
        ctypes.c_void_p,
        ctypes.c_double,
        ctypes.POINTER(_UvObservablesC),
    ]
    lib.uv_model_observables_at.restype = ctypes.c_int32

    lib.uv_model_comoving_distance_batch.argtypes = [
        ctypes.c_void_p,
        ctypes.POINTER(ctypes.c_double),
        ctypes.c_size_t,
        ctypes.POINTER(ctypes.c_double),
    ]
    lib.uv_model_comoving_distance_batch.restype = ctypes.c_int32

    lib.uv_healpix_ang2pix_ring.argtypes = [
        ctypes.c_uint8,
        ctypes.c_double,
        ctypes.c_double,
        ctypes.POINTER(ctypes.c_uint64),
    ]
    lib.uv_healpix_ang2pix_ring.restype = ctypes.c_int32

    lib.uv_healpix_pix2ang_ring.argtypes = [
        ctypes.c_uint8,
        ctypes.c_uint64,
        ctypes.POINTER(ctypes.c_double),
        ctypes.POINTER(ctypes.c_double),
    ]
    lib.uv_healpix_pix2ang_ring.restype = ctypes.c_int32

    lib.uv_healpix_query_disc.argtypes = [
        ctypes.c_uint8,
        ctypes.c_double,
        ctypes.c_double,
        ctypes.c_double,
    ]
    lib.uv_healpix_query_disc.restype = _UvU64BufferC

    lib.uv_parse_catalog_summary_json.argtypes = [
        ctypes.POINTER(ctypes.c_uint8),
        ctypes.c_size_t,
        ctypes.c_char_p,
    ]
    lib.uv_parse_catalog_summary_json.restype = _UvByteBufferC

    lib.uv_convert_catalog_columnar.argtypes = [
        ctypes.POINTER(ctypes.c_uint8),
        ctypes.c_size_t,
        ctypes.c_char_p,
        ctypes.c_char_p,
        ctypes.c_uint8,
    ]
    lib.uv_convert_catalog_columnar.restype = _UvByteBufferC

    _FFI_LIB = lib
    return lib


def _last_error(lib: ctypes.CDLL) -> str:
    n = int(lib.uv_last_error_len())
    if n == 0:
        return "error.ffi.unknown"
    buf = ctypes.create_string_buffer(n + 1)
    lib.uv_last_error_copy(buf, n + 1)
    return buf.value.decode("utf-8", errors="replace")


def _opt_float(val: float) -> Optional[float]:
    return None if math.isnan(val) else float(val)


def _read_and_free_bytes(lib: ctypes.CDLL, buf: _UvByteBufferC) -> bytes:
    try:
        if not buf.data or buf.len == 0:
            err_n = int(lib.uv_last_error_len())
            if err_n > 0:
                raise ValueError(_last_error(lib))
            return b""
        return ctypes.string_at(buf.data, buf.len)
    finally:
        lib.uv_free_byte_buffer(buf)


def version() -> str:
    """Returns the native library version string."""
    if _pyo3_ext is not None:
        return str(_pyo3_ext.crate_version())
    lib = _load_ffi()
    return lib.uv_ffi_version().decode("utf-8")


def list_models() -> List[str]:
    """Lists all built-in cosmological model identifiers."""
    if _pyo3_ext is not None:
        return list(_pyo3_ext.list_models())
    lib = _load_ffi()
    raw = _read_and_free_bytes(lib, lib.uv_list_model_ids_json())
    return list(json.loads(raw.decode("utf-8")))


class Cosmology:
    """High-level wrapper around a Universe Viewer ``CosmologyModel``."""

    def __init__(self, model_id: str = "flrw_lcdm", *, _custom_json: Optional[str] = None) -> None:
        self._model_id = model_id
        self._py_obj = None
        self._lib: Optional[ctypes.CDLL] = None
        self._handle: Optional[int] = None

        if _pyo3_ext is not None:
            self._py_obj = (
                _pyo3_ext.CosmologyModel.from_custom_json(_custom_json)
                if _custom_json is not None
                else _pyo3_ext.CosmologyModel(model_id)
            )
            return

        lib = _load_ffi()
        self._lib = lib
        if _custom_json is not None:
            handle = lib.uv_model_from_custom_json(_custom_json.encode("utf-8"))
        else:
            handle = lib.uv_model_new(model_id.encode("utf-8"))
        if not handle:
            raise ValueError(_last_error(lib))
        self._handle = int(handle)

    @classmethod
    def from_custom_json(cls, json_str: str) -> "Cosmology":
        """Instantiates a Sandbox custom-equation model from a JSON configuration."""
        return cls("sandbox_custom", _custom_json=json_str)

    def close(self) -> None:
        if self._lib is not None and self._handle:
            self._lib.uv_model_free(ctypes.c_void_p(self._handle))
            self._handle = None

    def __del__(self) -> None:
        self.close()

    def set_parameter(self, param_id: str, value: float) -> "Cosmology":
        if self._py_obj is not None:
            self._py_obj.set_parameter(param_id, float(value))
            return self
        assert self._lib is not None and self._handle is not None
        rc = self._lib.uv_model_set_parameter(
            ctypes.c_void_p(self._handle), param_id.encode("utf-8"), float(value)
        )
        if rc != 0:
            raise ValueError(_last_error(self._lib))
        return self

    def get_parameter(self, param_id: str) -> float:
        if self._py_obj is not None:
            return float(self._py_obj.get_parameter(param_id))
        assert self._lib is not None and self._handle is not None
        out = ctypes.c_double()
        rc = self._lib.uv_model_get_parameter(
            ctypes.c_void_p(self._handle), param_id.encode("utf-8"), ctypes.byref(out)
        )
        if rc != 0:
            raise ValueError(_last_error(self._lib))
        return float(out.value)

    def observables_at(self, z: float) -> Observables:
        if self._py_obj is not None:
            o = self._py_obj.observables_at(float(z))
            return Observables(
                z=o.z,
                comoving_distance_mpc=o.comoving_distance_mpc,
                luminosity_distance_mpc=o.luminosity_distance_mpc,
                angular_diameter_distance_mpc=o.angular_diameter_distance_mpc,
                lookback_time_gyr=o.lookback_time_gyr,
                comoving_volume_mpc3=o.comoving_volume_mpc3,
                e_z=o.e_z,
            )
        assert self._lib is not None and self._handle is not None
        c_obs = _UvObservablesC()
        rc = self._lib.uv_model_observables_at(
            ctypes.c_void_p(self._handle), float(z), ctypes.byref(c_obs)
        )
        if rc != 0:
            raise ValueError(_last_error(self._lib))
        return Observables(
            z=float(c_obs.z),
            comoving_distance_mpc=_opt_float(c_obs.comoving_distance_mpc),
            luminosity_distance_mpc=_opt_float(c_obs.luminosity_distance_mpc),
            angular_diameter_distance_mpc=_opt_float(c_obs.angular_diameter_distance_mpc),
            lookback_time_gyr=_opt_float(c_obs.lookback_time_gyr),
            comoving_volume_mpc3=_opt_float(c_obs.comoving_volume_mpc3),
            e_z=_opt_float(c_obs.e_z),
        )

    def comoving_distance(self, z_values: Iterable[float]) -> List[float]:
        """Vectorized batch evaluation of radial comoving distance $D_C(z)$ in Mpc."""
        zs = [float(v) for v in z_values]
        if self._py_obj is not None:
            return list(self._py_obj.comoving_distance_batch(zs))
        if not zs:
            return []
        assert self._lib is not None and self._handle is not None
        n = len(zs)
        z_arr = (ctypes.c_double * n)(*zs)
        out_arr = (ctypes.c_double * n)()
        rc = self._lib.uv_model_comoving_distance_batch(
            ctypes.c_void_p(self._handle), z_arr, n, out_arr
        )
        if rc != 0:
            raise ValueError(_last_error(self._lib))
        return [float(out_arr[i]) for i in range(n)]


def ang2pix_ring(order: int, ra_rad: float, dec_rad: float) -> int:
    """Maps `(ra_rad, dec_rad)` to HEALPix RING pixel index at `order`."""
    if _pyo3_ext is not None:
        return int(_pyo3_ext.healpix_ang2pix_ring(order, ra_rad, dec_rad))
    lib = _load_ffi()
    out = ctypes.c_uint64()
    rc = lib.uv_healpix_ang2pix_ring(int(order), float(ra_rad), float(dec_rad), ctypes.byref(out))
    if rc != 0:
        raise ValueError(_last_error(lib))
    return int(out.value)


def pix2ang_ring(order: int, pix: int) -> Tuple[float, float]:
    """Maps HEALPix RING pixel `pix` at `order` to `(ra_rad, dec_rad)`."""
    if _pyo3_ext is not None:
        ra, dec = _pyo3_ext.healpix_pix2ang_ring(order, pix)
        return (float(ra), float(dec))
    lib = _load_ffi()
    ra = ctypes.c_double()
    dec = ctypes.c_double()
    rc = lib.uv_healpix_pix2ang_ring(int(order), int(pix), ctypes.byref(ra), ctypes.byref(dec))
    if rc != 0:
        raise ValueError(_last_error(lib))
    return (float(ra.value), float(dec.value))


def query_disc(order: int, ra_rad: float, dec_rad: float, radius_rad: float) -> List[int]:
    """Returns HEALPix RING pixel indices overlapping `(ra_rad, dec_rad, radius_rad)`."""
    if _pyo3_ext is not None:
        return [int(p) for p in _pyo3_ext.healpix_query_disc(order, ra_rad, dec_rad, radius_rad)]
    lib = _load_ffi()
    buf = lib.uv_healpix_query_disc(int(order), float(ra_rad), float(dec_rad), float(radius_rad))
    try:
        if not buf.data or buf.len == 0:
            err_n = int(lib.uv_last_error_len())
            if err_n > 0:
                raise ValueError(_last_error(lib))
            return []
        return [int(buf.data[i]) for i in range(buf.len)]
    finally:
        lib.uv_free_u64_buffer(buf)


def _bytes_ptr(data: bytes) -> Tuple[ctypes.Array[ctypes.c_uint8], ctypes.POINTER(ctypes.c_uint8)]:
    arr = (ctypes.c_uint8 * max(1, len(data))).from_buffer_copy(data or b"\x00")
    return arr, ctypes.cast(arr, ctypes.POINTER(ctypes.c_uint8))


def parse_catalog_summary(data: bytes, fmt: str = "auto") -> dict:
    """Parses any supported catalog payload and returns `{name, count, z_min, z_max, has_magnitude}`."""
    if _pyo3_ext is not None:
        return dict(json.loads(_pyo3_ext.parse_catalog_summary_json(data, fmt)))
    lib = _load_ffi()
    _arr, ptr = _bytes_ptr(data)
    raw = _read_and_free_bytes(
        lib, lib.uv_parse_catalog_summary_json(ptr, len(data), fmt.encode("utf-8"))
    )
    return dict(json.loads(raw.decode("utf-8")))


def convert_catalog_columnar(
    data: bytes,
    in_format: str = "auto",
    out_format: str = "uvcol",
    compact_f32: bool = False,
) -> bytes:
    """Converts a catalog buffer to `UVC1` (`uvcol`) or Apache Arrow IPC (`arrow`)."""
    if _pyo3_ext is not None:
        return bytes(_pyo3_ext.convert_catalog_columnar(data, in_format, out_format, compact_f32))
    lib = _load_ffi()
    _arr, ptr = _bytes_ptr(data)
    return _read_and_free_bytes(
        lib,
        lib.uv_convert_catalog_columnar(
            ptr,
            len(data),
            in_format.encode("utf-8"),
            out_format.encode("utf-8"),
            1 if compact_f32 else 0,
        ),
    )


__all__ = [
    "Cosmology",
    "Observables",
    "ang2pix_ring",
    "convert_catalog_columnar",
    "list_models",
    "parse_catalog_summary",
    "pix2ang_ring",
    "query_disc",
    "version",
]
