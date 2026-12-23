//! Sandbox engine: safe compilation and runtime evaluation of user-defined equations.
//!
//! Pure Rust recursive-descent parser and AST evaluator with zero external dependencies,
//! enabling runtime overrides of $E(z) = H(z)/H_0$, $d(z)$, observables ($d_L, d_A, t_L, V_C$),
//! and 4D embedding coordinates $(x, y, z, t)$ without recompiling Rust/WASM.
//!
//! # Supported grammar
//! - Sequential local bindings: `let name = expr; body`
//! - Comparison operators (returning `1.0` or `0.0`): `<`, `<=`, `>`, `>=`, `==`, `!=`
//! - Binary operators: `+`, `-`, `*`, `/`, `^` (right-associative power)
//! - Unary operators: `+`, `-`
//! - Parentheses: `(...)`
//! - Built-in constants: `pi`, `e`
//! - Built-in unary functions: `sin`, `cos`, `tan`, `asin`, `acos`, `atan`,
//!   `sinh`, `cosh`, `tanh`, `exp`, `ln`, `log10`, `sqrt`, `abs`, `floor`, `ceil`, `sign`
//! - Built-in multi-argument functions: `min(a, b)`, `max(a, b)`, `clamp(x, lo, hi)`,
//!   and short-circuiting conditional `if(cond, then_expr, else_expr)` (`cond > 0` selects `then_expr`)
//! - Runtime variables supplied via `BTreeMap<String, f64>` (e.g. `z`, `d`, `ra`, `dec`, `mag`,
//!   `H0`, `c`, and any custom model parameters)

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum AST nesting depth preventing stack overflow on untrusted expressions.
const MAX_PARSE_DEPTH: usize = 64;
/// Argument count expected by binary built-ins (`min`, `max`).
const BINARY_FN_ARITY: usize = 2;
/// Argument count expected by ternary built-ins (`clamp`, `if`).
const TERNARY_FN_ARITY: usize = 3;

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
    #[serde(default)]
    pub hubble_expr: Option<String>,
    /// Optional closed-form expression for radial comoving distance $d(z)$ (in Mpc).
    #[serde(default)]
    pub distance_expr: Option<String>,
    /// Optional override for luminosity distance $d_L(z)$ (in Mpc; receives `d`, `z`, `c`, params).
    #[serde(default)]
    pub luminosity_distance_expr: Option<String>,
    /// Optional override for angular diameter distance $d_A(z)$ (in Mpc; receives `d`, `z`, `c`, params).
    #[serde(default)]
    pub angular_diameter_distance_expr: Option<String>,
    /// Optional override for lookback time $t_L(z)$ (in Gyr; receives `d`, `z`, `c`, params).
    #[serde(default)]
    pub lookback_time_expr: Option<String>,
    /// Optional override for full-sky comoving volume $V_C(z)$ (in $\mathrm{Mpc}^3$; receives `d`, `z`, `c`, params).
    #[serde(default)]
    pub comoving_volume_expr: Option<String>,
    /// Optional redshift-varying speed of light $c(z)$ (km/s; scales comoving distance integrand
    /// $c(z')/H(z')$ without modifying lookback time $t_L(z)$).
    #[serde(default)]
    pub speed_of_light_expr: Option<String>,
    /// Optional Etherington distance-duality violation exponent $\eta(z)$ such that
    /// $d_L(z) = (1+z)^{1+\eta(z)} D_M(z)$ when no explicit `luminosity_distance_expr` override is set.
    #[serde(default)]
    pub etherington_eta_expr: Option<String>,
    /// Optional override for the 4D embedding $x$ coordinate (Mpc; receives `d`, `z`, `ra`, `dec`, `mag`, `c`, params).
    #[serde(default)]
    pub embed_x_expr: Option<String>,
    /// Optional override for the 4D embedding $y$ coordinate (Mpc).
    #[serde(default)]
    pub embed_y_expr: Option<String>,
    /// Optional override for the 4D embedding $z$ coordinate (Mpc).
    #[serde(default)]
    pub embed_z_expr: Option<String>,
    /// Optional override for the 4D embedding $t$ coordinate (Mpc).
    #[serde(default)]
    pub embed_t_expr: Option<String>,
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
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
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
    Log10,
    Sqrt,
    Abs,
    Floor,
    Ceil,
    Sign,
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
            "log10" => Some(Self::Log10),
            "sqrt" => Some(Self::Sqrt),
            "abs" => Some(Self::Abs),
            "floor" => Some(Self::Floor),
            "ceil" => Some(Self::Ceil),
            "sign" => Some(Self::Sign),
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
            Self::Log10 => x.log10(),
            Self::Sqrt => x.sqrt(),
            Self::Abs => x.abs(),
            Self::Floor => x.floor(),
            Self::Ceil => x.ceil(),
            Self::Sign => {
                if x > 0.0 {
                    1.0
                } else if x < 0.0 {
                    -1.0
                } else {
                    0.0
                }
            }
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
    Min(Box<Expr>, Box<Expr>),
    Max(Box<Expr>, Box<Expr>),
    Clamp(Box<Expr>, Box<Expr>, Box<Expr>),
    If {
        cond: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Box<Expr>,
    },
    Let {
        name: String,
        value: Box<Expr>,
        body: Box<Expr>,
    },
}

fn bool_to_f64(flag: bool) -> f64 {
    if flag { 1.0 } else { 0.0 }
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
                    BinaryOp::Lt => bool_to_f64(a < b),
                    BinaryOp::Le => bool_to_f64(a <= b),
                    BinaryOp::Gt => bool_to_f64(a > b),
                    BinaryOp::Ge => bool_to_f64(a >= b),
                    BinaryOp::Eq => bool_to_f64(a == b),
                    BinaryOp::Ne => bool_to_f64(a != b),
                }
            }
            Self::Call { func, arg } => func.eval(arg.eval(vars)?),
            Self::Min(a, b) => a.eval(vars)?.min(b.eval(vars)?),
            Self::Max(a, b) => a.eval(vars)?.max(b.eval(vars)?),
            Self::Clamp(x, lo, hi) => {
                let xv = x.eval(vars)?;
                let lov = lo.eval(vars)?;
                let hiv = hi.eval(vars)?;
                if lov > hiv {
                    return Err(SandboxError::Eval("invalid_clamp_bounds".to_string()));
                }
                xv.clamp(lov, hiv)
            }
            Self::If {
                cond,
                then_branch,
                else_branch,
            } => {
                if cond.eval(vars)? > 0.0 {
                    then_branch.eval(vars)?
                } else {
                    else_branch.eval(vars)?
                }
            }
            Self::Let { name, value, body } => {
                let bound = value.eval(vars)?;
                let mut inner = vars.clone();
                inner.insert(name.clone(), bound);
                body.eval(&inner)?
            }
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

    fn peek_next(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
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
        let expr = self.parse_let_or_comparison()?;
        self.skip_ws();
        if self.pos < self.bytes.len() {
            return Err(SandboxError::Syntax("unexpected_trailing".to_string()));
        }
        Ok(expr)
    }

    fn starts_with_let_keyword(&mut self) -> bool {
        self.skip_ws();
        let rest = &self.bytes[self.pos..];
        rest.starts_with(b"let") && rest.get(3).is_some_and(|b| b.is_ascii_whitespace())
    }

    fn parse_let_or_comparison(&mut self) -> Result<Expr, SandboxError> {
        self.enter()?;
        let res = if self.starts_with_let_keyword() {
            self.pos += 3;
            self.skip_ws();
            let name = self.read_ident()?;
            if self.peek() != Some(b'=') {
                Err(SandboxError::Syntax("expected_equals".to_string()))
            } else {
                self.pos += 1;
                let value = self.parse_comparison()?;
                if self.peek() != Some(b';') {
                    Err(SandboxError::Syntax("expected_semicolon".to_string()))
                } else {
                    self.pos += 1;
                    let body = self.parse_let_or_comparison()?;
                    Ok(Expr::Let {
                        name,
                        value: Box::new(value),
                        body: Box::new(body),
                    })
                }
            }
        } else {
            self.parse_comparison()
        };
        self.leave();
        res
    }

    fn parse_comparison(&mut self) -> Result<Expr, SandboxError> {
        let mut lhs = self.parse_add_sub()?;
        loop {
            self.skip_ws();
            let op = match (self.bytes.get(self.pos), self.peek_next(1)) {
                (Some(b'<'), Some(b'=')) => {
                    self.pos += 2;
                    Some(BinaryOp::Le)
                }
                (Some(b'>'), Some(b'=')) => {
                    self.pos += 2;
                    Some(BinaryOp::Ge)
                }
                (Some(b'='), Some(b'=')) => {
                    self.pos += 2;
                    Some(BinaryOp::Eq)
                }
                (Some(b'!'), Some(b'=')) => {
                    self.pos += 2;
                    Some(BinaryOp::Ne)
                }
                (Some(b'<'), _) => {
                    self.pos += 1;
                    Some(BinaryOp::Lt)
                }
                (Some(b'>'), _) => {
                    self.pos += 1;
                    Some(BinaryOp::Gt)
                }
                _ => None,
            };
            match op {
                Some(op) => {
                    let rhs = self.parse_add_sub()?;
                    lhs = Expr::Binary {
                        op,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    };
                }
                None => break,
            }
        }
        Ok(lhs)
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
                let inner = self.parse_let_or_comparison()?;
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

    fn read_ident(&mut self) -> Result<String, SandboxError> {
        let start = self.pos;
        if !matches!(
            self.bytes.get(self.pos),
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'_')
        ) {
            return Err(SandboxError::Syntax("invalid_ident".to_string()));
        }
        while matches!(
            self.bytes.get(self.pos),
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
        ) {
            self.pos += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .map(str::to_string)
            .map_err(|_| SandboxError::Syntax("invalid_ident".to_string()))
    }

    fn parse_args(&mut self) -> Result<Vec<Expr>, SandboxError> {
        // Assumes opening '(' has already been matched via `peek()`.
        self.pos += 1;
        let mut args = Vec::new();
        if self.peek() == Some(b')') {
            self.pos += 1;
            return Ok(args);
        }
        loop {
            args.push(self.parse_let_or_comparison()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b')') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(SandboxError::Syntax("unclosed_call".to_string())),
            }
        }
        Ok(args)
    }

    fn parse_ident_or_call(&mut self) -> Result<Expr, SandboxError> {
        let name = self.read_ident()?;
        if !matches!(self.peek(), Some(b'(')) {
            return Ok(Expr::Var(name));
        }

        let mut args = self.parse_args()?;
        match name.as_str() {
            "min" => {
                if args.len() != BINARY_FN_ARITY {
                    return Err(SandboxError::Syntax("invalid_arity".to_string()));
                }
                let b = args.pop().expect("arity verified");
                let a = args.pop().expect("arity verified");
                Ok(Expr::Min(Box::new(a), Box::new(b)))
            }
            "max" => {
                if args.len() != BINARY_FN_ARITY {
                    return Err(SandboxError::Syntax("invalid_arity".to_string()));
                }
                let b = args.pop().expect("arity verified");
                let a = args.pop().expect("arity verified");
                Ok(Expr::Max(Box::new(a), Box::new(b)))
            }
            "clamp" => {
                if args.len() != TERNARY_FN_ARITY {
                    return Err(SandboxError::Syntax("invalid_arity".to_string()));
                }
                let hi = args.pop().expect("arity verified");
                let lo = args.pop().expect("arity verified");
                let x = args.pop().expect("arity verified");
                Ok(Expr::Clamp(Box::new(x), Box::new(lo), Box::new(hi)))
            }
            "if" => {
                if args.len() != TERNARY_FN_ARITY {
                    return Err(SandboxError::Syntax("invalid_arity".to_string()));
                }
                let else_branch = args.pop().expect("arity verified");
                let then_branch = args.pop().expect("arity verified");
                let cond = args.pop().expect("arity verified");
                Ok(Expr::If {
                    cond: Box::new(cond),
                    then_branch: Box::new(then_branch),
                    else_branch: Box::new(else_branch),
                })
            }
            other => {
                let func = BuiltinFn::from_name(other)
                    .ok_or_else(|| SandboxError::UnknownSymbol(other.to_string()))?;
                if args.len() != 1 {
                    return Err(SandboxError::Syntax("invalid_arity".to_string()));
                }
                Ok(Expr::Call {
                    func,
                    arg: Box::new(args.pop().expect("arity verified")),
                })
            }
        }
    }
}

fn compile_optional(src: Option<&str>) -> Result<Option<Expr>, SandboxError> {
    match src.map(str::trim) {
        Some(s) if !s.is_empty() => Parser::new(s).parse().map(Some),
        _ => Ok(None),
    }
}

/// Compiled expression representation (AST) ready for repeated evaluation.
#[derive(Debug, Clone)]
pub struct EquationProgram {
    source: EquationSource,
    hubble_ast: Option<Expr>,
    distance_ast: Option<Expr>,
    luminosity_distance_ast: Option<Expr>,
    angular_diameter_distance_ast: Option<Expr>,
    lookback_time_ast: Option<Expr>,
    comoving_volume_ast: Option<Expr>,
    speed_of_light_ast: Option<Expr>,
    etherington_eta_ast: Option<Expr>,
    embed_x_ast: Option<Expr>,
    embed_y_ast: Option<Expr>,
    embed_z_ast: Option<Expr>,
    embed_t_ast: Option<Expr>,
}

impl EquationProgram {
    /// Compiles user-provided equations into an executable AST.
    ///
    /// Requires at least one of `hubble_expr`, `distance_expr`, or any `embed_{x,y,z,t}_expr`.
    pub fn compile(source: EquationSource) -> Result<Self, SandboxError> {
        let hubble_ast = compile_optional(source.hubble_expr.as_deref())?;
        let distance_ast = compile_optional(source.distance_expr.as_deref())?;
        let luminosity_distance_ast = compile_optional(source.luminosity_distance_expr.as_deref())?;
        let angular_diameter_distance_ast =
            compile_optional(source.angular_diameter_distance_expr.as_deref())?;
        let lookback_time_ast = compile_optional(source.lookback_time_expr.as_deref())?;
        let comoving_volume_ast = compile_optional(source.comoving_volume_expr.as_deref())?;
        let speed_of_light_ast = compile_optional(source.speed_of_light_expr.as_deref())?;
        let etherington_eta_ast = compile_optional(source.etherington_eta_expr.as_deref())?;
        let embed_x_ast = compile_optional(source.embed_x_expr.as_deref())?;
        let embed_y_ast = compile_optional(source.embed_y_expr.as_deref())?;
        let embed_z_ast = compile_optional(source.embed_z_expr.as_deref())?;
        let embed_t_ast = compile_optional(source.embed_t_expr.as_deref())?;

        let has_any_embed = embed_x_ast.is_some()
            || embed_y_ast.is_some()
            || embed_z_ast.is_some()
            || embed_t_ast.is_some();

        if hubble_ast.is_none() && distance_ast.is_none() && !has_any_embed {
            return Err(SandboxError::Syntax("empty_expression".to_string()));
        }
        Ok(Self {
            source,
            hubble_ast,
            distance_ast,
            luminosity_distance_ast,
            angular_diameter_distance_ast,
            lookback_time_ast,
            comoving_volume_ast,
            speed_of_light_ast,
            etherington_eta_ast,
            embed_x_ast,
            embed_y_ast,
            embed_z_ast,
            embed_t_ast,
        })
    }

    /// Returns the original textual equation source.
    pub fn source(&self) -> &EquationSource {
        &self.source
    }

    /// Returns `true` if a custom $E(z)$ expression is compiled.
    pub fn has_hubble(&self) -> bool {
        self.hubble_ast.is_some()
    }

    /// Returns `true` if a direct $d(z)$ expression is compiled.
    pub fn has_distance(&self) -> bool {
        self.distance_ast.is_some()
    }

    /// Returns `true` if a custom speed-of-light $c(z)$ expression is compiled.
    pub fn has_speed_of_light(&self) -> bool {
        self.speed_of_light_ast.is_some()
    }

    /// Returns `true` if at least one 4D embedding axis override is compiled.
    pub fn has_any_embed(&self) -> bool {
        self.embed_x_ast.is_some()
            || self.embed_y_ast.is_some()
            || self.embed_z_ast.is_some()
            || self.embed_t_ast.is_some()
    }

    /// Evaluates the compiled $E(z)$ expression if present.
    pub fn eval_hubble(&self, vars: &BTreeMap<String, f64>) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.hubble_ast, vars)
    }

    /// Evaluates the compiled $d(z)$ expression if present.
    pub fn eval_distance(&self, vars: &BTreeMap<String, f64>) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.distance_ast, vars)
    }

    /// Evaluates the compiled $d_L(z)$ override expression if present.
    pub fn eval_luminosity_distance(
        &self,
        vars: &BTreeMap<String, f64>,
    ) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.luminosity_distance_ast, vars)
    }

    /// Evaluates the compiled $d_A(z)$ override expression if present.
    pub fn eval_angular_diameter_distance(
        &self,
        vars: &BTreeMap<String, f64>,
    ) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.angular_diameter_distance_ast, vars)
    }

    /// Evaluates the compiled $t_L(z)$ override expression if present.
    pub fn eval_lookback_time(
        &self,
        vars: &BTreeMap<String, f64>,
    ) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.lookback_time_ast, vars)
    }

    /// Evaluates the compiled $V_C(z)$ override expression if present.
    pub fn eval_comoving_volume(
        &self,
        vars: &BTreeMap<String, f64>,
    ) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.comoving_volume_ast, vars)
    }

    /// Evaluates the compiled varying speed-of-light $c(z)$ expression if present (km/s).
    pub fn eval_speed_of_light(
        &self,
        vars: &BTreeMap<String, f64>,
    ) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.speed_of_light_ast, vars)
    }

    /// Evaluates the compiled Etherington duality exponent $\eta(z)$ if present.
    pub fn eval_etherington_eta(
        &self,
        vars: &BTreeMap<String, f64>,
    ) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.etherington_eta_ast, vars)
    }

    /// Evaluates the compiled 4D embedding $x$ override if present.
    pub fn eval_embed_x(&self, vars: &BTreeMap<String, f64>) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.embed_x_ast, vars)
    }

    /// Evaluates the compiled 4D embedding $y$ override if present.
    pub fn eval_embed_y(&self, vars: &BTreeMap<String, f64>) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.embed_y_ast, vars)
    }

    /// Evaluates the compiled 4D embedding $z$ override if present.
    pub fn eval_embed_z(&self, vars: &BTreeMap<String, f64>) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.embed_z_ast, vars)
    }

    /// Evaluates the compiled 4D embedding $t$ override if present.
    pub fn eval_embed_t(&self, vars: &BTreeMap<String, f64>) -> Result<Option<f64>, SandboxError> {
        eval_opt(&self.embed_t_ast, vars)
    }
}

fn eval_opt(ast: &Option<Expr>, vars: &BTreeMap<String, f64>) -> Result<Option<f64>, SandboxError> {
    match ast {
        Some(expr) => expr.eval(vars).map(Some),
        None => Ok(None),
    }
}
