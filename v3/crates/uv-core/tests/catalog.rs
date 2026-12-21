//! Tests for `uv_core::catalog` using frozen fixtures in `tests/fixtures/` for fast
//! unit/mutation testing, plus optional full-dataset checks against `v3/data/`.

use std::path::PathBuf;

use uv_core::catalog::{CatalogFormat, parse_catalog, parse_fits_bytes};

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
    assert_eq!(
        err.i18n_params(),
        vec![("detail", "votable_xml".to_string())]
    );
}

#[test]
fn catalog_error_i18n_params_match_expected_placeholders() {
    let err = parse_catalog("RA,Dec\n10.0,20.0\n", CatalogFormat::Csv).unwrap_err();
    assert_eq!(err.i18n_params(), vec![("name", "z".to_string())]);

    let err = parse_catalog("0.5 -0.2\n", CatalogFormat::AsciiLegacy).unwrap_err();
    assert_eq!(
        err.i18n_params(),
        vec![
            ("line", "1".to_string()),
            ("detail", "error.catalog.invalid_format".to_string())
        ]
    );
    // Exact 1-based line number after a comment/empty line.
    let err = parse_catalog("# comment\n\n0.5 -0.2\n", CatalogFormat::AsciiLegacy).unwrap_err();
    assert_eq!(err.i18n_params()[0], ("line", "3".to_string()));
}

#[test]
fn parse_votable_modern_deg_scientific_notation_and_vmag() {
    let xml = r#"<?xml version="1.0"?>
<VOTABLE>
  <RESOURCE><TABLE>
    <FIELD name="id" ucd="meta.id" datatype="char"/>
    <FIELD name="ra" datatype="double" unit="deg"/>
    <FIELD name="dec" datatype="double" unit="deg"/>
    <FIELD name="redshift" datatype="float"/>
    <FIELD name="mag" datatype="float" unit="mag"/>
    <DATA><TABLEDATA>
      <TR><TD>OBJ-1</TD><TD>1.8e+2</TD><TD>-4.5e1</TD><TD>1.5e0</TD><TD>20.25</TD></TR>
      <TR><TD>OBJ-2</TD><TD>90.0</TD><TD>30.0</TD><TD>0.5</TD><TD>  </TD></TR>
    </TABLEDATA></DATA>
  </TABLE></RESOURCE>
</VOTABLE>"#;

    let catalog = parse_catalog(xml, CatalogFormat::VoTableXml).unwrap();
    assert_eq!(catalog.objects.len(), 2);
    let o1 = &catalog.objects[0];
    assert_eq!(o1.id.as_deref(), Some("OBJ-1"));
    assert!((o1.ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((o1.dec_rad - CSV_TEST_DEC_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((o1.redshift - 1.5).abs() < ANGLE_CONV_EPS);
    assert!((o1.magnitude.unwrap() - 20.25).abs() < ANGLE_CONV_EPS);
    assert!(catalog.objects[1].magnitude.is_none());

    // Missing required columns in VOTable return MissingColumn.
    let no_z = r#"<VOTABLE><FIELD name="ra" datatype="double"/><FIELD name="dec" datatype="double"/><DATA><TABLEDATA></TABLEDATA></DATA></VOTABLE>"#;
    assert_eq!(
        parse_catalog(no_z, CatalogFormat::VoTableXml)
            .unwrap_err()
            .i18n_key(),
        "error.catalog.missing_column"
    );
    // Char-typed RA column is ignored in favor of numeric missing check.
    let char_ra = r#"<VOTABLE><FIELD name="RAJ2000" datatype="char"/><FIELD name="dec" datatype="double"/><FIELD name="z" datatype="double"/><DATA><TABLEDATA></TABLEDATA></DATA></VOTABLE>"#;
    assert_eq!(
        parse_catalog(char_ra, CatalogFormat::VoTableXml)
            .unwrap_err()
            .i18n_key(),
        "error.catalog.missing_column"
    );
}

#[test]
fn parse_csv_empty_optional_mag_and_line_numbers() {
    let csv = "# comment\nRA,Dec,z,mag\n10.0,20.0,1.0,\n";
    let catalog = parse_catalog(csv, CatalogFormat::Csv).unwrap();
    assert_eq!(catalog.objects.len(), 1);
    assert!(catalog.objects[0].magnitude.is_none());

    let bad = "# comment\nRA,Dec,z,mag\n10.0,20.0,bad,19.0\n";
    let err = parse_catalog(bad, CatalogFormat::Csv).unwrap_err();
    assert_eq!(err.i18n_key(), "error.catalog.parse_line");
    assert_eq!(err.i18n_params()[0], ("line", "3".to_string()));
}

#[test]
fn parse_votable_rejects_unclosed_tabledata_and_missing_fields() {
    let no_fields = "<VOTABLE><DATA><TABLEDATA></TABLEDATA></DATA></VOTABLE>";
    assert_eq!(
        parse_catalog(no_fields, CatalogFormat::VoTableXml)
            .unwrap_err()
            .i18n_key(),
        "error.catalog.invalid_format"
    );
    let unclosed = r#"<VOTABLE><FIELD name="ra" datatype="double"/><FIELD name="dec" datatype="double"/><FIELD name="z" datatype="double"/><DATA><TABLEDATA><TR><TD>1</TD><TD>2</TD><TD>3</TD></TR></VOTABLE>"#;
    assert_eq!(
        parse_catalog(unclosed, CatalogFormat::VoTableXml)
            .unwrap_err()
            .i18n_key(),
        "error.catalog.invalid_format"
    );
    // Rejects leading non-numeric token and preserves sign placement rules.
    let bad_ra = r#"<VOTABLE><FIELD name="ra" datatype="double"/><FIELD name="dec" datatype="double"/><FIELD name="z" datatype="double"/><DATA><TABLEDATA><TR><TD>abc</TD><TD>2</TD><TD>3</TD></TR></TABLEDATA></DATA></VOTABLE>"#;
    assert_eq!(
        parse_catalog(bad_ra, CatalogFormat::VoTableXml)
            .unwrap_err()
            .i18n_key(),
        "error.catalog.parse_line"
    );
    let double_dot = r#"<VOTABLE><FIELD name="ra" datatype="double"/><FIELD name="dec" datatype="double"/><FIELD name="z" datatype="double"/><DATA><TABLEDATA><TR><TD>1.2.3</TD><TD>2</TD><TD>3</TD></TR></TABLEDATA></DATA></VOTABLE>"#;
    let parsed = parse_catalog(double_dot, CatalogFormat::VoTableXml).unwrap();
    assert!((parsed.objects[0].ra_rad - 1.2_f64.to_radians()).abs() < ANGLE_CONV_EPS);
    let plus_inside = r#"<VOTABLE><FIELD name="ra" datatype="double"/><FIELD name="dec" datatype="double"/><FIELD name="z" datatype="double"/><DATA><TABLEDATA><TR><TD>1+2</TD><TD>2</TD><TD>3</TD></TR></TABLEDATA></DATA></VOTABLE>"#;
    let parsed = parse_catalog(plus_inside, CatalogFormat::VoTableXml).unwrap();
    assert!((parsed.objects[0].ra_rad - 1.0_f64.to_radians()).abs() < ANGLE_CONV_EPS);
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

#[test]
fn parse_csv_rfc4180_quoted_fields_bom_and_unclosed_quote_error() {
    let csv = "\u{feff}\"id\",\"RA\",\"Dec\",\"z\",\"mag\"\n\"QSO, \"\"Alpha\"\"\",180.0,-45.0,1.25,19.4\n";
    let catalog = parse_catalog(csv, CatalogFormat::Csv).unwrap();
    assert_eq!(catalog.objects.len(), 1);
    let obj = &catalog.objects[0];
    assert_eq!(obj.id.as_deref(), Some("QSO, \"Alpha\""));
    assert!((obj.ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((obj.dec_rad - CSV_TEST_DEC_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((obj.redshift - CSV_TEST_Z).abs() < ANGLE_CONV_EPS);
    assert!((obj.magnitude.unwrap() - CSV_TEST_MAG).abs() < ANGLE_CONV_EPS);

    let bad_quote = "id,RA,Dec,z\n\"unclosed,180.0,-45.0,1.25\n";
    let err = parse_catalog(bad_quote, CatalogFormat::Csv).unwrap_err();
    assert_eq!(err.i18n_key(), "error.catalog.parse_line");
    assert_eq!(err.i18n_params()[0], ("line", "2".to_string()));
}

#[test]
fn parse_votable_handles_single_quotes_tag_attributes_and_self_closing_cells() {
    let xml = r#"<?xml version='1.0'?>
<VOTABLE>
  <RESOURCE><TABLE>
    <field name='id' ucd='meta.id' datatype='char'/>
    <FIELD name='ra' datatype='double' unit='deg' description='RA > 0'/>
    <FIELD name='dec' datatype='double' unit='deg'/>
    <FIELD name='redshift' datatype='float'/>
    <FIELD name='mag' datatype='float'/>
    <DATA><tabledata>
      <tr id='r1'><td align='right'>OBJ-1</td><td>180.0</td><td>-45.0</td><td>1.5</td><td/></tr>
      <tr id='r2'><td/><td>90.0</td><td>30.0</td><td>0.5</td><td>21.0</td></tr>
    </tabledata></DATA>
  </TABLE></RESOURCE>
</VOTABLE>"#;

    let catalog = parse_catalog(xml, CatalogFormat::VoTableXml).unwrap();
    assert_eq!(catalog.objects.len(), 2);
    assert_eq!(catalog.objects[0].id.as_deref(), Some("OBJ-1"));
    assert!((catalog.objects[0].ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!(catalog.objects[0].magnitude.is_none());
    assert!(catalog.objects[1].id.is_none());
    assert!((catalog.objects[1].magnitude.unwrap() - 21.0).abs() < ANGLE_CONV_EPS);
}

#[test]
fn parse_tsv_and_survey_column_aliases() {
    let tsv = "# SDSS/DESI/Gaia export\ntargetid\tra\tdec\tzbest\tphot_g_mean_mag\n---\t---\t---\t---\t---\nDESI-1\t180.0\t-45.0\t1.25\t19.4\n";
    let catalog = parse_catalog(tsv, CatalogFormat::Csv).unwrap();
    assert_eq!(catalog.objects.len(), 1);
    let obj = &catalog.objects[0];
    assert_eq!(obj.id.as_deref(), Some("DESI-1"));
    assert!((obj.ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((obj.dec_rad - CSV_TEST_DEC_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((obj.redshift - CSV_TEST_Z).abs() < ANGLE_CONV_EPS);
    assert!((obj.magnitude.unwrap() - CSV_TEST_MAG).abs() < ANGLE_CONV_EPS);
}

#[test]
fn parse_json_array_and_tap_json_formats() {
    let array_json = r#"[
      { "source_id": 42, "RA": 180.0, "Dec": -45.0, "zspec": 1.25, "rmag": 19.4 },
      { "RA_rad": 1.0, "Dec_rad": 0.2, "z": 0.8 }
    ]"#;
    let cat_arr = parse_catalog(array_json, CatalogFormat::Json).unwrap();
    assert_eq!(cat_arr.objects.len(), 2);
    assert_eq!(cat_arr.objects[0].id.as_deref(), Some("42"));
    assert!((cat_arr.objects[0].ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((cat_arr.objects[0].magnitude.unwrap() - CSV_TEST_MAG).abs() < ANGLE_CONV_EPS);
    assert!((cat_arr.objects[1].ra_rad - 1.0).abs() < ANGLE_CONV_EPS);
    assert!(cat_arr.objects[1].magnitude.is_none());

    let tap_json = r#"{
      "metadata": [{"name": "objid"}, {"name": "ra"}, {"name": "dec"}, {"name": "redshift_qsoc"}, {"name": "psfmag_r"}],
      "data": [["Q-99", 180.0, -45.0, 1.25, 19.4]]
    }"#;
    let cat_tap = parse_catalog(tap_json, CatalogFormat::Json).unwrap();
    assert_eq!(cat_tap.objects.len(), 1);
    assert_eq!(cat_tap.objects[0].id.as_deref(), Some("Q-99"));
    assert!((cat_tap.objects[0].redshift - CSV_TEST_Z).abs() < ANGLE_CONV_EPS);

    assert_eq!(
        parse_catalog("{not json", CatalogFormat::Json)
            .unwrap_err()
            .i18n_key(),
        "error.catalog.invalid_format"
    );
}

fn push_fits_header_cards(buf: &mut Vec<u8>, cards: &[&str]) {
    for card in cards {
        let mut raw = [b' '; 80];
        let bytes = card.as_bytes();
        let len = bytes.len().min(80);
        raw[..len].copy_from_slice(&bytes[..len]);
        buf.extend_from_slice(&raw);
    }
    let mut end_card = [b' '; 80];
    end_card[..3].copy_from_slice(b"END");
    buf.extend_from_slice(&end_card);
    while !buf.len().is_multiple_of(2880) {
        buf.push(b' ');
    }
}

fn pad_fits_data_block(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(2880) {
        buf.push(0);
    }
}

#[test]
fn parse_fits_bintable_and_ascii_table_formats() {
    // 1) Binary FITS table (BINTABLE) with Primary HDU + 2 rows (row 2 has NaN magnitude).
    let mut fits_bin = Vec::new();
    push_fits_header_cards(
        &mut fits_bin,
        &[
            "SIMPLE  =                    T",
            "BITPIX  =                    8",
            "NAXIS   =                    0",
        ],
    );
    push_fits_header_cards(
        &mut fits_bin,
        &[
            "XTENSION= 'BINTABLE'",
            "BITPIX  =                    8",
            "NAXIS   =                    2",
            "NAXIS1  =                   32",
            "NAXIS2  =                    2",
            "PCOUNT  =                    0",
            "GCOUNT  =                    1",
            "TFIELDS =                    5",
            "TTYPE1  = 'TARGETID'",
            "TFORM1  = '8A      '",
            "TTYPE2  = 'RA      '",
            "TFORM2  = '1D      '",
            "TUNIT2  = 'deg     '",
            "TTYPE3  = 'DEC     '",
            "TFORM3  = '1D      '",
            "TTYPE4  = 'ZSPEC   '",
            "TFORM4  = '1E      '",
            "TTYPE5  = 'RMAG    '",
            "TFORM5  = '1E      '",
        ],
    );
    // Row 1: DESI-01, RA=180.0, Dec=-45.0, z=1.25, rmag=19.4
    fits_bin.extend_from_slice(b"DESI-01 ");
    fits_bin.extend_from_slice(&CSV_TEST_RA_DEG.to_be_bytes());
    fits_bin.extend_from_slice(&CSV_TEST_DEC_DEG.to_be_bytes());
    fits_bin.extend_from_slice(&(CSV_TEST_Z as f32).to_be_bytes());
    fits_bin.extend_from_slice(&(CSV_TEST_MAG as f32).to_be_bytes());
    // Row 2: DESI-02, RA=90.0, Dec=30.0, z=0.5, rmag=NaN
    fits_bin.extend_from_slice(b"DESI-02 ");
    fits_bin.extend_from_slice(&90.0f64.to_be_bytes());
    fits_bin.extend_from_slice(&30.0f64.to_be_bytes());
    fits_bin.extend_from_slice(&0.5f32.to_be_bytes());
    fits_bin.extend_from_slice(&f32::NAN.to_be_bytes());
    pad_fits_data_block(&mut fits_bin);

    let bin_cat = parse_fits_bytes(&fits_bin).unwrap();
    assert_eq!(bin_cat.objects.len(), 2);
    assert_eq!(bin_cat.objects[0].id.as_deref(), Some("DESI-01"));
    assert!((bin_cat.objects[0].ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((bin_cat.objects[0].dec_rad - CSV_TEST_DEC_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((bin_cat.objects[0].redshift - CSV_TEST_Z).abs() < 1e-6);
    assert!((bin_cat.objects[0].magnitude.unwrap() - CSV_TEST_MAG).abs() < 1e-5);
    assert!(bin_cat.objects[1].magnitude.is_none());

    // 2) Scaled integer + TUNIT='rad' override in BINTABLE.
    let mut fits_scaled = Vec::new();
    push_fits_header_cards(
        &mut fits_scaled,
        &[
            "SIMPLE  =                    T",
            "BITPIX  =                    8",
            "NAXIS   =                    0",
        ],
    );
    push_fits_header_cards(
        &mut fits_scaled,
        &[
            "XTENSION= 'BINTABLE'",
            "BITPIX  =                    8",
            "NAXIS   =                    2",
            "NAXIS1  =                   20",
            "NAXIS2  =                    1",
            "PCOUNT  =                    0",
            "GCOUNT  =                    1",
            "TFIELDS =                    4",
            "TTYPE1  = 'SOURCE_ID'",
            "TFORM1  = '1J      '",
            "TTYPE2  = 'RA      '",
            "TFORM2  = '1J      '",
            "TUNIT2  = 'rad     '",
            "TSCAL2  =             0.001",
            "TZERO2  =               1.0",
            "TTYPE3  = 'DEC     '",
            "TFORM3  = '1E      '",
            "TUNIT3  = 'rad     '",
            "TTYPE4  = 'Z       '",
            "TFORM4  = '1D      '",
        ],
    );
    fits_scaled.extend_from_slice(&777i32.to_be_bytes());
    fits_scaled.extend_from_slice(&500i32.to_be_bytes()); // 500 * 0.001 + 1.0 = 1.5 rad
    fits_scaled.extend_from_slice(&(-0.25f32).to_be_bytes());
    fits_scaled.extend_from_slice(&2.1f64.to_be_bytes());
    pad_fits_data_block(&mut fits_scaled);

    let scaled_cat = parse_fits_bytes(&fits_scaled).unwrap();
    assert_eq!(scaled_cat.objects[0].id.as_deref(), Some("777"));
    assert!((scaled_cat.objects[0].ra_rad - 1.5).abs() < 1e-12);
    assert!((scaled_cat.objects[0].dec_rad + 0.25).abs() < 1e-6);

    // 3) ASCII FITS table (XTENSION = 'TABLE').
    let mut fits_ascii = Vec::new();
    push_fits_header_cards(
        &mut fits_ascii,
        &[
            "SIMPLE  =                    T",
            "BITPIX  =                    8",
            "NAXIS   =                    0",
        ],
    );
    push_fits_header_cards(
        &mut fits_ascii,
        &[
            "XTENSION= 'TABLE   '",
            "BITPIX  =                    8",
            "NAXIS   =                    2",
            "NAXIS1  =                   40",
            "NAXIS2  =                    1",
            "PCOUNT  =                    0",
            "GCOUNT  =                    1",
            "TFIELDS =                    4",
            "TTYPE1  = 'OBJID   '",
            "TBCOL1  =                    1",
            "TFORM1  = 'A8      '",
            "TTYPE2  = 'RA      '",
            "TBCOL2  =                    9",
            "TFORM2  = 'F10.4   '",
            "TTYPE3  = 'DEC     '",
            "TBCOL3  =                   19",
            "TFORM3  = 'F10.4   '",
            "TTYPE4  = 'Z       '",
            "TBCOL4  =                   29",
            "TFORM4  = 'D12.4   '",
        ],
    );
    fits_ascii.extend_from_slice(b"SDSS-9  180.0000  -45.0000   1.2500D+00 ");
    pad_fits_data_block(&mut fits_ascii);

    let ascii_cat = parse_fits_bytes(&fits_ascii).unwrap();
    assert_eq!(ascii_cat.objects.len(), 1);
    assert_eq!(ascii_cat.objects[0].id.as_deref(), Some("SDSS-9"));
    assert!((ascii_cat.objects[0].ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((ascii_cat.objects[0].redshift - CSV_TEST_Z).abs() < ANGLE_CONV_EPS);

    assert_eq!(
        parse_fits_bytes(b"NOT_A_FITS_FILE").unwrap_err().i18n_key(),
        "error.catalog.invalid_format"
    );
}

#[test]
fn parse_html_table_and_votable_html_formats() {
    // 1) VOTable-XSL file saved with .html extension (matching v3/data/5.html, 50.html, 1000.html).
    let votable_html = include_str!("../../../data/5.html");
    let cat_vot = parse_catalog(votable_html, CatalogFormat::Html).unwrap();
    assert_eq!(cat_vot.objects.len(), 5);
    assert_eq!(cat_vot.objects[0].id.as_deref(), Some("1"));
    assert!((cat_vot.objects[0].redshift - 1.356).abs() < ANGLE_CONV_EPS);

    // 2) Standard HTML <table> with wrapper layout table and inline <a> link cells.
    let html_table = r##"<!doctype html><html><body>
      <table><tr><td>Navigation</td></tr></table>
      <table class="catalog">
        <thead><tr><th>id</th><th>RA</th><th>Dec</th><th>zspec</th><th>rmag</th></tr></thead>
        <tbody>
          <tr><td><a href="#">QSO-A</a></td><td>180.0</td><td>-45.0</td><td>1.25</td><td>19.4</td></tr>
          <tr><td>QSO-B</td><td>90.0</td><td>30.0</td><td>0.75</td><td></td></tr>
        </tbody>
      </table>
    </body></html>"##;
    let cat_tbl = parse_catalog(html_table, CatalogFormat::Html).unwrap();
    assert_eq!(cat_tbl.objects.len(), 2);
    assert_eq!(cat_tbl.objects[0].id.as_deref(), Some("QSO-A"));
    assert!((cat_tbl.objects[0].ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((cat_tbl.objects[0].dec_rad - CSV_TEST_DEC_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((cat_tbl.objects[0].redshift - CSV_TEST_Z).abs() < ANGLE_CONV_EPS);
    assert!((cat_tbl.objects[0].magnitude.unwrap() - CSV_TEST_MAG).abs() < ANGLE_CONV_EPS);
    assert!(cat_tbl.objects[1].magnitude.is_none());

    assert_eq!(
        parse_catalog(
            "<html><body><p>Pas de tableau</p></body></html>",
            CatalogFormat::Html
        )
        .unwrap_err()
        .i18n_key(),
        "error.catalog.invalid_format"
    );
}
