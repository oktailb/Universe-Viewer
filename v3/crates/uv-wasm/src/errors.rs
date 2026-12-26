//! Structured i18n error conversion from `uv-core` errors into JavaScript values.

use std::collections::BTreeMap;

use serde::Serialize;
use uv_core::catalog::CatalogError;
use uv_core::model::ModelError;
use wasm_bindgen::prelude::*;

use super::ERR_UNKNOWN_FORMAT;

/// Structured error DTO forwarded to JS when `i18n_params` are available.
#[derive(Serialize)]
struct WasmI18nErrorDto {
    key: &'static str,
    params: BTreeMap<&'static str, String>,
}

fn serialize_wasm_error(dto: &WasmI18nErrorDto) -> JsValue {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    dto.serialize(&serializer)
        .unwrap_or_else(|_| JsValue::from_str(dto.key))
}

pub(super) fn catalog_error_to_js(err: CatalogError) -> JsValue {
    let key = err.i18n_key();
    let params: BTreeMap<&'static str, String> = err.i18n_params().into_iter().collect();
    serialize_wasm_error(&WasmI18nErrorDto { key, params })
}

pub(super) fn model_error_to_js(err: &ModelError) -> JsValue {
    let key = err.i18n_key();
    let params_vec = err.i18n_params();
    if params_vec.is_empty() {
        return JsValue::from_str(key);
    }
    let params: BTreeMap<&'static str, String> = params_vec.into_iter().collect();
    serialize_wasm_error(&WasmI18nErrorDto { key, params })
}

#[derive(Debug)]
pub(super) enum SessionError {
    Key(&'static str),
    Model(ModelError),
}

impl SessionError {
    pub(super) fn i18n_key(&self) -> &'static str {
        match self {
            Self::Key(k) => k,
            Self::Model(m) => m.i18n_key(),
        }
    }

    pub(super) fn to_js(&self) -> JsValue {
        match self {
            Self::Key(k) => JsValue::from_str(k),
            Self::Model(m) => model_error_to_js(m),
        }
    }
}

pub(super) fn key_error_to_js(key: &'static str, format: &str) -> JsValue {
    if key == ERR_UNKNOWN_FORMAT {
        let mut params = BTreeMap::new();
        params.insert("format", format.to_string());
        return serialize_wasm_error(&WasmI18nErrorDto { key, params });
    }
    JsValue::from_str(key)
}
