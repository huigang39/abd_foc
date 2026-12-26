pub mod plot;
pub mod svg;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinePattern {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl LinePattern {
    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => crate::tr("Solid", "实线"),
            Self::Dashed => crate::tr("Dashed", "虚线"),
            Self::Dotted => crate::tr("Dotted", "点线"),
        }
    }
}
