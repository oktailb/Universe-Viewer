//! Tests d'intégration WebAssembly pour `uv-wasm`.
//!
//! Exécution (une fois `wasm-pack` installé) :
//!   wasm-pack test --headless --chrome crates/uv-wasm

use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
fn wasm_bridge_initializes_session() {
    let version = uv_wasm::crate_version();
    assert!(!version.is_empty());

    let _session = uv_wasm::UniverseSession::new();
}
