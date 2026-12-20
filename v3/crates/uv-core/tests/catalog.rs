//! Integration tests for `uv_core::catalog` covering legacy Burbridge catalogs, CSV, and VOTable XML.

use std::path::PathBuf;

use uv_core::catalog::{CatalogFormat, parse_catalog};

const BURBRIDGE_ASCII_COUNT: usize = 7236;
const BURBRIDGE_XML_COUNT: usize = 7237;
const BURBRIDGE_FIRST_REDSHIFT: f64 = 1.74;
const BURBRIDGE_FIRST_RA_RAD: f64 = 0.00026;
const BURBRIDGE_FIRST_DEC_RAD: f64 = -0.04593;
const PARSE_EPS: f64 = 1e-5;
const ANGLE_CONV_EPS: f64 = 1e-12;
const CSV_TEST_RA_DEG: f64 = 180.0;
const CSV_TEST_DEC_DEG: f64 = -45.0;
const CSV_TEST_Z: f64 = 1.25;
const CSV_TEST_MAG: f64 = 19.4;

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
fn parse_burbridge_dot_ascii() {
    let raw = std::fs::read_to_string(legacy_data_path("Burbridge-p.txt")).unwrap();
    let catalog = parse_catalog(&raw, CatalogFormat::AsciiLegacy).unwrap();
    assert_eq!(catalog.objects.len(), BURBRIDGE_ASCII_COUNT);
    assert!((catalog.objects[0].ra_rad - BURBRIDGE_FIRST_RA_RAD).abs() < PARSE_EPS);
    assert!((catalog.objects[0].dec_rad - BURBRIDGE_FIRST_DEC_RAD).abs() < PARSE_EPS);
    assert!((catalog.objects[0].redshift - BURBRIDGE_FIRST_REDSHIFT).abs() < PARSE_EPS);
}

#[test]
fn parse_burbridge_comma_ascii() {
    let raw = std::fs::read_to_string(legacy_data_path("Burbridge.txt")).unwrap();
    let catalog = parse_catalog(&raw, CatalogFormat::AsciiLegacy).unwrap();
    assert_eq!(catalog.objects.len(), BURBRIDGE_ASCII_COUNT);
    assert!((catalog.objects[0].ra_rad - BURBRIDGE_FIRST_RA_RAD).abs() < PARSE_EPS);
    assert!((catalog.objects[0].dec_rad - BURBRIDGE_FIRST_DEC_RAD).abs() < PARSE_EPS);
    assert!((catalog.objects[0].redshift - BURBRIDGE_FIRST_REDSHIFT).abs() < PARSE_EPS);
}

#[test]
fn parse_burbridge_votable_xml() {
    // Legacy Burbridge.xml contains a non-UTF-8 byte (0xF0) on record 12 and VizieR flag suffixes.
    let bytes = std::fs::read(legacy_data_path("Burbridge.xml")).unwrap();
    let raw = String::from_utf8_lossy(&bytes);
    let catalog = parse_catalog(&raw, CatalogFormat::VoTableXml).unwrap();
    assert_eq!(catalog.objects.len(), BURBRIDGE_XML_COUNT);
    assert!((catalog.objects[0].redshift - BURBRIDGE_FIRST_REDSHIFT).abs() < PARSE_EPS);
    assert_eq!(catalog.objects[0].id.as_deref(), Some("1"));
}

#[test]
fn parse_csv_degrees_and_optional_fields() {
    let input = format!(
        "id,RA,Dec,z,mag\nQSO-1,{CSV_TEST_RA_DEG},{CSV_TEST_DEC_DEG},{CSV_TEST_Z},{CSV_TEST_MAG}\n"
    );
    let catalog = parse_catalog(&input, CatalogFormat::Csv).unwrap();
    assert_eq!(catalog.objects.len(), 1);
    let obj = &catalog.objects[0];
    assert_eq!(obj.id.as_deref(), Some("QSO-1"));
    assert!((obj.ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((obj.dec_rad - CSV_TEST_DEC_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((obj.redshift - CSV_TEST_Z).abs() < ANGLE_CONV_EPS);
    assert!((obj.magnitude.unwrap() - CSV_TEST_MAG).abs() < ANGLE_CONV_EPS);
}

#[test]
fn parse_csv_missing_column_and_invalid_votable_return_i18n_keys() {
    let err = parse_catalog("RA,Dec\n10.0,20.0\n", CatalogFormat::Csv).unwrap_err();
    assert_eq!(err.i18n_key(), "error.catalog.missing_column");

    let err = parse_catalog("<VOTABLE></VOTABLE>", CatalogFormat::VoTableXml).unwrap_err();
    assert_eq!(err.i18n_key(), "error.catalog.invalid_format");
}
