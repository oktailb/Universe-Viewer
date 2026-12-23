# Universe Viewer — ROADMAP (V3)

## 1. Socle acquis (V3.0 opérationnelle)

La base scientifique, WASM et WebGL2 de **Universe Viewer V3** (`v3/`) est fonctionnelle, validée et déployable :

- **Cœur scientifique Rust pur (`v3/crates/uv-core`)** :
  - **13 modèles intégrés** (`flrw_lcdm`, lumière fatiguée, Milne, $R_h = ct$, Einstein–de Sitter, de Sitter, radiatif pur, DGP 5D, gaz de Chaplygin généralisé, Cardassian, SIV, cosmographie cinématique $(q_0, j_0)$, Janus bimétrique), **presets externes** (`vsl.json`, `bounce_torsion.json`, `mond_effective.json`) et évaluateur live **Sandbox** (`sandbox.rs`, `CustomEquationModel`).
  - **Cosmographie 4D & topologies compactes** : plongement exact ($S^3 \subset \mathbb{R}^4$, $H^3 \subset \mathbb{R}^{3,1}$, $\mathbb{R}^3$), projections 3D (*orthogonale, stéréographique, gnomonique*), 6 vues orthogonales, hypercube 4D, distances géodésiques exactes, bascule radiale $d_C(z) / d_A(z)$, filtre d'époque $[t_{L,\min}, t_{L,\max}]$, cône isotrope sur $S^2$ (avec option $\sigma_v$), et topologies multiconnexes **tore plat $T^3$** / **dodécaèdre de Poincaré $S^3/I^*$**.
  - **Diagnostics statistiques & plan des paramètres** : plan $(\Omega_m, \Omega_\Lambda)$ (frontières analytiques, iso-âge $t_0 \pm \Delta t_0$, cellules causales à $z_{\mathrm{dec}}$), courbes comparatives A/B dont distorsion de volume $(dV_B/dz)/(dV_A/dz)$, histogramme $N(z)$, test radial $V/V_{\max}$ (KS $D$, $\chi^2_\nu$), fonctions de corrélation 1D $\xi(r)$ et 2D $\xi(r_\perp, r_\parallel)$ (Landy–Szalay).
  - **Précision & robustesse** : constantes et tolérances externalisées (`v3/config/constants.json`, `numerics.json`), validation croisée Astropy ($< 10^{-8}$), tests de mutation (`cargo-mutants`) et gestion non bloquante des domaines partiels.
- **Passerelle WASM (`v3/crates/uv-wasm`) & Interface Web (`v3/web`)** :
  - Exécution asynchrone dans un Web Worker dédié (`wasmWorker.ts` / `wasmClient.ts`) avec transfert *zero-copy* (`Transferable`) pour catalogues $> 10^6$ objets, rendu WebGL2 (+ fallback Canvas 2D), mode comparatif A/B, règle géodésique 2 clics.
  - Connecteurs locaux (ASCII, CSV/TSV, JSON/TAP, VOTable XML, HTML, FITS, `.gz`) et distants (**SDSS DR17**, **Gaia DR3**) avec cache IndexedDB, exports **CSV / VOTable / JSON / PNG / SVG / rapport PDF complet (annexe de thèse)** et interface en **4 langues** (`fr`, `en`, `es`, `de`).

---

## 2. Chantier prioritaire — Rigueur statistique sur relevés réels (biais de sélection & estimateurs)

Points de vigilance identifiés lors de la revue scientifique du moteur pour l'exploitation quantitative de catalogues observationnels profonds (SDSS, Gaia, relevés de quasars) :

- **Test $V/V_{\max}$ & effet Malmquist (`uv-core::diagnostics`)** :
  - Distinguer explicitement dans l'interface et le rapport PDF l'homogénéité en volume géométrique (valide pour un échantillon complet en volume ou synthétique) du véritable test de Schmidt (1968) pour un catalogue limité en flux.
  - Introduire une modélisation optionnelle de la limite en magnitude apparente $m_{\lim}$ (avec correction $K(z)$ simple et $D_L(z)$) ou d'une fonction de sélection radiale $S(z) / n(z)$ afin d'éviter de confondre géométrie cosmologique et biais de sélection.
- **Estimateur de Landy–Szalay $\xi(r)$ & $\xi(r_\perp, r_\parallel)$ haute fidélité** :
  - Supporter un masque angulaire réaliste et un profil radial $n(z)$ empirique/lissé (ou un catalogue aléatoire importé) en complément du cône englobant uniforme actuel.
  - Lever le plafond de sous-échantillonnage $O(N^2)$ (`MAX_CORR_DATA_SAMPLES = 600`) via un partitionnement spatial (grille / arbre) pour exploiter des relevés massifs.
  - Remplacer ou compléter l'approximation poissonienne de $\sigma_\xi$ par un rééchantillonnage (*jackknife* spatial par sous-régions ou *bootstrap*) capturant la covariance des paires.

---

## 3. Chantier géométrique & topologique — Courbure forte et espaces multiconnexes

- **Décomposition $(r_\perp, r_\parallel)$ exacte en géométrie courbe (`pair_perp_para`)** :
  - Passer de la projection sur la médiane cartésienne 3D rééchelonnée par $d_{\mathrm{geod}} / \|\Delta \vec{x}\|_3$ à une projection tangente géodésique exacte sur $S^3$ et $H^3$ le long de la géodésique reliant l'observateur au point milieu sur la variété (indispensable aux grandes séparations devant $R_0$).
- **Corrélation à 2 points dans les topologies compactes ($T^3$, $S^3/I^*$)** :
  - Relier `CompactTopologyConfig::minimal_geodesic_distance` aux compteurs de paires de $\xi(r)$ et $\xi(r_\perp, r_\parallel)$ pour permettre l'étude directe des signatures topologiques (paires fantômes / échelle d'injectivité).

---

## 4. Chantier physique — Hypothèses des modèles phénoménologiques & Sandbox

- **Dualité d'Etherington & modèles non métriques / à constantes variables** :
  - Expliciter dans le Sandbox et le rapport PDF que les modèles définis par $d(z)$ directe (`distance_expr`, ex. `janus.json`) ou par $E(z)$ effectif (ex. `vsl.json`) utilisent par défaut les relations FLRW standard $D_L = (1+z) D_M$, $D_A = D_M/(1+z)$ et $V_C(z)$ associées à la signature choisie.
  - Permettre la surcharge optionnelle de $D_L(z)$ / $D_A(z)$ (ou de la variation effective $c(z)$ dans $D_H$ et les temps de regard) dans `CustomEquationModel` pour les théories violant la dualité de distance ou la constance de $c$.
