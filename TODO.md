# TODO — Chantiers techniques à venir (V3)

Les chantiers de stabilisation initiaux (caches 4D, tabulation Hermite $D_C(z)$, factorisation géométrique, durcissement parseurs/contraintes, campagne `cargo-mutants` initiale, mode A/B Sandbox, héritage V0/V1/V2 et gestion des domaines partiels) sont **terminés et archivés dans l'historique Git**.

Ce document détaille uniquement le travail d'ingénierie à réaliser par ordre de priorité.

---

## 1. Top 1 — Statistique 2D $\xi(r_\perp, r_\parallel)$, distorsion de volume & test $V/V_{\max}$

### 1.1 Corrélation anisotrope $\xi(r_\perp, r_\parallel)$ (`uv-core::diagnostics`, `uv-wasm`, `DiagnosticsWindow`) *(fait)*
- [x] **Mathématiques (`v3/crates/uv-core/src/diagnostics.rs`)** : décomposition $(r_\perp, r_\parallel)$ le long de la ligne de visée médiane $\hat{\ell} = \widehat{p_i + p_j}$ (étendue aux géométries courbes), grille Landy–Szalay `compute_correlation_2d` et passerelle `compute_correlation_xi_2d` dans `uv-wasm`.
- [x] **Interface (`v3/web/src/ui/diagnosticsWindow.ts`)** : vue `correlation_xi_2d` rendue en carte thermique divergente symétrique (Canvas 2D + export SVG/PDF).
- [x] **Extension pédagogique optionnelle (cône isotrope)** : paramètre `sigma_v_km_s` via `generate_isotropic_catalog_with_rsd` (composition Doppler relativiste) et champ UI `iso-sigmaVKmS` pour illustrer les *Fingers of God* sans altérer le catalogue réel.

### 1.2 Distorsion de volume A/B & test radial $V/V_{\max}$ (`uv-core::diagnostics`, `uv-wasm`, `ui/`) *(fait)*
- [x] **Cœur (`diagnostics.rs`, `uv-wasm/src/lib.rs`)** : `compute_volume_distortion_curve` (ratio $(dV_B/dz)/(dV_A/dz)$ sur $[0, z_{\max}]$) et `compute_radial_homogeneity` ($\langle V/V_{\max} \rangle$, KS $D$, $\chi^2_\nu$ et bins uniformes $u \in [0, 1]$ tabulés pour gros catalogues).
- [x] **Interface, PDF & tests** : vues `volume_distortion` et `radial_homogeneity` dans `DiagnosticsWindow`, synthèse dans le rapport PDF, traductions 4 langues et tests analytiques + E2E.

---

## 2. Top 2 — Cône de lumière passé, tranches temporelles & topologies compactes

### 2.1 Mode d'affichage $d_A(z)$ & tranches d'époque (`uv-core`, `uv-wasm`, `v3/web/`) — [x]
- **Cœur & passerelle (`uv-wasm/src/lib.rs`)** :
  - [x] Ajouter un mode radial sélectionnable (`"comoving"` $d_C$ par défaut vs `"angular_diameter"` $d_A = d_M / (1+z)$) dans `SlotCache` / plongement 3D.
  - [x] Exposer un calcul d'âge cosmique $t(z)$ et d'échelle physique par seconde d'arc ($\text{kpc}/\text{arcsec}$) dans `object_info_key`.
- **Interface (`v3/web/src/ui/index.ts`, `main.ts`)** :
  - [x] Sélecteur de rayon cosmographique (`Comobile d_C` / `Angulaire d_A`) et filtre non destructif par **tranche de temps de regard en arrière $[t_{L,\min}, t_{L,\max}]$** (atténuation/isolation des objets hors tranche, sans supprimer d'objets du catalogue).
  - [x] Courbe espace-temps $(d_C(z), t_L(z))$ dans `DiagnosticsWindow`.

### 2.2 Topologie compacte : tore plat $T^3$ (et extension Poincaré $S^3$) (`uv-core::geometry`, `uv-wasm`, `renderer/`) — [x]
- **Cœur (`geometry.rs`)** :
  - [x] Ajouter une structure `CompactTopologyConfig` (`FlatTorus3 { lx_mpc, ly_mpc, lz_mpc }` et `PoincareDodecahedron` sur $S^3/I^*$) avec :
    - Repliement d'un point dans le domaine fondamental ($[-L/2, L/2)^3$ ou cellule de Dirichlet dodécaédrique).
    - Génération des répliques adjacentes (26 mailles $T^3$, 12 faces $S^3/I^*$) et calcul de distance géodésique minimale.
- **Interface & rendu (`renderer/`, `sixViews.ts`, `ui/`)** :
  - [x] Panneau « Topologie compacte » (taille de maille $L$ en Mpc, affichage des arêtes de la boîte/dodécaèdre fondamental et des répliques semi-transparentes en 3D et 6 vues).
  - [x] Générateurs du dodécaèdre de Poincaré sur $S^3$ activables dès qu'une géométrie fermée ($\Omega_k < 0$) est active.

---

## 3. Priorité 3 — Presets alternatifs, export sélection JSON & Web Worker

- [x] **Presets externes (`v3/config/models/`)** :
  - [x] `vsl.json` : vitesse de la lumière variable $c(z)$ paramétrée via expression Sandbox validée.
  - [x] `bounce_torsion.json` : cosmologie à rebond analytique non singulière (ex. terme $-\Omega_{\mathrm{tor}}(1+z)^6$) testant aussi les bornes de domaine.
  - [x] `mond_effective.json` : paramétrisation effective de gravité modifiée à grand redshift.
- [x] **Export JSON d'une sélection hypercube 4D (`uv-wasm`, `ui/`)** :
  - [x] Ajouter `export_catalog_json(mask)` exportant métadonnées du modèle actif + tableau d'objets sélectionnés (`id, ra_deg, dec_deg, redshift, magnitude`).
- [x] **Web Worker haute volumétrie ($> 10^6$ objets)** :
  - `UniverseSession` exécuté dans un ES Module Worker dédié (`wasmWorker.ts` / `wasmClient.ts`) avec transfert zero-copy `Transferable` des `Float32Array` et `Uint8Array`, pré-allocation/déduplication sans clones `uv-core`/`uv-wasm`, et libération des tampons B hors mode comparatif.
- [x] **Hygiène continue** :
  - `cargo mutants -p uv-core` exécuté sur les nouveaux modules (`catalog.rs`, `geometry.rs`, `diagnostics.rs`) avec durcissement ciblé des tests unitaires, et parité `fr/en/es/de.json` vérifiée par `config_i18n.rs`.
