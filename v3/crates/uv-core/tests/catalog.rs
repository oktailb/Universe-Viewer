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

#[test]
fn parse_catalog_mutation_hardening_text_and_markup() {
    // 1) Quoted delimiter/escaped quotes in CSV header + mixed ';' & ',' prefers ',' + absent id is None.
    let quoted_hdr_csv = "\"id\"\"s;1\",ra,dec,z\n\"x\",180.0,-45.0,1.25\n";
    let cat_qh = parse_catalog(quoted_hdr_csv, CatalogFormat::Csv).unwrap();
    assert_eq!(cat_qh.objects.len(), 1);
    assert!(cat_qh.objects[0].id.is_none());
    assert!((cat_qh.objects[0].ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);

    // Quoted comma inside semicolon-delimited header (with escaped "") still selects ';'.
    let quoted_comma_semi = "\"id\"\"s,1\";ra;dec;z\n\"x\";180.0;-45.0;1.25\n";
    let cat_qcs = parse_catalog(quoted_comma_semi, CatalogFormat::Csv).unwrap();
    assert_eq!(cat_qcs.objects.len(), 1);
    assert!((cat_qcs.objects[0].ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);

    let mixed_delim_csv = "ra,dec,z,note;1\n180.0,-45.0,1.25,ok\n";
    let cat_mix = parse_catalog(mixed_delim_csv, CatalogFormat::Csv).unwrap();
    assert_eq!(cat_mix.objects.len(), 1);
    assert!(cat_mix.objects[0].id.is_none());

    // Header unclosed quote after comment reports exact 1-based line 2 (not 0 or 1).
    let err_hdr = parse_catalog("# cmt\n\"unclosed,ra,dec,z\n", CatalogFormat::Csv).unwrap_err();
    assert_eq!(err_hdr.i18n_key(), "error.catalog.parse_line");
    assert_eq!(err_hdr.i18n_params()[0], ("line", "2".to_string()));

    // Strict CSV rejects malformed exponent, while VOTable/numeric-prefix stops at the first exponent.
    let dup_exp_csv = "ra,dec,z\n1e2e3,-45.0,1.5\n";
    assert_eq!(
        parse_catalog(dup_exp_csv, CatalogFormat::Csv)
            .unwrap_err()
            .i18n_key(),
        "error.catalog.parse_line"
    );

    // 2) VOTable: '>' in quoted attr BEFORE required attrs, spaces around '=', unquoted bool attr,
    // UCD fallback with generic field names, trailing whitespace in closing tag, <TD / >, and row 2 error line.
    let vot_ucd = r#"<VOTABLE><RESOURCE><TABLE>
      <FIELD description='RA > 0' flag name = "c0" ucd="pos.eq.ra" datatype="double" unit="deg"/>
      <FIELD name="c1" ucd="pos.eq.dec" datatype="double" unit="deg"/>
      <FIELD name="c2" ucd="src.redshift" datatype="float"/>
      <FIELD name="c3" ucd="phot.mag" datatype="float"/>
      <FIELD name="c4" ucd="meta.id" datatype="char"/>
      <DATA><TABLEDATA>
        <TR><TD>1e2e3</TD><TD>-45.0</TD><TD>1.25</TD><TD / ><TD>Q-1</TD></TR  >
        <TR><TD>90.0</TD><TD>30.0</TD><TD>bad</TD><TD>20.0</TD><TD/></TR>
      </TABLEDATA></DATA>
    </TABLE></RESOURCE></VOTABLE>"#;
    let err_vot = parse_catalog(vot_ucd, CatalogFormat::VoTableXml).unwrap_err();
    assert_eq!(err_vot.i18n_key(), "error.catalog.parse_line");
    assert_eq!(err_vot.i18n_params()[0], ("line", "2".to_string()));

    let vot_ok = vot_ucd.replace("<TD>bad</TD>", "<TD>0.75</TD>");
    let cat_vot = parse_catalog(&vot_ok, CatalogFormat::VoTableXml).unwrap();
    assert_eq!(cat_vot.objects.len(), 2);
    assert!((cat_vot.objects[0].ra_rad - 100.0_f64.to_radians()).abs() < ANGLE_CONV_EPS);
    assert_eq!(cat_vot.objects[0].id.as_deref(), Some("Q-1"));
    assert!(cat_vot.objects[0].magnitude.is_none());
    assert!(cat_vot.objects[1].id.is_none());
    assert!((cat_vot.objects[1].magnitude.unwrap() - 20.0).abs() < ANGLE_CONV_EPS);

    // 3) HTML table: rule row skipped, non-rule data row after it parsed, and row 2 error reports redshift at line 2.
    let html_rule_ok = r#"<table><tr><th>ra</th><th>dec</th><th>z</th></tr>
      <tr><td>180.0</td><td>-45.0</td><td>1.25</td></tr>
      <tr><td>---</td><td></td><td></td></tr>
      <tr><td>90.0</td><td>30.0</td><td>0.5</td></tr></table>"#;
    assert_eq!(
        parse_catalog(html_rule_ok, CatalogFormat::Html)
            .unwrap()
            .objects
            .len(),
        2
    );
    let html_bad = html_rule_ok.replace("0.5", "oops");
    let err_html = parse_catalog(&html_bad, CatalogFormat::Html).unwrap_err();
    assert_eq!(err_html.i18n_key(), "error.catalog.parse_line");
    assert_eq!(err_html.i18n_params()[0], ("line", "2".to_string()));

    // 4) JSON array & TAP JSON: row 2 errors, null vs invalid mag, absent id -> None.
    let json_bad_r2 = r#"[{"ra":10,"dec":20,"z":1.0},{"ra":10,"dec":20,"z":"bad"}]"#;
    let err_j = parse_catalog(json_bad_r2, CatalogFormat::Json).unwrap_err();
    assert_eq!(err_j.i18n_params()[0], ("line", "2".to_string()));

    let json_bad_mag =
        r#"[{"ra":10,"dec":20,"z":1.0,"mag":null},{"ra":10,"dec":20,"z":1.0,"mag":"bad"}]"#;
    let err_jm = parse_catalog(json_bad_mag, CatalogFormat::Json).unwrap_err();
    assert_eq!(err_jm.i18n_params()[0], ("line", "2".to_string()));

    let tap_ok = r#"{
      "metadata": [{"name": "RA"}, {"name": "Dec"}, {"name": "z"}, {"name": "mag"}],
      "data": [[180.0, -45.0, 1.25, null], [90.0, 30.0, 0.5, 20.5]]
    }"#;
    let cat_tap = parse_catalog(tap_ok, CatalogFormat::Json).unwrap();
    assert_eq!(cat_tap.objects.len(), 2);
    assert!(cat_tap.objects[0].id.is_none());
    assert!(cat_tap.objects[0].magnitude.is_none());
    assert!((cat_tap.objects[1].magnitude.unwrap() - 20.5).abs() < ANGLE_CONV_EPS);

    let tap_bad_mag = r#"{
      "metadata": [{"name": "RA"}, {"name": "Dec"}, {"name": "z"}, {"name": "mag"}],
      "data": [[180.0, -45.0, 1.25, 19.0], [90.0, 30.0, 0.5, "oops"]]
    }"#;
    let err_tap = parse_catalog(tap_bad_mag, CatalogFormat::Json).unwrap_err();
    assert_eq!(err_tap.i18n_params()[0], ("line", "2".to_string()));
}

#[test]
fn parse_catalog_mutation_hardening_fits() {
    // 1) Multi-HDU FITS: primary image with BITPIX=8, NAXIS=2 (100x20=2000), PCOUNT=1000, GCOUNT=2
    // -> data_len = 2 * (2000 + 1000) = 6000 > 2880 (3 FITS blocks) skipped cleanly before BINTABLE.
    // Payload starts with a deceptive card so skipping wrong block count would corrupt the next HDU.
    let mut fits = Vec::new();
    push_fits_header_cards(
        &mut fits,
        &[
            "SIMPLE  =                    T",
            "BITPIX  =                    8",
            "NAXIS   =                    2",
            "NAXIS1  =                  100",
            "NAXIS2  =                   20",
            "NAXIS65 =                    1",
            "PCOUNT  =                 1000",
            "GCOUNT  =                    2",
        ],
    );
    let mut img_payload = vec![b' '; 6000];
    img_payload[..30].copy_from_slice(b"XTENSION= 'CORRUPT '          ");
    fits.extend_from_slice(&img_payload);
    pad_fits_data_block(&mut fits);

    push_fits_header_cards(
        &mut fits,
        &[
            "XTENSION= 'BINTABLE'",
            "BITPIX  =                    8",
            "NAXIS   =                    2",
            "NAXIS1  =                   70",
            "NAXIS2  =                    2",
            "PCOUNT  =                    4",
            "GCOUNT  =                    1",
            "TFIELDS =                   11",
            "TTYPE1  = 'L_PAD   '",
            "TFORM1  = '1L      '",
            "TTYPE2  = 'X_PAD   '",
            "TFORM2  = '9X      '",
            "TTYPE3  = 'C_PAD   '",
            "TFORM3  = '1C      '",
            "TTYPE4  = 'M_PAD   '",
            "TFORM4  = '1M      '",
            "TTYPE5  = 'P_PAD   '",
            "TFORM5  = '1P      '",
            "TTYPE6  = 'Q_PAD   '",
            "TFORM6  = '1Q      '",
            "TTYPE7  = 'RA      ' / ''quoted'' comment",
            "TFORM7  = '1B      '",
            "TUNIT7  = 'radians '",
            "TSCAL7  =                 0.01",
            "TZERO7  =                  0.5",
            "TNULL7  =                  255",
            "TTYPE8  = 'DEC_RAD '",
            "TFORM8  = '1I      '",
            "TUNIT8  = 'degree  '",
            "TSCAL8  =                  0.5",
            "TZERO8  =                 -5.0",
            "TNULL8  =               -32768",
            "TTYPE9  = 'Z       '",
            "TFORM9  = '1K      '",
            "TSCAL9  =                0.001",
            "TZERO9  =                 0.25",
            "TNULL9  =                 -999",
            "TTYPE10 = 'MAG     '",
            "TFORM10 = '6A      '",
            "TSCAL10 =                  2.0",
            "TZERO10 =                  1.0",
            "TTYPE11 = 'ID      '",
            "TFORM11 = '1I      '",
            "TSCAL11 =                  2.0",
            "TZERO11 =                 10.0",
            "TNULL11 =                  999",
        ],
    );
    // Row 1: RA_raw=100 (1.5 rad), Dec_raw=-80 (-45 deg via TUNIT8='degree' override on DEC_RAD),
    // Z_raw=1000 (1.25), Mag="9.20\0\0" (19.4 with NUL padding), ID=15 (40).
    fits.extend_from_slice(&[0u8; 51]); // 1L + 9X(2) + 1C(8) + 1M(16) + 1P(8) + 1Q(16) = 51 bytes
    fits.push(100u8);
    fits.extend_from_slice(&(-80i16).to_be_bytes());
    fits.extend_from_slice(&1000i64.to_be_bytes());
    fits.extend_from_slice(b"9.20\0\0");
    fits.extend_from_slice(&15i16.to_be_bytes());
    // Row 2: RA_raw=50 (1.0 rad), Dec_raw=70 (30 deg), Z_raw=250 (0.5), Mag="      " (None), ID=999 (TNULL -> None)
    fits.extend_from_slice(&[0u8; 51]);
    fits.push(50u8);
    fits.extend_from_slice(&70i16.to_be_bytes());
    fits.extend_from_slice(&250i64.to_be_bytes());
    fits.extend_from_slice(b"      ");
    fits.extend_from_slice(&999i16.to_be_bytes());
    fits.extend_from_slice(&[0u8; 4]); // PCOUNT=4 heap bytes
    pad_fits_data_block(&mut fits);

    let bin_cat = parse_fits_bytes(&fits).unwrap();
    assert_eq!(bin_cat.objects.len(), 2);
    assert_eq!(bin_cat.objects[0].id.as_deref(), Some("40"));
    assert!((bin_cat.objects[0].ra_rad - 1.5).abs() < ANGLE_CONV_EPS);
    assert!((bin_cat.objects[0].dec_rad - (-45.0_f64).to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((bin_cat.objects[0].redshift - 1.25).abs() < ANGLE_CONV_EPS);
    assert!((bin_cat.objects[0].magnitude.unwrap() - 19.4).abs() < ANGLE_CONV_EPS);
    assert!(bin_cat.objects[1].id.is_none());
    assert!(bin_cat.objects[1].magnitude.is_none());

    // Row 2 TNULL error on Z reports exact row_no=2 on BINTABLE.
    let mut fits_err_r2 = fits.clone();
    let z_r2_off = fits_err_r2.len() - 2880 + 70 + 51 + 1 + 2;
    fits_err_r2[z_r2_off..z_r2_off + 8].copy_from_slice(&(-999i64).to_be_bytes());
    let err_b2 = parse_fits_bytes(&fits_err_r2).unwrap_err();
    assert_eq!(err_b2.i18n_key(), "error.catalog.parse_line");
    assert_eq!(err_b2.i18n_params()[0], ("line", "2".to_string()));

    // 2) TNULL triggers ParseLine with exact row_no=2 on BINTABLE, plus large 64-bit >2^53 ID precision and F32/F64 scaling.
    let mut fits_types = Vec::new();
    push_fits_header_cards(
        &mut fits_types,
        &[
            "SIMPLE  =                    T",
            "BITPIX  =                    8",
            "NAXIS   =                    0",
        ],
    );
    push_fits_header_cards(
        &mut fits_types,
        &[
            "XTENSION= 'BINTABLE'",
            "BITPIX  =                    8",
            "NAXIS   =                    2",
            "NAXIS1  =                   22",
            "NAXIS2  =                    1",
            "PCOUNT  =                    0",
            "GCOUNT  =                    1",
            "TFIELDS =                    5",
            "TTYPE1  = 'ID      '",
            "TFORM1  = '1K      '",
            "TTYPE2  = 'RA      '",
            "TFORM2  = '1E      '",
            "TUNIT2  = 'radian  '",
            "TSCAL2  =                  2.0",
            "TZERO2  =                  0.5",
            "TTYPE3  = 'DEC_RAD '",
            "TFORM3  = '1D      '",
            "TUNIT3  = 'degrees '",
            "TSCAL3  =                  0.5",
            "TZERO3  =                -10.0",
            "TTYPE4  = 'Z       '",
            "TFORM4  = '1B      '",
            "TNULL4  =                    0",
            "TTYPE5  = 'MAG     '",
            "TFORM5  = '1B      '",
        ],
    );
    let large_id: i64 = 4_611_686_018_427_387_905; // > 2^53 so f64 cast would lose low bits
    fits_types.extend_from_slice(&large_id.to_be_bytes());
    fits_types.extend_from_slice(&0.5f32.to_be_bytes()); // 0.5 * 2 + 0.5 = 1.5 rad
    fits_types.extend_from_slice(&(-20.0f64).to_be_bytes()); // -20 * 0.5 - 10 = -20 deg via TUNIT='degrees' override on DEC_RAD
    fits_types.push(2u8);
    fits_types.push(19u8);
    pad_fits_data_block(&mut fits_types);
    let t_cat = parse_fits_bytes(&fits_types).unwrap();
    assert_eq!(t_cat.objects[0].id.as_deref(), Some("4611686018427387905"));
    assert!((t_cat.objects[0].ra_rad - 1.5).abs() < 1e-6);
    assert!((t_cat.objects[0].dec_rad - (-20.0_f64).to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((t_cat.objects[0].redshift - 2.0).abs() < ANGLE_CONV_EPS);
    assert!((t_cat.objects[0].magnitude.unwrap() - 19.0).abs() < ANGLE_CONV_EPS);

    // 3) Multi-row FITS ASCII TABLE with TSCAL/TZERO on all numeric cols + row 2 verification + error line=2.
    let mut fits_ascii2 = Vec::new();
    push_fits_header_cards(
        &mut fits_ascii2,
        &[
            "SIMPLE  =                    T",
            "BITPIX  =                    8",
            "NAXIS   =                    0",
        ],
    );
    push_fits_header_cards(
        &mut fits_ascii2,
        &[
            "XTENSION= 'TABLE   '",
            "BITPIX  =                    8",
            "NAXIS   =                    2",
            "NAXIS1  =                   48",
            "NAXIS2  =                    2",
            "PCOUNT  =                    0",
            "GCOUNT  =                    1",
            "TFIELDS =                    5",
            "TTYPE1  = 'OBJID   '",
            "TBCOL1  =                    1",
            "TFORM1  = 'A8      '",
            "TTYPE2  = 'RA      '",
            "TBCOL2  =                    9",
            "TFORM2  = 'F10.4   '",
            "TSCAL2  =                  2.0",
            "TZERO2  =                 10.0",
            "TTYPE3  = 'DEC     '",
            "TBCOL3  =                   19",
            "TFORM3  = 'F10.4   '",
            "TSCAL3  =                  0.5",
            "TZERO3  =                 -5.0",
            "TTYPE4  = 'Z       '",
            "TBCOL4  =                   29",
            "TFORM4  = 'F10.4   '",
            "TSCAL4  =                  0.5",
            "TZERO4  =                  0.25",
            "TTYPE5  = 'MAG     '",
            "TBCOL5  =                   39",
            "TFORM5  = 'F10.4   '",
            "TSCAL5  =                  2.0",
            "TZERO5  =                  1.0",
        ],
    );
    // Row 1: ID="ASC-1   ", RA=85 (180), Dec=-80 (-45), Z=2.0 (1.25), Mag=9.2 (19.4)
    // Row 2: ID="        " (None), RA=40 (90), Dec=70 (30), Z=0.5 (0.5), Mag="          " (None)
    fits_ascii2.extend_from_slice(b"ASC-1      85.0000  -80.0000    2.0000    9.2000");
    fits_ascii2.extend_from_slice(b"           40.0000   70.0000    0.5000          ");
    pad_fits_data_block(&mut fits_ascii2);
    let a2_cat = parse_fits_bytes(&fits_ascii2).unwrap();
    assert_eq!(a2_cat.objects.len(), 2);
    assert_eq!(a2_cat.objects[0].id.as_deref(), Some("ASC-1"));
    assert!((a2_cat.objects[0].ra_rad - CSV_TEST_RA_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((a2_cat.objects[0].dec_rad - CSV_TEST_DEC_DEG.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((a2_cat.objects[0].redshift - CSV_TEST_Z).abs() < ANGLE_CONV_EPS);
    assert!((a2_cat.objects[0].magnitude.unwrap() - CSV_TEST_MAG).abs() < ANGLE_CONV_EPS);
    assert!(a2_cat.objects[1].id.is_none());
    assert!((a2_cat.objects[1].ra_rad - 90.0_f64.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((a2_cat.objects[1].dec_rad - 30.0_f64.to_radians()).abs() < ANGLE_CONV_EPS);
    assert!((a2_cat.objects[1].redshift - 0.5).abs() < ANGLE_CONV_EPS);
    assert!(a2_cat.objects[1].magnitude.is_none());

    // Exact 2880-byte boundary check: 2879 bytes starting with "SIMPLE  " is still rejected.
    // Exact 2880-byte boundary check + U8 integer ID + row_len < cursor error.
    let mut fits_u8_id = Vec::new();
    push_fits_header_cards(
        &mut fits_u8_id,
        &[
            "SIMPLE  =                    T",
            "BITPIX  =                    8",
            "NAXIS   =                    0",
        ],
    );
    push_fits_header_cards(
        &mut fits_u8_id,
        &[
            "XTENSION= 'BINTABLE'",
            "BITPIX  =                    8",
            "NAXIS   =                    2",
            "NAXIS1  =                   25",
            "NAXIS2  =                    1",
            "PCOUNT  =                    0",
            "GCOUNT  =                    1",
            "TFIELDS =                    4",
            "TTYPE1  = 'ID      '",
            "TFORM1  = '1B      '",
            "TTYPE2  = 'RA      '",
            "TFORM2  = '1D      '",
            "TTYPE3  = 'DEC     '",
            "TFORM3  = '1D      '",
            "TTYPE4  = 'Z       '",
            "TFORM4  = '1D      '",
        ],
    );
    fits_u8_id.push(77u8);
    fits_u8_id.extend_from_slice(&180.0f64.to_be_bytes());
    fits_u8_id.extend_from_slice(&(-45.0f64).to_be_bytes());
    fits_u8_id.extend_from_slice(&1.25f64.to_be_bytes());
    pad_fits_data_block(&mut fits_u8_id);
    let u8_cat = parse_fits_bytes(&fits_u8_id).unwrap();
    assert_eq!(u8_cat.objects[0].id.as_deref(), Some("77"));

    // Row 2 error on ASCII TABLE reports line=2.
    let mut bad_ascii2 = fits_ascii2.clone();
    let r2_z_off = bad_ascii2.len() - 2880 + 48 + 28;
    bad_ascii2[r2_z_off..r2_z_off + 4].copy_from_slice(b"BAD ");
    let err_a2 = parse_fits_bytes(&bad_ascii2).unwrap_err();
    assert_eq!(err_a2.i18n_key(), "error.catalog.parse_line");
    assert_eq!(err_a2.i18n_params()[0], ("line", "2".to_string()));

    // Corrupt row_len < cursor triggers InvalidFormat.
    let bad_rowlen_fits = String::from_utf8_lossy(&fits_u8_id).replace(
        "NAXIS1  =                   25",
        "NAXIS1  =                   10",
    );
    assert_eq!(
        parse_fits_bytes(bad_rowlen_fits.as_bytes())
            .unwrap_err()
            .i18n_key(),
        "error.catalog.invalid_format"
    );

    let mut short_fits = vec![b' '; 2879];
    short_fits[..8].copy_from_slice(b"SIMPLE  ");
    assert_eq!(
        parse_fits_bytes(&short_fits).unwrap_err().i18n_key(),
        "error.catalog.invalid_format"
    );
    // Exact 2880-byte non-SIMPLE file tests `len < 2880 || !starts_with(SIMPLE)`.
    assert_eq!(
        parse_fits_bytes(&vec![b' '; 2880]).unwrap_err().i18n_key(),
        "error.catalog.invalid_format"
    );
}

#[test]
fn export_votable_xml_roundtrips_with_xml_escaping_and_optional_fields() {
    use uv_core::catalog::{Catalog, CatalogObject, export_catalog_votable_xml};

    let catalog = Catalog {
        name: "Test <Survey & \"Export\">".to_string(),
        objects: vec![
            CatalogObject {
                id: Some("QSO <A&B>".to_string()),
                ra_rad: 185.25_f64.to_radians(),
                dec_rad: (-12.5_f64).to_radians(),
                redshift: 2.345,
                magnitude: Some(19.12),
                parallax_mas: None,
                color_index: None,
            },
            CatalogObject {
                id: None,
                ra_rad: 42.0_f64.to_radians(),
                dec_rad: 8.75_f64.to_radians(),
                redshift: 0.41,
                magnitude: None,
                parallax_mas: None,
                color_index: None,
            },
        ],
    };

    let xml = export_catalog_votable_xml(&catalog);
    assert!(xml.contains("<VOTABLE version=\"1.3\""));
    assert!(xml.contains("QSO &lt;A&amp;B&gt;"));

    let parsed = parse_catalog(&xml, CatalogFormat::VoTableXml).unwrap();
    assert_eq!(parsed.objects.len(), 2);
    assert_eq!(parsed.objects[0].id.as_deref(), Some("QSO <A&B>"));
    assert!((parsed.objects[0].ra_rad - 185.25_f64.to_radians()).abs() < 1e-12);
    assert!((parsed.objects[0].dec_rad + 12.5_f64.to_radians()).abs() < 1e-12);
    assert!((parsed.objects[0].redshift - 2.345).abs() < 1e-12);
    assert!((parsed.objects[0].magnitude.unwrap() - 19.12).abs() < 1e-12);
    assert!(parsed.objects[1].id.is_none());
    assert!(parsed.objects[1].magnitude.is_none());
}

#[test]
fn parses_csv_beyond_one_million_objects() {
    use std::fmt::Write as _;

    const TARGET_COUNT: usize = 1_050_000;
    let mut csv = String::with_capacity(TARGET_COUNT * 24 + 32);
    csv.push_str("ra_deg,dec_deg,z\n");
    for i in 0..TARGET_COUNT {
        let ra = (i % 360) as f64 + 0.25;
        let dec = ((i % 120) as i32 - 60) as f64 + 0.5;
        let z = 0.05 + (i % 1000) as f64 * 0.002;
        let _ = writeln!(csv, "{ra:.2},{dec:.1},{z:.3}");
    }

    let parsed = parse_catalog(&csv, CatalogFormat::Csv).unwrap();
    assert_eq!(parsed.objects.len(), TARGET_COUNT);
    assert!(parsed.objects[0].id.is_none());
    assert!((parsed.objects[TARGET_COUNT - 1].redshift - (0.05 + 999.0 * 0.002)).abs() < 1e-6);
}

#[test]
fn parses_and_exports_binary_columnar_uvcol_and_arrow_ipc() {
    use uv_core::catalog::CatalogObject;
    use uv_core::columnar::{
        export_objects_arrow_ipc, export_objects_uvcol, parse_columnar_bytes, parse_uvcol_header,
    };

    let objs = [
        CatalogObject {
            id: Some("COL-1".to_string()),
            ra_rad: 120.5_f64.to_radians(),
            dec_rad: -23.25_f64.to_radians(),
            redshift: 0.42,
            magnitude: Some(18.75),
            parallax_mas: None,
            color_index: None,
        },
        CatalogObject {
            id: None,
            ra_rad: 359.75_f64.to_radians(),
            dec_rad: 41.0_f64.to_radians(),
            redshift: 1.85,
            magnitude: None,
            parallax_mas: None,
            color_index: None,
        },
    ];
    let refs: Vec<&CatalogObject> = objs.iter().collect();

    // UVC1 f64 roundtrip + 32-byte Byte-Range header offsets check.
    let uvc_f64 = export_objects_uvcol(&refs, false);
    let hdr = parse_uvcol_header(&uvc_f64[..32]).unwrap();
    assert_eq!(hdr.row_count, 2);
    assert!(!hdr.f32_coords);
    assert!(hdr.has_magnitude);
    assert!(hdr.has_ids);
    assert_eq!(hdr.ra_offset, 32);
    assert_eq!(hdr.dec_offset, 32 + 16);
    assert_eq!(hdr.z_offset, 32 + 32);

    let decoded_uvc = parse_columnar_bytes(&uvc_f64).unwrap();
    assert_eq!(decoded_uvc.objects.len(), 2);
    assert_eq!(decoded_uvc.objects[0].id.as_deref(), Some("COL-1"));
    assert!((decoded_uvc.objects[0].ra_rad - objs[0].ra_rad).abs() < 1e-12);
    assert!((decoded_uvc.objects[1].redshift - 1.85).abs() < 1e-12);
    assert!(decoded_uvc.objects[1].magnitude.is_none());

    // Compact f32 UVC1 roundtrip.
    let uvc_f32 = export_objects_uvcol(&refs, true);
    let decoded_f32 = parse_columnar_bytes(&uvc_f32).unwrap();
    assert_eq!(decoded_f32.objects.len(), 2);
    assert!((decoded_f32.objects[0].redshift - 0.42).abs() < 1e-6);

    // Standards-compliant Apache Arrow IPC File (ARROW1) roundtrip.
    let arrow_bytes = export_objects_arrow_ipc(&refs);
    assert!(arrow_bytes.starts_with(b"ARROW1"));
    let decoded_arrow = parse_columnar_bytes(&arrow_bytes).unwrap();
    assert_eq!(decoded_arrow.objects.len(), 2);
    assert!((decoded_arrow.objects[0].ra_rad - objs[0].ra_rad).abs() < 1e-12);
    assert!((decoded_arrow.objects[0].dec_rad - objs[0].dec_rad).abs() < 1e-12);
    assert!((decoded_arrow.objects[0].redshift - 0.42).abs() < 1e-12);
    assert!((decoded_arrow.objects[0].magnitude.unwrap() - 18.75).abs() < 1e-12);
    assert!(decoded_arrow.objects[1].magnitude.is_none());
}

#[test]
fn columnar_rejects_malformed_inputs_and_handles_leading_utf8_arrow_column() {
    use uv_core::catalog::CatalogObject;
    use uv_core::columnar::{
        export_objects_arrow_ipc, export_objects_uvcol, parse_arrow_ipc_bytes,
        parse_columnar_bytes, parse_uvcol_bytes,
    };

    // 1. UVC1 with overflowing/truncated ID length (u32::MAX) must return Err, never panic.
    let obj = CatalogObject {
        id: Some("OK".to_string()),
        ra_rad: 0.5,
        dec_rad: -0.2,
        redshift: 0.8,
        magnitude: None,
        parallax_mas: None,
        color_index: None,
    };
    let mut bad_uvc = export_objects_uvcol(&[&obj], false);
    let ids_off = u64::from_le_bytes(bad_uvc[24..32].try_into().unwrap()) as usize;
    bad_uvc[ids_off..ids_off + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(parse_uvcol_bytes(&bad_uvc).is_err());

    // Truncated UVC1 ID tail must return Err.
    let mut trunc_uvc = export_objects_uvcol(&[&obj], false);
    trunc_uvc.pop();
    assert!(parse_uvcol_bytes(&trunc_uvc).is_err());

    // 2. Arrow IPC with meta_len < 4 must return Err instead of panicking on meta_slice[0..4].
    let mut tiny_meta = Vec::new();
    tiny_meta.extend_from_slice(b"ARROW1\0\0");
    tiny_meta.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    tiny_meta.extend_from_slice(&2i32.to_le_bytes());
    tiny_meta.extend_from_slice(&[0, 0, 0, 0]);
    assert!(parse_arrow_ipc_bytes(&tiny_meta).is_err());

    // 3. Arrow IPC with negative buffer offset in RecordBatch must return Err.
    let mut neg_buf_arrow = export_objects_arrow_ipc(&[&obj]);
    let schema_len = i32::from_le_bytes(neg_buf_arrow[12..16].try_into().unwrap()) as usize;
    let rb_start = 8 + 8 + schema_len + 8;
    let rb_len =
        i32::from_le_bytes(neg_buf_arrow[rb_start - 4..rb_start].try_into().unwrap()) as usize;
    let rb_msg = &mut neg_buf_arrow[rb_start..rb_start + rb_len];
    let root_off = u32::from_le_bytes(rb_msg[0..4].try_into().unwrap()) as usize;
    let voff = i32::from_le_bytes(rb_msg[root_off..root_off + 4].try_into().unwrap());
    let msg_vt = (root_off as isize - voff as isize) as usize;
    let hdr_rel = u16::from_le_bytes(rb_msg[msg_vt + 8..msg_vt + 10].try_into().unwrap()) as usize;
    let hdr_slot = root_off + hdr_rel;
    let rb_pos =
        hdr_slot + u32::from_le_bytes(rb_msg[hdr_slot..hdr_slot + 4].try_into().unwrap()) as usize;
    let rb_voff = i32::from_le_bytes(rb_msg[rb_pos..rb_pos + 4].try_into().unwrap());
    let rb_vt = (rb_pos as isize - rb_voff as isize) as usize;
    let bufs_rel = u16::from_le_bytes(rb_msg[rb_vt + 8..rb_vt + 10].try_into().unwrap()) as usize;
    let bufs_slot = rb_pos + bufs_rel;
    let bufs_vec = bufs_slot
        + u32::from_le_bytes(rb_msg[bufs_slot..bufs_slot + 4].try_into().unwrap()) as usize;
    // Buffer #1 is the data buffer of column 0 (ra_deg); corrupt its offset to -8.
    let buf1_off = bufs_vec + 4 + 16;
    rb_msg[buf1_off..buf1_off + 8].copy_from_slice(&(-8i64).to_le_bytes());
    assert!(parse_columnar_bytes(&neg_buf_arrow).is_err());

    // 4. Arrow IPC with a leading Utf8 column (3 buffers: validity, offsets, data) must not shift RA/Dec/z.
    let arrow_with_utf8 = build_arrow_with_leading_utf8(45.0, -30.0, 1.25);
    let parsed = parse_arrow_ipc_bytes(&arrow_with_utf8).unwrap();
    assert_eq!(parsed.objects.len(), 1);
    assert!((parsed.objects[0].ra_rad - 45.0_f64.to_radians()).abs() < 1e-12);
    assert!((parsed.objects[0].dec_rad - (-30.0_f64).to_radians()).abs() < 1e-12);
    assert!((parsed.objects[0].redshift - 1.25).abs() < 1e-12);
}

fn build_arrow_with_leading_utf8(ra_deg: f64, dec_deg: f64, z: f64) -> Vec<u8> {
    fn align8(b: &mut Vec<u8>) {
        while !b.len().is_multiple_of(8) {
            b.push(0);
        }
    }
    fn push_vt(b: &mut Vec<u8>, words: &[u16]) -> usize {
        let p = b.len();
        for &w in words {
            b.extend_from_slice(&w.to_le_bytes());
        }
        while !b.len().is_multiple_of(4) {
            b.push(0);
        }
        p
    }
    fn patch_rel(b: &mut [u8], slot: usize, target: usize) {
        let rel = (target - slot) as u32;
        b[slot..slot + 4].copy_from_slice(&rel.to_le_bytes());
    }
    fn push_str(b: &mut Vec<u8>, s: &str) -> usize {
        let p = b.len();
        b.extend_from_slice(&(s.len() as u32).to_le_bytes());
        b.extend_from_slice(s.as_bytes());
        b.push(0);
        while !b.len().is_multiple_of(4) {
            b.push(0);
        }
        p
    }

    // Schema: [id: Utf8 (type_id=5), ra_deg: Float64, dec_deg: Float64, z: Float64]
    let mut sb = vec![0u8; 4];
    let msg_vt = push_vt(&mut sb, &[12, 20, 0, 4, 8, 12]);
    let schema_vt = push_vt(&mut sb, &[8, 8, 0, 4]);
    let field_vt = push_vt(&mut sb, &[12, 16, 4, 0, 8, 12]);
    let fp_vt = push_vt(&mut sb, &[6, 8, 4]);
    let empty_vt = push_vt(&mut sb, &[4, 4]);

    let msg_pos = sb.len();
    sb[0..4].copy_from_slice(&(msg_pos as u32).to_le_bytes());
    sb.extend_from_slice(&((msg_pos as i32) - (msg_vt as i32)).to_le_bytes());
    sb.push(1);
    sb.extend_from_slice(&[0; 3]);
    let hdr_slot = sb.len();
    sb.extend_from_slice(&[0; 4]);
    sb.extend_from_slice(&0i64.to_le_bytes());

    let schema_pos = sb.len();
    patch_rel(&mut sb, hdr_slot, schema_pos);
    sb.extend_from_slice(&((schema_pos as i32) - (schema_vt as i32)).to_le_bytes());
    let fields_slot = sb.len();
    sb.extend_from_slice(&[0; 4]);

    let fv_pos = sb.len();
    patch_rel(&mut sb, fields_slot, fv_pos);
    sb.extend_from_slice(&4u32.to_le_bytes());
    let f_base = sb.len();
    sb.resize(f_base + 16, 0);

    for (idx, (name, type_id)) in [("id", 5u8), ("ra_deg", 3u8), ("dec_deg", 3u8), ("z", 3u8)]
        .into_iter()
        .enumerate()
    {
        let fpos = sb.len();
        patch_rel(&mut sb, f_base + idx * 4, fpos);
        sb.extend_from_slice(&((fpos as i32) - (field_vt as i32)).to_le_bytes());
        let name_slot = sb.len();
        sb.extend_from_slice(&[0; 4]);
        sb.push(type_id);
        sb.extend_from_slice(&[0; 3]);
        let type_slot = sb.len();
        sb.extend_from_slice(&[0; 4]);

        let tpos = sb.len();
        patch_rel(&mut sb, type_slot, tpos);
        if type_id == 3 {
            sb.extend_from_slice(&((tpos as i32) - (fp_vt as i32)).to_le_bytes());
            sb.extend_from_slice(&2u16.to_le_bytes());
            sb.extend_from_slice(&[0; 2]);
        } else {
            sb.extend_from_slice(&((tpos as i32) - (empty_vt as i32)).to_le_bytes());
        }
        let npos = push_str(&mut sb, name);
        patch_rel(&mut sb, name_slot, npos);
    }
    align8(&mut sb);

    // Body: [utf8_offsets(8), utf8_data(8), ra(8), dec(8), z(8)] = 40 bytes.
    let mut body = Vec::new();
    body.extend_from_slice(&0i32.to_le_bytes());
    body.extend_from_slice(&2i32.to_le_bytes());
    body.extend_from_slice(b"Q1\0\0\0\0\0\0");
    body.extend_from_slice(&ra_deg.to_le_bytes());
    body.extend_from_slice(&dec_deg.to_le_bytes());
    body.extend_from_slice(&z.to_le_bytes());

    let mut rb = vec![0u8; 4];
    let rb_msg_vt = push_vt(&mut rb, &[12, 20, 0, 4, 8, 12]);
    let rb_vt = push_vt(&mut rb, &[10, 20, 4, 12, 16]);
    let rb_msg_pos = rb.len();
    rb[0..4].copy_from_slice(&(rb_msg_pos as u32).to_le_bytes());
    rb.extend_from_slice(&((rb_msg_pos as i32) - (rb_msg_vt as i32)).to_le_bytes());
    rb.push(3);
    rb.extend_from_slice(&[0; 3]);
    let rb_hdr_slot = rb.len();
    rb.extend_from_slice(&[0; 4]);
    rb.extend_from_slice(&(body.len() as i64).to_le_bytes());

    let rb_pos = rb.len();
    patch_rel(&mut rb, rb_hdr_slot, rb_pos);
    rb.extend_from_slice(&((rb_pos as i32) - (rb_vt as i32)).to_le_bytes());
    rb.extend_from_slice(&1i64.to_le_bytes());
    let nodes_slot = rb.len();
    rb.extend_from_slice(&[0; 4]);
    let bufs_slot = rb.len();
    rb.extend_from_slice(&[0; 4]);

    let nodes_vec = rb.len();
    patch_rel(&mut rb, nodes_slot, nodes_vec);
    rb.extend_from_slice(&4u32.to_le_bytes());
    for _ in 0..4 {
        rb.extend_from_slice(&1i64.to_le_bytes());
        rb.extend_from_slice(&0i64.to_le_bytes());
    }
    // 3 buffers for Utf8 + 2 buffers each for ra_deg, dec_deg, z = 9 buffers.
    let bufs: [(i64, i64); 9] = [
        (0, 0),
        (0, 8),
        (8, 2),
        (0, 0),
        (16, 8),
        (0, 0),
        (24, 8),
        (0, 0),
        (32, 8),
    ];
    let bufs_vec = rb.len();
    patch_rel(&mut rb, bufs_slot, bufs_vec);
    rb.extend_from_slice(&(bufs.len() as u32).to_le_bytes());
    for (off, len) in bufs {
        rb.extend_from_slice(&off.to_le_bytes());
        rb.extend_from_slice(&len.to_le_bytes());
    }
    align8(&mut rb);

    let mut out = Vec::new();
    out.extend_from_slice(b"ARROW1\0\0");
    out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    out.extend_from_slice(&(sb.len() as i32).to_le_bytes());
    out.extend_from_slice(&sb);
    out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    out.extend_from_slice(&(rb.len() as i32).to_le_bytes());
    out.extend_from_slice(&rb);
    out.extend_from_slice(&body);
    out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out
}
