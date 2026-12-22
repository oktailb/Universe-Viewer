# TODO — Chantiers techniques à venir (V3)

Les chantiers de stabilisation initiaux (caches 4D, tabulation Hermite $D_C(z)$, factorisation géométrique, durcissement parseurs/contraintes, campagne `cargo-mutants` initiale, mode A/B Sandbox, héritage V0/V1/V2 et gestion des domaines partiels) sont **terminés et archivés dans l'historique Git**.

Ce document détaille uniquement le travail d'ingénierie à réaliser par ordre de priorité.

---

## 1. Top 1 — Statistique 2D $\xi(r_\perp, r_\parallel)$, distorsion de volume & test $V/V_{\max}$

### 1.1 Corrélation anisotrope $\xi(r_\perp, r_\parallel)$ (`uv-core::diagnostics`, `uv-wasm`, `DiagnosticsWindow`)
- **Mathématiques (`v3/crates/uv-core/src/diagnostics.rs`)** :
  - À partir de paires $(p_i, p_j)$ en espace comobile, définir le vecteur ligne de visée médian $\hat{\ell} = \widehat{p_i + p_j}$ et la séparation $\vec{s} = p_j - p_i$ (généralisable via projections géodésiques en géométrie courbe).
  - Calculer $r_\parallel = |\vec{s} \cdot \hat{\ell}|$ et $r_\perp = \|\vec{s} - (\vec{s}\cdot\hat{\ell})\hat{\ell}\|$, puis accumuler `DD`, `DR`, `RR` sur une grille 2D $(N_\perp \times N_\parallel)$ avec estimateur de Landy–Szalay.
  - Exposer `compute_correlation_2d` dans `uv-core` puis `compute_correlation_xi_2d` dans `uv-wasm`.
- **Interface (`v3/web/src/ui/diagnosticsWindow.ts`)** :
  - Nouveau type de graphique `correlation_xi_2d` rendu en **carte thermique (heatmap)** $(r_\perp, r_\parallel)$ avec palette perceptuelle, échelle symétrique et export SVG/PDF.
- **Extension pédagogique optionnelle (cône isotrope)** :
  - Paramètre optionnel `peculiar_velocity_sigma_km_s` sur `IsotropicConeConfig` décalant $z_{\mathrm{obs}} = (1 + z_{\mathrm{cosmo}})(1 + v_\parallel / c) - 1$ pour illustrer les *Fingers of God* dans le cône synthétique sans altérer le catalogue réel.

### 1.2 Distorsion de volume A/B & test radial $V/V_{\max}$ (`uv-core::diagnostics`, `uv-wasm`, `ui/`)
- **Cœur (`diagnostics.rs`)** :
  - Étendre `ComparisonReport` (ou ajouter `compute_volume_distortion_curve`) pour fournir le ratio différentiel $\frac{dV_B/dz}{dV_A/dz}$ sur $[0, z_{\max}]$.
  - Ajouter `compute_radial_homogeneity` calculant $\langle V(z)/V(z_{\max}) \rangle$ (attendu $= 0.5$ pour un échantillon homogène complet en volume) et un test $\chi^2$ / KS normalisé par rapport aux effectifs attendus du modèle actif.
- **Tests & validation** : tests unitaires analytiques sur univers plat uniforme ($\langle V/V_{\max} \rangle \approx 0.5$), vérification i18n dans `config_i18n.rs`, et mise à jour des exports PDF.

---

## 2. Top 2 — Cône de lumière passé, tranches temporelles & topologies compactes

### 2.1 Mode d'affichage $d_A(z)$ & tranches d'époque (`uv-core`, `uv-wasm`, `v3/web/`)
- **Cœur & passerelle (`uv-wasm/src/lib.rs`)** :
  - Ajouter un mode radial sélectionnable (`"comoving"` $d_C$ par défaut vs `"angular_diameter"` $d_A = d_M / (1+z)$) dans `SlotCache` / plongement 3D.
  - Exposer un calcul d'âge cosmique $t(z)$ et d'échelle physique par seconde d'arc ($\text{kpc}/\text{arcsec}$) dans `object_info_key`.
- **Interface (`v3/web/src/ui/index.ts`, `main.ts`)** :
  - Sélecteur de rayon cosmographique (`Comobile d_C` / `Angulaire d_A`) et filtre non destructif par **tranche de temps de regard en arrière $[t_{L,\min}, t_{L,\max}]$** (affichage visuel ou atténuation des objets hors tranche, sans supprimer d'objets du catalogue).
  - Courbe espace-temps $(d_C(z), t_L(z))$ dans `DiagnosticsWindow`.

### 2.2 Topologie compacte : tore plat $T^3$ (et extension Poincaré $S^3$) (`uv-core::geometry`, `uv-wasm`, `renderer/`)
- **Cœur (`geometry.rs`)** :
  - Ajouter une structure `CompactTopologyConfig` (`FlatTorus3 { lx_mpc, ly_mpc, lz_mpc }` dans un premier temps) avec :
    - Repliement d'un point dans la maille fondamentale $[-L/2, L/2]^3$.
    - Génération des répliques adjacentes ($[-1, 0, 1]^3$) et calcul de distance géodésique minimale sur $T^3$.
- **Interface & rendu (`renderer/`, `sixViews.ts`, `ui/`)** :
  - Panneau optionnel « Topologie » (taille de maille $L$ en Mpc, affichage des arêtes de la boîte fondamentale et des répliques semi-transparentes en 3D et 6 vues).
  - Phase ultérieure : générateurs du dodécaèdre de Poincaré sur $S^3$ si géométrie fermée active.

---

## 3. Priorité 3 — Presets alternatifs, export sélection JSON & Web Worker

- [ ] **Presets externes (`v3/config/models/`)** :
  - `vsl.json` : vitesse de la lumière variable $c(z)$ paramétrée via expression Sandbox validée.
  - `bounce_torsion.json` : cosmologie à rebond analytique non singulière (ex. terme $-\Omega_{\mathrm{tor}}(1+z)^6$) testant aussi les bornes de domaine.
  - `mond_effective.json` : paramétrisation effective de gravité modifiée à grand redshift.
- [ ] **Export JSON d'une sélection hypercube 4D (`uv-wasm`, `ui/`)** :
  - Ajouter `export_catalog_json(mask)` exportant métadonnées du modèle actif + tableau d'objets sélectionnés (`id, ra_deg, dec_deg, redshift, magnitude`).
- [ ] **Web Worker haute volumétrie ($> 10^6$ objets)** :
  - Instancier `UniverseSession` dans un Worker dédié et transférer les `Float32Array` de positions/scalaires vers le thread principal via buffers `Transferable`.
- [ ] **Hygiène continue** :
  - Exécuter `cargo mutants -p uv-core` sur chaque nouveau module (`diagnostics.rs`, `geometry.rs`) avant validation finale et tenir `fr/en/es/de.json` synchronisés via `config_i18n.rs`.
