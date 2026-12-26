use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    Bang,
    LParen,
    RParen,
    Comma,
    Lt,
    Le,
    Gt,
    Ge,
    EqEq,
    Ne,
    AndAnd,
    OrOr,
}

impl Token {
    fn describe(&self) -> String {
        match self {
            Self::Num(v) => format!("'{v}'"),
            Self::Ident(s) => format!("'{s}'"),
            Self::Plus => "'+'".into(),
            Self::Minus => "'-'".into(),
            Self::Star => "'*'".into(),
            Self::Slash => "'/'".into(),
            Self::Percent => "'%'".into(),
            Self::Caret => "'^'".into(),
            Self::Bang => "'!'".into(),
            Self::LParen => "'('".into(),
            Self::RParen => "')'".into(),
            Self::Comma => "','".into(),
            Self::Lt => "'<'".into(),
            Self::Le => "'<='".into(),
            Self::Gt => "'>'".into(),
            Self::Ge => "'>='".into(),
            Self::EqEq => "'=='".into(),
            Self::Ne => "'!='".into(),
            Self::AndAnd => "'&&'".into(),
            Self::OrOr => "'||'".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinFn {
    If,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Exp,
    Ln,
    Log10,
    Sqrt,
    Abs,
    Sign,
    Floor,
    Ceil,
    Round,
    Min,
    Max,
    Pow,
    Clamp,
}

impl BuiltinFn {
    fn from_name(name: &str) -> Option<(Self, usize)> {
        Some(match name {
            "if" => (Self::If, 3),
            "sin" => (Self::Sin, 1),
            "cos" => (Self::Cos, 1),
            "tan" => (Self::Tan, 1),
            "asin" => (Self::Asin, 1),
            "acos" => (Self::Acos, 1),
            "atan" => (Self::Atan, 1),
            "atan2" => (Self::Atan2, 2),
            "exp" => (Self::Exp, 1),
            "ln" => (Self::Ln, 1),
            "log10" => (Self::Log10, 1),
            "sqrt" => (Self::Sqrt, 1),
            "abs" => (Self::Abs, 1),
            "sign" => (Self::Sign, 1),
            "floor" => (Self::Floor, 1),
            "ceil" => (Self::Ceil, 1),
            "round" => (Self::Round, 1),
            "min" => (Self::Min, 2),
            "max" => (Self::Max, 2),
            "pow" => (Self::Pow, 2),
            "clamp" => (Self::Clamp, 3),
            _ => return None,
        })
    }

    #[inline]
    fn eval_1(self, a: f64) -> f64 {
        match self {
            Self::Sin => a.sin(),
            Self::Cos => a.cos(),
            Self::Tan => a.tan(),
            Self::Asin => a.clamp(-1.0, 1.0).asin(),
            Self::Acos => a.clamp(-1.0, 1.0).acos(),
            Self::Atan => a.atan(),
            Self::Exp => a.exp(),
            Self::Ln => {
                if a > 0.0 {
                    a.ln()
                } else {
                    0.0
                }
            }
            Self::Log10 => {
                if a > 0.0 {
                    a.log10()
                } else {
                    0.0
                }
            }
            Self::Sqrt => a.max(0.0).sqrt(),
            Self::Abs => a.abs(),
            Self::Sign => {
                if a > 0.0 {
                    1.0
                } else if a < 0.0 {
                    -1.0
                } else {
                    0.0
                }
            }
            Self::Floor => a.floor(),
            Self::Ceil => a.ceil(),
            Self::Round => a.round(),
            _ => 0.0,
        }
    }

    #[inline]
    fn eval_2(self, a: f64, b: f64) -> f64 {
        match self {
            Self::Atan2 => a.atan2(b),
            Self::Min => a.min(b),
            Self::Max => a.max(b),
            Self::Pow => a.powf(b),
            _ => 0.0,
        }
    }

    #[inline]
    fn clamp_3(v: f64, lo: f64, hi: f64) -> f64 {
        if !v.is_finite() || !lo.is_finite() || !hi.is_finite() {
            f64::NAN
        } else {
            v.clamp(lo.min(hi), lo.max(hi))
        }
    }
}

#[derive(Clone, Debug)]
pub enum Expr {
    Num(f64),
    Var(String),
    UnaryMinus(Box<Expr>),
    UnaryNot(Box<Expr>),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Call {
        func: BuiltinFn,
        args: Vec<Expr>,
    },
}

#[derive(Clone, Debug)]
pub enum CompiledExpr {
    Num(f64),
    X,
    Slot(usize),
    UnaryMinus(Box<CompiledExpr>),
    UnaryNot(Box<CompiledExpr>),
    Binary {
        op: BinOp,
        lhs: Box<CompiledExpr>,
        rhs: Box<CompiledExpr>,
    },
    Call {
        func: BuiltinFn,
        args: Vec<CompiledExpr>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

#[inline]
fn eval_binary_eager(op: BinOp, l: f64, r: f64) -> f64 {
    match op {
        BinOp::Add => l + r,
        BinOp::Sub => l - r,
        BinOp::Mul => l * r,
        BinOp::Div => {
            if r.abs() < 1e-15 {
                0.0
            } else {
                l / r
            }
        }
        BinOp::Rem => {
            if r.abs() < 1e-15 {
                0.0
            } else {
                l % r
            }
        }
        BinOp::Pow => l.powf(r),
        BinOp::Lt => {
            if l < r {
                1.0
            } else {
                0.0
            }
        }
        BinOp::Le => {
            if l <= r {
                1.0
            } else {
                0.0
            }
        }
        BinOp::Gt => {
            if l > r {
                1.0
            } else {
                0.0
            }
        }
        BinOp::Ge => {
            if l >= r {
                1.0
            } else {
                0.0
            }
        }
        BinOp::Eq => {
            if (l - r).abs() <= 1e-9 {
                1.0
            } else {
                0.0
            }
        }
        BinOp::Ne => {
            if (l - r).abs() > 1e-9 {
                1.0
            } else {
                0.0
            }
        }
        BinOp::And | BinOp::Or => 0.0,
    }
}

#[inline]
fn resolve_builtin_const(name: &str) -> f64 {
    match name {
        "pi" | "PI" => std::f64::consts::PI,
        "tau" | "TAU" => std::f64::consts::TAU,
        "e" | "E" => std::f64::consts::E,
        _ => 0.0,
    }
}

fn tokenize(src: &str) -> Result<Vec<Token>, String> {
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b.is_ascii_digit() || (b == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            let start = i;
            let mut dots = usize::from(b == b'.');
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                if bytes[i] == b'.' {
                    dots += 1;
                }
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    if bytes[i] == b'.' {
                        dots += 1;
                    }
                    i += 1;
                }
            }
            let raw = &src[start..i];
            if dots > 1 {
                return Err(crate::tr_format!(
                    "Invalid number literal \"{raw}\"",
                    "无效数字字面量 \"{raw}\""
                ));
            }
            let val = raw
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    crate::tr_format!(
                        "Invalid number literal \"{raw}\"",
                        "无效数字字面量 \"{raw}\""
                    )
                })?;
            out.push(Token::Num(val));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(Token::Ident(src[start..i].to_owned()));
            continue;
        }
        match b {
            b'+' => {
                out.push(Token::Plus);
                i += 1;
            }
            b'-' => {
                out.push(Token::Minus);
                i += 1;
            }
            b'*' => {
                out.push(Token::Star);
                i += 1;
            }
            b'/' => {
                out.push(Token::Slash);
                i += 1;
            }
            b'%' => {
                out.push(Token::Percent);
                i += 1;
            }
            b'^' => {
                out.push(Token::Caret);
                i += 1;
            }
            b'(' => {
                out.push(Token::LParen);
                i += 1;
            }
            b')' => {
                out.push(Token::RParen);
                i += 1;
            }
            b',' => {
                out.push(Token::Comma);
                i += 1;
            }
            b'<' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    out.push(Token::Le);
                    i += 2;
                } else {
                    out.push(Token::Lt);
                    i += 1;
                }
            }
            b'>' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    out.push(Token::Ge);
                    i += 2;
                } else {
                    out.push(Token::Gt);
                    i += 1;
                }
            }
            b'=' if bytes.get(i + 1) == Some(&b'=') => {
                out.push(Token::EqEq);
                i += 2;
            }
            b'!' => {
                if bytes.get(i + 1) == Some(&b'=') {
                    out.push(Token::Ne);
                    i += 2;
                } else {
                    out.push(Token::Bang);
                    i += 1;
                }
            }
            b'&' if bytes.get(i + 1) == Some(&b'&') => {
                out.push(Token::AndAnd);
                i += 2;
            }
            b'|' if bytes.get(i + 1) == Some(&b'|') => {
                out.push(Token::OrOr);
                i += 2;
            }
            _ => {
                let bad = src[i..].chars().next().unwrap_or('?');
                return Err(crate::tr_format!(
                    "Unsupported character '{bad}' in expression",
                    "表达式包含不支持的字符 '{bad}'"
                ));
            }
        }
    }
    Ok(out)
}

const MAX_EXPR_DEPTH: usize = 64;

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        if self.depth >= MAX_EXPR_DEPTH {
            return Err(crate::tr(
                "Expression nesting exceeds maximum depth",
                "表达式嵌套层数超过上限",
            )
            .into());
        }
        self.depth += 1;
        let res = (|| {
            let mut node = self.parse_and()?;
            while self.peek() == Some(&Token::OrOr) {
                self.next();
                let rhs = self.parse_and()?;
                node = Expr::Binary {
                    op: BinOp::Or,
                    lhs: Box::new(node),
                    rhs: Box::new(rhs),
                };
            }
            Ok(node)
        })();
        self.depth -= 1;
        res
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut node = self.parse_cmp()?;
        while self.peek() == Some(&Token::AndAnd) {
            self.next();
            let rhs = self.parse_cmp()?;
            node = Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(node),
                rhs: Box::new(rhs),
            };
        }
        Ok(node)
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let mut node = self.parse_add()?;
        loop {
            let op = match self.peek() {
                Some(Token::Lt) => BinOp::Lt,
                Some(Token::Le) => BinOp::Le,
                Some(Token::Gt) => BinOp::Gt,
                Some(Token::Ge) => BinOp::Ge,
                Some(Token::EqEq) => BinOp::Eq,
                Some(Token::Ne) => BinOp::Ne,
                _ => break,
            };
            self.next();
            let rhs = self.parse_add()?;
            node = Expr::Binary {
                op,
                lhs: Box::new(node),
                rhs: Box::new(rhs),
            };
        }
        Ok(node)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut node = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Sub,
                _ => break,
            };
            self.next();
            let rhs = self.parse_mul()?;
            node = Expr::Binary {
                op,
                lhs: Box::new(node),
                rhs: Box::new(rhs),
            };
        }
        Ok(node)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut node = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Mul,
                Some(Token::Slash) => BinOp::Div,
                Some(Token::Percent) => BinOp::Rem,
                _ => break,
            };
            self.next();
            let rhs = self.parse_unary()?;
            node = Expr::Binary {
                op,
                lhs: Box::new(node),
                rhs: Box::new(rhs),
            };
        }
        Ok(node)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.depth >= MAX_EXPR_DEPTH {
            return Err(crate::tr(
                "Expression nesting exceeds maximum depth",
                "表达式嵌套层数超过上限",
            )
            .into());
        }
        self.depth += 1;
        let res = match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                Ok(Expr::UnaryMinus(Box::new(self.parse_unary()?)))
            }
            Some(Token::Bang) => {
                self.next();
                Ok(Expr::UnaryNot(Box::new(self.parse_unary()?)))
            }
            _ => self.parse_pow(),
        };
        self.depth -= 1;
        res
    }

    fn parse_pow(&mut self) -> Result<Expr, String> {
        let base = self.parse_primary()?;
        if self.peek() == Some(&Token::Caret) {
            self.next();
            let exp = self.parse_unary()?;
            Ok(Expr::Binary {
                op: BinOp::Pow,
                lhs: Box::new(base),
                rhs: Box::new(exp),
            })
        } else {
            Ok(base)
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Num(v)) => Ok(Expr::Num(v)),
            Some(Token::Ident(name)) => {
                if self.peek() == Some(&Token::LParen) {
                    self.next();
                    let mut args = Vec::new();
                    if self.peek() != Some(&Token::RParen) {
                        loop {
                            args.push(self.parse_or()?);
                            if self.peek() == Some(&Token::Comma) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if self.next() != Some(Token::RParen) {
                        return Err(crate::tr_format!(
                            "Function call {name}(...) is missing closing ')'",
                            "函数调用 {name}(...) 缺少右括号 ')'"
                        ));
                    }
                    let Some((func, expected)) = BuiltinFn::from_name(&name) else {
                        return Err(crate::tr_format!(
                            "Unknown function \"{name}\"",
                            "未知函数 \"{name}\""
                        ));
                    };
                    if args.len() != expected {
                        return Err(crate::tr_format!(
                            "Function {name}() expects {expected} arguments, got {}",
                            "函数 {name}() 需要 {expected} 个参数, 实际传入 {} 个",
                            args.len()
                        ));
                    }
                    Ok(Expr::Call { func, args })
                } else {
                    Ok(Expr::Var(name))
                }
            }
            Some(Token::LParen) => {
                let inner = self.parse_or()?;
                if self.next() != Some(Token::RParen) {
                    return Err(crate::tr(
                        "Parenthesized expression is missing closing ')'",
                        "括号表达式缺少右括号 ')'",
                    )
                    .into());
                }
                Ok(inner)
            }
            Some(tok) => {
                let desc = tok.describe();
                Err(crate::tr_format!(
                    "Syntax error in expression: unexpected token {desc}",
                    "表达式语法错误, 意外标记 {desc}"
                ))
            }
            None => Err(crate::tr(
                "Syntax error in expression: unexpected end of expression",
                "表达式语法错误, 表达式意外结束",
            )
            .into()),
        }
    }
}

impl Expr {
    pub fn parse(src: &str) -> Result<Self, String> {
        let tokens = tokenize(src)?;
        if tokens.is_empty() {
            return Err(crate::tr("Expression cannot be empty", "表达式不能为空").into());
        }
        let mut parser = Parser {
            tokens,
            pos: 0,
            depth: 0,
        };
        let ast = parser.parse_or()?;
        if parser.pos < parser.tokens.len() {
            let desc = parser.tokens[parser.pos].describe();
            return Err(crate::tr_format!(
                "Unexpected trailing token {desc} in expression",
                "表达式末尾存在多余标记 {desc}"
            ));
        }
        Ok(ast)
    }

    pub fn compile_bindings(&self, names: &[String]) -> CompiledExpr {
        match self {
            Self::Num(v) => CompiledExpr::Num(*v),
            Self::Var(name) => {
                if name == "x" {
                    CompiledExpr::X
                } else if let Some(idx) = names.iter().position(|n| n == name) {
                    CompiledExpr::Slot(idx)
                } else {
                    CompiledExpr::Num(resolve_builtin_const(name))
                }
            }
            Self::UnaryMinus(e) => CompiledExpr::UnaryMinus(Box::new(e.compile_bindings(names))),
            Self::UnaryNot(e) => CompiledExpr::UnaryNot(Box::new(e.compile_bindings(names))),
            Self::Binary { op, lhs, rhs } => CompiledExpr::Binary {
                op: *op,
                lhs: Box::new(lhs.compile_bindings(names)),
                rhs: Box::new(rhs.compile_bindings(names)),
            },
            Self::Call { func, args } => CompiledExpr::Call {
                func: *func,
                args: args.iter().map(|a| a.compile_bindings(names)).collect(),
            },
        }
    }

    pub fn eval(&self, x: f64, vars: &BTreeMap<String, f64>) -> f64 {
        let raw = self.eval_inner(x, vars);
        if raw.is_finite() { raw } else { 0.0 }
    }

    fn eval_inner(&self, x: f64, vars: &BTreeMap<String, f64>) -> f64 {
        match self {
            Self::Num(v) => *v,
            Self::Var(name) => {
                if name == "x" {
                    x
                } else if let Some(&v) = vars.get(name) {
                    v
                } else {
                    resolve_builtin_const(name)
                }
            }
            Self::UnaryMinus(e) => -e.eval_inner(x, vars),
            Self::UnaryNot(e) => {
                if e.eval_inner(x, vars).abs() < 1e-12 {
                    1.0
                } else {
                    0.0
                }
            }
            Self::Binary { op, lhs, rhs } => match op {
                BinOp::And => {
                    let l = lhs.eval_inner(x, vars).abs() >= 1e-12;
                    if !l {
                        0.0
                    } else if rhs.eval_inner(x, vars).abs() >= 1e-12 {
                        1.0
                    } else {
                        0.0
                    }
                }
                BinOp::Or => {
                    let l = lhs.eval_inner(x, vars).abs() >= 1e-12;
                    if l || rhs.eval_inner(x, vars).abs() >= 1e-12 {
                        1.0
                    } else {
                        0.0
                    }
                }
                _ => eval_binary_eager(*op, lhs.eval_inner(x, vars), rhs.eval_inner(x, vars)),
            },
            Self::Call { func, args } => match func {
                BuiltinFn::If => {
                    if args[0].eval_inner(x, vars).abs() >= 1e-12 {
                        args[1].eval_inner(x, vars)
                    } else {
                        args[2].eval_inner(x, vars)
                    }
                }
                BuiltinFn::Clamp => BuiltinFn::clamp_3(
                    args[0].eval_inner(x, vars),
                    args[1].eval_inner(x, vars),
                    args[2].eval_inner(x, vars),
                ),
                BuiltinFn::Atan2 | BuiltinFn::Min | BuiltinFn::Max | BuiltinFn::Pow => {
                    func.eval_2(args[0].eval_inner(x, vars), args[1].eval_inner(x, vars))
                }
                _ => func.eval_1(args[0].eval_inner(x, vars)),
            },
        }
    }
}

impl CompiledExpr {
    #[inline]
    pub fn eval_slice(&self, x: f64, values: &[f64]) -> f64 {
        let raw = self.eval_inner(x, values);
        if raw.is_finite() { raw } else { 0.0 }
    }

    #[inline]
    fn eval_inner(&self, x: f64, values: &[f64]) -> f64 {
        match self {
            Self::Num(v) => *v,
            Self::X => x,
            Self::Slot(idx) => values.get(*idx).copied().unwrap_or(0.0),
            Self::UnaryMinus(e) => -e.eval_inner(x, values),
            Self::UnaryNot(e) => {
                if e.eval_inner(x, values).abs() < 1e-12 {
                    1.0
                } else {
                    0.0
                }
            }
            Self::Binary { op, lhs, rhs } => match op {
                BinOp::And => {
                    let l = lhs.eval_inner(x, values).abs() >= 1e-12;
                    if !l {
                        0.0
                    } else if rhs.eval_inner(x, values).abs() >= 1e-12 {
                        1.0
                    } else {
                        0.0
                    }
                }
                BinOp::Or => {
                    let l = lhs.eval_inner(x, values).abs() >= 1e-12;
                    if l || rhs.eval_inner(x, values).abs() >= 1e-12 {
                        1.0
                    } else {
                        0.0
                    }
                }
                _ => eval_binary_eager(*op, lhs.eval_inner(x, values), rhs.eval_inner(x, values)),
            },
            Self::Call { func, args } => match func {
                BuiltinFn::If => {
                    if args[0].eval_inner(x, values).abs() >= 1e-12 {
                        args[1].eval_inner(x, values)
                    } else {
                        args[2].eval_inner(x, values)
                    }
                }
                BuiltinFn::Clamp => BuiltinFn::clamp_3(
                    args[0].eval_inner(x, values),
                    args[1].eval_inner(x, values),
                    args[2].eval_inner(x, values),
                ),
                BuiltinFn::Atan2 | BuiltinFn::Min | BuiltinFn::Max | BuiltinFn::Pow => {
                    func.eval_2(args[0].eval_inner(x, values), args[1].eval_inner(x, values))
                }
                _ => func.eval_1(args[0].eval_inner(x, values)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_stribeck_piecewise_and_trig_expressions() {
        let expr = Expr::parse(
            "if(abs(x) < 0.0001, 0.0, if(x > 0.0, ic_pos + stribeck_a * exp(-x / max(stribeck_w, 0.05)) + viscous * x, ic_neg - stribeck_a * exp(x / max(stribeck_w, 0.05)) + viscous * x))",
        )
        .expect("parse stribeck expr");

        let mut vars = BTreeMap::new();
        vars.insert("ic_pos".into(), 0.20);
        vars.insert("ic_neg".into(), -0.18);
        vars.insert("viscous".into(), 0.03);
        vars.insert("stribeck_a".into(), 0.05);
        vars.insert("stribeck_w".into(), 0.40);

        let names: Vec<String> = vars.keys().cloned().collect();
        let vals: Vec<f64> = vars.values().copied().collect();
        let compiled = expr.compile_bindings(&names);

        assert_eq!(expr.eval(0.0, &vars), 0.0);
        assert_eq!(compiled.eval_slice(0.0, &vals), 0.0);
        let pos_y = expr.eval(5.0, &vars);
        let expected_pos = 0.20 + 0.05 * (-5.0f64 / 0.40).exp() + 0.03 * 5.0;
        assert!((pos_y - expected_pos).abs() < 1e-12);
        assert!((compiled.eval_slice(5.0, &vals) - expected_pos).abs() < 1e-12);

        let neg_y = expr.eval(-5.0, &vars);
        let expected_neg = -0.18 - 0.05 * (-5.0f64 / 0.40).exp() - 0.03 * 5.0;
        assert!((neg_y - expected_neg).abs() < 1e-12);
        assert!((compiled.eval_slice(-5.0, &vals) - expected_neg).abs() < 1e-12);

        let harm = Expr::parse("1.85 * sin(x) + 0.42 * cos(2 * x)^2").unwrap();
        let h0 = harm.eval(0.0, &vars);
        assert!((h0 - 0.42).abs() < 1e-12);
    }

    #[test]
    fn rejects_unknown_functions_wrong_arity_multi_dot_numbers_and_hides_enum_debug() {
        assert!(Expr::parse("unknown_fn(x)").is_err());
        assert!(Expr::parse("sin(x, 2)").is_err());
        assert!(Expr::parse("clamp(x, 0)").is_err());
        assert!(Expr::parse("1.2.3 + x").is_err());
        assert!(Expr::parse("1.2e3.4").is_err());
        let trailing_err = Expr::parse("x + 1 )").unwrap_err();
        assert!(!trailing_err.contains("RParen") && !trailing_err.contains("Some("));
        let eof_err = Expr::parse("x +").unwrap_err();
        assert!(!eof_err.contains("None"));
    }
}
