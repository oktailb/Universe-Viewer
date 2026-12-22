# Universe Viewer (V3)

**Atelier interactif de cosmographie comparative à grand décalage spectral** — moteur scientifique **Rust + WebAssembly (`uv-core` / `uv-wasm`)** et interface **TypeScript + WebGL2** fonctionnant directement dans le navigateur sans installation.

> *Démarrage rapide local* : consultez [`v3/README.md`](./v3/README.md) · *Feuille de route* : [`ROADMAP.md`](./ROADMAP.md) · *Règles d’ingénierie* : [`AGENTS.md`](./AGENTS.md)

---

## Fonctionnalités clés (V3)

- **Catalogue d’exemple intégré en 1 clic** (*Burbridge*, 7 236 quasars) + import local par glisser-déposer (**ASCII**, **CSV**, **TSV**, **JSON/TAP**, **VOTable XML**, **HTML**, **FITS `TABLE`/`BINTABLE`**, et archives **`.gz`**).
- **Connecteur en ligne sans compte & synchronisation incrémentale** : téléchargement asynchrone par tranches depuis **SDSS DR17** (accès direct CORS) et **Gaia DR3** (via le proxy `npm run dev` en local), mise en cache **IndexedDB**, export **`.csv.gz`** horodaté avec reprise exacte à la tranche interrompue et fusion sans doublons (`append_catalog_dedup`).
- **Cosmologies comparatives (Mode simple ou A/B)** :
  - **FLRW $w_0 w_a\mathrm{CDM}$** plat/courbe ($S^3, H^3, \mathbb{R}^3$) validé contre `astropy.cosmology` ($< 10^{-8}$), **Lumière fatiguée**, **Milne**, **$R_h = ct$**, **Einstein–de Sitter**.
  - **Sandbox d’équations libres** : redéfinition live de $E(z)$, $d(z)$, $d_L(z)$, $d_A(z)$, $t_L(z)$, $V_C(z)$, plongement 4D libre $(x,y,z,t)$ et paramètres auto-générés sur A ou B.
- **Vues 3D & 4D historiques** : vue 3D WebGL2 (projections orthogonale, stéréographique et gnomonique), grille des **6 projections orthogonales 2D** (*Edge 1–3*, *Front 1–3*) optimisée jusqu’à 600k+ objets, repère mobile $(\alpha, \delta, \beta)$ verrouillable, cône isotrope synthétique superposable.
- **Outils d’analyse & coloration scientifique** :
  - Coloration par **Redshift ($z$)**, **Distance comobile**, **Magnitude apparente ($m$) / absolue ($M$)** ou **Écart A/B (%)**, palettes perceptives (*Spectre*, *Viridis*, *Plasma*, *Thermique*), échelle linéaire/logarithmique, taille/opacité et **accumulation additive (densité)**.
  - **Sélection par hypercube 4D** (isolation, recentrage, stats en $z$), **Règle géodésique exacte** en 2 clics, **Plan $(\Omega_m, \Omega_\Lambda)$** avec courbes iso-âge, distribution **$N(z)$** et fonction de corrélation de paires **$\xi(r)$** (Landy-Szalay).

### Raccourcis d’interaction

| Action | Effet |
| --- | --- |
| Glisser sur la vue 3D / 6 vues | Tourner le repère $(\alpha, \delta)$ |
| `Maj` + glisser | Rotation de roulis $\beta$ |
| `Alt` + glisser *(ou mode boîte)* | Tracer / affiner l’hypercube de sélection 4D |
| Molette *(vue 3D)* | Zoom / recul caméra |

---

## Publier une release & déployer sur GitHub Pages

Le workflow [`.github/workflows/v3-release.yml`](./.github/workflows/v3-release.yml) compile `uv-wasm` en `--release`, exécute les tests Rust et Web, empaquette l’archive publiable (`universe-viewer-v3-web.zip` + `SHA256SUMS.txt`) et déploie automatiquement le site statique sur **GitHub Pages**.

1. Dans les paramètres du dépôt GitHub : **Settings → Pages → Build and deployment → Source : GitHub Actions**. *(Si l’environnement `github-pages` limite les branches de déploiement, autorisez les tags `v*` ou lancez manuellement le workflow depuis `master`.)*
2. Publier une version :
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
   *(Ou déclencher **V3 Release & Deploy** via **Actions → workflow_dispatch** pour mettre à jour GitHub Pages à la demande.)*

---

## Contexte historique & crédit scientifique

Universe Viewer trouve son origine dans un cadre de cosmographie à grand décalage spectral développé au Centre de Physique Théorique (CPT) de Marseille (voir les documentations d’origine [`UniverseViewer old/doc/doc.html`](./UniverseViewer%20old/doc/doc.html) et [`Documentation.html`](./UniverseViewer%20old/doc/Documentation.html)) :

- **1994/1995 (V0 — C / Motif)** : **Rémi Lafaye** et **Lionel Spinelli** (programmation, DEA de Physique des particules, physique mathématique et modélisation, Faculté d’Aix-Marseille II), encadrement scientifique **Roland Triay** (`CPT-94/P.3138`, [`cpt.univ-mrs.fr/cosmology/UV`](http://cpt.univ-mrs.fr/cosmology/UV)) — plongement 4D des espaces courbes ($S^3, H^3, \mathbb{R}^3$), cartographie globale et catalogue de quasars.
- **2002/2003 (V1 — C / GTK2)** : **LECOQ Vincent** (*Vincent Lecoq*), **Xavier Laugier**, **Pascal Bonnet** et **Christophe Crotta** (programmation, projet informatique Université d’Aix-Marseille I), sous la direction de **Roland Triay**, conservée dans [`UniverseViewer old/`](./UniverseViewer%20old).
- **2008 / V2** : portage Java par **M. Abati** et **J. Fontaine**, puis refonte C++/Qt5 conservée dans [`Universe Viewer/`](./Universe%20Viewer).
- **V3 (Rust / WASM / WebGL2)** : modernisation complète du moteur et de l’atelier comparatif par **LECOQ Vincent** dans [`v3/`](./v3).

---

## Licence

Distribué sous licence **MIT** — `Copyright (c) 2015-2026 LECOQ Vincent` (voir [`LICENSE.md`](./LICENSE.md)).
