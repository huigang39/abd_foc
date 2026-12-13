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
pub use crate::terminal::{Lang, is_zh, lang, parse_lang, set_lang, tr};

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

#[path = "../../rtcode/src/terminal/mod.rs"]
pub mod terminal;
#[path = "../../rtcode/src/terminal/tui.rs"]
pub mod terminal_ui;
pub mod spectrum_math;
