# Universe Viewer V3

Architecture complète et chaîne de test/release pour **Universe Viewer V3** (Rust/WASM + WebGL2 + streaming HEALPix + bindings FFI/Python + validation Astropy).
Voir la feuille de route complète dans [../ROADMAP.md](../ROADMAP.md) et les règles de collaboration dans [../AGENTS.md](../AGENTS.md).

## Organisation

- `crates/uv-core/` — Cœur scientifique et géométrique en Rust pur (aucune dépendance UI/Web).
  - 16 modèles cosmologiques intégrés (`flrw.rs`, `tired_light.rs`, `custom.rs` + presets dans `config/models/*.json`) et moteur live `sandbox.rs`.
  - Géométrie 4D & topologies compactes (`geometry.rs`), quadrature et tables (`numerics.rs`), diagnostics statistiques (`diagnostics.rs`).
  - Indexation spatiale HEALPix RING (`tiles.rs`), parsing catalogues (`catalog.rs`) et flux binaires colonnaires `UVC1` / Apache Arrow IPC (`columnar.rs`).
  - `tests/` — Suite d'intégration (numérique, géométrie 4D, catalogues historiques, columnar, i18n, validation croisée Astropy).
- `crates/uv-wasm/` — Bindings WebAssembly (`wasm-bindgen`), caches de session et registre multi-tuiles LRU (`tile_registry.rs`).
- `crates/uv-ffi/` — Bibliothèque partagée C-ABI (`cdylib`) exposant `uv-core` sans en-têtes Python.
- `crates/uv-py/` & `python/universe_viewer/` — Extension native `PyO3`/`maturin` (hors workspace Cargo par défaut) et package Python avec repli automatique `ctypes` sur `uv-ffi`.
- `config/` — Constantes physiques (`constants.json`), paramètres numériques/tiling (`numerics.json`), 16 presets de modèles et 4 locales i18n (`fr`, `en`, `es`, `de`).
- `web/` — Interface Web TypeScript + Vite + WebGL2/Canvas 2D, streaming caméra tuilé, tests unitaires **Vitest** et tests fonctionnels E2E **Playwright**.
- `validation/` — Générateur de fixtures de référence via `astropy.cosmology`.
- `scripts/uv.sh` (Linux/macOS), `scripts/uv.ps1` (Windows) & `Justfile` — Commandes unifiées pour tester, lancer l'app et construire une release.

## Démarrage rapide (Linux / macOS, depuis `v3/`)

```bash
# 1. Vérification complète Rust (fmt + clippy + tests actifs + wasm32)
./scripts/uv.sh check

# 2. Exécuter les tests complets sur v3/data/ (marqués #[ignore])
./scripts/uv.sh test --ignored

# 3. Compiler uv-ffi et exécuter les tests Python (unittest)
./scripts/uv.sh python

# 4. Lancer la campagne de tests de mutation (cargo-mutants)
./scripts/uv.sh mutants

# 5. Générer les fixtures de référence numériques Astropy (crée un venv isolé dans validation/.venv)
./scripts/uv.sh astropy

# 6. Compiler uv-wasm (dev ou --release)
./scripts/uv.sh wasm

# 7. Lancer l'application Web en local (recompile uv-wasm si wasm-pack est installé)
./scripts/uv.sh dev

# 8. Lancer les tests frontend + fonctionnels E2E dans Chromium
./scripts/uv.sh e2e

# 9. Construire une archive de release publiable (v3/dist/universe-viewer-v3-<version>-web.zip)
./scripts/uv.sh release
```

## Démarrage rapide (Windows PowerShell, depuis `v3/`)

```powershell
# 1. Vérification complète Rust (fmt + clippy + tests actifs + wasm32)
.\scripts\uv.ps1 check

# 2. Exécuter les tests complets sur v3/data/ (marqués #[ignore])
.\scripts\uv.ps1 test -Ignored

# 3. Compiler uv-ffi et exécuter les tests Python (unittest)
.\scripts\uv.ps1 python

# 4. Lancer la campagne de tests de mutation (cargo-mutants)
.\scripts\uv.ps1 mutants

# 5. Générer les fixtures de référence numériques Astropy (crée un venv isolé dans validation/.venv)
.\scripts\uv.ps1 astropy

# 6. Compiler uv-wasm (dev ou -Release)
.\scripts\uv.ps1 wasm

# 7. Lancer l'application Web en local (recompile uv-wasm si wasm-pack est installé)
.\scripts\uv.ps1 dev

# 8. Lancer les tests frontend + fonctionnels E2E (Chromium en CI, repli Edge sous Windows)
.\scripts\uv.ps1 e2e

# 9. Construire une archive de release publiable (v3/dist/universe-viewer-v3-<version>-web.zip)
.\scripts\uv.ps1 release
```

## Prérequis WASM (une seule fois)

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
```

## CI & Publication de release

- **CI automatique** (`.github/workflows/v3-ci.yml`) : vérifie `rustfmt`, `clippy`, `cargo test`, la compilation `wasm32`, les tests unitaires Vitest, le build Vite et les tests fonctionnels Playwright à chaque push/PR touchant `v3/`.
- **Release & déploiement** (`.github/workflows/v3-release.yml`) : la version de build atomique est définie dans `v3/Cargo.toml` (`[workspace.package].version`). Pousser un tag `git tag vX.Y.Z && git push --tags` génère automatiquement le bundle optimisé, crée la GitHub Release avec l'archive `universe-viewer-v3-<version>-web.zip` + `SHA256SUMS.txt`, et déploie l'application sur GitHub Pages.
