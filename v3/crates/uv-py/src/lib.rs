//! Native `PyO3` module (`universe_viewer._uv_core`) exposing [`uv_core`] to Python.

use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use uv_core::catalog::{Catalog, CatalogFormat, CatalogObject, parse_catalog, parse_fits_bytes};
use uv_core::columnar::{
    export_objects_arrow_ipc, export_objects_uvcol, is_columnar_magic, parse_columnar_bytes,
};
use uv_core::config::CustomModelConfig;
use uv_core::model::{CosmologyModel, ModelError, ModelRegistry};
use uv_core::models::custom::CustomEquationModel;
use uv_core::tiles::{MAX_SUPPORTED_HEALPIX_ORDER, ang2pix_ring, pix2ang_ring, query_disc_ring};

fn model_err_to_py(err: ModelError) -> PyErr {
    PyValueError::new_err(err.i18n_key().to_string())
}

#[pyclass(name = "Observables", frozen)]
#[derive(Clone)]
struct PyObservables {
    #[pyo3(get)]
    z: f64,
    #[pyo3(get)]
    comoving_distance_mpc: Option<f64>,
    #[pyo3(get)]
    luminosity_distance_mpc: Option<f64>,
    #[pyo3(get)]
    angular_diameter_distance_mpc: Option<f64>,
    #[pyo3(get)]
    lookback_time_gyr: Option<f64>,
    #[pyo3(get)]
    comoving_volume_mpc3: Option<f64>,
    #[pyo3(get)]
    e_z: Option<f64>,
}

#[pyclass(name = "CosmologyModel", unsendable)]
struct PyCosmologyModel {
    registry: ModelRegistry,
    active_id: String,
}

#[pymethods]
impl PyCosmologyModel {
    #[new]
    #[pyo3(signature = (model_id="flrw_lcdm"))]
    fn new(model_id: &str) -> PyResult<Self> {
        let registry = ModelRegistry::with_default_models();
        if registry.get(model_id).is_none() {
            return Err(PyValueError::new_err("error.wasm.unknown_model"));
        }
        Ok(Self {
            registry,
            active_id: model_id.to_string(),
        })
    }

    #[staticmethod]
    fn from_custom_json(json: &str) -> PyResult<Self> {
        let cfg = CustomModelConfig::from_json(json).map_err(model_err_to_py)?;
        let model = CustomEquationModel::from_config(cfg).map_err(model_err_to_py)?;
        let active_id = model.id().to_string();
        let mut registry = ModelRegistry::new();
        registry.register(Box::new(model));
        Ok(Self {
            registry,
            active_id,
        })
    }

    fn set_parameter(&mut self, param_id: &str, value: f64) -> PyResult<()> {
        let model = self
            .registry
            .get_mut(&self.active_id)
            .ok_or_else(|| PyRuntimeError::new_err("error.wasm.unknown_model"))?;
        model
            .set_parameter(param_id, value)
            .map_err(model_err_to_py)
    }

    fn get_parameter(&self, param_id: &str) -> PyResult<f64> {
        let model = self
            .registry
            .get(&self.active_id)
            .ok_or_else(|| PyRuntimeError::new_err("error.wasm.unknown_model"))?;
        model.get_parameter(param_id).map_err(model_err_to_py)
    }

    fn observables_at(&self, z: f64) -> PyResult<PyObservables> {
        let model = self
            .registry
            .get(&self.active_id)
            .ok_or_else(|| PyRuntimeError::new_err("error.wasm.unknown_model"))?;
        let obs = model.observables_at(z).map_err(model_err_to_py)?;
        let e_z = model.dimensionless_hubble_at(z).ok().flatten();
        Ok(PyObservables {
            z,
            comoving_distance_mpc: obs.comoving_distance_mpc,
            luminosity_distance_mpc: obs.luminosity_distance_mpc,
            angular_diameter_distance_mpc: obs.angular_diameter_distance_mpc,
            lookback_time_gyr: obs.lookback_time_gyr,
            comoving_volume_mpc3: obs.comoving_volume_mpc3,
            e_z,
        })
    }

    fn comoving_distance_batch(&self, zs: Vec<f64>) -> PyResult<Vec<f64>> {
        let model = self
            .registry
            .get(&self.active_id)
            .ok_or_else(|| PyRuntimeError::new_err("error.wasm.unknown_model"))?;
        let mut out = Vec::with_capacity(zs.len());
        for z in zs {
            let d = model.comoving_distance_at(z).map_err(model_err_to_py)?;
            out.push(d.unwrap_or(f64::NAN));
        }
        Ok(out)
    }
}

#[pyfunction]
fn list_models() -> Vec<String> {
    ModelRegistry::with_default_models()
        .list_ids()
        .into_iter()
        .map(str::to_string)
        .collect()
}

#[pyfunction]
fn healpix_ang2pix_ring(order: u8, ra_rad: f64, dec_rad: f64) -> PyResult<u64> {
    if order > MAX_SUPPORTED_HEALPIX_ORDER {
        return Err(PyValueError::new_err("error.tile.invalid_order"));
    }
    ang2pix_ring(1u64 << order, ra_rad, dec_rad).map_err(PyValueError::new_err)
}

#[pyfunction]
fn healpix_pix2ang_ring(order: u8, pix: u64) -> PyResult<(f64, f64)> {
    if order > MAX_SUPPORTED_HEALPIX_ORDER {
        return Err(PyValueError::new_err("error.tile.invalid_order"));
    }
    pix2ang_ring(1u64 << order, pix).map_err(PyValueError::new_err)
}

#[pyfunction]
fn healpix_query_disc(order: u8, ra_rad: f64, dec_rad: f64, radius_rad: f64) -> PyResult<Vec<u64>> {
    if order > MAX_SUPPORTED_HEALPIX_ORDER {
        return Err(PyValueError::new_err("error.tile.invalid_order"));
    }
    query_disc_ring(1u64 << order, ra_rad, dec_rad, radius_rad).map_err(PyValueError::new_err)
}

fn parse_catalog_bytes(data: &[u8], in_format: &str) -> PyResult<Catalog> {
    let lower = in_format.trim().to_ascii_lowercase();
    if (lower == "auto" && is_columnar_magic(data))
        || lower == "uvcol"
        || lower == "arrow"
        || lower == "arrow_ipc"
    {
        parse_columnar_bytes(data).map_err(|e| PyValueError::new_err(e.i18n_key().to_string()))
    } else if (lower == "auto" && data.starts_with(b"SIMPLE  =")) || lower == "fits" {
        parse_fits_bytes(data).map_err(|e| PyValueError::new_err(e.i18n_key().to_string()))
    } else {
        let text = std::str::from_utf8(data)
            .map_err(|_| PyValueError::new_err("error.ffi.invalid_utf8"))?;
        let fmt = match lower.as_str() {
            "csv" | "tsv" | "auto" => CatalogFormat::Csv,
            "ascii" | "ascii_legacy" => CatalogFormat::AsciiLegacy,
            "votable" | "votable_xml" | "xml" => CatalogFormat::VoTableXml,
            "json" => CatalogFormat::Json,
            "html" | "htm" => CatalogFormat::Html,
            _ => return Err(PyValueError::new_err("error.catalog.unknown_format")),
        };
        parse_catalog(text, fmt).map_err(|e| PyValueError::new_err(e.i18n_key().to_string()))
    }
}

#[pyfunction]
fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[pyfunction]
#[pyo3(signature = (data, fmt="auto"))]
fn parse_catalog_summary_json(data: &[u8], fmt: &str) -> PyResult<String> {
    let catalog = parse_catalog_bytes(data, fmt)?;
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
    let payload = serde_json::json!({
        "name": catalog.name,
        "count": catalog.objects.len(),
        "z_min": z_min.is_finite().then_some(z_min),
        "z_max": z_max.is_finite().then_some(z_max),
        "has_magnitude": has_magnitude,
    });
    serde_json::to_string(&payload).map_err(|_| PyRuntimeError::new_err("error.ffi.serialize"))
}

#[pyfunction]
#[pyo3(signature = (data, in_format="auto", out_format="arrow", compact_f32=false))]
fn convert_catalog_columnar<'py>(
    py: Python<'py>,
    data: &[u8],
    in_format: &str,
    out_format: &str,
    compact_f32: bool,
) -> PyResult<Bound<'py, PyBytes>> {
    let cat = parse_catalog_bytes(data, in_format)?;
    let refs: Vec<&CatalogObject> = cat.objects.iter().collect();
    let out = match out_format.trim().to_ascii_lowercase().as_str() {
        "uvcol" | "uvc1" => export_objects_uvcol(&refs, compact_f32),
        "arrow" | "arrow_ipc" => export_objects_arrow_ipc(&refs),
        _ => return Err(PyValueError::new_err("error.catalog.unknown_format")),
    };
    Ok(PyBytes::new(py, &out))
}

#[pymodule]
fn _uv_core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyObservables>()?;
    m.add_class::<PyCosmologyModel>()?;
    m.add_function(wrap_pyfunction!(crate_version, m)?)?;
    m.add_function(wrap_pyfunction!(list_models, m)?)?;
    m.add_function(wrap_pyfunction!(healpix_ang2pix_ring, m)?)?;
    m.add_function(wrap_pyfunction!(healpix_pix2ang_ring, m)?)?;
    m.add_function(wrap_pyfunction!(healpix_query_disc, m)?)?;
    m.add_function(wrap_pyfunction!(parse_catalog_summary_json, m)?)?;
    m.add_function(wrap_pyfunction!(convert_catalog_columnar, m)?)?;
    Ok(())
}
