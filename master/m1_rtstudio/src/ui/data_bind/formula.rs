use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const MAX_CACHED_FORMULAS: usize = 512;

#[derive(Clone, Debug)]
enum Expr {
    Const(f64),
    Var(usize),
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Min(Box<Expr>, Box<Expr>),
    Max(Box<Expr>, Box<Expr>),
    Abs(Box<Expr>),
}

impl Expr {
    #[inline]
    fn eval(&self, vars: &[f64]) -> f64 {
        match self {
            Self::Const(v) => *v,
            Self::Var(idx) => vars.get(*idx).copied().unwrap_or(0.0),
            Self::Neg(inner) => -inner.eval(vars),
            Self::Add(a, b) => a.eval(vars) + b.eval(vars),
            Self::Sub(a, b) => a.eval(vars) - b.eval(vars),
            Self::Mul(a, b) => a.eval(vars) * b.eval(vars),
            Self::Div(a, b) => {
                let denom = b.eval(vars);
                if denom.abs() < 1e-18 {
                    0.0
                } else {
                    a.eval(vars) / denom
                }
            }
            Self::Min(a, b) => a.eval(vars).min(b.eval(vars)),
            Self::Max(a, b) => a.eval(vars).max(b.eval(vars)),
            Self::Abs(inner) => inner.eval(vars).abs(),
        }
    }
}

pub(super) struct CompiledFormula {
    paths: Vec<String>,
    ast: Expr,
}

thread_local! {
    static FORMULA_CACHE: RefCell<HashMap<String, Option<Rc<CompiledFormula>>>> =
        RefCell::new(HashMap::new());
}

fn compile_cached(template: &str) -> Option<Rc<CompiledFormula>> {
    FORMULA_CACHE.with(|slot| {
        if let Some(found) = slot.borrow().get(template) {
            return found.clone();
        }
        let compiled = FormulaParser::new(template).compile().map(Rc::new);
        let mut cache = slot.borrow_mut();
        if cache.len() >= MAX_CACHED_FORMULAS {
            cache.clear();
        }
        cache.insert(template.to_owned(), compiled.clone());
        compiled
    })
}

pub(super) fn eval_template(template: &str, mut resolve: impl FnMut(&str) -> f64) -> Option<f64> {
    let compiled = compile_cached(template)?;
    let n = compiled.paths.len();
    let v = if n <= 8 {
        let mut stack_vars = [0.0_f64; 8];
        for (slot, path) in stack_vars[..n].iter_mut().zip(compiled.paths.iter()) {
            *slot = resolve(path);
        }
        compiled.ast.eval(&stack_vars[..n])
    } else {
        let heap_vars: Vec<f64> = compiled.paths.iter().map(|p| resolve(p)).collect();
        compiled.ast.eval(&heap_vars)
    };
    v.is_finite().then_some(v)
}

struct FormulaParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    paths: Vec<String>,
}

impl<'a> FormulaParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
            paths: Vec::new(),
        }
    }

    fn compile(mut self) -> Option<CompiledFormula> {
        let ast = self.parse_expr()?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return None;
        }
        Some(CompiledFormula {
            paths: self.paths,
            ast,
        })
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn intern_path(&mut self, path: &str) -> usize {
        if let Some(existing) = self.paths.iter().position(|p| p == path) {
            existing
        } else {
            let idx = self.paths.len();
            self.paths.push(path.to_owned());
            idx
        }
    }

    fn parse_expr(&mut self) -> Option<Expr> {
        let mut v = self.parse_term()?;
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                break;
            }
            match self.bytes[self.pos] {
                b'+' => {
                    self.pos += 1;
                    v = Expr::Add(Box::new(v), Box::new(self.parse_term()?));
                }
                b'-' => {
                    self.pos += 1;
                    v = Expr::Sub(Box::new(v), Box::new(self.parse_term()?));
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_term(&mut self) -> Option<Expr> {
        let mut v = self.parse_factor()?;
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                break;
            }
            match self.bytes[self.pos] {
                b'*' => {
                    self.pos += 1;
                    v = Expr::Mul(Box::new(v), Box::new(self.parse_factor()?));
                }
                b'/' => {
                    self.pos += 1;
                    v = Expr::Div(Box::new(v), Box::new(self.parse_factor()?));
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_factor(&mut self) -> Option<Expr> {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return None;
        }
        if self.bytes[self.pos..].starts_with(b"{{") {
            self.pos += 2;
            let start = self.pos;
            while self.pos + 1 < self.bytes.len() && &self.bytes[self.pos..self.pos + 2] != b"}}" {
                self.pos += 1;
            }
            if self.pos + 1 >= self.bytes.len() {
                return None;
            }
            let raw = std::str::from_utf8(&self.bytes[start..self.pos])
                .ok()?
                .trim();
            self.pos += 2;
            if raw.is_empty() {
                return None;
            }
            return Some(Expr::Var(self.intern_path(raw)));
        }
        match self.bytes[self.pos] {
            b'+' => {
                self.pos += 1;
                self.parse_factor()
            }
            b'-' => {
                self.pos += 1;
                self.parse_factor().map(|v| Expr::Neg(Box::new(v)))
            }
            b'(' => {
                self.pos += 1;
                let v = self.parse_expr()?;
                self.skip_ws();
                if self.pos < self.bytes.len() && self.bytes[self.pos] == b')' {
                    self.pos += 1;
                }
                Some(v)
            }
            c if c.is_ascii_alphabetic() => {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && (self.bytes[self.pos].is_ascii_alphanumeric()
                        || self.bytes[self.pos] == b'_')
                {
                    self.pos += 1;
                }
                let ident = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                if ident.eq_ignore_ascii_case("pi") {
                    return Some(Expr::Const(std::f64::consts::PI));
                }
                self.skip_ws();
                if self.pos < self.bytes.len() && self.bytes[self.pos] == b'(' {
                    self.pos += 1;
                    let a = self.parse_expr()?;
                    self.skip_ws();
                    let b = if self.pos < self.bytes.len() && self.bytes[self.pos] == b',' {
                        self.pos += 1;
                        Some(self.parse_expr()?)
                    } else {
                        None
                    };
                    self.skip_ws();
                    if self.pos < self.bytes.len() && self.bytes[self.pos] == b')' {
                        self.pos += 1;
                    }
                    match ident {
                        "min" => {
                            let rhs = b.unwrap_or_else(|| a.clone());
                            Some(Expr::Min(Box::new(a), Box::new(rhs)))
                        }
                        "max" => {
                            let rhs = b.unwrap_or_else(|| a.clone());
                            Some(Expr::Max(Box::new(a), Box::new(rhs)))
                        }
                        "abs" => Some(Expr::Abs(Box::new(a))),
                        _ => None,
                    }
                } else {
                    None
                }
            }
            _ => {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && (self.bytes[self.pos].is_ascii_digit()
                        || matches!(self.bytes[self.pos], b'.' | b'e' | b'E' | b'+' | b'-'))
                {
                    if matches!(self.bytes[self.pos], b'+' | b'-')
                        && self.pos > start
                        && !matches!(self.bytes[self.pos - 1], b'e' | b'E')
                    {
                        break;
                    }
                    self.pos += 1;
                }
                let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                s.parse::<f64>().ok().map(Expr::Const)
            }
        }
    }
}
