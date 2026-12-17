//! Tests TDD pour `uv_core::catalog` sur les vrais catalogues historiques du dépôt.
//!
//! Retirez `#[ignore = ...]` au fur et à mesure de votre implémentation.

use std::path::PathBuf;

use uv_core::catalog::{CatalogFormat, parse_catalog};

fn legacy_data_path(filename: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../Universe Viewer/data")
        .join(filename)
}

#[test]
fn legacy_catalog_files_are_present() {
    assert!(legacy_data_path("Burbridge-p.txt").exists());
    assert!(legacy_data_path("Burbridge.txt").exists());
    assert!(legacy_data_path("Burbridge.xml").exists());
}

#[test]
#[ignore = "TDD: implémenter parse_catalog (AsciiLegacy avec point décimal)"]
fn parse_burbridge_dot_ascii() {
    let raw = std::fs::read_to_string(legacy_data_path("Burbridge-p.txt")).unwrap();
    let catalog = parse_catalog(&raw, CatalogFormat::AsciiLegacy).unwrap();
    assert_eq!(catalog.objects.len(), 7236);
    assert!((catalog.objects[0].redshift - 1.74).abs() < 1e-5);
}

#[test]
#[ignore = "TDD: implémenter parse_catalog (AsciiLegacy tolérant aux virgules décimales FR)"]
fn parse_burbridge_comma_ascii() {
    let raw = std::fs::read_to_string(legacy_data_path("Burbridge.txt")).unwrap();
    let catalog = parse_catalog(&raw, CatalogFormat::AsciiLegacy).unwrap();
    assert_eq!(catalog.objects.len(), 7236);
    assert!((catalog.objects[0].redshift - 1.74).abs() < 1e-5);
}

#[test]
#[ignore = "TDD: implémenter parse_catalog (VoTableXml IVOA)"]
fn parse_burbridge_votable_xml() {
    let raw = std::fs::read_to_string(legacy_data_path("Burbridge.xml")).unwrap();
    let catalog = parse_catalog(&raw, CatalogFormat::VoTableXml).unwrap();
    assert!(!catalog.objects.is_empty());
}
