//! Sandbox engine: safe compilation and runtime evaluation of user-defined equations.
//!
//! Pure Rust recursive-descent parser and AST evaluator with zero external dependencies,
//! enabling runtime overrides of $E(z) = H(z)/H_0$ or $d(z)$ without recompiling Rust/WASM.
//!
//! # Supported grammar
//! - Binary operators: `+`, `-`, `*`, `/`, `^` (right-associative power)
//! - Unary operators: `+`, `-`
//! - Parentheses: `(...)`
//! - Built-in constants: `pi`, `e`
//! - Built-in unary functions: `sin`, `cos`, `tan`, `asin`, `acos`, `atan`,
//!   `sinh`, `cosh`, `tanh`, `exp`, `ln`, `sqrt`, `abs`
//! - Runtime variables supplied via `EvalContext` (e.g. `z`, `H0`, `c`, custom parameters)

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum AST nesting depth preventing stack overflow on untrusted expressions.
const MAX_PARSE_DEPTH: usize = 64;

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
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquationSource {
    /// Optional expression for the dimensionless Hubble function $E(z) = H(z)/H_0$.
    pub hubble_expr: Option<String>,
    /// Optional closed-form expression for distance $d(z)$ (in Mpc).
    pub distance_expr: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnaryOp {
    Neg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinFn {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Exp,
    Ln,
    Sqrt,
    Abs,
}

impl BuiltinFn {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "sin" => Some(Self::Sin),
            "cos" => Some(Self::Cos),
            "tan" => Some(Self::Tan),
            "asin" => Some(Self::Asin),
            "acos" => Some(Self::Acos),
            "atan" => Some(Self::Atan),
            "sinh" => Some(Self::Sinh),
            "cosh" => Some(Self::Cosh),
            "tanh" => Some(Self::Tanh),
            "exp" => Some(Self::Exp),
            "ln" => Some(Self::Ln),
            "sqrt" => Some(Self::Sqrt),
            "abs" => Some(Self::Abs),
            _ => None,
        }
    }

    fn eval(self, x: f64) -> f64 {
        match self {
            Self::Sin => x.sin(),
            Self::Cos => x.cos(),
            Self::Tan => x.tan(),
            Self::Asin => x.asin(),
            Self::Acos => x.acos(),
            Self::Atan => x.atan(),
            Self::Sinh => x.sinh(),
            Self::Cosh => x.cosh(),
            Self::Tanh => x.tanh(),
            Self::Exp => x.exp(),
            Self::Ln => x.ln(),
            Self::Sqrt => x.sqrt(),
            Self::Abs => x.abs(),
        }
    }
}

#[derive(Debug, Clone)]
enum Expr {
    Number(f64),
    Var(String),
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Call {
        func: BuiltinFn,
        arg: Box<Expr>,
    },
}

impl Expr {
    fn eval(&self, vars: &BTreeMap<String, f64>) -> Result<f64, SandboxError> {
        let value = match self {
            Self::Number(v) => *v,
            Self::Var(name) => match name.as_str() {
                "pi" => std::f64::consts::PI,
                "e" => std::f64::consts::E,
                other => vars
                    .get(other)
                    .copied()
                    .ok_or_else(|| SandboxError::UnknownSymbol(other.to_string()))?,
            },
            Self::Unary { op, operand } => {
                let v = operand.eval(vars)?;
                match op {
                    UnaryOp::Neg => -v,
                }
            }
            Self::Binary { op, lhs, rhs } => {
                let a = lhs.eval(vars)?;
                let b = rhs.eval(vars)?;
                match op {
                    BinaryOp::Add => a + b,
                    BinaryOp::Sub => a - b,
                    BinaryOp::Mul => a * b,
                    BinaryOp::Div => a / b,
                    BinaryOp::Pow => a.powf(b),
                }
            }
            Self::Call { func, arg } => func.eval(arg.eval(vars)?),
        };
        if !value.is_finite() {
            return Err(SandboxError::Eval("non_finite".to_string()));
        }
        Ok(value)
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn enter(&mut self) -> Result<(), SandboxError> {
        if self.depth >= MAX_PARSE_DEPTH {
            return Err(SandboxError::Syntax("max_depth".to_string()));
        }
        self.depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    fn parse(mut self) -> Result<Expr, SandboxError> {
        let expr = self.parse_add_sub()?;
        self.skip_ws();
        if self.pos < self.bytes.len() {
            return Err(SandboxError::Syntax("unexpected_trailing".to_string()));
        }
        Ok(expr)
    }

    fn parse_add_sub(&mut self) -> Result<Expr, SandboxError> {
        let mut lhs = self.parse_mul_div()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    let rhs = self.parse_mul_div()?;
                    lhs = Expr::Binary {
                        op: BinaryOp::Add,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    };
                }
                Some(b'-') => {
                    self.pos += 1;
                    let rhs = self.parse_mul_div()?;
                    lhs = Expr::Binary {
                        op: BinaryOp::Sub,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    };
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_mul_div(&mut self) -> Result<Expr, SandboxError> {
        let mut lhs = self.parse_unary()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    lhs = Expr::Binary {
                        op: BinaryOp::Mul,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    };
                }
                Some(b'/') => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    lhs = Expr::Binary {
                        op: BinaryOp::Div,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    };
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, SandboxError> {
        self.enter()?;
        let res = match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    operand: Box::new(self.parse_unary()?),
                })
            }
            _ => self.parse_power(),
        };
        self.leave();
        res
    }

    fn parse_power(&mut self) -> Result<Expr, SandboxError> {
        let base = self.parse_primary()?;
        if matches!(self.peek(), Some(b'^')) {
            self.pos += 1;
            let exp = self.parse_unary()?;
            Ok(Expr::Binary {
                op: BinaryOp::Pow,
                lhs: Box::new(base),
                rhs: Box::new(exp),
            })
        } else {
            Ok(base)
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, SandboxError> {
        self.enter()?;
        let res = match self.peek() {
            Some(b'(') => {
                self.pos += 1;
                let inner = self.parse_add_sub()?;
                if self.peek() != Some(b')') {
                    Err(SandboxError::Syntax("unclosed_paren".to_string()))
                } else {
                    self.pos += 1;
                    Ok(inner)
                }
            }
            Some(b'0'..=b'9' | b'.') => self.parse_number(),
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'_') => self.parse_ident_or_call(),
            _ => Err(SandboxError::Syntax("expected_primary".to_string())),
        };
        self.leave();
        res
    }

    fn parse_number(&mut self) -> Result<Expr, SandboxError> {
        let start = self.pos;
        let mut seen_digit = false;
        let mut seen_dot = false;
        while let Some(&b) = self.bytes.get(self.pos) {
            match b {
                b'0'..=b'9' => {
                    seen_digit = true;
                    self.pos += 1;
                }
                b'.' if !seen_dot => {
                    seen_dot = true;
                    self.pos += 1;
                }
                b'e' | b'E' if seen_digit => {
                    self.pos += 1;
                    if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                        self.pos += 1;
                    }
                    while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                        self.pos += 1;
                    }
                    break;
                }
                _ => break,
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| SandboxError::Syntax("invalid_number".to_string()))?;
        let val = slice
            .parse::<f64>()
            .map_err(|_| SandboxError::Syntax("invalid_number".to_string()))?;
        if !val.is_finite() {
            return Err(SandboxError::Eval("non_finite".to_string()));
        }
        Ok(Expr::Number(val))
    }

    fn parse_ident_or_call(&mut self) -> Result<Expr, SandboxError> {
        let start = self.pos;
        while matches!(
            self.bytes.get(self.pos),
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
        ) {
            self.pos += 1;
        }
        let name = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| SandboxError::Syntax("invalid_ident".to_string()))?;

        if matches!(self.peek(), Some(b'(')) {
            let func = BuiltinFn::from_name(name)
                .ok_or_else(|| SandboxError::UnknownSymbol(name.to_string()))?;
            self.pos += 1;
            let arg = self.parse_add_sub()?;
            if self.peek() != Some(b')') {
                return Err(SandboxError::Syntax("unclosed_call".to_string()));
            }
            self.pos += 1;
            Ok(Expr::Call {
                func,
                arg: Box::new(arg),
            })
        } else {
            Ok(Expr::Var(name.to_string()))
        }
    }
}

/// Compiled expression representation (AST) ready for repeated evaluation.
#[derive(Debug, Clone)]
pub struct EquationProgram {
    source: EquationSource,
    hubble_ast: Option<Expr>,
    distance_ast: Option<Expr>,
}

impl EquationProgram {
    /// Compiles user-provided equations into an executable AST.
    pub fn compile(source: EquationSource) -> Result<Self, SandboxError> {
        let hubble_ast = match source.hubble_expr.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => Some(Parser::new(s).parse()?),
            _ => None,
        };
        let distance_ast = match source.distance_expr.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => Some(Parser::new(s).parse()?),
            _ => None,
        };
        if hubble_ast.is_none() && distance_ast.is_none() {
            return Err(SandboxError::Syntax("empty_expression".to_string()));
        }
        Ok(Self {
            source,
            hubble_ast,
            distance_ast,
        })
    }

    /// Returns the original textual equation source.
    pub fn source(&self) -> &EquationSource {
        &self.source
    }

    /// Evaluates the compiled $E(z)$ expression if present.
    pub fn eval_hubble(&self, vars: &BTreeMap<String, f64>) -> Result<Option<f64>, SandboxError> {
        match &self.hubble_ast {
            Some(ast) => ast.eval(vars).map(Some),
            None => Ok(None),
        }
    }

    /// Evaluates the compiled $d(z)$ expression if present.
    pub fn eval_distance(&self, vars: &BTreeMap<String, f64>) -> Result<Option<f64>, SandboxError> {
        match &self.distance_ast {
            Some(ast) => ast.eval(vars).map(Some),
            None => Ok(None),
        }
    }
}
