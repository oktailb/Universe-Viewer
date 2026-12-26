//! `uv-core` — Core mathematical, geometric, and cosmological engine for Universe Viewer V3.
//!
//! Pure Rust crate with no UI/Web dependencies, designed to compile natively,
//! to WebAssembly (`uv-wasm`), or as future Python bindings (`PyO3`).

pub mod catalog;
pub mod columnar;
pub mod config;
pub mod diagnostics;
pub mod galactic;
pub mod geometry;
pub mod model;
pub mod models;
pub mod numerics;
pub mod sandbox;
pub mod tiles;
