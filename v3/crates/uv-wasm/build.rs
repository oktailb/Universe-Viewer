//! Build script injecting the workspace version from `v3/Cargo.toml` so
//! `uv-wasm` keeps explicit TOML metadata for `wasm-pack` while still picking up
//! atomic version bumps from `[workspace.package].version`.

use std::env;
use std::fs;
use std::path::Path;

fn extract_workspace_version(toml: &str) -> Option<String> {
    let mut in_workspace_package = false;
    for raw_line in toml.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_workspace_package = line == "[workspace.package]";
            continue;
        }
        if !in_workspace_package {
            continue;
        }
        if let Some(rest) = line.strip_prefix("version") {
            let rest = rest.trim_start();
            if let Some(rhs) = rest.strip_prefix('=') {
                let rhs = rhs.trim();
                let quote = rhs.chars().next()?;
                if quote == '"' || quote == '\'' {
                    let after_open = &rhs[quote.len_utf8()..];
                    if let Some(end) = after_open.find(quote) {
                        return Some(after_open[..end].to_string());
                    }
                }
            }
        }
    }
    None
}

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set");
    let workspace_toml = Path::new(&manifest_dir).join("../..").join("Cargo.toml");
    println!("cargo:rerun-if-changed={}", workspace_toml.display());
    let contents = fs::read_to_string(&workspace_toml)
        .expect("v3/Cargo.toml must be readable from uv-wasm build.rs");
    let version = extract_workspace_version(&contents)
        .expect("[workspace.package].version must be defined in v3/Cargo.toml");
    println!("cargo:rustc-env=UV_BUILD_VERSION={version}");
}
