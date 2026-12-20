//! Tests for `uv_core::catalog` using frozen fixtures in `tests/fixtures/` for fast
//! unit/mutation testing, plus optional full-dataset checks against `v3/data/`.

use std::path::PathBuf;

use uv_core::catalog::{CatalogFormat, parse_catalog};

const SAMPLE_ASCII_COUNT: usize = 10;
const SAMPLE_XML_COUNT: usize = 8;
const BURBRIDGE_ASCII_COUNT: usize = 7236;
const BURBRIDGE_XML_COUNT: usize = 7237;
const BURBRIDGE_FIRST_REDSHIFT: f64 = 1.74;
const BURBRIDGE_FIRST_RA_RAD: f64 = 0.00026;
const BURBRIDGE_FIRST_DEC_RAD: f64 = -0.04593;
const BURBRIDGE_LAST_RA_RAD: f64 = 6.28297;
const BURBRIDGE_LAST_REDSHIFT: f64 = 1.36;
const PARSE_EPS: f64 = 1e-5;
const ANGLE_CONV_EPS: f64 = 1e-12;
const CSV_TEST_RA_DEG: f64 = 180.0;
const CSV_TEST_DEC_DEG: f64 = -45.0;
const CSV_TEST_Z: f64 = 1.25;
const CSV_TEST_MAG: f64 = 19.4;

fn fixture_path(filename: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(filename)
}

fn data_path(filename: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data")
        .join(filename)
}

#[test]
fn parse_burbridge_dot_ascii_sample() {
    let raw = std::fs::read_to_string(fixture_path("burbridge_dot_sample.txt")).unwrap();
    let catalog = parse_catalog(&raw, CatalogFormat::AsciiLegacy).unwrap();
    assert_eq!(catalog.objects.len(), SAMPLE_ASCII_COUNT);
    assert!((catalog.objects[0].ra_rad - BURBRIDGE_FIRST_RA_RAD).abs() < PARSE_EPS);
    assert!((catalog.objects[0].dec_rad - BURBRIDGE_FIRST_DEC_RAD).abs() < PARSE_EPS);
    assert!((catalog.objects[0].redshift - BURBRIDGE_FIRST_REDSHIFT).abs() < PARSE_EPS);
    let last = catalog.objects.last().unwrap();
    assert!((last.ra_rad - BURBRIDGE_LAST_RA_RAD).abs() < PARSE_EPS);
    assert!((last.redshift - BURBRIDGE_LAST_REDSHIFT).abs() < PARSE_EPS);
}

#[test]
fn parse_burbridge_comma_ascii_sample() {
    let raw = std::fs::read_to_string(fixture_path("burbridge_comma_sample.txt")).unwrap();
    let catalog = parse_catalog(&raw, CatalogFormat::AsciiLegacy).unwrap();
    assert_eq!(catalog.objects.len(), SAMPLE_ASCII_COUNT);
    assert!((catalog.objects[0].ra_rad - BURBRIDGE_FIRST_RA_RAD).abs() < PARSE_EPS);
    assert!((catalog.objects[0].dec_rad - BURBRIDGE_FIRST_DEC_RAD).abs() < PARSE_EPS);
    assert!((catalog.objects[0].redshift - BURBRIDGE_FIRST_REDSHIFT).abs() < PARSE_EPS);
    let last = catalog.objects.last().unwrap();
    assert!((last.ra_rad - BURBRIDGE_LAST_RA_RAD).abs() < PARSE_EPS);
    assert!((last.redshift - BURBRIDGE_LAST_REDSHIFT).abs() < PARSE_EPS);
}

#[test]
fn parse_burbridge_votable_xml_sample() {
    // Sample preserves VizieR flag suffixes ('el', 'n1', 'ar', 'G') and raw 0xF0 byte on recno 12.
    let bytes = std::fs::read(fixture_path("burbridge_sample.xml")).unwrap();
    let raw = String::from_utf8_lossy(&bytes);
    let catalog = parse_catalog(&raw, CatalogFormat::VoTableXml).unwrap();
    assert_eq!(catalog.objects.len(), SAMPLE_XML_COUNT);
    assert!((catalog.objects[0].redshift - BURBRIDGE_FIRST_REDSHIFT).abs() < PARSE_EPS);
    assert_eq!(catalog.objects[0].id.as_deref(), Some("1"));
    assert_eq!(catalog.objects[1].id.as_deref(), Some("2"));
    assert_eq!(catalog.objects[4].id.as_deref(), Some("12"));
    assert_eq!(catalog.objects[6].id.as_deref(), Some("7236"));
}

#[test]
fn parse_ascii_comments_magnitude_and_errors() {
    let input = "# header comment\n; alt comment\n\n0.5 -0.2 1.1 18.5\n";
    let catalog = parse_catalog(input, CatalogFormat::AsciiLegacy).unwrap();
    assert_eq!(catalog.objects.len(), 1);
    assert!((catalog.objects[0].magnitude.unwrap() - 18.5).abs() < ANGLE_CONV_EPS);

    let err = parse_catalog("0.5 -0.2\n", CatalogFormat::AsciiLegacy).unwrap_err();
    assert_eq!(err.i18n_key(), "error.catalog.parse_line");
}

#[test]
fn parse_csv_degrees_semicolon_and_optional_fields() {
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

    // Semicolon-delimited CSV with comma decimals and radian headers.
    let semi = "id;ra_rad;dec_rad;z\nQSO-2;1,25;-0,5;2,1\n";
    let catalog_semi = parse_catalog(semi, CatalogFormat::Csv).unwrap();
    assert_eq!(catalog_semi.objects.len(), 1);
    assert!((catalog_semi.objects[0].ra_rad - 1.25).abs() < ANGLE_CONV_EPS);
    assert!((catalog_semi.objects[0].dec_rad - (-0.5)).abs() < ANGLE_CONV_EPS);
    assert!((catalog_semi.objects[0].redshift - 2.1).abs() < ANGLE_CONV_EPS);
}

#[test]
fn parse_csv_missing_column_and_invalid_votable_return_i18n_keys() {
    let err = parse_catalog("RA,Dec\n10.0,20.0\n", CatalogFormat::Csv).unwrap_err();
    assert_eq!(err.i18n_key(), "error.catalog.missing_column");

    let err = parse_catalog("", CatalogFormat::Csv).unwrap_err();
    assert_eq!(err.i18n_key(), "error.catalog.invalid_format");

    let err = parse_catalog("<VOTABLE></VOTABLE>", CatalogFormat::VoTableXml).unwrap_err();
    assert_eq!(err.i18n_key(), "error.catalog.invalid_format");
}

#[test]
#[ignore = "full real dataset check against v3/data (run with -- --ignored)"]
fn parse_full_v3_data_burbridge_catalogs() {
    let dot = std::fs::read_to_string(data_path("Burbridge-p.txt")).unwrap();
    assert_eq!(
        parse_catalog(&dot, CatalogFormat::AsciiLegacy)
            .unwrap()
            .objects
            .len(),
        BURBRIDGE_ASCII_COUNT
    );

    let comma = std::fs::read_to_string(data_path("Burbridge.txt")).unwrap();
    assert_eq!(
        parse_catalog(&comma, CatalogFormat::AsciiLegacy)
            .unwrap()
            .objects
            .len(),
        BURBRIDGE_ASCII_COUNT
    );

    let bytes = std::fs::read(data_path("Burbridge.xml")).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert_eq!(
        parse_catalog(&xml, CatalogFormat::VoTableXml)
            .unwrap()
            .objects
            .len(),
        BURBRIDGE_XML_COUNT
    );
}
