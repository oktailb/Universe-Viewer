# Universe Viewer — ROADMAP (V3 → V4)

## 1. Socle acquis (V3.1 opérationnelle)

La base scientifique, WASM et WebGL2 de **Universe Viewer V3** (`v3/`) ainsi que la montée en charge multi-millions et le catalogue multi-sources sont fonctionnels, validés et déployables :

- **Cœur scientifique Rust pur (`v3/crates/uv-core`)** :
  - **13 modèles intégrés**, presets externes (`vsl.json`, `bounce_torsion.json`, `mond_effective.json`) et évaluateur live **Sandbox** (`CustomEquationModel`) avec couplage exact $c(z)$ dans $D_C(z)$ (sans biaiser $t_L(z)$), facteur de violation d'Etherington $\eta(z)$ ($D_L = (1+z)^{1+\eta} D_M$), variable transverse `dm` et traçabilité explicite des hypothèses FLRW (UI & PDF).
  - **Cosmographie 4D & topologies compactes** : plongement exact ($S^3 \subset \mathbb{R}^4$, $H^3 \subset \mathbb{R}^{3,1}$, $\mathbb{R}^3$), projections 3D (*orthogonale, stéréographique, gnomonique*), 6 vues orthogonales, hypercube 4D, distances géodésiques exactes, bascule radiale $d_C(z) / d_A(z)$, filtre d'époque $[t_{L,\min}, t_{L,\max}]$, cône isotrope sur $S^2$ (avec $\sigma_v$), et topologies multiconnexes **tore plat $T^3$** / **dodécaèdre de Poincaré $S^3/I^*$**.
  - **Diagnostics statistiques & plan des paramètres** : plan $(\Omega_m, \Omega_\Lambda)$, test radial $V/V_{\max}$ géométrique et pondéré de Schmidt (1968) sous limite de flux ($m_{\lim}, \alpha_\nu$), corrélations $\xi(r)$ et $\xi(r_\perp, r_\parallel)$ avec projection tangente géodésique exacte en courbure forte (sans annulation $\sqrt{1-\cos^2\theta}$), support $T^3$ / $S^3/I^*$, élagage radial $|D_C(a) - D_C(b)| \le r_{\max}$, erreurs jackknife spatiales (8 secteurs), sélection empirique lissée $S(z)$ (`EmpiricalSmoothedNz`) et catalogue aléatoire externe $R$.
  - **Précision & robustesse** : constantes/tolérances externalisées (`v3/config/`), validation croisée Astropy ($< 10^{-8}$), tests de mutation (`cargo-mutants`) et gestion non bloquante des domaines partiels.
- **Passerelle WASM (`v3/crates/uv-wasm`) & Interface Web (`v3/web`)** :
  - Web Worker dédié (`wasmWorker.ts` / `wasmClient.ts`) avec transfert *zero-copy*, rendu WebGL2 (+ Canvas 2D), mode comparatif A/B, règle géodésique 2 clics, connecteurs locaux multi-formats (ASCII, CSV/TSV, JSON/TAP, VOTable XML, HTML, FITS, `.gz`), exports **CSV en flux segmenté (`compressCatalogCsvStream`) / VOTable / JSON / PNG / SVG / PDF**, cache IndexedDB et i18n **4 langues** (`fr`, `en`, `es`, `de`).
  - **11 sources en ligne sans compte** avec levée du plafond à $10^6$ objets, `displayCap` étendu et **bisection adaptative récursive des tranches saturées** (zéro perte de données dans les coquilles denses) :
    - Direct CORS : **SDSS DR17** (Galaxies / QSO), **CDS TAPVizieR** (**Milliquas v8**, **GLADE+**, **2MRS**, **6dFGS DR3**, **2dFGRS**) ;
    - Via proxy Vite dev : **DESI DR1 (`desi_dr1.zpix`)**, **ESA Gaia DR3**, **SIMBAD TAP**.

---

## 2. Chantier majeur suivant — Streaming tuilé à la volée piloté par la caméra (LOD / Out-of-Core)

Passer d'un téléchargement séquentiel global à une architecture en deux temps (*Step 1 : source + filtres → Step 2 : streaming temps réel guidé par le frustum, le champ de vision et le zoom*), capable d'explorer des catalogues de $10^7$ à $10^9+$ objets sans saturer la RAM `wasm32` ni les serveurs distants :

- **Système de tuiles cosmologique invariant par modèle (`HEALPix` $\times$ coquilles $\Delta z$)** :
  - Indexer les tuiles en coordonnées observées $(\alpha, \delta, z)$ (ordre HEALPix $N_{\mathrm{side}}$ croissant $\times$ intervalles $[z_k, z_{k+1})$) plutôt qu'en cubes $(x, y, z)$ en Mpc, afin de conserver les mêmes tuiles en cache lors de tout changement de cosmologie ($H_0, \Omega_m, \Omega_\Lambda$, courbure, modèle A/B).
  - Support multi-résolution / LOD progressif : vue globale en couche *coarse* (triée par magnitude ou échantillonnage déterministe), puis raffinement automatique des tuiles au cœur du frustum quand l'utilisateur zoome.
- **Ordonnanceur réseau & résilience TAP** :
  - *Debounce* sur les mouvements caméra (~150 ms), file de priorité par proximité au centre du champ de vision, annulation immédiate (`AbortController`) des requêtes sorties du cône visible, concurrence bornée (2–3 requêtes max) et backoff sur 429/503 ; support optionnel de catalogues pré-tuilés statiques (HiPS / Parquet HEALPix).
- **Gestion mémoire LRU avec double marge d'hystérésis (`wasm` + GPU)** :
  - Séparer la zone d'acquisition ($R_{\mathrm{load}}$ = frustum + anneau de garde angulaire/radial) de la zone de rétention ($R_{\mathrm{keep}} > R_{\mathrm{load}}$) et borner la RAM active par un budget configurable (ex. 2–4M sommets GPU / ~500 Mo WASM) avec éviction LRU des tuiles les plus anciennes hors champ.
- **Cache persistant (`OPFS` / `IndexedDB`) & politique de datation** :
  - Persister les tuiles binaires compressées par clé `(sourceId, filtersHash, releaseTag, healpixOrder, pixId, zShell)` avec métadonnées de fraîcheur (`fetchedAt`, `ttlMs`).
  - Vérification périodique non bloquante des mises à jour au niveau de la source (version de *Data Release*, `tap_schema.tables`, `COUNT(*)` / `MAX(mjd)` — TTL long pour archives figées type SDSS DR17 / Gaia DR3, court pour catalogues vivants type SIMBAD).
- **Cohérence statistique en mode tuilé** :
  - Prévenir les biais de frustum et de sélection LOD dans $N(z)$, $V/V_{\max}$ et $\xi(r)$ via des requêtes d'agrégats/échantillons tout-ciel découplées du cache visuel caméra.
