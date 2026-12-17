//! `uv-core` — Cœur mathématique, géométrique et cosmologique d'Universe Viewer V3.
//!
//! Crate Rust pur, sans dépendance UI/Web, conçu pour être compilé en natif,
//! en WebAssembly (`uv-wasm`), ou exposé ultérieurement vers Python (`PyO3`).

pub mod catalog;
pub mod diagnostics;
pub mod geometry;
pub mod model;
pub mod models;
pub mod numerics;
pub mod sandbox;
