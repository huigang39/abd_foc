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
        name: String,
        args: Vec<Expr>,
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
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let raw = &src[start..i];
            let val = raw
                .parse::<f64>()
                .map_err(|_| format!("无效数字字面量: {raw}"))?;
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
                return Err(format!(
                    "表达式包含不支持的字符 '{}'",
                    src[i..].chars().next().unwrap_or('?')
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
            return Err("表达式嵌套层数超过上限".into());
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
            return Err("表达式嵌套层数超过上限".into());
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
                        return Err(format!("函数调用 {name}(...) 缺少右括号 ')'"));
                    }
                    Ok(Expr::Call { name, args })
                } else {
                    Ok(Expr::Var(name))
                }
            }
            Some(Token::LParen) => {
                let inner = self.parse_or()?;
                if self.next() != Some(Token::RParen) {
                    return Err("括号表达式缺少右括号 ')'".into());
                }
                Ok(inner)
            }
            other => Err(format!("表达式语法错误, 意外标记: {other:?}")),
        }
    }
}

impl Expr {
    pub fn parse(src: &str) -> Result<Self, String> {
        let tokens = tokenize(src)?;
        if tokens.is_empty() {
            return Err("表达式不能为空".into());
        }
        let mut parser = Parser {
            tokens,
            pos: 0,
            depth: 0,
        };
        let ast = parser.parse_or()?;
        if parser.pos < parser.tokens.len() {
            return Err(format!(
                "表达式末尾存在多余标记: {:?}",
                parser.tokens[parser.pos]
            ));
        }
        Ok(ast)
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
                    match name.as_str() {
                        "pi" | "PI" => std::f64::consts::PI,
                        "tau" | "TAU" => std::f64::consts::TAU,
                        "e" | "E" => std::f64::consts::E,
                        _ => 0.0,
                    }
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
                _ => {
                    let l = lhs.eval_inner(x, vars);
                    let r = rhs.eval_inner(x, vars);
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
                        BinOp::And | BinOp::Or => unreachable!(),
                    }
                }
            },
            Self::Call { name, args } => match name.as_str() {
                "if" if args.len() == 3 => {
                    if args[0].eval_inner(x, vars).abs() >= 1e-12 {
                        args[1].eval_inner(x, vars)
                    } else {
                        args[2].eval_inner(x, vars)
                    }
                }
                "sin" if args.len() == 1 => args[0].eval_inner(x, vars).sin(),
                "cos" if args.len() == 1 => args[0].eval_inner(x, vars).cos(),
                "tan" if args.len() == 1 => args[0].eval_inner(x, vars).tan(),
                "asin" if args.len() == 1 => args[0].eval_inner(x, vars).clamp(-1.0, 1.0).asin(),
                "acos" if args.len() == 1 => args[0].eval_inner(x, vars).clamp(-1.0, 1.0).acos(),
                "atan" if args.len() == 1 => args[0].eval_inner(x, vars).atan(),
                "atan2" if args.len() == 2 => args[0]
                    .eval_inner(x, vars)
                    .atan2(args[1].eval_inner(x, vars)),
                "exp" if args.len() == 1 => args[0].eval_inner(x, vars).exp(),
                "ln" if args.len() == 1 => {
                    let v = args[0].eval_inner(x, vars);
                    if v > 0.0 { v.ln() } else { 0.0 }
                }
                "log10" if args.len() == 1 => {
                    let v = args[0].eval_inner(x, vars);
                    if v > 0.0 { v.log10() } else { 0.0 }
                }
                "sqrt" if args.len() == 1 => args[0].eval_inner(x, vars).max(0.0).sqrt(),
                "abs" if args.len() == 1 => args[0].eval_inner(x, vars).abs(),
                "sign" if args.len() == 1 => {
                    let v = args[0].eval_inner(x, vars);
                    if v > 0.0 {
                        1.0
                    } else if v < 0.0 {
                        -1.0
                    } else {
                        0.0
                    }
                }
                "floor" if args.len() == 1 => args[0].eval_inner(x, vars).floor(),
                "ceil" if args.len() == 1 => args[0].eval_inner(x, vars).ceil(),
                "round" if args.len() == 1 => args[0].eval_inner(x, vars).round(),
                "min" if args.len() == 2 => {
                    args[0].eval_inner(x, vars).min(args[1].eval_inner(x, vars))
                }
                "max" if args.len() == 2 => {
                    args[0].eval_inner(x, vars).max(args[1].eval_inner(x, vars))
                }
                "pow" if args.len() == 2 => args[0]
                    .eval_inner(x, vars)
                    .powf(args[1].eval_inner(x, vars)),
                "clamp" if args.len() == 3 => {
                    let v = args[0].eval_inner(x, vars);
                    let lo = args[1].eval_inner(x, vars);
                    let hi = args[2].eval_inner(x, vars);
                    if !v.is_finite() || !lo.is_finite() || !hi.is_finite() {
                        f64::NAN
                    } else {
                        v.clamp(lo.min(hi), lo.max(hi))
                    }
                }
                _ => 0.0,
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

        assert_eq!(expr.eval(0.0, &vars), 0.0);
        let pos_y = expr.eval(5.0, &vars);
        let expected_pos = 0.20 + 0.05 * (-5.0f64 / 0.40).exp() + 0.03 * 5.0;
        assert!((pos_y - expected_pos).abs() < 1e-12);

        let neg_y = expr.eval(-5.0, &vars);
        let expected_neg = -0.18 - 0.05 * (-5.0f64 / 0.40).exp() - 0.03 * 5.0;
        assert!((neg_y - expected_neg).abs() < 1e-12);

        let harm = Expr::parse("1.85 * sin(x) + 0.42 * cos(2 * x)^2").unwrap();
        let h0 = harm.eval(0.0, &vars);
        assert!((h0 - 0.42).abs() < 1e-12);
    }
}
