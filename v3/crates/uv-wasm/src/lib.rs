//! `uv-wasm` — WebAssembly bridge exposing `uv-core` to the TypeScript / WebGL frontend.

use wasm_bindgen::prelude::*;

use uv_core::catalog::Catalog;
use uv_core::model::ModelRegistry;

/// Returns the `uv-wasm` crate version (used for WASM ↔ JS smoke tests).
#[wasm_bindgen]
pub fn crate_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Cosmography session stored in WASM memory (loaded catalog plus A/B comparison models).
#[wasm_bindgen]
pub struct UniverseSession {
    _registry: ModelRegistry,
    _catalog: Option<Catalog>,
}

#[wasm_bindgen]
impl UniverseSession {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            _registry: ModelRegistry::new(),
            _catalog: None,
        }
    }

    /// Loads a raw catalog (ASCII, CSV, or IVOA VOTable) into WASM memory.
    pub fn load_catalog(&mut self, _raw: &str, _format: &str) -> Result<usize, JsValue> {
        todo!("Delegate to uv_core::catalog::parse_catalog and return the object count")
    }

    /// Returns 4D or projected positions as a flat `Float32Array` buffer for GPU upload.
    pub fn compute_positions_f32(&self, _model_slot: &str) -> Result<Vec<f32>, JsValue> {
        todo!("Compute positions for model slot A or B and return a flat GPU buffer")
    }
}

impl Default for UniverseSession {
    fn default() -> Self {
        Self::new()
    }
}
