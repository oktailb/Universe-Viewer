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

## Pistes futures (V4)

- [ ] **Connecteur binaire Apache Arrow / GeoParquet** pour streaming colonnaire ultra-rapide sur archives $10^8$–$10^9$ objets.
- [ ] **Bindings Python (`PyO3`)** autour de `uv-core` pour scripts d'analyse notebook et reproductibilité directe depuis Python/Astropy.
- [ ] **Instancing WebGL2 / WebGPU & LOD GPU** pour porter le plafond d'affichage interactif au-delà de $10^7$ points simultanés.
