# TODO — Chantiers techniques et scientifiques à venir (V3)

Les chantiers précédents — socle 4D/Hermite, Top 1 ($\xi(r_\perp, r_\parallel)$, distorsion de volume A/B, test radial $V/V_{\max}$), Top 2 ($d_A(z)$, filtre d'époque, topologies compactes $T^3$ et $S^3/I^*$) et Top 3 (presets `vsl`/`bounce_torsion`/`mond_effective`, export JSON, Web Worker $> 10^6$ objets, `cargo-mutants` initial) — sont **terminés et archivés dans l'historique Git**.

Ce document recense uniquement les **points de vigilance scientifiques et travaux d'ingénierie restants** identifiés lors de la revue cosmologique de la V3.

---

## 1. Vigilance statistique : biais de sélection & test $V/V_{\max}$

### 1.1 Clarification et extension du test $V/V_{\max}$ (`uv-core::diagnostics`, `DiagnosticsWindow`, PDF)
- [x] **Documentation & avertissement UI/PDF** : préciser explicitement dans `compute_radial_homogeneity`, `DiagnosticsWindow` et l'annexe PDF que le mode géométrique sans limite de flux suppose un échantillon complet en volume (risque de biais de Malmquist si limité en flux).
- [x] **Option $V/V_{\max}$ de Schmidt (1968) pondéré par limite de flux** : `SchmidtFluxConfig` et `compute_schmidt_v_vmax` (`apparent_mag_limit` $m_{\lim}$, indice spectral `k_corr_alpha` $\alpha_\nu$) calculant $z_{\max, i}$ et $V_{\max, i}$ par objet, exposés via `uv-wasm` et `DiagnosticsWindow`.
- [x] **Fonction de sélection radiale $S(z)$** : `RadialSelectionMode::EmpiricalSmoothedNz` (KDE gaussienne à réflexion $[z_{\min}, z_{\max}]$ avec largeur de Silverman) pour le catalogue aléatoire $R$ dans $\xi(r)$ / $\xi(r_\perp, r_\parallel)$ (en plus de $dN \propto dV_C$ purement volumique), exposé via `uv-wasm` et `DiagnosticsWindow`.

---

## 2. Vigilance estimateurs : $\xi(r)$, $\xi(r_\perp, r_\parallel)$ et incertitudes

### 2.1 Masque angulaire, montée en charge $O(N^2)$ et erreurs (`uv-core::diagnostics`)
- [x] **Catalogue aléatoire / masque externe** : support d'un catalogue aléatoire externe $R$ (`CorrelationOptions::external_randoms` / `RadialSelectionMode::ExternalCatalog` dans `uv-core`, import multi-format `load_random_catalog*` dans `uv-wasm` et sélecteur/effacement de fichier dans `DiagnosticsWindow`) éliminant les biais de bord et de masques complexes (type SDSS).
- [x] **Accélération spatiale du comptage de paires** : élagage exact par fenêtre radiale $|D_C(a) - D_C(b)| \le r_{\max}$ (inégalité triangulaire valide sur $\mathbb{R}^3, S^3, H^3$), relevant le plafond d'échantillonnage de `600`/`800` à `1000`/`1200` hors topologies compactes.
- [x] **Barres d'erreur réalistes** : compléter l'estimation poissonienne `sigma_a` ($\approx (1+\xi)/\sqrt{DD}$) dans `CorrelationBin` par un estimateur *jackknife* par sous-régions angulaires (`jackknife_sigma_a` sur 8 secteurs azimutaux) rendant compte de la variance cosmique et de la corrélation entre paires.

---

## 3. Vigilance géométrique : courbure forte & topologies compactes

### 3.1 Décomposition $(r_\perp, r_\parallel)$ et quotient topologique (`uv-core::diagnostics`, `geometry.rs`)
- [x] **Projection tangente géodésique exacte dans `pair_perp_para`** : remplacer l'approximation actuelle (médiane cartésienne 3D $(a+b)/2$ rééchelonnée par $d_{\mathrm{geod}} / \|\Delta\vec{x}\|_3$) par la décomposition rigoureuse le long du vecteur tangent à la géodésique joignant l'observateur au point milieu sur $S^3$ (`Euclidean4D`) et $H^3$ (`Minkowski31`), critique dès que la séparation n'est plus négligeable devant $R_0$.
- [x] **Corrélation à 2 points en espace multiconnexe** : ajouter une option dans `compute_correlation_xi` / `compute_correlation_2d` pour évaluer les séparations via `CompactTopologyConfig::minimal_geodesic_distance` (en $T^3$ et $S^3/I^*$) au lieu de `pair_chord_sq` dans le recouvrement universel, afin d'observer directement la signature des paires fantômes.

---

## 4. Vigilance physique : modèles phénoménologiques & Sandbox

### 4.1 Dualité d'Etherington et constantes variables (`uv-core::models::custom`, `v3/config/models/`)
- [x] **Traçabilité des hypothèses FLRW dans le Sandbox & rapport PDF** : signaler explicitement lorsqu'un modèle `CustomEquationModel` défini par `distance_expr` (ex. `janus.json`) ou `hubble_expr` effective (ex. `vsl.json`) hérite par défaut des relations métriques FLRW $D_L = (1+z) D_M$, $D_A = D_M/(1+z)$ et $V_C(z)$ (dualité d'Etherington et $c$ constant dans $D_H$), ou contourne la dualité par surcharge `d_L(z)` / `d_A(z)`.
- [x] **Surcharges optionnelles avancées (`(1+z)^η` / `c(z)` dans $t_L$)** : ajout de `speed_of_light_expr` (couplant $c(z)$ dans $\int c(z')/H(z')\,dz'$ sans biaiser $t_L(z)$, appliqué à `vsl.json`) et `etherington_eta_expr` ($\eta(z)$ donnant $D_L = (1+z)^{1+\eta} D_M$), plus variable `dm` dans `CustomModelConfig`, `SandboxWindow` et le rapport PDF.
