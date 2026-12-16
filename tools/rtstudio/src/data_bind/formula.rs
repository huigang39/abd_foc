//! Numeric expressions after data binding has substituted field values.

pub(super) fn evaluate(expr: &str) -> Option<f64> {
    FormulaParser::new(expr)
        .parse_expr()
        .filter(|v| v.is_finite())
}

struct FormulaParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> FormulaParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut v = self.parse_term()?;
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                break;
            }
            match self.bytes[self.pos] {
                b'+' => {
                    self.pos += 1;
                    v += self.parse_term()?;
                }
                b'-' => {
                    self.pos += 1;
                    v -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut v = self.parse_factor()?;
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                break;
            }
            match self.bytes[self.pos] {
                b'*' => {
                    self.pos += 1;
                    v *= self.parse_factor()?;
                }
                b'/' => {
                    self.pos += 1;
                    let denom = self.parse_factor()?;
                    if denom.abs() < 1e-18 {
                        return Some(0.0);
                    }
                    v /= denom;
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_factor(&mut self) -> Option<f64> {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return None;
        }
        match self.bytes[self.pos] {
            b'+' => {
                self.pos += 1;
                self.parse_factor()
            }
            b'-' => {
                self.pos += 1;
                self.parse_factor().map(|v| -v)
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
                    return Some(std::f64::consts::PI);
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
                        "min" => Some(a.min(b.unwrap_or(a))),
                        "max" => Some(a.max(b.unwrap_or(a))),
                        "abs" => Some(a.abs()),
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
                s.parse::<f64>().ok()
            }
        }
    }
}
