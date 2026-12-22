# TODO — Stabilisation & dette technique V3

Liste des points d'attention identifiés lors de l'audit du projet, à traiter avant d'ajouter de nouvelles fonctionnalités complexes.

---

## 1. Performance (`uv-wasm` & `uv-core`)

- [x] **Mettre en cache les positions 4D plongées (`Vec4`) dans `UniverseSession`** (`v3/crates/uv-wasm/src/lib.rs`)
  - `SlotCache` par slot (`distances_mpc`, `embedded_4d`) invalidé automatiquement lors du chargement de catalogue, changement de modèle, modification de paramètre (y compris lorsque A et B partagent le même `model_id`) ou mise à jour Sandbox.
  - Réutilisé par `compute_positions_xyz_key`, `compute_positions_xyzt_key`, `compute_six_projections_xy_key`, `select_hypercube_key` et `compare_ab_key`.
- [x] **Tabulation 1D $D_C(z)$ et accesseurs rapides dans `uv-core`** (`v3/crates/uv-core/src/numerics.rs`, `model.rs`, `diagnostics.rs`, `config.rs`)
  - Ajout de `comoving_distance_at`, `comoving_volume_at`, `embed_with_distance` et `tabulate_comoving_distance` sur `CosmologyModel` (évite les quadratures redondantes de $t_L(z)$ et $V_C(z)$).
  - Ajout de `numerics::tabulate_integral` et `DistanceTable` (interpolation cubique d'Hermite d'ordre 4 avec filtre de monotonie de Hyman, résolue en $O(1)$, paramétrée via `distance_table_steps` dans `v3/config/numerics.json`) activée dans `UniverseSession` au-delà de `distance_table_steps` objets.
  - *Optionnel ultérieur* : déporter le recalcul dans un Web Worker si les catalogues dépassent plusieurs centaines de milliers d'objets.

---

## 2. Nettoyage, robustesse & tests `uv-core`

- [x] **Factoriser la géométrie 4D et le calcul de volume courbe** (`v3/crates/uv-core/src/geometry.rs`, `models/flrw.rs`, `models/custom.rs`, `models/tired_light.rs`)
  - Fonctions partagées `embed_spherical_comoving`, `geodesic_distance_4d`, `transverse_comoving_distance` et `comoving_volume_full_sky` (avec série de Taylor d'ordre 9 pour $\chi < \chi_{\mathrm{eps}}$) extraites dans `geometry.rs`.
- [x] **Valider les bornes complètes sous contrainte de fermeture dans `FlrwModel::set_parameter`** (`v3/crates/uv-core/src/models/flrw.rs`)
  - Vérification atomique des bornes `[min, max]` du paramètre modifié et du paramètre lié (`Ok0` ou `Ode0`), y compris à l'initialisation depuis `FlrwConfig`, sans mutation partielle en cas de rejet.
- [x] **Clarifier la dépendance à `H0` pour les modèles Sandbox courbes à distance directe** (`v3/crates/uv-core/src/models/custom.rs`, `v3/crates/uv-core/src/config.rs`)
  - Support optionnel de `curvature_radius_mpc` sur `CustomModelConfig` pour les modèles courbes (`open`/`closed`) sans `H0`, et validation précoce de `H0` dès `CustomModelConfig::validate()` lorsqu'il est requis (`hubble_expr` ou modèle courbe sans `curvature_radius_mpc`).
- [x] **Durcir les parseurs de catalogues** (`v3/crates/uv-core/src/catalog.rs`)
  - `parse_csv` : prise en charge RFC 4180 des champs entre guillemets, échappement `""` et BOM UTF-8.
  - `parse_votable_xml` : balises insensibles à la casse avec attributs (y compris `>` dans les attributs), guillemets simples `'...'` et cellules auto-fermantes `<TD/>`.
- [x] **Étendre la campagne `cargo-mutants` aux modules restants** (`v3/crates/uv-core/tests/config_i18n.rs`, `v3/crates/uv-core/tests/catalog.rs`)
  - `cargo-mutants v27.1.0` installé localement et exécuté sur `config.rs` (**74/74 mutants viables tués — 100 %**, 8 non viables) puis sur `catalog.rs` (**561 tués + 21 timeouts / 642 viables — 90,7 % avec timeouts**, 60 survivants équivalents/bornes défensives, 15 non viables).

---

## 3. Cohérence UI, Mode A/B & Visualisation (`v3/web/`)

- [x] **Permettre d'appliquer un modèle Sandbox sur le slot A ou B** (`v3/web/src/ui/sandboxWindow.ts`, `v3/crates/uv-wasm/src/lib.rs`, `v3/web/src/main.ts`)
  - Sélecteur de slot cible (`A` ou `B`) dans `sandboxWindow.ts`, export ciblé `get_sandbox_config_json_for(slot)`, renommage automatique `"sandbox_custom"` → `"sandbox_custom_b"` côté `uv-wasm` pour préserver le modèle A, et activation automatique du mode A/B lors de l'application sur `B`.
- [x] **Rendre la sélection par hypercube 4D cohérente en mode A/B et en vue 3D** (`v3/web/src/main.ts`, `v3/web/src/renderer/sixViews.ts`, `v3/web/src/renderer/index.ts`)
  - `SixViewsGridRenderer` surligne les points sélectionnés sur `projA`/`projB` selon les opacités actives (`alphaA`/`alphaB`), `applyBoxSelection` évalue `select_hypercube` sur le slot dominant visible (`currentMorph > 0.5 ? "B" : "A"`), et `WebGl2CosmographyRenderer` affiche également `selectionMask` dans le viewport 3D/split (WebGL2 et repli Canvas 2D).
- [x] **Exploiter les coordonnées 4D en vue 3D pour les espaces courbes** (`v3/crates/uv-core/src/geometry.rs`, `v3/crates/uv-wasm/src/lib.rs`, `v3/web/src/ui/index.ts`, `v3/web/src/main.ts`)
  - Ajout de `Projection3D` (`Orthogonal`, `Stereographic`, `Gnomonic`) et `project_4d_to_3d` dans `uv-core`, exposés via `compute_positions_projected_f32` et `generate_isotropic_cone_projected_f32`, et sélectionnables dans le panneau de contrôle (`projection-3d-select`).
- [x] **Rendre le cône isotrope paramétrable et visible dans les 6 vues** (`v3/crates/uv-wasm/src/lib.rs`, `v3/web/src/ui/index.ts`, `v3/web/src/renderer/sixViews.ts`, `v3/web/src/main.ts`)
  - Contrôles UI dédiés (`count`, `z_min`, `z_max`, `center_ra_deg`, `center_dec_deg`, `half_angle_deg`, `seed`) dans `ui/index.ts`, et rendu projeté dans les 6 vues 2D via `generate_isotropic_six_projections_f32`.
- [x] **Câbler les graphes de diagnostic manquants** (`v3/crates/uv-core/src/diagnostics.rs`, `v3/crates/uv-wasm/src/lib.rs`, `v3/web/src/ui/diagnosticsWindow.ts`, `v3/web/src/ui/omegaPlane.ts`)
  - Nouvelle fenêtre flottante `DiagnosticsWindow` affichant $d(z)$, $t_L(z)$, $a(t)$ et $1/\sqrt{P(a)}$ en simple ou en comparaison A/B, plus contours iso-âge (`10 Gyr`, `13.8 Gyr`) intégrés dans `OmegaPlaneWidget`.

---

## 4. Outillage, CI & Documentation

- [x] **Synchroniser les scripts PowerShell et Bash** (`v3/scripts/uv.ps1` vs `v3/scripts/uv.sh`)
  - Ajout dans `uv.ps1` de la commande `mutants` (`cargo mutants -p uv-core -j $MutantsJobs`) et de `cargo check -p uv-wasm --target wasm32-unknown-unknown` dans `check`.
- [x] **Activer et étoffer les tests E2E Playwright** (`v3/web/tests/e2e/smoke.spec.ts`, `v3/web/playwright.config.ts`)
  - Repli automatique sur Microsoft Edge sous Windows quand le binaire Chromium Playwright n'est pas installé (tout en gardant Chromium en CI Linux), et activation de 3 scénarios E2E complets (`Burbridge-p.txt`, A/B, 3D/6 vues, hypercube, Diagnostics et Sandbox slot B).
- [x] **Résoudre la référence manquante à `AGENTS.md`** (`AGENTS.md`, `ROADMAP.md`, `v3/README.md`)
  - Création de `AGENTS.md` à la racine (architecture, configurabilité, i18n, validation scientifique, règle de progression par étapes et commits unitaires) et mise à jour de `v3/README.md` et `ROADMAP.md`.

---

## 5. Héritage V0/V1/V2 à intégrer (`uv-core`, `uv-wasm`, `v3/web/`)

Points identifiés lors de l'audit de V0 (`doc/index.txt`), V1 (`UniverseViewer old/`) et V2 (`Universe Viewer/`) qui ne sont pas encore portés en V3 :

- [x] **Cellules causales & bande d'iso-âge configurable sur le plan $(\Omega_m, \Omega_\Lambda)$** (`v3/crates/uv-core/src/diagnostics.rs`, `v3/crates/uv-wasm/src/lib.rs`, `v3/web/src/ui/omegaPlane.ts`, `v3/config/i18n/*.json`)
  - Implémenter le calcul du nombre de cellules causales au découplage ($z_{\mathrm{dec}}$, `1100` par défaut, configurable) et les courbes d'iso-cellules causales dans `diagnostics.rs` (référence V1 : `donne_cell` / `grapheC4` dans `space.c`), avec exposition du nombre de cellules causales du modèle A actif.
  - Permettre le réglage utilisateur de l'âge cible $t_0$ et de la demi-largeur $\Delta t_0$ (bande $[t_0 - \Delta t_0, t_0 + \Delta t_0]$), ainsi que $z_{\mathrm{dec}}$ et $N_{\mathrm{cell}}$, directement dans `OmegaPlaneWidget` au lieu des seules courbes fixes `10 Gyr` et `13.8 Gyr`.

- [ ] **Marqueur « Terre », recentrage rapide et « Localize Zoom »** (`v3/crates/uv-core/src/geometry.rs`, `v3/web/src/renderer/index.ts`, `v3/web/src/renderer/sixViews.ts`, `v3/web/src/ui/index.ts`)
  - Afficher un repère visuel optionnel de la **Terre** (`(0, 0, 0, 1)` dans l'espace 4D, cohérent avec `embed_origin` selon la courbure $S^3 / H^3 / \mathbb{R}^3$) en vue 3D et dans les 6 projections 2D.
  - Ajouter des raccourcis de cadrage rapide : centrer sur **l'origine `(0,0,0)`**, sur la **Terre** ou sur le **centroïde de la sélection**.
  - Ajouter l'option **Localize Zoom** dans le mode 6 vues : dessiner un cadre coloré léger sur chaque vue voisine indiquant l'emprise exacte de la fenêtre visible sur les axes partagés lorsque l'utilisateur zoome/panne une tuile.

- [ ] **Export vectoriel publication-ready (SVG / PDF) et export catalogue VOTable XML** (`v3/crates/uv-core/src/catalog.rs`, `v3/crates/uv-wasm/src/lib.rs`, `v3/web/src/renderer/sixViews.ts`, `v3/web/src/renderer/index.ts`, `v3/web/src/main.ts`)
  - Ajouter un export **SVG vectoriel** (et impression/export PDF propre) des projections 6 vues et des graphes diagnostiques incluant un cartouche de métadonnées (modèle, constantes cosmologiques, $(\alpha, \delta, \beta)$, nombre d'objets, inspiré de `write_ps_quasar.c`).
  - Ajouter un bouton d'export **VOTable XML** standard IVOA en complément de `.csv.gz` (catalogue complet ou sélection hypercube uniquement).

- [ ] **Préférences de pas d'incrément, limite d'affichage et bascule degrés/radians** (`v3/web/src/ui/index.ts`, `v3/web/src/renderer/index.ts`, `v3/web/src/main.ts`, `v3/config/i18n/*.json`)
  - Exposer un réglage du **pas d'incrément** (*Move steps*) pour les paramètres cosmologiques, les angles $(\alpha, \delta, \beta)$ et le facteur de zoom molette.
  - Ajouter une option optionnelle de **plafond d'objets affichés / sous-échantillonnage rapide** lors de l'exploration interactive de très gros catalogues (> 200k objets).
  - Ajouter une bascule **degrés / radians** pour l'affichage et la saisie de $(\alpha, \delta, \beta)$ et du résumé règle géodésique.
