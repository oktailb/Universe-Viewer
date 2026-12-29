//! Catalog ingestion, deduplication, random-catalog loading, and text/XML/JSON export.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;

use uv_core::catalog::{Catalog, CatalogObject, parse_catalog, parse_fits_bytes};
use uv_core::columnar::{is_columnar_magic, parse_columnar_bytes};
use uv_core::geometry::CompactTopologyConfig;

use crate::types::digest_id_128;
use crate::{
    ERR_NO_CATALOG, ERR_SERIALIZE, FORMAT_ARROW, FORMAT_FITS, FORMAT_UVCOL, SLOT_A,
    SPATIAL_COSMOLOGY, SPATIAL_GALACTIC_PC, TOPO_FLAT_TORUS, TOPO_NONE, TOPO_POINCARE_S3,
    UniverseSession, parse_format_key,
};

fn strip_ascii_ws_lower(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn extract_hip_digits(compact: &str) -> Option<&str> {
    let digits = compact.strip_prefix("hip").unwrap_or(compact);
    if !digits.is_empty() && digits.len() <= 6 && digits.bytes().all(|b| b.is_ascii_digit()) {
        let trimmed = digits.trim_start_matches('0');
        return Some(if trimmed.is_empty() { "0" } else { trimmed });
    }
    None
}

fn normalize_deep_sky_key(compact: &str) -> Option<String> {
    for prefix in ["ngc", "ic", "m"] {
        if let Some(rest) = compact.strip_prefix(prefix)
            && !rest.is_empty()
            && rest.len() <= 5
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            let trimmed = rest.trim_start_matches('0');
            let num = if trimmed.is_empty() { "0" } else { trimmed };
            return Some(format!("{prefix}{num}"));
        }
    }
    None
}

fn catalog_id_matches_exact(
    candidate: &str,
    query_lower: &str,
    query_compact: &str,
    query_hip: Option<&str>,
    query_ds: Option<&str>,
) -> bool {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.eq_ignore_ascii_case(query_lower) {
        return true;
    }
    let cand_compact = strip_ascii_ws_lower(trimmed);
    if cand_compact == query_compact {
        return true;
    }
    if let Some(q_digits) = query_hip
        && extract_hip_digits(&cand_compact) == Some(q_digits)
    {
        return true;
    }
    if let Some(q_ds) = query_ds
        && normalize_deep_sky_key(&cand_compact).as_deref() == Some(q_ds)
    {
        return true;
    }
    false
}

fn detect_spatial_mode(catalog: &Catalog) -> &'static str {
    if !catalog.objects.is_empty()
        && catalog.objects.iter().any(|o| o.parallax_mas.is_some())
        && catalog.objects.iter().all(|o| o.redshift == 0.0)
    {
        SPATIAL_GALACTIC_PC
    } else {
        SPATIAL_COSMOLOGY
    }
}

impl UniverseSession {
    pub(super) fn store_catalog(&mut self, catalog: Catalog) -> usize {
        let count = catalog.objects.len();
        self.spatial_mode = detect_spatial_mode(&catalog).to_string();
        self.tile_registry.clear();
        self.catalog = Some(catalog);
        self.invalidate_all_caches();
        count
    }

    pub(super) fn merge_catalog(&mut self, mut incoming: Catalog) -> usize {
        if let Some(existing) = self.catalog.as_mut() {
            existing.objects.append(&mut incoming.objects);
            let total = existing.objects.len();
            self.spatial_mode = detect_spatial_mode(existing).to_string();
            self.invalidate_all_caches();
            return total;
        }
        self.store_catalog(incoming)
    }

    pub(super) fn merge_catalog_dedup(&mut self, mut incoming: Catalog) -> usize {
        let Some(existing) = self.catalog.as_mut() else {
            return self.store_catalog(incoming);
        };
        let has_incoming_ids = incoming.objects.iter().any(|o| {
            o.id.as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty())
        });
        if !has_incoming_ids {
            existing.objects.append(&mut incoming.objects);
        } else {
            let mut seen_digests: HashSet<(u64, u64)> =
                HashSet::with_capacity(existing.objects.len());
            for obj in &existing.objects {
                if let Some(id_str) = obj.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    seen_digests.insert(digest_id_128(id_str));
                }
            }
            existing.objects.reserve(incoming.objects.len());
            for obj in incoming.objects {
                if let Some(id_str) = obj.id.as_deref().map(str::trim).filter(|s| !s.is_empty())
                    && !seen_digests.insert(digest_id_128(id_str))
                {
                    continue;
                }
                existing.objects.push(obj);
            }
        }
        let total = existing.objects.len();
        self.spatial_mode = detect_spatial_mode(existing).to_string();
        self.invalidate_all_caches();
        total
    }

    /// Drops cached distances, lookback times, and 4D embeddings for `slot` to reclaim WASM RAM.
    pub fn release_slot_cache_key(&self, slot: &str) -> Result<(), &'static str> {
        self.slot_cache(slot)?.borrow_mut().invalidate();
        Ok(())
    }

    /// Finds the first object index in the active catalog whose ID matches `query`
    /// (case-insensitive, ignoring whitespace, normalizing `HIP`/`NGC`/`IC`/`M` prefixes).
    pub fn find_object_index_key(&self, query: &str) -> Option<usize> {
        let catalog = self.catalog.as_ref()?;
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return None;
        }
        let query_lower = trimmed.to_ascii_lowercase();
        let query_compact = strip_ascii_ws_lower(trimmed);
        let query_hip = extract_hip_digits(&query_compact);
        let query_ds = normalize_deep_sky_key(&query_compact);
        catalog.objects.iter().position(|obj| {
            obj.id.as_deref().is_some_and(|id| {
                catalog_id_matches_exact(
                    id,
                    &query_lower,
                    &query_compact,
                    query_hip,
                    query_ds.as_deref(),
                )
            })
        })
    }

    /// Returns up to `limit` unique catalog object IDs matching `query` (prefix matches first,
    /// then substring matches). Stops early once `limit` prefix matches are found.
    pub fn search_object_ids_key(&self, query: &str, limit: usize) -> Vec<String> {
        let Some(catalog) = self.catalog.as_ref() else {
            return Vec::new();
        };
        let trimmed = query.trim();
        if trimmed.is_empty() || limit == 0 {
            return Vec::new();
        }
        let cap = limit.min(50);
        let query_lower = trimmed.to_ascii_lowercase();
        let query_compact = strip_ascii_ws_lower(trimmed);
        let query_ds = normalize_deep_sky_key(&query_compact);
        let mut prefix_hits: Vec<String> = Vec::with_capacity(cap);
        let mut substr_hits: Vec<String> = Vec::with_capacity(cap);
        let mut seen: HashSet<String> = HashSet::new();

        for obj in &catalog.objects {
            let Some(raw_id) = obj.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            let cand_lower = raw_id.to_ascii_lowercase();
            let cand_compact = strip_ascii_ws_lower(raw_id);
            let cand_ds = normalize_deep_sky_key(&cand_compact);
            let is_ds_prefix = query_ds
                .as_deref()
                .zip(cand_ds.as_deref())
                .is_some_and(|(q, c)| c.starts_with(q));
            let is_prefix = cand_lower.starts_with(&query_lower)
                || cand_compact.starts_with(&query_compact)
                || is_ds_prefix;
            let is_substr = is_prefix
                || cand_lower.contains(&query_lower)
                || cand_compact.contains(&query_compact);
            if !is_substr {
                continue;
            }
            if is_prefix {
                if seen.insert(raw_id.to_string()) {
                    prefix_hits.push(raw_id.to_string());
                    if prefix_hits.len() >= cap {
                        break;
                    }
                }
            } else if substr_hits.len() < cap && seen.insert(raw_id.to_string()) {
                substr_hits.push(raw_id.to_string());
            }
        }
        for hit in substr_hits {
            if prefix_hits.len() >= cap {
                break;
            }
            prefix_hits.push(hit);
        }
        prefix_hits
    }

    /// Parses and stores a catalog in session memory (native-testable core).
    pub fn load_catalog_key(&mut self, raw: &str, format: &str) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        Ok(self.store_catalog(catalog))
    }

    /// Parses and stores a catalog slice strictly for global statistical diagnostics (`self.catalog`)
    /// without clearing active camera tiles (`self.tile_registry`).
    pub fn load_diagnostic_catalog_key(
        &mut self,
        raw: &str,
        format: &str,
    ) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        let count = catalog.objects.len();
        self.catalog = Some(catalog);
        self.cache_a.borrow_mut().invalidate();
        self.cache_b.borrow_mut().invalidate();
        Ok(count)
    }

    /// Parses and appends objects to the active session catalog (native-testable core).
    pub fn append_catalog_key(&mut self, raw: &str, format: &str) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        Ok(self.merge_catalog(catalog))
    }

    /// Parses a catalog slice and merges only non-duplicate object IDs into the active catalog.
    pub fn append_catalog_dedup_key(
        &mut self,
        raw: &str,
        format: &str,
    ) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        Ok(self.merge_catalog_dedup(catalog))
    }

    pub(super) fn parse_catalog_bytes_shared(
        bytes: &[u8],
        format: &str,
    ) -> Result<Catalog, &'static str> {
        if format.trim().eq_ignore_ascii_case(FORMAT_FITS) {
            return parse_fits_bytes(bytes).map_err(|err| err.i18n_key());
        }
        let fmt_lower = format.trim().to_ascii_lowercase();
        if fmt_lower == FORMAT_UVCOL || fmt_lower == FORMAT_ARROW || is_columnar_magic(bytes) {
            return parse_columnar_bytes(bytes).map_err(|err| err.i18n_key());
        }
        let fmt = parse_format_key(format)?;
        let raw = String::from_utf8_lossy(bytes);
        parse_catalog(&raw, fmt).map_err(|err| err.i18n_key())
    }

    /// Parses and stores a binary or text catalog buffer in session memory (native-testable core).
    ///
    /// Non-FITS text inputs use lossy UTF-8 decoding so legacy ISO-8859-1 astronomical tables
    /// (such as VizieR VOTables containing Latin-1 flag bytes) load cleanly like `File.text()`.
    pub fn load_catalog_bytes_key(
        &mut self,
        bytes: &[u8],
        format: &str,
    ) -> Result<usize, &'static str> {
        let catalog = Self::parse_catalog_bytes_shared(bytes, format)?;
        Ok(self.store_catalog(catalog))
    }

    /// Parses and stores an external random baseline catalog $R$ for masked two-point
    /// correlation diagnostics (native-testable core).
    pub fn load_random_catalog_key(
        &mut self,
        raw: &str,
        format: &str,
    ) -> Result<usize, &'static str> {
        let fmt = parse_format_key(format)?;
        let catalog = parse_catalog(raw, fmt).map_err(|err| err.i18n_key())?;
        let count = catalog.objects.len();
        self.random_catalog = Some(catalog);
        Ok(count)
    }

    /// Parses and stores an external random baseline catalog $R$ from raw bytes or FITS.
    pub fn load_random_catalog_bytes_key(
        &mut self,
        bytes: &[u8],
        format: &str,
    ) -> Result<usize, &'static str> {
        let catalog = Self::parse_catalog_bytes_shared(bytes, format)?;
        let count = catalog.objects.len();
        self.random_catalog = Some(catalog);
        Ok(count)
    }

    /// Clears any loaded external random catalog $R$.
    pub fn clear_random_catalog_key(&mut self) {
        self.random_catalog = None;
    }

    /// Exports the active catalog (or masked selection when `mask` is non-empty) as RFC-4180 CSV
    /// (`id,ra_deg,dec_deg,z,mag`), ready for local download or IndexedDB caching.
    pub fn export_catalog_csv_key(&self, mask: &[u8]) -> Result<String, &'static str> {
        let selected = self.selected_objects(mask)?;
        Ok(Self::write_catalog_csv_slice(&selected, true))
    }

    /// Exports a bounded slice `[start .. start + limit)` of the catalog or masked selection as
    /// RFC-4180 CSV so multi-million catalogs can stream without overflowing JS string limits.
    pub fn export_catalog_csv_range_key(
        &self,
        mask: &[u8],
        start: usize,
        limit: usize,
        include_header: bool,
    ) -> Result<String, &'static str> {
        let selected = self.selected_objects(mask)?;
        let from = start.min(selected.len());
        let to = from.saturating_add(limit).min(selected.len());
        Ok(Self::write_catalog_csv_slice(
            &selected[from..to],
            include_header,
        ))
    }

    fn write_catalog_csv_slice(selected: &[&CatalogObject], include_header: bool) -> String {
        let header_len = if include_header { 24 } else { 0 };
        let mut out = String::with_capacity(selected.len() * 48 + header_len);
        if include_header {
            out.push_str("id,ra_deg,dec_deg,z,mag\n");
        }
        for obj in selected {
            if let Some(id) = obj.id.as_deref() {
                if id.contains([',', '"', '\r', '\n']) {
                    out.push('"');
                    for ch in id.chars() {
                        if ch == '"' {
                            out.push_str("\"\"");
                        } else {
                            out.push(ch);
                        }
                    }
                    out.push('"');
                } else {
                    out.push_str(id);
                }
            }
            let ra_deg = obj.ra_rad.to_degrees().rem_euclid(360.0);
            let dec_deg = obj.dec_rad.to_degrees();
            let _ = write!(out, ",{ra_deg},{dec_deg},{},", obj.redshift);
            if let Some(mag) = obj.magnitude {
                let _ = writeln!(out, "{mag}");
            } else {
                out.push('\n');
            }
        }
        out
    }

    /// Exports the active catalog (or masked selection when `mask` is non-empty) as IVOA VOTable 1.3 XML.
    pub fn export_catalog_votable_xml_key(&self, mask: &[u8]) -> Result<String, &'static str> {
        let selected = self.selected_objects(mask)?;
        let name = self
            .catalog
            .as_ref()
            .map(|c| c.name.as_str())
            .unwrap_or("universe_viewer_catalog");
        Ok(uv_core::catalog::export_objects_votable_xml(
            name, &selected,
        ))
    }

    /// Exports the active catalog (or masked selection when `mask` is non-empty) as structured JSON
    /// containing active slot A model metadata + selected object array `(id, ra_deg, dec_deg, redshift, magnitude)`.
    pub fn export_catalog_json_key(&self, mask: &[u8]) -> Result<String, &'static str> {
        let catalog = self.catalog.as_ref().ok_or(ERR_NO_CATALOG)?;
        let selected = self.selected_objects(mask)?;
        let model_a = self.slot_model(SLOT_A)?;
        let mut parameters = BTreeMap::new();
        for spec in model_a.parameters() {
            if let Ok(val) = model_a.get_parameter(&spec.id) {
                parameters.insert(spec.id.clone(), val);
            }
        }
        let topology_str = match self.topology {
            CompactTopologyConfig::None => TOPO_NONE,
            CompactTopologyConfig::FlatTorus3 { .. } => TOPO_FLAT_TORUS,
            CompactTopologyConfig::PoincareDodecahedron => TOPO_POINCARE_S3,
        };
        uv_core::catalog::export_objects_json(
            &catalog.name,
            catalog.objects.len(),
            uv_core::catalog::CatalogJsonModelMetadata {
                id: model_a.id().to_string(),
                geometry: self.slot_geometry_key(SLOT_A)?.to_string(),
                radial_mode: self.radial_mode.clone(),
                topology: topology_str.to_string(),
                parameters,
            },
            &selected,
        )
        .map_err(|_| ERR_SERIALIZE)
    }
}
