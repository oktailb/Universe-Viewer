# Universe Viewer — ROADMAP (V3)

## 1. Socle acquis (V3.1 opérationnelle)

La base scientifique, WASM et WebGL2 de **Universe Viewer V3** (`v3/`) ainsi que le plan complet de vigilance cosmologique sont fonctionnels, validés et déployables :

- **Cœur scientifique Rust pur (`v3/crates/uv-core`)** :
  - **13 modèles intégrés**, presets externes (`vsl.json`, `bounce_torsion.json`, `mond_effective.json`) et évaluateur live **Sandbox** (`CustomEquationModel`) avec couplage exact $c(z)$ dans $D_C(z)$ (sans biaiser $t_L(z)$), facteur de violation d'Etherington $\eta(z)$ ($D_L = (1+z)^{1+\eta} D_M$), variable transverse `dm` et traçabilité explicite des hypothèses FLRW (UI & PDF).
  - **Cosmographie 4D & topologies compactes** : plongement exact ($S^3 \subset \mathbb{R}^4$, $H^3 \subset \mathbb{R}^{3,1}$, $\mathbb{R}^3$), projections 3D (*orthogonale, stéréographique, gnomonique*), 6 vues orthogonales, hypercube 4D, distances géodésiques exactes, bascule radiale $d_C(z) / d_A(z)$, filtre d'époque $[t_{L,\min}, t_{L,\max}]$, cône isotrope sur $S^2$ (avec $\sigma_v$), et topologies multiconnexes **tore plat $T^3$** / **dodécaèdre de Poincaré $S^3/I^*$**.
  - **Diagnostics statistiques & plan des paramètres** : plan $(\Omega_m, \Omega_\Lambda)$, test radial $V/V_{\max}$ géométrique et pondéré de Schmidt (1968) sous limite de flux ($m_{\lim}, \alpha_\nu$), corrélations $\xi(r)$ et $\xi(r_\perp, r_\parallel)$ avec projection tangente géodésique exacte en courbure forte (sans annulation $\sqrt{1-\cos^2\theta}$), support $T^3$ / $S^3/I^*$, élagage radial $|D_C(a) - D_C(b)| \le r_{\max}$, erreurs jackknife spatiales (8 secteurs), sélection empirique lissée $S(z)$ (`EmpiricalSmoothedNz`) et catalogue aléatoire externe $R$.
  - **Précision & robustesse** : constantes/tolérances externalisées (`v3/config/`), validation croisée Astropy ($< 10^{-8}$), tests de mutation (`cargo-mutants`) et gestion non bloquante des domaines partiels.
- **Passerelle WASM (`v3/crates/uv-wasm`) & Interface Web (`v3/web`)** :
  - Web Worker dédié (`wasmWorker.ts` / `wasmClient.ts`) avec transfert *zero-copy*, rendu WebGL2 (+ Canvas 2D), mode comparatif A/B, règle géodésique 2 clics, connecteurs locaux multi-formats (ASCII, CSV/TSV, JSON/TAP, VOTable XML, HTML, FITS, `.gz`), connecteurs distants initiaux (**SDSS DR17**, **Gaia DR3**), cache IndexedDB, exports **CSV / VOTable / JSON / PNG / SVG / PDF** et i18n **4 langues** (`fr`, `en`, `es`, `de`).

---

## 2. Chantier prioritaire — Montée en charge au-delà de $10^6$ objets (`v3/web`, `uv-wasm`)

Lever les derniers verrous applicatifs pour l'import et la manipulation de catalogues multi-millions (ex. relevés complets SDSS, Gaia, GLADE+, DESI) dans les limites physiques de la mémoire linéaire WASM 32 bits :

- **Suppression du plafond artificiel à $10^6$ objets** :
  - Retirer le bridage `MAX_TOTAL_LIMIT = 1_000_000` et la limite statique `MAX_SLICES = 200` dans [onlineCatalogs.ts](v3/web/src/onlineCatalogs.ts) et [onlineCatalogWindow.ts](v3/web/src/ui/onlineCatalogWindow.ts), en conservant uniquement la taille maximale par requête serveur (`serverMaxSlice`).
  - Étendre les options de plafond d'affichage (`displayCap`) dans [ui/index.ts](v3/web/src/ui/index.ts) au-delà de `1 000 000` (tout en conservant `0 = Illimité`).
- **Robustesse mémoire & I/O multi-millions** :
  - Préserver la fluidité de chargement par tranches, la tolérance d'IndexedDB et des exports locaux lorsque les chaînes CSV complètes approchent ou dépassent plusieurs centaines de Mo (export segmenté / streaming et garde-fou mémoire clair en i18n).

---

## 3. Chantier catalogues — Nouvelles sources astronomiques publiques (sans compte)

Élargir la couverture céleste (hémisphère Sud, tout-ciel local, quasars lointains, grands relevés spectroscopiques modernes) via des endpoints IVOA/TAP sans authentification :

- **Sources CORS natives en production statique (CDS TAPVizieR — `tapvizier.cds.unistra.fr`)** :
  - **Milliquas v8** (`"VII/294/catalog"`, Flesch 2023) : quasars et AGN tout-ciel à grand redshift.
  - **GLADE+** (`"VII/291/gladep"`, Dálya et al. 2022) : catalogue galactique tout-ciel multi-millions.
  - **2MRS** (`"J/ApJS/199/26/table3"`, Huchra et al. 2012) : relevé proche tout-ciel ($z \lesssim 0.1$, structures locales / vides).
  - **6dFGS DR3** (`"VII/259/6dfgs"`, Jones et al. 2009) & **2dFGRS** (`"VII/250/2dfgrs"`, Colless et al. 2001) : couverture complémentaire de l'hémisphère Sud.
- **Sources profondes / de référence via proxy dev (et relais optionnel)** :
  - **DESI DR1** (`desi_dr1.zpix` sur NOIRLab Astro Data Lab `datalab.noirlab.edu/tap/sync`) : millions de spectres `GALAXY` et `QSO` (`mean_fiber_ra`, `mean_fiber_dec`, `z`, `zwarn = 0`).
  - **SIMBAD TAP** (`simbad.cds.unistra.fr/simbad/sim-tap/sync`, table `basic` / `rvz_redshift`) : objets extragalactiques proches et brillants de référence.
