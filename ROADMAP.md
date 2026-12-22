# Universe Viewer — ROADMAP (V3)

## 1. Socle acquis (V3 opérationnelle)

La base scientifique, WASM et WebGL2 de **Universe Viewer V3** (`v3/`) est fonctionnelle, testée et déployable :

- **Cœur scientifique Rust pur (`v3/crates/uv-core`)** :
  - **13 modèles intégrés** + évaluateur live **Sandbox** (`sandbox.rs`, `CustomEquationModel`) : FLRW courbe ($w_0 w_a$CDM), Lumière fatiguée, Milne, $R_h = ct$, Einstein–de Sitter, de Sitter, Radiatif pur, DGP 5D, Gaz de Chaplygin généralisé, Cardassian, SIV, Cosmographie cinématique $(q_0, j_0)$ et Janus bimétrique.
  - Géométrie 4D ($S^3, H^3, \mathbb{R}^3$), projections 3D (*orthogonale, stéréographique, gnomonique*), 6 vues orthogonales, hypercube 4D, distances géodésiques exactes, cône isotrope sur $S^2$.
  - Tolérances & constantes externes (`v3/config/constants.json`, `numerics.json`, `models/*.json`), validation croisée Astropy ($< 10^{-8}$) et campagnes de tests de mutation (`cargo-mutants`).
  - Gestion non bloquante des catalogues sortant partiellement du domaine d'un modèle (projection directionnelle sur sphère horizon et comptage explicite).
- **Passerelle WASM (`v3/crates/uv-wasm`) & Interface Web (`v3/web`)** :
  - Rendu WebGL2 (+ fallback Canvas 2D) et 6 vues 2D haute densité (`Uint32Array`), zoom/pan synchronisé, marqueur Terre, *Localize Zoom*, mode comparatif A/B (split / fondu), coloration par observables (LUT perceptuelles), règle géodésique 2 clics.
  - Fenêtres flottantes : **Plan $(\Omega_m, \Omega_\Lambda)$** (iso-âge configurable $t_0 \pm \Delta t_0$ et cellules causales), **Courbes diagnostiques** ($d(z)$, $t_L(z)$, $a(t)$, $1/\sqrt{P(a)}$, $N(z)$, $\xi(r)$ en mode simple ou grille 2×2), **Sandbox** avec aperçu mathématique WYSIWYG et clonage de modèles, **Couleurs**, **À propos**.
  - Import/export complet : fichiers locaux (ASCII, CSV/TSV, JSON/TAP, VOTable XML, HTML, FITS, `.gz`), connecteurs **SDSS DR17** et **Gaia DR3** par tranches avec reprise, cache IndexedDB, exports **PNG / SVG / VOTable / CSV / rapport PDF complet (annexe de thèse)** et partage par URL.
  - Internationalisation complète en **4 langues** (`fr`, `en`, `es`, `de`) avec sélecteur temps réel.

---

## 2. Priorité 1 (Top 1) — Statistique anisotrope & métriques d'homogénéité A/B

Axes scientifiques prioritaires pour l'exploitation quantitative de vrais relevés (`SDSS`, `Gaia`, `Burbridge`) :

- [x] **Fonction de corrélation 2D $\xi(r_\perp, r_\parallel)$ (distorsions dans l'espace des redshifts)** *(fait — carte thermique Canvas/SVG, décomposition ligne de visée et $\sigma_v$ pédagogique sur cône isotrope)*
  - Décomposer chaque séparation de paires $(\vec{x}_i, \vec{x}_j)$ selon la ligne de visée moyenne (composante radiale $r_\parallel$ et transverse $r_\perp$) via l'estimateur de Landy–Szalay.
  - Visualiser directement sur les données les signatures observationnelles réelles : allongement radial aux petites échelles (*Fingers of God*) et aplatissement Kaiser aux grandes échelles (sans altération artificielle des positions individuelles du catalogue).
  - Option pédagogique sur le *cône isotrope synthétique* : injection d'un champ de vitesses aléatoires $\sigma_v$ pour illustrer la déformation en $z_{\mathrm{obs}}$.
- [ ] **Distorsion de volume A/B & test d'homogénéité radiale ($V/V_{\max}$)**
  - Tracer et quantifier le rapport des volumes comobiles différentiels $\Delta V_B(z) / \Delta V_A(z)$ dans la comparaison A/B.
  - Ajouter un test statistique radial ($V/V_{\max}$ moyen et statistique KS / $\chi^2$ normalisée) confrontant la distribution observée du catalogue (ou de la sélection hypercube) à la prédiction isotrope homogène du modèle actif.

---

## 3. Priorité 2 (Top 2) — Cône de lumière passé & topologies compactes

Axes cosmographiques et géométriques fidèles à l'esprit historique CPT Marseille :

- [ ] **Cône de lumière passé, tranches temporelles & bascule $d_C$ / $d_A$**
  - Ajouter un mode de visualisation en **distance diamètre angulaire physique $d_A(z)$** (en plus de $d_C(z)$) afin d'observer directement l'inversion d'échelle angulaire à grand $z$ et d'afficher l'équivalence $\theta \leftrightarrow \mathrm{kpc}$.
  - Ajouter un filtre/curseur de **tranche d'époque cosmique** $[t(z) - \Delta t, t(z) + \Delta t]$ et un graphe espace-temps $(d_C(z), t_L(z))$ reliant distance observée et âge à l'émission.
- [ ] **Topologies compactes (espaces multiconnexes)**
  - **Tore plat $T^3$** : repliement périodique de taille fondamentale $L_x \times L_y \times L_z$ réglable, pavage visuel des mailles voisines en 3D/6 vues et détection de paires candidates (*images fantômes*).
  - **Extension $S^3$ (optionnelle)** : espace dodécaédrique de Poincaré (générateurs $I^*$) pour les modèles fermés courbes.

---

## 4. Priorité 3 — Compléments cosmologiques & mise à l'échelle

- [ ] **Presets alternatifs complémentaires (`v3/config/models/`)** : modèles prêts à l'emploi pour constantes variables (VSL $c(z)$), cosmologie à rebond / torsion (type Poplawski) et paramétrisation MOND effective (déjà prototypables dès aujourd'hui dans le Sandbox).
- [ ] **Export JSON d'une sélection hypercube 4D** (en complément des exports CSV et VOTable déjà actifs).
- [ ] **Web Worker pour très gros catalogues ($> 10^6$ objets)** : déport asynchrone de l'intégration/tabulation et du plongement 4D hors du thread principal.
