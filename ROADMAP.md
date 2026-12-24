# Universe Viewer — ROADMAP (V3 → V4)

## 1. Socle acquis (V3.2 opérationnelle)

La base scientifique, WASM, WebGL2 et de streaming out-of-core de **Universe Viewer V3** (`v3/`) est complète, validée et déployable :

- **Cœur scientifique Rust pur (`v3/crates/uv-core`)** :
  - **13 modèles intégrés**, presets externes (`vsl.json`, `bounce_torsion.json`, `mond_effective.json`) et évaluateur live **Sandbox** (`CustomEquationModel`) avec couplage exact $c(z)$ dans $D_C(z)$, facteur de violation d'Etherington $\eta(z)$, variable transverse `dm` et traçabilité FLRW (UI & PDF).
  - **Cosmographie 4D & topologies compactes** : plongement exact ($S^3 \subset \mathbb{R}^4$, $H^3 \subset \mathbb{R}^{3,1}$, $\mathbb{R}^3$), projections 3D, 6 vues orthogonales, hypercube 4D, distances géodésiques exactes, bascule radiale $d_C(z)/d_A(z)$, filtre d'époque $[t_{L,\min}, t_{L,\max}]$, cône isotrope $S^2$ (avec $\sigma_v$), et topologies **tore plat $T^3$** / **dodécaèdre de Poincaré $S^3/I^*$**.
  - **Diagnostics statistiques & plan des paramètres** : $(\Omega_m, \Omega_\Lambda)$, test radial $V/V_{\max}$ (géométrique et Schmidt 1968), corrélations $\xi(r)$ et $\xi(r_\perp, r_\parallel)$ (projection tangente géodésique exacte, jackknife 8 secteurs, sélection lissée $S(z)$ et catalogue aléatoire externe $R$).
  - **Indexation spatiale HEALPix RING (`uv_core::tiles`)** : clés cosmologiquement invariantes $(RA, Dec, z)$ (`CatalogTileKey`), `ang2pix_ring` / `pix2ang_ring` / `query_disc_ring` et planification frustum/zoom avec double marge d'hystérésis $R_{\mathrm{keep}} > R_{\mathrm{load}}$ externalisée dans `v3/config/numerics.json`.
- **Passerelle WASM (`v3/crates/uv-wasm`) & Interface Web (`v3/web`)** :
  - **Mode streaming caméra HEALPix × Δz à la volée** (*Step 1 : Source & Filtres → Step 2 : Caméra Live* via `tileScheduler.ts`) : registre multi-tuiles `TileRegistry` à cache indépendant par slot A/B, *clipping* disjoint sans doublons aux frontières, éviction LRU hors $R_{\mathrm{keep}}$, file HTTP bornée + annulation hors champ, connecteur HiPS/CSV statique optionnel.
  - **Cache persistant daté (`tileCache.ts`)** : stockage binaire compressé `OPFS` + fallback `IndexedDB`, TTL différencié *Data Releases* figées vs sources évolutives (SIMBAD), vérification périodique légère de version et réinitialisation complète (`Reset sync & cache`).
  - **Intégrité scientifique en mode tuilé** : garde-fou explicite UI & PDF sur $N(z)$, $V/V_{\max}$, $\xi$ + échantillonnage stratifié tout-ciel ($4\pi$) indépendant du cache caméra (`load_diagnostic_catalog`).
  - **Imports & exports massifs** : 11 sources en ligne sans compte (SDSS DR17, CDS TAPVizieR, DESI DR1, SIMBAD, Gaia DR3), bisection adaptative récursive, export CSV en flux segmenté `.csv.gz`, VOTable, JSON, PNG, SVG et rapport PDF.

---

## 2. Optimisations V4 livrées — Flux colonnaires, GPU instancié & Python

- **Flux binaires colonnaires & *Byte-Range* (`v3/crates/uv-core/src/columnar.rs`, `v3/web/src/onlineCatalogs.ts`)** : encodeur/décodeur Rust pur **`UVC1`** (en-tête 32 octets compatible `Range: bytes=0-31`) et **Apache Arrow IPC (`ARROW1`)** sans dépendance externe, auto-détection magique côté WASM et ingestion de tuiles pré-découpées sans parsing CSV/SQL.
- **Cache VBO multi-tuiles, *frustum culling* & LOD GPU WebGL2 (`v3/crates/uv-wasm`, `v3/web/src/renderer/index.ts`, `main.ts`)** : descripteurs de révision par tuile, payloads transférables zéro-copie via Web Worker, éviction/mise à jour différentielle des VBO par tuile, tests de sphère englobante sur les 6 plans du frustum et sous-échantillonnage dynamique par pas (*stride* matériel instancié `gl.drawArraysInstanced`).
- **Passerelle FFI & écosystème Python (`v3/crates/uv-ffi`, `v3/crates/uv-py`, `v3/python/universe_viewer`)** : bibliothèque partagée C-ABI `uv-ffi`, extension native `PyO3` / `maturin` (`uv-py`), et package `universe_viewer` exposant modèles cosmologiques, lots $D_C(z)$, HEALPix RING et conversion binaire `UVC1` ↔ Arrow IPC avec parité numérique exacte.

---

## 3. Horizons V4+

- **Lecture GeoParquet / Parquet Zstd par *Byte-Range*** : support direct des archives tabulaires *cloud-native* à grande échelle.
- **Pipeline WebGPU compute shaders** : filtrage d'époque, coloration et *LOD culling* entièrement exécutés sur GPU.
- **Distribution PyPI / wheels `maturin` précompilées** pour installation directe `pip install universe-viewer-core`.
