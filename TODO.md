# TODO — Suivi technique (Universe Viewer V3)

Tout le chantier **Streaming tuilé & LOD caméra (HEALPix × Δz, LRU à hystérésis, cache OPFS/IndexedDB daté et intégrité statistique)** vient d'être implémenté, validé et intégré sur `master`.

---

## 1. Indexation spatiale invariante & gestionnaire de tuiles (`uv-core`, `uv-wasm`) — Terminé

- [x] **Schéma `CatalogTileKey`** (`source_id`, `filters_hash`, `healpix_order`, `pix_id`, `z_shell_idx`, `lod_tier`) en coordonnées observées $(RA, Dec, z)$ dans [`uv_core::tiles`](v3/crates/uv-core/src/tiles.rs).
- [x] **Utilitaires HEALPix RING & planificateur frustum** (`ang2pix_ring`, `pix2ang_ring`, `query_disc_ring`, `plan_camera_tiles`) configurables via `v3/config/numerics.json` (`TileConfig`).
- [x] **Registre multi-tuiles `TileRegistry`** dans [`uv_wasm::tile_registry`](v3/crates/uv-wasm/src/tile_registry.rs) avec cache indépendant par tuile et par slot A/B, *clipping* exact sur pixel HEALPix et coquille $\Delta z$.

---

## 2. Ordonnanceur de streaming & boucle caméra (`v3/web`) — Terminé

- [x] **Workflow Step 1 (Source & Filtres) → Step 2 (Caméra Live)** dans `onlineCatalogWindow.ts` & `main.ts` (« Explorer à la volée (tuiles caméra) » + stats live).
- [x] **Planificateur FoV / Zoom (`tileScheduler.ts`)** : priorisation LOD 0 grossier puis détail fin du centre vers la périphérie.
- [x] **Contrôle réseau TAP / HTTP** : *debounce* 150 ms sur mouvement caméra, file bornée (max 3 requêtes), annulation `AbortController` hors enveloppe $R_{\mathrm{keep}}$, backoff sur 429/503 et connecteur optionnel HiPS/CSV statique.

---

## 3. Déchargement mémoire avec marge d'hystérésis (`uv-wasm`, `renderer`) — Terminé

- [x] **Double enveloppe d'hystérésis** $R_{\mathrm{keep}} = 1.45 R_{\mathrm{load}}$ (angulaire et radiale).
- [x] **Cache LRU borné en mémoire** (`evict_tiles_lru`, plafond `max_resident_objects` / `max_gpu_points`) avec éviction automatique des tuiles les plus anciennes hors $R_{\mathrm{keep}}$.

---

## 4. Cache persistant, datation & vérification des mises à jour (`v3/web`) — Terminé

- [x] **Stockage binaire tuile (`tileCache.ts`)** : `OPFS` primaire avec fallback `IndexedDB`, compression `gzip` et métadonnées (`fetchedAtMs`, `ttlMs`, `releaseTag`).
- [x] **Contrôle périodique de version par source** (`verifySourceVersionIfDue`) avec TTL long (30 j) sur *Data Releases* figées et TTL court (6 h) sur catalogues évolutifs (SIMBAD), invalidation sélective par source.

---

## 5. Intégrité scientifique des diagnostics en mode tuilé (`uv-core`, `web`) — Terminé

- [x] **Garde-fou explicite UI & PDF** (`diagnosticsWindow.ts`, `reportExport.ts`) bloquant $N(z)$, $V/V_{\max}$ et $\xi(r)$ sur sous-ensemble FoV/LOD partiel, accompagné du chargement d'un **échantillon stratifié tout-ciel ($4\pi$)** dédié via `load_diagnostic_catalog` sans écraser les tuiles caméra.

---

## 6. Optimisations V4 — Flux colonnaires, GPU instancié & Python — Terminé

- [x] **Codecs binaires colonnaires & Byte-Range HTTP** (`UVC1` SoA en-tête 32 o + Apache Arrow IPC `ARROW1` en Rust pur dans [`uv_core::columnar`](v3/crates/uv-core/src/columnar.rs), auto-détection magique `uv-wasm`, connecteur `Range: bytes=...` dans `onlineCatalogs.ts` / `tileScheduler.ts`).
- [x] **Cache VBO GPU multi-tuiles, *frustum culling* & LOD WebGL2 instancié** (`TileGpuPayloadHandle` zéro-copie dans `uv-wasm`, transfert delta par tuile dans `main.ts` / `wasmClient.ts`, `extractFrustumPlanes` + `sphereIntersectsFrustum` + `computeTileLodStride` + `gl.drawArraysInstanced` dans [`renderer/index.ts`](v3/web/src/renderer/index.ts)).
- [x] **Bindings Python & passerelle FFI C-ABI** ([`uv-ffi`](v3/crates/uv-ffi/src/lib.rs), crate [`uv-py`](v3/crates/uv-py/src/lib.rs) PyO3/`maturin`, package Python [`universe_viewer`](v3/python/universe_viewer/__init__.py) avec fallback `ctypes` zéro-dépendance + suite [`unittest`](v3/python/tests/test_python_bindings.py)).

---

## Pistes futures (V4+)

- [ ] **Connecteur GeoParquet natif** (compression Snappy/Zstd + lecture des groupes de lignes *Row Groups* par plages HTTP).
- [ ] **Backend WebGPU compute & tri hiérarchique GPU** (*prefix-sum* / *screen-space splatting* sur GPU).
- [ ] **Publication automatisée PyPI** de wheels précompilées `maturin` multi-plateformes (`uv-py`).
