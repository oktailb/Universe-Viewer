# Universe Viewer V3

Squelette d'architecture et chaîne de test/release pour la V3 de **Universe Viewer** (Rust/WASM + WebGL/WebGPU + validation Astropy).
Voir la feuille de route complète dans [../ROADMAP.md](../ROADMAP.md) et les règles de collaboration dans [../AGENTS.md](../AGENTS.md).

## Organisation

- `crates/uv-core/` — Cœur scientifique et géométrique en Rust pur (aucune dépendance UI/Web).
  - `tests/` — Suite TDD (numérique, géométrie 4D, catalogues historiques, validation croisée Astropy).
- `crates/uv-wasm/` — Bindings WebAssembly (`wasm-bindgen`) + tests `wasm-bindgen-test`.
- `web/` — Interface Web TypeScript + Vite, tests unitaires **Vitest** et tests fonctionnels E2E **Playwright**.
- `validation/` — Générateur de fixtures de référence via `astropy.cosmology`.
- `scripts/uv.sh` (Linux/macOS), `scripts/uv.ps1` (Windows) & `Justfile` — Commandes unifiées pour tester, lancer l'app et construire une release.

## Démarrage rapide (Linux / macOS, depuis `v3/`)

```bash
# 1. Vérification complète Rust (fmt + clippy + tests actifs + wasm32)
./scripts/uv.sh check

# 2. Exécuter les tests complets sur v3/data/ (marqués #[ignore])
./scripts/uv.sh test --ignored

# 3. Lancer la campagne de tests de mutation (cargo-mutants)
./scripts/uv.sh mutants

# 4. Générer les fixtures de référence numériques Astropy (crée un venv isolé dans validation/.venv)
./scripts/uv.sh astropy

# 5. Compiler uv-wasm (dev ou --release)
./scripts/uv.sh wasm

# 6. Lancer l'application Web en local (recompile uv-wasm si wasm-pack est installé)
./scripts/uv.sh dev

# 7. Lancer les tests frontend + fonctionnels E2E dans Chromium
./scripts/uv.sh e2e

# 8. Construire une archive de release publiable (v3/dist/universe-viewer-v3-<version>-web.zip)
./scripts/uv.sh release
```

## Démarrage rapide (Windows PowerShell, depuis `v3/`)

```powershell
# 1. Vérification complète Rust (fmt + clippy + tests actifs + wasm32)
.\scripts\uv.ps1 check

# 2. Exécuter les tests TDD encore marqués #[ignore] (ou retirer #[ignore] au fil du code)
.\scripts\uv.ps1 test -Ignored

# 3. Lancer la campagne de tests de mutation (cargo-mutants)
.\scripts\uv.ps1 mutants

# 4. Générer les fixtures de référence numériques Astropy (crée un venv isolé dans validation/.venv)
.\scripts\uv.ps1 astropy

# 5. Compiler uv-wasm (dev ou -Release)
.\scripts\uv.ps1 wasm

# 6. Lancer l'application Web en local (recompile uv-wasm si wasm-pack est installé)
.\scripts\uv.ps1 dev

# 7. Lancer les tests frontend + fonctionnels E2E (Chromium en CI, repli Edge sous Windows)
.\scripts\uv.ps1 e2e

# 8. Construire une archive de release publiable (v3/dist/universe-viewer-v3-<version>-web.zip)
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
