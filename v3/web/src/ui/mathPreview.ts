/**
 * Client-side mathematical AST parser and HTML/CSS WYSIWYG typesetter for Sandbox
 * cosmological expressions (`uv-core::sandbox` grammar).
 *
 * Uses safe DOM node construction (`document.createElement` / `Text` only) so user
 * inputs can never inject HTML, while rendering fractions, powers, square roots,
 * integrals, Greek symbols, and subscripts cleanly in real time.
 */

export type MathRenderOptions = {
  paramSymbols?: ReadonlyMap<string, string>;
  whereLabel?: string;
  ifLabel?: string;
  elseLabel?: string;
};

type Token =
  | { kind: "num"; text: string }
  | { kind: "ident"; text: string }
  | { kind: "op"; text: string }
  | { kind: "punct"; text: string };

type AstNode =
  | { kind: "num"; text: string }
  | { kind: "ident"; name: string }
  | { kind: "unary"; op: "+" | "-"; arg: AstNode }
  | { kind: "binary"; op: string; left: AstNode; right: AstNode }
  | { kind: "group"; inner: AstNode }
  | { kind: "call"; name: string; args: AstNode[] }
  | { kind: "let"; name: string; value: AstNode; body: AstNode };

const KNOWN_SYMBOLS: Record<string, { base: string; sub?: string }> = {
  H0: { base: "H", sub: "0" },
  Om0: { base: "Ω", sub: "m" },
  Ode0: { base: "Ω", sub: "Λ" },
  Ok0: { base: "Ω", sub: "k" },
  Or0: { base: "Ω", sub: "r" },
  w0: { base: "w", sub: "0" },
  wa: { base: "w", sub: "a" },
  pi: { base: "π" },
  alpha: { base: "α" },
  beta: { base: "β" },
  gamma: { base: "γ" },
  delta: { base: "δ" },
  lambda: { base: "λ" },
  omega: { base: "Ω" },
  ra: { base: "α" },
  dec: { base: "δ" },
  d: { base: "d", sub: "C" },
};

const GREEK_BASES: Record<string, string> = {
  alpha: "α",
  beta: "β",
  gamma: "γ",
  delta: "δ",
  epsilon: "ε",
  theta: "θ",
  lambda: "λ",
  mu: "μ",
  nu: "ν",
  rho: "ρ",
  sigma: "σ",
  tau: "τ",
  phi: "φ",
  psi: "ψ",
  omega: "ω",
  Omega: "Ω",
};

function tokenize(input: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  while (i < input.length) {
    const ch = input[i];
    if (/\s/.test(ch)) {
      i += 1;
      continue;
    }
    if (/\d/.test(ch) || (ch === "." && i + 1 < input.length && /\d/.test(input[i + 1]))) {
      let end = i;
      while (end < input.length && /[\d.]/.test(input[end])) end += 1;
      if (end < input.length && (input[end] === "e" || input[end] === "E")) {
        const expStart = end;
        end += 1;
        if (end < input.length && (input[end] === "+" || input[end] === "-")) end += 1;
        if (end < input.length && /\d/.test(input[end])) {
          while (end < input.length && /\d/.test(input[end])) end += 1;
        } else {
          end = expStart;
        }
      }
      tokens.push({ kind: "num", text: input.slice(i, end) });
      i = end;
      continue;
    }
    if (/[A-Za-z_]/.test(ch)) {
      let end = i + 1;
      while (end < input.length && /[A-Za-z0-9_]/.test(input[end])) end += 1;
      tokens.push({ kind: "ident", text: input.slice(i, end) });
      i = end;
      continue;
    }
    const two = input.slice(i, i + 2);
    if (two === "<=" || two === ">=" || two === "==" || two === "!=") {
      tokens.push({ kind: "op", text: two });
      i += 2;
      continue;
    }
    if ("+-*/^<>=".includes(ch)) {
      tokens.push({ kind: "op", text: ch });
      i += 1;
      continue;
    }
    if ("(),;".includes(ch)) {
      tokens.push({ kind: "punct", text: ch });
      i += 1;
      continue;
    }
    throw new Error(`Unexpected char: ${ch}`);
  }
  return tokens;
}

class Parser {
  private pos = 0;

  constructor(private readonly tokens: Token[]) {}

  private peek(): Token | undefined {
    return this.tokens[this.pos];
  }

  private consume(): Token {
    const tok = this.tokens[this.pos];
    if (!tok) throw new Error("Unexpected end");
    this.pos += 1;
    return tok;
  }

  parseAll(): AstNode {
    const node = this.parseStatement();
    if (this.pos < this.tokens.length) {
      throw new Error("Trailing tokens");
    }
    return node;
  }

  private parseStatement(): AstNode {
    const tok = this.peek();
    if (tok?.kind === "ident" && tok.text === "let") {
      this.consume();
      const nameTok = this.consume();
      if (nameTok.kind !== "ident") throw new Error("Expected identifier");
      const eqTok = this.consume();
      if (eqTok.kind !== "op" || eqTok.text !== "=") throw new Error("Expected =");
      const value = this.parseComparison();
      const semi = this.consume();
      if (semi.kind !== "punct" || semi.text !== ";") throw new Error("Expected ;");
      const body = this.parseStatement();
      return { kind: "let", name: nameTok.text, value, body };
    }
    return this.parseComparison();
  }

  private parseComparison(): AstNode {
    let left = this.parseAddSub();
    while (true) {
      const tok = this.peek();
      if (
        tok?.kind === "op" &&
        (tok.text === "<" ||
          tok.text === "<=" ||
          tok.text === ">" ||
          tok.text === ">=" ||
          tok.text === "==" ||
          tok.text === "!=")
      ) {
        this.consume();
        const right = this.parseAddSub();
        left = { kind: "binary", op: tok.text, left, right };
      } else {
        break;
      }
    }
    return left;
  }

  private parseAddSub(): AstNode {
    let left = this.parseMulDiv();
    while (true) {
      const tok = this.peek();
      if (tok?.kind === "op" && (tok.text === "+" || tok.text === "-")) {
        this.consume();
        const right = this.parseMulDiv();
        left = { kind: "binary", op: tok.text, left, right };
      } else {
        break;
      }
    }
    return left;
  }

  private parseMulDiv(): AstNode {
    let left = this.parseUnary();
    while (true) {
      const tok = this.peek();
      if (tok?.kind === "op" && (tok.text === "*" || tok.text === "/")) {
        this.consume();
        const right = this.parseUnary();
        left = { kind: "binary", op: tok.text, left, right };
      } else {
        break;
      }
    }
    return left;
  }

  private parseUnary(): AstNode {
    const tok = this.peek();
    if (tok?.kind === "op" && (tok.text === "+" || tok.text === "-")) {
      this.consume();
      const arg = this.parseUnary();
      return { kind: "unary", op: tok.text, arg };
    }
    return this.parsePower();
  }

  private parsePower(): AstNode {
    const base = this.parsePrimary();
    const tok = this.peek();
    if (tok?.kind === "op" && tok.text === "^") {
      this.consume();
      const exp = this.parseUnary();
      return { kind: "binary", op: "^", left: base, right: exp };
    }
    return base;
  }

  private parsePrimary(): AstNode {
    const tok = this.consume();
    if (tok.kind === "num") {
      return { kind: "num", text: tok.text };
    }
    if (tok.kind === "ident") {
      const next = this.peek();
      if (next?.kind === "punct" && next.text === "(") {
        this.consume();
        const args: AstNode[] = [];
        if (this.peek()?.kind !== "punct" || this.peek()?.text !== ")") {
          while (true) {
            args.push(this.parseStatement());
            const sep = this.peek();
            if (sep?.kind === "punct" && sep.text === ",") {
              this.consume();
              continue;
            }
            break;
          }
        }
        const close = this.consume();
        if (close.kind !== "punct" || close.text !== ")") throw new Error("Expected )");
        return { kind: "call", name: tok.text, args };
      }
      return { kind: "ident", name: tok.text };
    }
    if (tok.kind === "punct" && tok.text === "(") {
      const inner = this.parseStatement();
      const close = this.consume();
      if (close.kind !== "punct" || close.text !== ")") throw new Error("Expected )");
      return { kind: "group", inner };
    }
    throw new Error("Unexpected token");
  }
}

export function mathEl<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className?: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}

export function mathSym(base: string, sub?: string, sup?: string): HTMLElement {
  const span = mathEl("span", "math-sym");
  span.append(document.createTextNode(base));
  if (sub) {
    const subEl = document.createElement("sub");
    subEl.textContent = sub;
    span.append(subEl);
  }
  if (sup) {
    const supEl = document.createElement("sup");
    supEl.textContent = sup;
    span.append(supEl);
  }
  return span;
}

export function mathFrac(num: Node | string, den: Node | string): HTMLElement {
  const wrap = mathEl("span", "math-frac");
  const numEl = mathEl("span", "math-num");
  const denEl = mathEl("span", "math-den");
  numEl.append(typeof num === "string" ? document.createTextNode(num) : num);
  denEl.append(typeof den === "string" ? document.createTextNode(den) : den);
  wrap.append(numEl, denEl);
  return wrap;
}

function unwrapGroup(node: AstNode): AstNode {
  let cur = node;
  while (cur.kind === "group") {
    cur = cur.inner;
  }
  return cur;
}

function formatSymbol(name: string, options?: MathRenderOptions): HTMLElement {
  const custom = options?.paramSymbols?.get(name);
  if (custom && custom.trim().length > 0) {
    const raw = custom.trim();
    const under = raw.indexOf("_");
    if (under > 0 && under < raw.length - 1) {
      return mathSym(raw.slice(0, under), raw.slice(under + 1));
    }
    return mathEl("span", "math-var", raw);
  }

  const mapped = KNOWN_SYMBOLS[name];
  if (mapped) {
    return mathSym(mapped.base, mapped.sub);
  }

  const under = name.indexOf("_");
  if (under > 0 && under < name.length - 1) {
    const base = name.slice(0, under);
    const sub = name.slice(under + 1);
    return mathSym(GREEK_BASES[base] ?? base, sub);
  }

  return mathEl("span", "math-var", name);
}

function needsPowerBaseParens(node: AstNode): boolean {
  const inner = unwrapGroup(node);
  return inner.kind === "binary" || inner.kind === "unary" || inner.kind === "let";
}

function renderNumber(text: string): Node {
  const match = /^([^eE]+)[eE]([+-]?\d+)$/.exec(text);
  if (!match) {
    return mathEl("span", "math-num-lit", text);
  }
  const frag = document.createDocumentFragment();
  if (match[1] !== "1") {
    frag.append(mathEl("span", "math-num-lit", `${match[1]}·`));
  }
  const base = mathEl("span", "math-num-lit", "10");
  const sup = mathEl("sup", "math-sup", match[2].replace(/^\+/, ""));
  frag.append(base, sup);
  return frag;
}

function renderNode(node: AstNode, options?: MathRenderOptions): Node {
  switch (node.kind) {
    case "num":
      return renderNumber(node.text);
    case "ident":
      return formatSymbol(node.name, options);
    case "group": {
      const frag = document.createDocumentFragment();
      frag.append(document.createTextNode("("), renderNode(node.inner, options), document.createTextNode(")"));
      return frag;
    }
    case "unary": {
      const frag = document.createDocumentFragment();
      if (node.op === "-") {
        frag.append(document.createTextNode("−"));
      }
      frag.append(renderNode(node.arg, options));
      return frag;
    }
    case "binary": {
      if (node.op === "/") {
        return mathFrac(
          renderNode(unwrapGroup(node.left), options),
          renderNode(unwrapGroup(node.right), options),
        );
      }
      if (node.op === "^") {
        const frag = document.createDocumentFragment();
        const baseNode = unwrapGroup(node.left);
        if (needsPowerBaseParens(baseNode)) {
          frag.append(
            document.createTextNode("("),
            renderNode(baseNode, options),
            document.createTextNode(")"),
          );
        } else {
          frag.append(renderNode(baseNode, options));
        }
        const sup = mathEl("sup", "math-sup");
        sup.append(renderNode(unwrapGroup(node.right), options));
        frag.append(sup);
        return frag;
      }
      const frag = document.createDocumentFragment();
      const opSymbol: Record<string, string> = {
        "+": " + ",
        "-": " − ",
        "*": " · ",
        "<": " < ",
        "<=": " ≤ ",
        ">": " > ",
        ">=": " ≥ ",
        "==": " = ",
        "!=": " ≠ ",
      };
      frag.append(
        renderNode(node.left, options),
        document.createTextNode(opSymbol[node.op] ?? ` ${node.op} `),
        renderNode(node.right, options),
      );
      return frag;
    }
    case "call": {
      if (node.name === "sqrt" && node.args.length === 1) {
        const wrap = mathEl("span", "math-sqrt");
        wrap.append(mathEl("span", "math-radical", "√"));
        const rad = mathEl("span", "math-radicand");
        rad.append(renderNode(unwrapGroup(node.args[0]), options));
        wrap.append(rad);
        return wrap;
      }
      if (node.name === "exp" && node.args.length === 1) {
        const frag = document.createDocumentFragment();
        frag.append(mathEl("span", "math-var", "e"));
        const sup = mathEl("sup", "math-sup");
        sup.append(renderNode(unwrapGroup(node.args[0]), options));
        frag.append(sup);
        return frag;
      }
      if (node.name === "abs" && node.args.length === 1) {
        const frag = document.createDocumentFragment();
        frag.append(
          document.createTextNode("|"),
          renderNode(unwrapGroup(node.args[0]), options),
          document.createTextNode("|"),
        );
        return frag;
      }
      if (node.name === "if" && node.args.length === 3) {
        const wrap = mathEl("span", "math-piecewise");
        wrap.append(
          document.createTextNode("{ "),
          renderNode(unwrapGroup(node.args[1]), options),
          mathEl("span", "math-kw", ` ${options?.ifLabel ?? "if"} `),
          renderNode(unwrapGroup(node.args[0]), options),
          document.createTextNode(" ; "),
          renderNode(unwrapGroup(node.args[2]), options),
          mathEl("span", "math-kw", ` ${options?.elseLabel ?? "else"}`),
          document.createTextNode(" }"),
        );
        return wrap;
      }
      const frag = document.createDocumentFragment();
      if (node.name === "log10") {
        frag.append(mathSym("log", "10"));
      } else {
        frag.append(mathEl("span", "math-fn", node.name));
      }
      frag.append(document.createTextNode("("));
      node.args.forEach((arg, idx) => {
        if (idx > 0) frag.append(document.createTextNode(", "));
        frag.append(renderNode(unwrapGroup(arg), options));
      });
      frag.append(document.createTextNode(")"));
      return frag;
    }
    case "let": {
      const frag = document.createDocumentFragment();
      frag.append(renderNode(node.body, options));
      const whereClause = mathEl("span", "math-where");
      whereClause.append(
        mathEl("span", "math-kw", `  (${options?.whereLabel ?? "where"} `),
        formatSymbol(node.name, options),
        document.createTextNode(" = "),
        renderNode(unwrapGroup(node.value), options),
        document.createTextNode(")"),
      );
      frag.append(whereClause);
      return frag;
    }
  }
}

export function parseMathAst(expr: string): AstNode {
  return new Parser(tokenize(expr.trim())).parseAll();
}

export function renderMathExpression(
  expr: string,
  options?: MathRenderOptions,
): { node: DocumentFragment; valid: boolean } {
  const frag = document.createDocumentFragment();
  const trimmed = expr.trim();
  if (trimmed.length === 0) {
    return { node: frag, valid: false };
  }
  try {
    const ast = parseMathAst(trimmed);
    frag.append(renderNode(ast, options));
    return { node: frag, valid: true };
  } catch {
    frag.append(mathEl("span", "math-partial", trimmed));
    return { node: frag, valid: false };
  }
}

/**
 * Renders the derived radial comoving distance integral for `E(z)` models:
 * `d_C(z) = (c / H₀) ∫₀^z dz' / E(z')`.
 */
export function buildComovingIntegralNode(): DocumentFragment {
  const frag = document.createDocumentFragment();
  frag.append(mathFrac("c", mathSym("H", "0")));
  const intWrap = mathEl("span", "math-integral");
  intWrap.append(mathEl("span", "math-int-sym", "∫"));
  const bounds = mathEl("span", "math-int-bounds");
  bounds.append(mathEl("span", "math-int-top", "z"), mathEl("span", "math-int-bot", "0"));
  intWrap.append(bounds);
  frag.append(
    intWrap,
    mathFrac(mathEl("span", "math-var", "dz'"), mathEl("span", "math-var", "E(z')")),
  );
  return frag;
}
