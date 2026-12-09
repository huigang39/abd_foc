#![allow(dead_code)]
pub mod cli;
pub mod cli_format;
pub mod fft;
pub use fft::*;
pub mod live;
pub mod plot;
pub mod svg;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinePattern {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl LinePattern {
    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "实线",
            Self::Dashed => "虚线",
            Self::Dotted => "点线",
        }
    }
}
