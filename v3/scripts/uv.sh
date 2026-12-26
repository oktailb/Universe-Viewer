#!/usr/bin/env bash
# Unified task launcher for Universe Viewer V3 (Linux / macOS).
# Mirrors `v3/scripts/uv.ps1`.
#
# Usage (from anywhere):
#   ./scripts/uv.sh check
#   ./scripts/uv.sh test [--ignored]
#   ./scripts/uv.sh python
#   ./scripts/uv.sh mutants
#   ./scripts/uv.sh wasm [--release]
#   ./scripts/uv.sh dev
#   ./scripts/uv.sh e2e
#   ./scripts/uv.sh astropy
#   ./scripts/uv.sh release

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
V3_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
WEB_DIR="${V3_ROOT}/web"
VALIDATION_DIR="${V3_ROOT}/validation"

TASK="${1:-help}"
shift || true

IGNORED=0
RELEASE=0
for arg in "$@"; do
  case "${arg}" in
    --ignored|-Ignored) IGNORED=1 ;;
    --release|-Release) RELEASE=1 ;;
    *)
      echo "Unknown option: ${arg}" >&2
      exit 2
      ;;
  esac
done

ensure_web_deps() {
  if [[ ! -d "${WEB_DIR}/node_modules" ]]; then
    echo ">> Installing npm dependencies..."
    (cd "${WEB_DIR}" && npm install)
  fi
}

get_build_version() {
  local version
  version=$(awk '
    /^\[workspace\.package\]/ { in_ws = 1; next }
    /^\[/ { in_ws = 0 }
    in_ws && /^version[[:space:]]*=/ {
      gsub(/^[^"]*"|".*$/, "", $0);
      print;
      exit
    }
  ' "${V3_ROOT}/Cargo.toml")
  if [[ -z "${version}" ]]; then
    echo "Unable to read [workspace.package].version from ${V3_ROOT}/Cargo.toml" >&2
    exit 1
  fi
  printf '%s' "${version}"
}

build_wasm() {
  local is_release="$1"
  if ! command -v wasm-pack >/dev/null 2>&1; then
    echo "wasm-pack not found. Install it with: cargo install wasm-pack" >&2
    exit 1
  fi
  local profile_flag="--dev"
  if [[ "${is_release}" -eq 1 ]]; then
    profile_flag="--release"
  fi
  echo ">> Building uv-wasm (${profile_flag})..."
  (cd "${V3_ROOT}" && wasm-pack build crates/uv-wasm "${profile_flag}" --target web --out-dir ../../web/src/wasm)
}

case "${TASK}" in
  help|-h|--help)
    cat <<'EOF'
Universe Viewer V3 — Available commands (from v3/):
  ./scripts/uv.sh check            Format check, Clippy (-D warnings), and Rust tests
  ./scripts/uv.sh test [--ignored] Run Rust tests (--ignored for full v3/data checks)
  ./scripts/uv.sh python           Build uv-ffi and run Python bindings unit tests
  ./scripts/uv.sh mutants          Run cargo-mutants on uv-core using .cargo/mutants.toml
  ./scripts/uv.sh wasm [--release] Build uv-wasm into web/src/wasm
  ./scripts/uv.sh dev              Build WASM (if wasm-pack is installed) and start Vite dev server
  ./scripts/uv.sh e2e              Typecheck, Vitest unit tests, and Playwright E2E tests
  ./scripts/uv.sh astropy          Generate Astropy fixtures in uv-core/tests/fixtures/
  ./scripts/uv.sh release          Build production bundle and zip archive in v3/dist/
EOF
    ;;

  check)
    cd "${V3_ROOT}"
    echo ">> cargo fmt --check"
    cargo fmt --all -- --check
    echo ">> cargo clippy"
    cargo clippy --workspace --all-targets -- -D warnings
    echo ">> cargo test"
    cargo test --workspace
    echo ">> cargo check (wasm32)"
    cargo check -p uv-wasm --target wasm32-unknown-unknown
    ;;

  test)
    cd "${V3_ROOT}"
    if [[ "${IGNORED}" -eq 1 ]]; then
      cargo test --workspace -- --ignored
    else
      cargo test --workspace
    fi
    ;;

  python)
    cd "${V3_ROOT}"
    echo ">> cargo build -p uv-ffi"
    cargo build -p uv-ffi
    echo ">> python3 -m unittest discover -s python/tests -v"
    python3 -m unittest discover -s python/tests -v
    ;;

  mutants)
    if ! command -v cargo-mutants >/dev/null 2>&1; then
      echo "cargo-mutants not found. Install it with: cargo install --locked cargo-mutants" >&2
      exit 1
    fi
    cd "${V3_ROOT}"
    cargo mutants -p uv-core -j "${MUTANTS_JOBS:-4}"
    ;;

  wasm)
    build_wasm "${RELEASE}"
    ;;

  dev)
    if command -v wasm-pack >/dev/null 2>&1; then
      build_wasm 0
    else
      echo "WARNING: wasm-pack missing — starting Web shell without WASM binary." >&2
    fi
    ensure_web_deps
    (cd "${WEB_DIR}" && npm run dev)
    ;;

  e2e)
    ensure_web_deps
    cd "${WEB_DIR}"
    npm run typecheck
    npm run test:unit
    npm run test:e2e
    ;;

  astropy)
    cd "${VALIDATION_DIR}"
    VENV_PY="${VALIDATION_DIR}/.venv/bin/python"
    if [[ ! -x "${VENV_PY}" ]]; then
      echo ">> Creating Python venv for Astropy..."
      python3 -m venv .venv
      "${VENV_PY}" -m pip install -r requirements.txt
    fi
    echo ">> Generating Astropy reference fixtures..."
    "${VENV_PY}" validate_astropy.py
    ;;

  release)
    build_wasm 1
    ensure_web_deps
    (cd "${WEB_DIR}" && npm run build)
    VERSION="$(get_build_version)"
    OUT_DIR="${V3_ROOT}/dist"
    mkdir -p "${OUT_DIR}"
    ZIP_PATH="${OUT_DIR}/universe-viewer-v3-${VERSION}-web.zip"
    rm -f "${ZIP_PATH}"
    (cd "${WEB_DIR}/dist" && zip -r "${ZIP_PATH}" .)
    echo ">> Release archive ready: ${ZIP_PATH}"
    ;;

  *)
    echo "Unknown command: ${TASK}. Run './scripts/uv.sh help'." >&2
    exit 2
    ;;
esac
