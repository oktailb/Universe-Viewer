//! `uv-wasm` — Pont WebAssembly exposant `uv-core` au frontend TypeScript / WebGL.

use wasm_bindgen::prelude::*;

use uv_core::catalog::Catalog;
use uv_core::model::ModelRegistry;

/// Retourne la version du crate `uv-wasm` (utile pour les smoke tests WASM ↔ JS).
#[wasm_bindgen]
pub fn crate_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Session cosmographique côté WASM (catalogue chargé + modèles A et B pour la comparaison).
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

    /// Charge un catalogue brut (ASCII, CSV ou VOTable) en mémoire WASM.
    pub fn load_catalog(&mut self, _raw: &str, _format: &str) -> Result<usize, JsValue> {
        todo!("Déléguer à uv_core::catalog::parse_catalog et retourner le nombre d'objets")
    }

    /// Retourne les positions 4D ou projetées sous forme de buffer plat Float32 pour le GPU.
    pub fn compute_positions_f32(&self, _model_slot: &str) -> Result<Vec<f32>, JsValue> {
        todo!("Calculer les positions pour le modèle A ou B et renvoyer un buffer GPU plat")
    }
}

impl Default for UniverseSession {
    fn default() -> Self {
        Self::new()
    }
}
