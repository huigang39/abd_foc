use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CurveStyle {
    pub color: Option<[u8; 3]>,
    pub width: f32,
    pub pattern: LinePattern,
    pub show_points: bool,
    pub point_size: f32,
}

impl Default for CurveStyle {
    fn default() -> Self {
        Self {
            color: None,
            width: 1.5,
            pattern: LinePattern::Solid,
            show_points: false,
            point_size: 5.0,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Styles(BTreeMap<String, CurveStyle>);

impl Styles {
    pub fn get(&self, signal: &super::Signal) -> CurveStyle {
        self.0.get(&signal.style_key()).copied().unwrap_or_default()
    }

    pub fn set(&mut self, signal: &super::Signal, style: CurveStyle) {
        let key = signal.style_key();
        if style == CurveStyle::default() {
            self.0.remove(&key);
        } else {
            self.0.insert(key, style);
        }
    }

    pub fn sanitize(&mut self) {
        self.0.retain(|key, style| {
            key.len() <= 512
                && style.width.is_finite()
                && (0.5..=4.0).contains(&style.width)
                && style.point_size.is_finite()
                && (3.0..=10.0).contains(&style.point_size)
        });
        while self.0.len() > 512 {
            self.0.pop_last();
        }
    }
}
