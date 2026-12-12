#![allow(dead_code)]
pub mod analysis;
pub mod cli;
pub mod daemon;
pub mod expr;
pub mod gui_bridge;
pub mod hub;
pub mod render;
pub mod tui;

pub use analysis as fft;
pub use analysis::*;
pub use cli::format as cli_format;
pub use render::{LinePattern, plot, svg};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Zh,
}

static CURRENT_LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    let code = match lang {
        Lang::En => 0,
        Lang::Zh => 1,
    };
    CURRENT_LANG.store(code, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    if CURRENT_LANG.load(Ordering::Relaxed) == 1 {
        Lang::Zh
    } else {
        Lang::En
    }
}

pub fn is_zh() -> bool {
    lang() == Lang::Zh
}

pub fn parse_lang(raw: &str) -> Lang {
    match raw.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh_cn" | "cn" | "chinese" => Lang::Zh,
        _ => Lang::En,
    }
}

pub fn tr<'a>(en: &'a str, zh: &'a str) -> &'a str {
    if is_zh() { zh } else { en }
}

pub fn ascii_punctuation(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            let trimmed = line.trim_end_matches([' ', '\t']);
            let mut chars = trimmed.chars().peekable();
            let mut out = String::with_capacity(trimmed.len() + 8);
            while let Some(ch) = chars.next() {
                match ch {
                    '\u{ff0c}' | '\u{3001}' => {
                        out.push(',');
                        if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                            out.push(' ');
                        }
                    }
                    '\u{ff1a}' => {
                        out.push(':');
                        if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                            out.push(' ');
                        }
                    }
                    '\u{ff1b}' => {
                        out.push(';');
                        if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                            out.push(' ');
                        }
                    }
                    '\u{3002}' => {
                        while chars.peek() == Some(&'\u{3002}') {
                            chars.next();
                        }
                        if chars.peek().is_some() {
                            out.push('.');
                            if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                                out.push(' ');
                            }
                        }
                    }
                    '\u{ff01}' => out.push('!'),
                    '\u{ff1f}' => out.push('?'),
                    '\u{ff08}' => out.push('('),
                    '\u{ff09}' => out.push(')'),
                    '\u{3010}' => out.push('['),
                    '\u{3011}' => out.push(']'),
                    '\u{300a}' => out.push('<'),
                    '\u{300b}' => out.push('>'),
                    '\u{201c}' | '\u{201d}' | '\u{300c}' | '\u{300d}' | '\u{300e}' | '\u{300f}' => {
                        out.push('"');
                    }
                    '\u{2018}' | '\u{2019}' => out.push('\''),
                    '\u{ff5e}' => out.push('~'),
                    '\u{ff0f}' => out.push('/'),
                    '\u{ff0b}' => out.push('+'),
                    '\u{2026}' => {
                        while chars.peek() == Some(&'\u{2026}') {
                            chars.next();
                        }
                        out.push_str("...");
                    }
                    _ => out.push(ch),
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}
