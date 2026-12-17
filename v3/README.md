# Universe Viewer V3

Squelette d'architecture pour la V3 de **Universe Viewer** (Rust/WASM + WebGL/WebGPU + validation Astropy).
Voir la feuille de route complète dans [../ROADMAP.md](../ROADMAP.md).

## Organisation

- `crates/uv-core/` — Cœur scientifique et géométrique en Rust pur (aucune dépendance UI/Web).
- `crates/uv-wasm/` — Bindings WebAssembly (`wasm-bindgen`) exposant `uv-core` au frontend.
- `web/` — Interface Web TypeScript + Vite (rendu GPU, 6 vues 2D + 3D, mode A/B, éditeur Sandbox).
- `validation/` — Validation croisée numérique des modèles standards contre `astropy.cosmology`.

## Prérequis & commandes de build

### 1. Rust / WASM
```bash
# Vérifier et tester le moteur Rust natif
cargo check --workspace
cargo test --workspace

# Installer la cible WASM et wasm-pack (une seule fois)
rustup target add wasm32-unknown-unknown
cargo install wasm-pack

# Compiler le paquet WASM consommé par web/
wasm-pack build crates/uv-wasm --target web --out-dir ../../web/src/wasm
```

### 2. Frontend Web
```bash
cd web
npm install
npm run dev
```

### 3. Validation croisée Astropy (optionnel)
```bash
cd validation
python -m venv .venv
# Activer le venv puis :
pip install -r requirements.txt
python validate_astropy.py
```
