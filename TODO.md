# TODO — Chantiers techniques à venir (Streaming tuilé & LOD caméra)

Les chantiers précédents — socle 4D/Hermite, vigilance statistique/géométrique/Sandbox, montée en charge $> 10^6$ objets, streaming CSV, 11 sources en ligne (SDSS, CDS TAPVizieR, DESI DR1, SIMBAD, Gaia DR3) et bisection adaptative récursive des tranches saturées — sont **terminés et archivés dans l'historique Git**.

Ce document recense exclusivement le prochain chantier d'architecture : **le chargement à la volée piloté par la caméra (tuiles HEALPix × redshift, gestion mémoire LRU et cache daté)**.

---

## 1. Indexation spatiale invariante & gestionnaire de tuiles (`uv-core`, `uv-wasm`)

### 1.1 Partition observée $(\alpha, \delta, z)$ et multi-résolution LOD
- [ ] **Définir le schéma `CatalogTileKey`** (`source_id`, `filters_hash`, `healpix_order`, `pix_id`, `z_shell_idx`, `lod_tier`) en coordonnées observées $(RA, Dec, z)$ pour éviter d'invalider le cache lors d'un changement de modèle cosmologique.
- [ ] **Utilitaires HEALPix / cône visible dans `uv-core`** : calculer rapidement l'intersection du frustum caméra 4D/3D + anneau de garde avec les pixels HEALPix et les coquilles $[z_{\mathrm{lo}}, z_{\mathrm{hi}})$ sous la cosmologie active (slots A et B).
- [ ] **Gestion multi-tuiles dans `uv-wasm`** : remplacer ou compléter le stockage monolithique `catalog: Option<Catalog>` par un registre de tuiles actives capables d'être insérées, re-projetées vers GPU (`Float32Array`) et déchargées indépendamment sans re-télécharger les tuiles voisines.

---

## 2. Ordonnanceur de streaming & boucle caméra (`v3/web`)

### 2.1 Workflow Step 1 (Source & Filtres) → Step 2 (Caméra Live)
- [ ] **Séparer la configuration logique du flux live** dans `onlineCatalogWindow.ts` / `main.ts` : bouton/mode « Explorer à la volée (tuiles caméra) » en complément de l'import complet borné.
- [ ] **Planificateur FoV / Zoom (`tileScheduler.ts`)** : traduire `(cameraFoV, zoom, projection3d, frame, cosmology)` en ensemble ordonné de tuiles prioritaires (centre du champ d'abord, couche LOD grossière avant détail fin).
- [ ] **Contrôle réseau TAP / HTTP** : *debounce* sur mouvement caméra (~150 ms), file d'attente bornée (max 2–3 requêtes simultanées), annulation `AbortController` des requêtes hors frustum et backoff sur 429/503 ; anticiper un connecteur optionnel pour archives pré-tuilées statiques (HiPS / Parquet).

---

## 3. Déchargement mémoire avec marge d'hystérésis (`uv-wasm`, `renderer`)

### 3.1 Budget RAM/GPU et éviction LRU
- [ ] **Double enveloppe d'hystérésis** : charger dans $R_{\mathrm{load}}$ (frustum + marge angulaire/radiale configurable pour absorber les petits pans/rotations) et ne marquer éligible au déchargement que hors d'une enveloppe élargie $R_{\mathrm{keep}} > R_{\mathrm{load}}$.
- [ ] **Cache LRU borné en mémoire** : plafonner le nombre d'objets / octets conservés en mémoire WASM et buffers WebGL2, avec déchargement automatique des tuiles hors champ les moins récemment utilisées et compteur live dans l'UI.

---

## 4. Cache persistant, datation & vérification des mises à jour (`v3/web`)

### 4.1 Stockage local rapide & fraîcheur des données
- [ ] **Stockage tuile binaire (`OPFS` avec fallback `IndexedDB`)** : persister chaque tuile avec horodatage `fetchedAt`, `ttlMs` et empreinte `(source, filtersHash, releaseTag)` pour rechargement instantané hors-ligne/sans download.
- [ ] **Contrôle périodique de version par source** : interroger périodiquement (au montage ou à intervalle configurable) la fraîcheur de la source (`tap_schema.tables`, `COUNT(*)` / `MAX(mjd)` léger selon la source — TTL long pour *Data Releases* figées SDSS DR17 / Gaia DR3 / DESI DR1, TTL court pour sources évolutives type SIMBAD) afin d'invalider sélectivement les tuiles obsolètes.

---

## 5. Intégrité scientifique des diagnostics en mode tuilé (`uv-core`, `web`)

### 5.1 Séparation rendu caméra / échantillonnage statistique
- [ ] **Garde-fou explicite UI & PDF** : interdire ou avertir clairement lorsqu'un diagnostic global ($N(z)$, $V/V_{\max}$, $\xi(r)$) est sollicité alors que seul un sous-ensemble partiel FoV/LOD est monté en RAM, et proposer l'échantillonnage stratifié tout-ciel dédié indépendant du cache de rendu caméra.
