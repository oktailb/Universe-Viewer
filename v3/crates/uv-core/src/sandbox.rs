//! Moteur Sandbox : compilation et évaluation sécurisée d'équations personnalisées.
//!
//! Permet de définir ou surcharger librement des formules (E(z), d(z), plongement)
//! depuis l'interface Web sans recompiler Rust.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SandboxError {
    #[error("erreur de syntaxe dans l'expression : {0}")]
    Syntax(String),

    #[error("variable ou fonction inconnue : {0}")]
    UnknownSymbol(String),

    #[error("erreur d'évaluation : {0}")]
    Eval(String),
}

/// Source textuelle des équations définies par l'utilisateur.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EquationSource {
    /// Expression optionnelle pour E(z) = H(z)/H₀ (mode intégration).
    pub hubble_expr: Option<String>,
    /// Expression directe optionnelle pour d(z) (ex. lumière fatiguée ou loi arbitraire).
    pub distance_expr: Option<String>,
}

/// Représentation compilée (AST ou bytecode) prête pour évaluation rapide.
#[derive(Debug, Clone)]
pub struct EquationProgram {
    source: EquationSource,
}

impl EquationProgram {
    pub fn compile(_source: EquationSource) -> Result<Self, SandboxError> {
        todo!("Parser et compiler les expressions utilisateur en bytecode / AST")
    }

    pub fn source(&self) -> &EquationSource {
        &self.source
    }
}
