# Universe Viewer — ROADMAP (V3)

## 1. Contexte & héritage

**Universe Viewer** trouve son origine dans un cadre de cosmographie à grand décalage spectral développé au Centre de Physique Théorique (CPT) de Marseille :
- **1994–1995 (V0 — C / Motif)** : R. Triay, L. Spinelli, R. Lafaye (`CPT-94/P.3138`). Plongement 4D de l’espace comobile courbe ($S^3$, $H^3$, $\mathbb{R}^3$), 6 projections orthogonales 2D, diagramme interactif $(\Omega, \Lambda)$, graphes cosmologiques et simulation isotrope.
- **2002–2003 (V1 — C / GTK2)** : R. Triay, V. Lecoq, X. Laugier, P. Bonnet, C. Crotta (TER Maîtrise Informatique, Aix-Marseille). Portage vers GTK2/Glade, sélection par hypercube 4D, import/export VOTable (VizieR) et PostScript. Conservé dans [`UniverseViewer old/`](./UniverseViewer%20old).
- **Tentative V2 (C / CMake / Qt5)** : extraction du moteur de calcul `uvEngine` séparé des interfaces. Conservé dans [`Universe Viewer/`](./Universe%20Viewer).

---

## 2. Vision de la V3

Moderniser Universe Viewer pour en faire un **atelier interactif de cosmographie comparative**, à la fois :
- **Rigoureux scientifiquement** : aligné sur les standards de l’Observatoire Virtuel (**IVOA VOTable / TAP / ICRS**) et **validé numériquement en CI contre `astropy.cosmology`** sur les modèles standards ($\Lambda$CDM plat/courbe, $w_0 w_a$CDM).
- **Ouvert à l’expérimentation** : moteur modulaire non verrouillé sur FLRW, permettant de brancher, comparer ou surcharger librement des modèles alternatifs (lumière fatiguée, constantes variables, MOND / cosmologies effectives, univers dans un trou noir / rebond, topologies compactes, ou équations arbitraires définies à la volée).
- **Pédagogique par confrontation directe (Mode A/B)** : afficher un **même catalogue d’observations réelles** sous deux modèles cosmologiques en parallèle (ou en morphing continu), avec comparaison à la distribution isotrope prédite par chaque modèle, afin de visualiser immédiatement les déformations, biais et incohérences d’une théorie face aux données.
- **Accessible sans installation** : compilé en **Rust → WebAssembly (WASM)** avec rendu **WebGL / WebGPU** fluide sur des catalogues modernes (dizaines à centaines de milliers d’objets).

---

## 3. Architecture technique cible (`v3/`)

```text
v3/
├── Cargo.toml                  # Workspace Rust
├── config/                     # Configuration runtime externe (modifiable sans recompilation)
│   ├── constants.json          # Constantes physiques SI/IAU (c, Mpc, année julienne)
│   ├── numerics.json           # Tolérances de quadrature, résolution des tables, seuils
│   ├── i18n/                   # Catalogues de traduction (clés anglaises, 1 langue : fr.json)
│   └── models/                 # Presets de modèles (flrw_planck18.json, …)
├── crates/
│   ├── uv-core/                # Cœur mathématique & physique (Rust pur, sans UI ni dépendance Web)
│   │   └── src/
│   │       ├── config.rs       # Schémas typés & validation JSON (PhysicalConstants, NumericsConfig, FlrwConfig)
│   │       ├── model.rs        # Trait CosmologyModel, erreurs structurées i18n, ModelRegistry
│   │       ├── models/         # Implémentations : FLRW (w₀wₐCDM), lumière fatiguée, Sandbox
│   │       ├── sandbox.rs      # Évaluateur d'équations personnalisées (surcharge live sans recompilation)
│   │       ├── geometry.rs     # Plongement 4D (S³, H³, R³), projections 6 vues, hypercube
│   │       ├── numerics.rs     # Quadrature adaptative, VolumeTable, PRNG SplitMix64, cône isotrope
│   │       ├── catalog.rs      # Structures d'objets (RA, Dec, z, mag) + parseurs ASCII / CSV / VOTable
│   │       └── diagnostics.rs  # Courbes a(t), τ(z), 1/√P(a), plans de paramètres (Ω vs Λ), comparaison A/B
│   └── uv-wasm/                # Pont Rust ↔ JavaScript/TypeScript (wasm-bindgen, buffers typés pour GPU)
├── validation/                 # Validation croisée automatisée contre astropy.cosmology (Python)
└── web/                        # Frontend TypeScript + Vite + WebGL/WebGPU (vues 2D/3D, mode A/B, éditeur d'équations)
```

### Principes directeurs
1. **Zéro dépendance UI dans `uv-core`** : le crate cœur reste 100 % Rust pur, réutilisable en WASM (navigateur), en CLI (benchmarks/batch) ou plus tard en module Python (`PyO3` / `maturin`).
2. **Contrat minimal de modèle (`CosmologyModel`)** : un modèle n’a *pas* l’obligation d’être FLRW ni même en expansion. Il expose ses paramètres déclaratifs, sa projection $(\alpha, \delta, z) \mapsto \text{point 3D/4D}$, sa métrique de distance géodésique et, de façon optionnelle, ses observables ($d_C, d_L, d_A, t(z)$, volume comobile).
3. **Validation croisée continue** : aucun code métier standard n’est considéré validé sans test de référence comparé à `astropy.cosmology` (tolérance relative cible $< 10^{-9}$).

---

## 4. Feuille de route par phases

### Phase 0 — Socle & chaîne de build *(quasi terminée)*
- [x] Audit des versions historiques (V1 GTK2 et V2 CMake) et recensement des bugs connus du moteur historique.
- [x] Rédaction de cette `ROADMAP.md`.
- [x] Rédaction de [`AGENTS.md`](./AGENTS.md) (zéro valeur magique, i18n, TDD/preuves, documentation scientifique, tests de mutation, configurabilité runtime).
- [x] Mise en place de l’arborescence `v3/` (workspace Cargo `uv-core` + `uv-wasm`, squelette `web/` Vite/TS, squelette `validation/`).
- [x] Externalisation de la configuration runtime et des constantes SI/IAU (`v3/config/constants.json`, `numerics.json`, `models/flrw_planck18.json`, `i18n/fr.json`) avec validation JSON.
- [x] Validation locale Rust complète (`cargo fmt`, `clippy -D warnings`, `cargo test --workspace` : 27/27 tests actifs, `cargo check -p uv-wasm --target wasm32-unknown-unknown`).
- [x] Vérification de la chaîne Web/WASM locale (`wasm-pack build`, `npm run typecheck`, `test:unit`, `vite build`, et Playwright E2E activé avec repli Edge local sous Windows / Chromium en CI).

### Phase 1 — Moteur `uv-core` : socle FLRW & parité scientifique V1 *(en cours)*
- [x] Types de base : `Vec4`, `MetricSignature`, `CatalogObject`, `Catalog`, `ParameterSpec`.
- [x] Trait `CosmologyModel` + erreurs structurées à clés i18n (`ModelError`, `CatalogError`, `SandboxError`).
- [x] `ModelRegistry` (`register`, `get`, `get_mut`, `with_default_models`).
- [x] Méthodes numériques de base : quadrature de Simpson adaptative, `VolumeTable` (échantillonnage monotone + inversion dichotomique), PRNG déterministe SplitMix64.
- [x] Modèle **FLRW courbe ($\Lambda$CDM avec $\Omega_\Lambda, \Omega_m, \Omega_k, \Omega_r$ + extension $w_0 w_a$CDM)** :
  - [x] Distance comobile $d_C(z)$, $d_M(z)$, $d_L(z)$, $d_A(z)$, temps de regard en arrière $t_L(z)$, volume comobile total $V_C(z)$ (développement limité près de la platitude).
  - [x] Plongement 4D ($S^3, H^3, \mathbb{R}^3$), repère mobile $(\alpha, \delta, \beta)$, 6 projections 2D, sélection par hypercube 4D et distance géodésique entre 2 objets.
  - [x] Courbes de diagnostic et plan $(\Omega_m, \Omega_\Lambda)$ : `compute_distance_curve`, `compute_lookback_curve`, `compute_scale_factor_curve` ($a(t)$), `compute_integrand_curve` ($1/\sqrt{P(a)}$), `compute_iso_age_curve`, `compare_models_ab`, et frontières exactes `compute_omega_plane_curves` (platitude, $q_0 = 0$, rebond/sans Big Bang, recontraction).
  - [x] Générateur isotrope rigoureux sur $S^2$ (base orthonormée 3D exacte, sans singularité polaire, reproductible par graine, configuration runtime).
- [x] Parseurs de catalogues : ASCII historique (`Burbridge-p.txt` / virgules locales, 7 236 quasars), CSV (`,`/`;`, conversion deg→rad), **VOTable (XML)** conforme IVOA (`Burbridge.xml`, 7 237 entrées avec suffixes VizieR gérés).
- [x] Suite de validation croisée Python (`validation/`) contre `astropy.cosmology` : `tests/fixtures/astropy_reference.json` généré (Astropy 8.0.3, 5 cas dont `flat_lcdm_planck18_like`, `open`, `closed` et `curved_w0wa_cdm`), `flrw_matches_astropy_reference_within_1e_8` vert (`1e-8`).
- [x] Campagne de tests de mutation (`cargo-mutants`) sur `geometry`, `numerics`, `models::flrw` et `models::tired_light` : score mesuré **74,4 % → 89,2 %** (663/743 mutants viables tués, `geometry.rs` à 100 %, tests supplémentaires ajoutés ensuite sur distances hors-origine et fermeture `set_parameter`).

### Phase 2 — Ouverture multi-modèles & bac à sable d’équations
- [ ] Modèles alternatifs intégrés implémentant `CosmologyModel` :
  - [x] Extension **$w_0 w_a$CDM** (énergie noire dynamique CPL intégrée dans `FlrwModel` et validée contre `astropy.cosmology.w0waCDM` à `1e-8`).
  - [x] **Lumière fatiguée** (univers statique, $d(z) = \frac{c}{H_0}\ln(1+z)$, brisure de la relation d’Etherington, preset `v3/config/models/tired_light.json`).
  - [x] **Univers de Milne** ($H^3$, $\Omega_k = 1$, $E(z) = 1+z$), **$R_h = ct$** (Melia, plat, $E(z) = 1+z$) et **Einstein–de Sitter** (plat, $E(z) = (1+z)^{3/2}$), définis via presets JSON externes (`v3/config/models/`).
  - **Constantes variables** ($c(z)$ / VSL, $G(z)$).
  - **Cosmologie à rebond / trou noir** (ex. modèle à torsion type Poplawski ou métrique interne paramétrique).
  - **Modèle effectif MOND / gravité modifiée** (paramétrisation effective de l’expansion / distances).
  - **Topologies compactes** (tore $T^3$, espace dodécaédrique de Poincaré — visualisation d’images multiples).
- [x] **Moteur Sandbox (évaluateur d’équations)** :
  - Parseur récursif descendant & AST pur Rust (`uv-core::sandbox`) + `CustomEquationModel` (`uv-core::models::custom`) sans nouvelle dépendance externe : `let x = …; …`, comparaisons (`< <= > >= == !=`), `if` court-circuité, `min`/`max`/`clamp`, `log10`/`floor`/`ceil`/`sign`, surcharges de $E(z)$, $d(z)$, $d_L(z)$, $d_A(z)$, $t_L(z)$, $V_C(z)$ et plongement 4D libre $(x, y, z, t)$ avec variables `d, z, ra, dec, mag, c, H0` et paramètres utilisateurs.
  - Campagne `cargo-mutants` sur `sandbox.rs` et `models/custom.rs` : **525 tués + 9 timeouts / 561 mutants viables (93,6 % / 95,2 % avec timeouts)** mesurés avant l’ajout des dernières assertions sur `clamp(5,3,3)`, comparaisons `pos != 2`, axes `embed_*` isolés et observables nuls (les mutants restants sont équivalents/défensifs).
- [ ] Métriques de comparaison A/B : écarts de distances, distorsion de volume, test d’isotropie / homogénéité radiale par rapport au catalogue synthétique isotrope.

### Phase 3 — Pont WASM & Interface Web interactive (Mode A/B)
- [x] Exposition `uv-wasm` : `UniverseSession` complet + bundle compilé via `wasm-pack` 0.15.1 (`uv_wasm_bg.wasm` : 257,8 Ko gzippé en dev).
- [x] Socle rendu **WebGL2** (`WebGl2CosmographyRenderer` avec fallback Canvas 2D, caméra orbitale/zoom et morphing GPU continu A → B).
- [x] Vues cosmographiques complètes :
  - [x] Les 6 projections 2D historiques (*Edge 1–3*, *Front 1–3*) calculées en Rust/WASM (`ProjectionBasis`), avec sliders `(α, δ, β)` verrouillables, rotation directe au glisser et **sélection par hypercube 4D** (boîte interactive, surbrillance simultanée, stats en $z$ et recentrage sur centroïde).
  - [x] Vue **3D interactive** (projection orthogonale / stéréographique / gnomonique de $S^3$ et $H^3$, rotation libre et synchronisation `(α, δ, β)`).
- [x] **Mode pédagogique A/B** :
  - [x] Split-screen synchronisé (même catalogue, même caméra, modèle A à gauche | modèle B à droite via `gl.scissor`).
  - [x] Curseur de **fondu d’opacité conservatif** A / B (sans déformation géométrique : A seul à `0`, les deux à 100 % à `0.5`, B seul à `1`) + métriques d’écart relatif moyen/max (`compare_ab`) + superposition du catalogue isotrope (modèle A).
- [x] Panneau de contrôle auto-généré depuis `ParameterSpec` (sliders + saisie numérique exacte + synchronisation de fermeture + badge géométrie) + diagramme interactif $(\Omega_m, \Omega_\Lambda)$ cliquable + **fenêtre flottante Sandbox complète** (géométrie/$\Omega_k$, `E(z)`/`d(z)`, surcharges `d_L`/`d_A`/`t_L`/`V_C`, plongement 4D libre, paramètres libres auto-générés, import/export JSON et 4 exemples prêts à tester) + import fichier catalogue (ASCII / CSV / VOTable) + i18n `v3/config/i18n/fr.json`.

### Phase 4 — Catalogues modernes, effets relativistes & écosystème
- [x] Import avancé & connecteur en ligne sans compte : chargement direct depuis **SDSS DR17** (CORS) et **Gaia DR3** (proxy dev Vite / TAP IVOA), téléchargement asynchrone par tranches avec reprise incrémentale et déduplication (`append_catalog_dedup`), exemple Burbridge intégré en 1 clic, plus import local FITS (`TABLE`/`BINTABLE`), VOTable, HTML, CSV/TSV, JSON/TAP et archives `.gz` par glisser-déposer (VizieR/DESI activables ultérieurement selon disponibilité CORS).
- [x] **Coloration scientifique & rendu de densité** : LUT 256 couleurs WebGL2 et 6 vues (*Spectre*, *Viridis*, *Plasma*, *Thermique*), coloration par redshift $z$, distance comobile, magnitude apparente/absolue ou écart A/B, échelle lin/log, taille/opacité, accumulation additive et barre de légende dynamique.
- [ ] Effets physiques avancés (évoqués dès le `README.md` d’origine) :
  - **Lentilles gravitationnelles** (simulation pédagogique de déflexion / cisaillement et correction).
  - **Distorsions dans l’espace des redshifts** (*Fingers of God*, effet Kaiser).
  - **Cône de lumière passé** et tranches temporelles.
- [ ] Export de figures vectorielles (SVG/PNG haute résolution) et export de presets/scénarios partageables par URL (pour cours et TP).
- [ ] Optionnel : bindings Python (`uv-py` via `PyO3`) pour utiliser les modèles personnalisés de `uv-core` dans Jupyter aux côtés d’`astropy`.

---

## 5. Prochaines étapes recommandées (ordre de priorité)

1. ~~**Valider `FlrwModel` contre `astropy.cosmology`**~~ *(fait — Astropy 8.0.3, 5 cas dont `w0waCDM`, tolérance `1e-8`)*
2. ~~**Implémenter `parse_catalog` (`uv-core::catalog`)**~~ *(fait — `AsciiLegacy`, `Csv`, `VoTableXml`, 6/6 tests verts)*
3. ~~**Finaliser `TiredLightModel` et `ModelRegistry`**~~ *(fait — preset JSON externe, test analytique vert, 35/35 tests actifs, 0 ignoré)*
4. ~~**Lancer la première campagne de mutation**~~ *(fait — 759 mutants testés, score passé de 74,4 % à 89,2 % mesurés avant l’ajout des dernières assertions `3-4-12` et fermeture `set_parameter` ; reste `catalog.rs` et `config.rs` à auditer)*
5. ~~**Implémenter `uv-core::diagnostics` + tests TDD**~~ *(fait — `compute_distance_curve`, `compute_lookback_curve`, `compute_scale_factor_curve`, `compute_integrand_curve`, `compute_iso_age_curve`, `compare_models_ab` et `compute_omega_plane_curves`)*
6. ~~**Câbler le pont `uv-wasm` et la chaîne Web**~~ *(fait — `wasm-pack`, `WebGl2CosmographyRenderer`, `DomUniverseUiController`, mode simple par défaut + A/B optionnel, plan $(\Omega_m, \Omega_\Lambda)$ et diagnostics flottants, 6 projections + hypercube 4D, Playwright E2E activé)*

---

## 6. Idées d’analyse de données & confort utilisateur (backlog)

- [x] **Mode « Isoler la sélection »** : masquer temporairement les objets hors hypercube 4D pour étudier un groupe sans bruit de fond.
- [x] **Histogramme $N(z)$ comparé à la prédiction isotrope** : intégré dans la fenêtre flottante *Courbes diagnostiques*, superposant la distribution en redshift du catalogue (ou de la sélection active) à la prédiction isotrope normalisée $\propto \Delta V_C(z)$ des modèles A et B.
- [x] **Mode « Règle géodésique » (2 clics)** : sélectionner deux objets (en 3D ou dans les 6 vues) pour afficher leurs coordonnées $(RA, Dec, z, mag)$, la séparation angulaire et leur **distance géodésique exacte** $d(A, B)$ en Mpc selon la courbure ($S^3$, $H^3$, $\mathbb{R}^3$).
- [x] **Statistique de paires / fonction de corrélation $\xi(r)$** : sur une sélection ou le catalogue complet, estimateur de Landy-Szalay comparant la distribution des distances géodésiques entre paires réelles à un catalogue isotrope adapté au cône et calculant l'écart significatif en $\sigma$.
- [ ] **Export CSV / JSON de la sélection & lien URL partageable** : sauvegarder un amas ou partager l’état exact d’une scène (modèle, paramètres, `(α, δ, β)`, hypercube) via l’URL pour cours, TP ou revues.
- [x] **Optimisation gros catalogues (50k–600k+ objets)** : table 1D $D_C(z)$ interpolée côté `uv-wasm` (gain ~30× au glissement des sliders), rasterisation 6 vues `Uint32Array`, cache local IndexedDB et export `.csv.gz` (*Web Worker optionnel pour > 1M d'objets*).
