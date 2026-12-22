# Universe Viewer

**Atelier interactif de cosmographie comparative à grand décalage spectral**, conçu pour les astrophysiciens, cosmologistes et étudiants souhaitant explorer visuellement et quantitativement la distribution des grandes structures de l’Univers (galaxies, quasars) selon différents modèles cosmologiques.

Fonctionne directement dans un navigateur moderne grâce à un moteur scientifique compilé en WebAssembly (`Rust` + `WebGL2`), sans installation requise sur la version en ligne.

---

## 1. Approche scientifique & cosmographique

### Plongement 4D et projections de l’espace-temps
À partir d’un catalogue observationnel $(\alpha, \delta, z)$, Universe Viewer convertit le décalage spectral $z$ en distance comobile $\chi(z)$ (ou $\tau(z)$) selon le modèle cosmologique choisi, puis plonge les objets dans un espace-temps à quatre dimensions $(x, y, z, t)$ respectant la géométrie de courbure :
- **Espace plat ($\Omega_k = 0$)** : plongement euclidien $\mathbb{R}^3$.
- **Espace fermé ($\Omega_k < 0$)** : plongement hypersphérique $S^3 \subset \mathbb{R}^4$.
- **Espace ouvert ($\Omega_k > 0$)** : plongement hyperbolique $H^3 \subset \mathbb{R}^{3,1}$.

L’observation s’effectue dans un repère mobile $(P, Q, R, T)$ orienté par les angles $(\alpha, \delta, \beta)$, où $(P, Q, R)$ forme la base spatiale orientée dans la direction du ciel $(\alpha, \delta)$ avec angle de roulis $\beta$, et $T$ représente l’axe temporel centré par défaut sur l’observateur terrestre.

### Modèles cosmologiques & mode comparatif A/B
L’application permet d’étudier un modèle unique ou de **superposer en temps réel deux modèles A et B** sur les mêmes objets :
- **FLRW $w_0 w_a\mathrm{CDM}$** (plat ou courbe, paramétrage $H_0, \Omega_m, \Omega_\Lambda, \Omega_r, \Omega_k, w_0, w_a$), validé numériquement contre `astropy.cosmology` (écart relatif $< 10^{-8}$).
- **Modèles analytiques de référence** : **Lumière fatiguée** (*Tired Light*), **Milne**, **$R_h = ct$**, **Einstein–de Sitter**.
- **Sandbox d’équations libres** : redéfinition interactive en direct de $E(z)$, $d_C(z)$, $d_L(z)$, $d_A(z)$, $t_L(z)$, $V_C(z)$ ou du plongement 4D libre $(x, y, z, t)$ avec génération automatique des curseurs de paramètres (sur A ou B).

### Visualisation 3D & 6 projections orthogonales
- **Vue 3D WebGL2** : projections **orthogonale**, **stéréographique** et **gnomonique**, marqueur Terre, recentrage rapide sur `(0,0)`, sur la Terre ou sur une sélection, et outil **Localize Zoom**.
- **Grille des 6 vues orthogonales** (*Edge 1–3* purement spatiales et *Front 1–3* incluant l’axe temporel $T$), optimisée jusqu’à **600 000+ objets**, avec zoom proportionnel synchronisé entre vues partageant un même axe.
- **Cône isotrope synthétique** : génération et superposition d’un cône uniforme dans le modèle actif afin de distinguer visuellement les artefacts géométriques des structures réelles.

### Catalogues, analyses statistiques & exports de publication
- **Chargement de catalogues** :
  - Échantillon intégré en un clic (*Burbridge*, 7 236 quasars).
  - Import local par glisser-déposer : **ASCII**, **CSV**, **TSV**, **JSON/TAP**, **VOTable XML**, **HTML**, **FITS (`TABLE` / `BINTABLE`)**, ainsi que leurs versions compressées **`.gz`**.
  - Import en ligne sans compte : **SDSS DR17** (accès direct CORS depuis le navigateur) et **Gaia DR3** (en local via le serveur de développement), par tranches asynchrones avec limite/pause configurables, cache **IndexedDB**, export **`.csv.gz`** horodaté et reprise incrémentale sans doublons.
- **Outils quantitatifs** :
  - **Courbes de diagnostic** (simple ou grille multi-panneaux) : distances $d_C(z), d_L(z), d_A(z)$, temps de regard en arrière $t_L(z)$, volume comobile $V_C(z)$, facteur d’échelle $a(t)$, intégrande $1/E(z)$, histogramme en redshift $N(z)$ et **fonction de corrélation à 2 points $\xi(r)$** (estimateur de Landy–Szalay).
  - **Plan interactif $(\Omega_m, \Omega_\Lambda)$** : sélection directe au clic, frontières de platitude ($\Omega_k = 0$), d’accélération nulle ($q_0 = 0$), de Big Bang / rebond et de recontraction, bande iso-âge $t_0 \pm \Delta t_0$ et calcul des **cellules causales** à $z_{\mathrm{dec}}$.
  - **Règle géodésique exacte** en 2 clics : séparation angulaire, $\Delta z$ et distance comobile / géodésique entre deux objets.
  - **Sélection par hypercube 4D** : isolation, filtrage, centroïde et statistiques en redshift sur une sous-région.
- **Colorimétrie & exports** :
  - Coloration par **redshift ($z$)**, **distance comobile**, **magnitude apparente ($m$) / absolue ($M$)** ou **écart A/B (%)**, palettes perceptives (*Spectre*, *Viridis*, *Plasma*, *Thermique*), échelle linéaire/logarithmique et accumulation additive de densité.
  - Export des données sélectionnées ou complètes (**CSV**, **VOTable XML**), capture **PNG**, figures vectorielles **SVG** (thème sombre ou clair), **lien de scène partageable**, et **rapport PDF complet type annexe de thèse** (date, résumé du catalogue et du repère, paramètres et équations analytiques mises en forme, constantes physiques, paramètres numériques et 3 figures vectorielles).
- **Interface multilingue** : changement immédiat de langue (**FR**, **EN**, **ES**, **DE**).

### Interactions souris & clavier

| Action | Effet |
| :--- | :--- |
| Glisser sur la vue 3D / 6 vues | Orienter le repère $(\alpha, \delta)$ |
| `Maj` + glisser | Rotation de roulis $\beta$ |
| `Ctrl` / `Cmd` + glisser *(ou clic droit / milieu)* | Déplacement latéral (*pan*) |
| Molette | Zoom / recul (synchronisé sur axes communs en 6 vues) |
| `Alt` + glisser *(ou mode boîte)* | Tracer / ajuster l’hypercube de sélection 4D |
| Double-clic sur une vue | Réinitialiser le zoom et le centrage de la vue |

---

## 2. Aspects techniques (architecture, exécution locale & build)

### Architecture & précision numérique
Le projet est structuré autour d’un cœur scientifique découplé de l’interface Web (dans `v3/`) :
- `crates/uv-core` : calculs cosmologiques, quadratures adaptatives (tolérances par défaut `abs_tol = 1e-12`, `rel_tol = 1e-11`, tabulation `512` pas), géométrie 4D et parseurs de catalogues en Rust pur. Constantes SI/IAU configurées dans `v3/config/constants.json` ($c = 299\,792{,}458\ \text{km/s}$).
- `crates/uv-wasm` : passerelle WebAssembly (`wasm-bindgen`) avec cache de session et transfert de tampons `Float32Array`.
- `web/` : interface TypeScript + Vite (WebGL2 / Canvas 2D), tests unitaires Vitest et tests E2E Playwright.

### Prérequis & lancement en local

**Prérequis** : Rust stable avec cible `wasm32-unknown-unknown`, `wasm-pack`, et Node.js 22+.

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
```

Depuis le dossier `v3/` :

```powershell
# Windows (PowerShell)
.\scripts\uv.ps1 dev       # Compile uv-wasm et lance le serveur Vite (inclut le proxy Gaia DR3)
.\scripts\uv.ps1 check     # Formatage, Clippy (-D warnings), tests Rust et check wasm32
.\scripts\uv.ps1 e2e       # Typecheck, tests unitaires Vitest et tests E2E Playwright
.\scripts\uv.ps1 release   # Bundle optimisé + archive v3/dist/universe-viewer-v3-<version>-web.zip
```

```bash
# Linux / macOS (Bash)
./scripts/uv.sh dev
./scripts/uv.sh check
./scripts/uv.sh e2e
./scripts/uv.sh release
```

> Les workflows GitHub Actions exécutent la CI sur chaque push/PR touchant `v3/` et génèrent automatiquement l’archive `universe-viewer-v3-<version>-web.zip`, `SHA256SUMS.txt` et le déploiement GitHub Pages (la version de build étant centralisée dans `v3/Cargo.toml` sous `[workspace.package].version`).

---

## 3. Origine scientifique, crédits & licence

Universe Viewer s’inscrit dans la continuité de travaux de cosmographie à grand décalage spectral initiés au Centre de Physique Théorique (CPT) de Marseille et à l’Université d’Aix-Marseille :

- **1994/1995 (V0 — C / Motif)** : **Rémi Lafaye** et **Lionel Spinelli** (DEA de Physique des particules, physique mathématique et modélisation, Faculté d’Aix-Marseille II), sous l’encadrement scientifique de **Roland Triay** (`CPT-94/P.3138`).
- **2002/2003 (V1 — C / GTK2)** : **LECOQ Vincent** (*Vincent Lecoq*), **Xavier Laugier**, **Pascal Bonnet** et **Christophe Crotta** (Université d’Aix-Marseille I), sous la direction de **Roland Triay**.
- **2008 (V2 — Java / C++ Qt5)** : **M. Abati** et **J. Fontaine**.
- **V3 (Rust / WASM / WebGL2)** : refonte complète et développement actuel par **LECOQ Vincent**.

### Licence
Distribué sous licence **MIT** — `Copyright (c) 2015-2026 LECOQ Vincent` (voir [`LICENSE.md`](./LICENSE.md)).
