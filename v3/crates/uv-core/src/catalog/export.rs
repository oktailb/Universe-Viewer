//! XML entity utilities and VOTable / JSON catalog exporters.

use serde::Serialize;

use super::{Catalog, CatalogObject};

pub(super) fn unescape_xml_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn push_xml_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
}

/// Serializes a slice of astronomical objects into an IVOA VOTable 1.3 XML document.
///
/// Coordinates are written in ICRS degrees (`RA` in `[0, 360)`, `Dec` in `[-90, 90]`)
/// alongside dimensionless redshift `z` and optional apparent magnitude `mag`.
pub fn export_objects_votable_xml(table_name: &str, objects: &[&CatalogObject]) -> String {
    use std::fmt::Write as _;

    let safe_name = if table_name.trim().is_empty() {
        "universe_viewer_catalog"
    } else {
        table_name.trim()
    };
    let mut out = String::with_capacity(objects.len() * 96 + 512);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<VOTABLE version=\"1.3\" xmlns=\"http://www.ivoa.net/xml/VOTable/v1.3\">\n");
    out.push_str("  <RESOURCE type=\"results\">\n");
    out.push_str("    <TABLE name=\"");
    push_xml_escaped(&mut out, safe_name);
    out.push_str("\">\n");
    out.push_str(
        "      <FIELD ID=\"id\" name=\"id\" ucd=\"meta.id;meta.main\" datatype=\"char\" arraysize=\"*\"/>\n",
    );
    out.push_str(
        "      <FIELD ID=\"ra\" name=\"ra\" ucd=\"pos.eq.ra;meta.main\" unit=\"deg\" datatype=\"double\"/>\n",
    );
    out.push_str(
        "      <FIELD ID=\"dec\" name=\"dec\" ucd=\"pos.eq.dec;meta.main\" unit=\"deg\" datatype=\"double\"/>\n",
    );
    out.push_str("      <FIELD ID=\"z\" name=\"z\" ucd=\"src.redshift\" datatype=\"double\"/>\n");
    out.push_str(
        "      <FIELD ID=\"mag\" name=\"mag\" ucd=\"phot.mag\" unit=\"mag\" datatype=\"double\"/>\n",
    );
    out.push_str("      <DATA>\n        <TABLEDATA>\n");
    for obj in objects {
        out.push_str("          <TR>");
        if let Some(id) = obj.id.as_deref() {
            out.push_str("<TD>");
            push_xml_escaped(&mut out, id);
            out.push_str("</TD>");
        } else {
            out.push_str("<TD/>");
        }
        let ra_deg = obj.ra_rad.to_degrees().rem_euclid(360.0);
        let dec_deg = obj.dec_rad.to_degrees();
        let _ = write!(
            out,
            "<TD>{ra_deg}</TD><TD>{dec_deg}</TD><TD>{}</TD>",
            obj.redshift
        );
        if let Some(mag) = obj.magnitude {
            let _ = write!(out, "<TD>{mag}</TD>");
        } else {
            out.push_str("<TD/>");
        }
        out.push_str("</TR>\n");
    }
    out.push_str("        </TABLEDATA>\n      </DATA>\n    </TABLE>\n  </RESOURCE>\n</VOTABLE>\n");
    out
}

/// Serializes an entire [`Catalog`] into an IVOA VOTable 1.3 XML document.
pub fn export_catalog_votable_xml(catalog: &Catalog) -> String {
    let refs: Vec<&CatalogObject> = catalog.objects.iter().collect();
    export_objects_votable_xml(&catalog.name, &refs)
}

/// Active model metadata recorded alongside exported catalog JSON selections.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogJsonModelMetadata {
    /// Active cosmological model identifier.
    pub id: String,
    /// Metric geometry tag (`"flat"`, `"closed"`, or `"open"`).
    pub geometry: String,
    /// Active radial distance convention (`"comoving"` or `"angular_diameter"`).
    pub radial_mode: String,
    /// Active compact quotient topology (`"none"`, `"flat_torus"`, `"poincare_s3"`).
    pub topology: String,
    /// Live scalar parameters mapped by ID.
    pub parameters: std::collections::BTreeMap<String, f64>,
}

/// Serializes selected [`CatalogObject`] entries plus active model metadata into pretty JSON.
pub fn export_objects_json(
    catalog_name: &str,
    total_count: usize,
    model: CatalogJsonModelMetadata,
    objects: &[&CatalogObject],
) -> Result<String, serde_json::Error> {
    #[derive(Serialize)]
    struct JsonCatalogObject {
        id: Option<String>,
        ra_deg: f64,
        dec_deg: f64,
        redshift: f64,
        magnitude: Option<f64>,
    }

    #[derive(Serialize)]
    struct JsonCatalogExport<'a> {
        catalog_name: &'a str,
        selected_count: usize,
        total_count: usize,
        model: CatalogJsonModelMetadata,
        objects: Vec<JsonCatalogObject>,
    }

    let payload = JsonCatalogExport {
        catalog_name,
        selected_count: objects.len(),
        total_count,
        model,
        objects: objects
            .iter()
            .map(|obj| JsonCatalogObject {
                id: obj.id.clone(),
                ra_deg: obj.ra_rad.to_degrees().rem_euclid(360.0),
                dec_deg: obj.dec_rad.to_degrees(),
                redshift: obj.redshift,
                magnitude: obj.magnitude,
            })
            .collect(),
    };
    serde_json::to_string_pretty(&payload)
}
