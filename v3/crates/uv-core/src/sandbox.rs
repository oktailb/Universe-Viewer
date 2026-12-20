//! Sandbox engine: safe compilation and runtime evaluation of user-defined equations.
//!
//! Enables overriding $E(z) = H(z)/H_0$ or $d(z)$ dynamically without recompiling Rust/WASM.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Structured sandbox compilation/evaluation errors exposing stable English i18n keys.
#[derive(Debug, Error)]
pub enum SandboxError {
    /// Syntax error while parsing a user-provided expression.
    #[error("error.sandbox.syntax")]
    Syntax(String),

    /// Reference to an unknown variable or mathematical function.
    #[error("error.sandbox.unknown_symbol")]
    UnknownSymbol(String),

    /// Runtime evaluation failure (e.g. division by zero or non-finite output).
    #[error("error.sandbox.eval")]
    Eval(String),
}

impl SandboxError {
    /// Returns the stable English i18n key corresponding to this error.
    pub fn i18n_key(&self) -> &'static str {
        match self {
            Self::Syntax(_) => "error.sandbox.syntax",
            Self::UnknownSymbol(_) => "error.sandbox.unknown_symbol",
            Self::Eval(_) => "error.sandbox.eval",
        }
    }

    /// Returns named interpolation parameters associated with [`SandboxError::i18n_key`].
    pub fn i18n_params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Syntax(detail) | Self::Eval(detail) => vec![("detail", detail.clone())],
            Self::UnknownSymbol(name) => vec![("name", name.clone())],
        }
    }
}

/// Textual source of user-defined cosmological equations.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EquationSource {
    /// Optional expression for the dimensionless Hubble function $E(z) = H(z)/H_0$.
    pub hubble_expr: Option<String>,
    /// Optional closed-form expression for distance $d(z)$ (in Mpc).
    pub distance_expr: Option<String>,
}

/// Compiled expression representation (AST or bytecode) ready for repeated evaluation.
#[derive(Debug, Clone)]
pub struct EquationProgram {
    source: EquationSource,
}

impl EquationProgram {
    /// Compiles user-provided equations into an executable program.
    pub fn compile(_source: EquationSource) -> Result<Self, SandboxError> {
        todo!("Parse and compile user expressions into bytecode or AST")
    }

    /// Returns the original textual equation source.
    pub fn source(&self) -> &EquationSource {
        &self.source
    }
}
