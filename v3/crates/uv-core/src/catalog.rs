//! Représentation des catalogues astronomiques et parseurs (ASCII, CSV, IVOA VOTable).

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("format de catalogue invalide : {0}")]
    InvalidFormat(String),

    #[error("colonne requise manquante : {0}")]
    MissingColumn(String),

    #[error("erreur de parsing à la ligne {line} : {message}")]
    ParseLine { line: usize, message: String },
}

/// Format d'entrée supporté.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CatalogFormat {
    /// Format historique (RA Dec z en radians ou degrés, point ou virgule décimale).
    AsciiLegacy,
    /// CSV avec en-têtes (RA, Dec, z, mag optionnelle).
    Csv,
    /// Format standard IVOA VOTable (VizieR, SDSS, DESI, Gaia).
    VoTableXml,
}

/// Objet astronomique minimal (coordonnées ICRS/J2000 en radians + redshift).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogObject {
    pub id: Option<String>,
    /// Ascension droite en radians `[0, 2π)`.
    pub ra_rad: f64,
    /// Déclinaison en radians `[-π/2, +π/2]`.
    pub dec_rad: f64,
    /// Décalage spectral (redshift) z.
    pub redshift: f64,
    /// Magnitude apparente (optionnelle).
    pub magnitude: Option<f64>,
}

/// Catalogue complet en mémoire.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub name: String,
    pub objects: Vec<CatalogObject>,
}

/// Parse un catalogue depuis une chaîne selon le format indiqué.
pub fn parse_catalog(_input: &str, _format: CatalogFormat) -> Result<Catalog, CatalogError> {
    todo!("Implémenter les parseurs ASCII, CSV et VOTable XML")
}
