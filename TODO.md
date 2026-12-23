# TODO — Chantiers techniques et scientifiques à venir (V3)

Les chantiers précédents — socle 4D/Hermite, Top 1 ($\xi(r_\perp, r_\parallel)$, distorsion de volume A/B, test radial $V/V_{\max}$), Top 2 ($d_A(z)$, filtre d'époque, topologies compactes $T^3$ et $S^3/I^*$) et Top 3 (presets `vsl`/`bounce_torsion`/`mond_effective`, export JSON, Web Worker $> 10^6$ objets, `cargo-mutants` initial) — sont **terminés et archivés dans l'historique Git**.

Ce document recense uniquement les **points de vigilance scientifiques et travaux d'ingénierie restants** identifiés lors de la revue cosmologique de la V3.

---

## 1. Vigilance statistique : biais de sélection & test $V/V_{\max}$

### 1.1 Clarification et extension du test $V/V_{\max}$ (`uv-core::diagnostics`, `DiagnosticsWindow`, PDF)
- [ ] **Documentation & avertissement UI/PDF** : préciser explicitement dans `compute_radial_homogeneity`, les infobulles UI et l'annexe PDF que la statistique actuelle $(V(z)-V_{\min})/(V_{\max}-V_{\min})$ suppose un échantillon **complet en volume** (ou synthétique) et qu'un écart à $0{,}5$ sur un relevé réel limité en flux reflète conjointement la géométrie, l'évolution de luminosité et la coupure observationnelle (effet Malmquist).
- [ ] **Option $V/V_{\max}$ de Schmidt (1968) pondéré par limite de flux** : ajouter un paramètre optionnel `apparent_mag_limit` ($m_{\lim}$) et une correction $K(z)$ simplifiée (spectre en loi de puissance $\alpha_\nu$) pour calculer $z_{\max, i}$ et $V_{\max, i}$ par objet lorsque la magnitude apparente est présente dans le catalogue.
- [ ] **Fonction de sélection radiale $S(z)$** : permettre d'injecter un profil $n(z)$ empirique lissé (histogramme/KDE) dans la génération du catalogue aléatoire de référence plutôt que de supposer systématiquement $dN \propto dV_C$.

---

## 2. Vigilance estimateurs : $\xi(r)$, $\xi(r_\perp, r_\parallel)$ et incertitudes

### 2.1 Masque angulaire, montée en charge $O(N^2)$ et erreurs (`uv-core::diagnostics`)
- [ ] **Catalogue aléatoire / masque externe** : autoriser la fourniture d'un catalogue aléatoire $R$ externe (ou d'un masque angulaire) pour éviter les effets de bord du cône englobant unique (`bounding_cone_config`) sur des relevés découpés comme SDSS.
- [ ] **Accélération spatiale du comptage de paires** : remplacer le double parcours naïf borné à `MAX_CORR_DATA_SAMPLES = 600` (`sample_uniform_strided`) et `MAX_CORR_RANDOM_SAMPLES = 800` par une grille spatiale ou un arbre (*kd-tree* / *ball-tree* sur $S^3, H^3, \mathbb{R}^3$) afin d'exploiter des échantillons plus vastes sans figer le Worker.
- [ ] **Barres d'erreur réalistes** : compléter l'estimation poissonienne `sigma_a` ($\approx (1+\xi)/\sqrt{DD}$) dans `CorrelationBin` par un estimateur *jackknife* par sous-régions angulaires (ou *bootstrap*) rendant compte de la variance cosmique et de la corrélation entre paires.

---

## 3. Vigilance géométrique : courbure forte & topologies compactes

### 3.1 Décomposition $(r_\perp, r_\parallel)$ et quotient topologique (`uv-core::diagnostics`, `geometry.rs`)
- [x] **Projection tangente géodésique exacte dans `pair_perp_para`** : remplacer l'approximation actuelle (médiane cartésienne 3D $(a+b)/2$ rééchelonnée par $d_{\mathrm{geod}} / \|\Delta\vec{x}\|_3$) par la décomposition rigoureuse le long du vecteur tangent à la géodésique joignant l'observateur au point milieu sur $S^3$ (`Euclidean4D`) et $H^3$ (`Minkowski31`), critique dès que la séparation n'est plus négligeable devant $R_0$.
- [x] **Corrélation à 2 points en espace multiconnexe** : ajouter une option dans `compute_correlation_xi` / `compute_correlation_2d` pour évaluer les séparations via `CompactTopologyConfig::minimal_geodesic_distance` (en $T^3$ et $S^3/I^*$) au lieu de `pair_chord_sq` dans le recouvrement universel, afin d'observer directement la signature des paires fantômes.

---

## 4. Vigilance physique : modèles phénoménologiques & Sandbox

### 4.1 Dualité d'Etherington et constantes variables (`uv-core::models::custom`, `v3/config/models/`)
- [ ] **Traçabilité des hypothèses FLRW dans le Sandbox & rapport PDF** : signaler explicitement lorsqu'un modèle `CustomEquationModel` défini par `distance_expr` (ex. `janus.json`) ou `hubble_expr` effective (ex. `vsl.json`) hérite par défaut des relations métriques FLRW $D_L = (1+z) D_M$, $D_A = D_M/(1+z)$ et $V_C(z)$ (dualité d'Etherington et $c$ constant dans $D_H$).
- [ ] **Surcharges optionnelles $D_L(z)$, $D_A(z)$ et $c(z)$** : évaluer l'ajout de champs optionnels `luminosity_distance_expr` / `angular_distance_expr` (ou d'un facteur de violation de la dualité $(1+z)^\eta$ et d'une vitesse $c(z)$ cohérente dans l'intégrande de distance) dans `CustomModelConfig`, accompagnés de tests unitaires dédiés et de la vérification `cargo mutants -p uv-core`.
