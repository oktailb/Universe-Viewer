# AGENTS.md — Conventions & règles d'ingénierie (Universe Viewer V3)

Ce document définit les règles de conception, de qualité, de validation et de gestion Git applicables au dépôt **Universe Viewer** (en particulier sous `v3/`).

---

## 1. Architecture et séparation des responsabilités

- **`v3/crates/uv-core`** : cœur scientifique, cosmologique et géométrique en Rust pur.
  - **Zéro dépendance UI/Web** (`wasm-bindgen`, DOM, `web-sys` interdits dans `uv-core`).
  - Tout modèle cosmologique implémente le trait `CosmologyModel` (`uv-core::model`).
- **`v3/crates/uv-wasm`** : passerelle mince vers JavaScript/WebAssembly (`wasm-bindgen`).
  - Ne réimplémente pas de logique physique ou géométrique : délègue à `uv-core` et gère uniquement le cache de session (`SlotCache`, `IsotropicCache`) et la sérialisation/buffers `Float32Array`.
- **`v3/web`** : interface interactive TypeScript + Vite (WebGL2 / Canvas 2D), découplée des formules mathématiques.

---

## 2. Configurabilité runtime & zéro valeur magique

- Aucune constante physique ou seuil numérique critique ne doit être codé en dur au milieu des algorithmes métier :
  - Constantes physiques SI/IAU : `v3/config/constants.json` (`PhysicalConstants`).
  - Paramètres d'intégration, de tabulation et de générateur : `v3/config/numerics.json` (`NumericsConfig`).
  - Presets de modèles : `v3/config/models/*.json` (`FlrwConfig`, `CustomModelConfig`).
- Toute configuration chargée au runtime doit être validée explicitement via sa méthode `validate()`.

---

## 3. Internationalisation (i18n)

- Tous les textes visibles utilisateur et erreurs structurées utilisent des **clés i18n** stables (jamais de messages français codés en dur dans `uv-core`, `uv-wasm` ou les composants TypeScript).
- Les traductions sont centralisées dans `v3/config/i18n/fr.json`.
- Chaque nouvelle clé ajoutée dans Rust ou TypeScript doit être vérifiée par les tests dédiés (`crates/uv-core/tests/config_i18n.rs`, `crates/uv-core/tests/diagnostics.rs`, `web/tests/unit/contracts.test.ts`).

---

## 4. Qualité scientifique, TDD & tests de mutation

- **Validation croisée Astropy** : toute évolution des observables FLRW standards ($d_C, d_L, d_A, t_L, V_C$) doit rester cohérente avec les fixtures de référence générées par `v3/validation/validate_astropy.py` (`astropy.cosmology`, tolérance cible $< 10^{-8}$).
- **Documentation scientifique** : chaque module, struct, trait et fonction publique documente ses équations, unités (Mpc, rad, Gyr, km/s/Mpc) et hypothèses de domaine.
- **TDD & non-régression** :
  - Côté Rust (`v3/`) : `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo check -p uv-wasm --target wasm32-unknown-unknown`.
  - Côté Web (`v3/web/`) : `npm run typecheck`, `npm run test:unit`, `npm run test:e2e`, `npm run build`.
- **Tests de mutation** : utiliser `cargo mutants -p uv-core` (configuration dans `v3/.cargo/mutants.toml`) sur les modules modifiés dès que `cargo-mutants` est disponible.

---

## 5. Progression par étapes et commits unitaires

- **Un changement fonctionnel = un commit unitaire** :
  - Chaque correction de bug, refactorisation ou ajout de fonctionnalité doit être **isolé fonctionnellement** et faire l'objet d'un **commit Git dédié et atomique**.
  - Éviter les gros commits regroupant plusieurs axes ou corrections sans lien direct : un commit doit rester lisible, réversible (`git revert`) et compréhensible indépendamment.
- **Travail incrémental par étapes** :
  - Découper tout chantier multi-points en étapes unitaires successives.
  - Vérifier (compilation + tests pertinents) et commiter **chaque étape** avant de passer à la suivante ; faire plusieurs commits distincts si une tâche touche plusieurs sous-systèmes indépendants.
- **Format des messages de commit** : suivre la convention du dépôt `type (scope): résumé concis` (ex. `fix (core): validate closure bounds in set_parameter`, `feat (web): add 3d projection selector`).
- **Exactitude des preuves** : ne jamais affirmer qu'un test ou check passe sans l'avoir exécuté après la dernière modification.
