# TODO — Chantiers techniques et scientifiques à venir (V3)

Les chantiers précédents — socle 4D/Hermite, diagnostics $\xi(r)$ / $\xi(r_\perp, r_\parallel)$ / $V/V_{\max}$ de Schmidt, sélection empirique $S(z)$ (`EmpiricalSmoothedNz`), catalogue aléatoire externe $R$, projection tangente géodésique exacte sur $S^3$/$H^3$, topologies compactes $T^3$ et $S^3/I^*$, et couplage Sandbox $c(z)$ / Etherington $\eta(z)$ — sont **terminés et archivés dans l'historique Git**.

Ce document recense uniquement les **travaux à venir sur la montée en charge multi-millions et l'extension des sources de catalogues**.

---

## 1. Catalogues au-delà de $1\,000\,000$ d'objets (`v3/web`, `uv-wasm`)

### 1.1 Levée des plafonds frontend et découpage dynamique (`onlineCatalogs.ts`, `onlineCatalogWindow.ts`, `ui/index.ts`)
- [x] **Supprimer `MAX_TOTAL_LIMIT = 1_000_000`** : plafond supprimé dans `onlineCatalogs.ts` (`normalizeParams` et `online-limit-input`), calcul dynamique de `totalSlices` au-delà de l'ancienne borne `MAX_SLICES = 200` (sous contrainte `serverMaxSlice` par tranche HTTP).
- [x] **Étendre le plafond d'affichage `displayCap`** (`ui/index.ts`) : paliers étendus (`2 000 000`, `5 000 000`) en plus de `0 = Illimité`.
- [x] **Robustesse mémoire / IndexedDB / Export $> 10^6$** : export CSV en tranches (`export_catalog_csv_chunk` / `exportCatalogCsvChunk` + `compressCatalogCsvStream` via `ReadableStream` + `CompressionStream("gzip")`) à mémoire JS constante sans limite de taille de chaîne V8.

---

## 2. Nouvelles sources publiques de catalogues en ligne (`onlineCatalogs.ts`, `vite.config.ts`, `i18n`)

### 2.1 Sources directes navigateur sans proxy (CDS TAPVizieR, CORS `*`)
- [x] **Milliquas v8** (`"VII/294/catalog"`) : requête cône / tout-ciel ADQL sur `RAJ2000, DEJ2000, z, Rmag` via `tapvizier.cds.unistra.fr`.
- [x] **GLADE+** (`"VII/291/gladep"`) : catalogue galactique tout-ciel multi-millions (`zcmb AS z`, `Bmag`).
- [x] **2MRS** (`"J/ApJS/199/26/table3"`), **6dFGS** (`"VII/259/spectra"`) et **2dFGRS** (`"VII/250/2dfgrs"`) : relevés locaux tout-ciel et hémisphère Sud (conversion `cz / 299792.458` pour 2MRS et 6dFGS).

### 2.2 Sources via proxy Vite dev (NOIRLab Data Lab & SIMBAD)
- [x] **DESI DR1 (`desi_dr1.zpix`)** : proxy `/api/tap-proxy/datalab` vers `https://datalab.noirlab.edu/tap/sync` et profils `desi_dr1_galaxy` / `desi_dr1_qso` (`mean_fiber_ra AS ra, mean_fiber_dec AS dec, z`, `zwarn = 0`).
- [x] **SIMBAD TAP (`basic`)** : proxy `/api/tap-proxy/simbad` vers `https://simbad.cds.unistra.fr/simbad/sim-tap/sync` et profil `simbad_extragal` (`main_id, ra, dec, rvz_redshift AS z`).
- [x] **Contrats UI, i18n (4 langues) et tests** : libellés `ui.online.source.*` dans `fr/en/es/de.json`, généralisation de la note proxy pour toutes les sources `requiresDevProxy` et tests unitaires dans `contracts.test.ts`.
