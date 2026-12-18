//! Data-only presentation overrides. The active document never contains actions or RPCs.
use super::pal;
use nsh_core::prelude::AdaptiveColor;
use serde::Deserialize;
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Style {
    pub layout: Layout,
    colors: BTreeMap<String, AdaptiveColor>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u32,
    #[serde(default)]
    colors: BTreeMap<String, [String; 2]>,
    #[serde(default)]
    layout: Layout,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Layout {
    pub sidebar_width: Option<u16>,
    pub toc_width: u16,
    pub column_min_width: u16,
    pub column_max_width: Option<u16>,
    pub gap: u16,
    pub page_padding: u16,
    pub row_padding: u16,
    pub pages: BTreeMap<String, Page>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            sidebar_width: None,
            toc_width: 164,
            column_min_width: 710,
            column_max_width: None,
            gap: 12,
            page_padding: 16,
            row_padding: 5,
            pages: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Page {
    pub columns: Option<u8>,
    pub second_column: Option<String>,
    pub order: Vec<String>,
}

fn parse_rgb(s: &str) -> Result<u32, String> {
    if s.len() != 7 || !s.starts_with('#') || !s[1..].bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("无效颜色 {s}，请使用 #RRGGBB"));
    }
    u32::from_str_radix(&s[1..], 16).map_err(|e| e.to_string())
}

impl Style {
    pub fn parse(value: Value) -> Result<Self, String> {
        let Document {
            schema,
            colors,
            layout: l,
        } = serde_json::from_value(value).map_err(|e| e.to_string())?;
        if schema != 1
            || !matches!(l.toc_width, 128..=240)
            || l.sidebar_width.is_some_and(|w| !(156..=260).contains(&w))
            || !matches!(l.column_min_width, 660..=1080)
            || l.column_max_width
                .is_some_and(|w| w < l.column_min_width || w > 1800)
            || !matches!(l.gap, 4..=32)
            || !matches!(l.page_padding, 4..=36)
            || !matches!(l.row_padding, 2..=12)
        {
            return Err("界面版本或布局尺寸超出范围".into());
        }
        for (id, p) in &l.pages {
            if id.trim().is_empty()
                || p.columns.is_some_and(|v| v != 1 && v != 2)
                || p.order.iter().collect::<BTreeSet<_>>().len() != p.order.len()
                || p.order.iter().any(|v| v.trim().is_empty())
            {
                return Err(format!("页面 {id} 的列数或顺序有误"));
            }
        }
        let mut result = Self {
            layout: l,
            ..Self::default()
        };
        for (name, [light, dark]) in colors {
            if !pal::EDITABLE.contains(&name.as_str()) {
                return Err(format!("不支持的界面颜色 {name}"));
            }
            result.colors.insert(
                name,
                AdaptiveColor::rgb(parse_rgb(&light)?, parse_rgb(&dark)?),
            );
        }
        Ok(result)
    }

    pub fn validate_pages(&self, doc: &Value) -> Result<(), String> {
        for (id, layout) in &self.layout.pages {
            let page = doc["workspaces"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|w| w["pages"].as_array().into_iter().flatten())
                .find(|p| p["id"] == *id)
                .ok_or_else(|| format!("找不到配置页 {id}"))?;
            for name in layout.order.iter().chain(layout.second_column.iter()) {
                if !page["blocks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|b| block_id(b) == name)
                {
                    return Err(format!("{id} 中没有分组 {name}"));
                }
            }
        }
        Ok(())
    }

    pub fn page<'a>(&self, id: &str, source: &'a [Value]) -> (Vec<&'a Value>, usize, bool) {
        let mut blocks: Vec<_> = source.iter().collect();
        let options = self.layout.pages.get(id);
        if let Some(p) = options.filter(|p| !p.order.is_empty()) {
            blocks.sort_by_key(|b| {
                p.order
                    .iter()
                    .position(|s| s == block_id(b))
                    .unwrap_or(usize::MAX)
            });
        }
        if options.and_then(|p| p.columns) == Some(1) {
            return (blocks, 0, false);
        }
        let second = options.and_then(|p| p.second_column.as_deref());
        let split = blocks
            .iter()
            .position(|b| second.map_or(b["startColumn"] == true, |s| s == block_id(b)))
            .unwrap_or_else(|| {
                if options.and_then(|p| p.columns) == Some(2) {
                    blocks.len().div_ceil(2)
                } else {
                    0
                }
            });
        let wide = split > 0
            || blocks
                .iter()
                .any(|b| matches!(b["kind"].as_str(), Some("catalog_module" | "dynamic_cards")));
        (blocks, split, wide)
    }
}
fn block_id(b: &Value) -> &str {
    b["title"]
        .as_str()
        .or_else(|| b["kind"].as_str())
        .unwrap_or_default()
}

// The native UI thread owns the shell. Keep colors accessible to callbacks
// outside the component owner, including hover and custom drawing callbacks.
thread_local! {static ACTIVE: RefCell<Rc<Style>>=RefCell::new(Rc::new(Style::default()));}
pub(crate) fn install(style: Rc<Style>) {
    ACTIVE.with(|s| *s.borrow_mut() = style);
}
pub fn current() -> Rc<Style> {
    ACTIVE.with(|s| s.borrow().clone())
}
pub(super) fn color(key: &str, default: AdaptiveColor) -> AdaptiveColor {
    ACTIVE.with(|s| s.borrow().colors.get(key).copied().unwrap_or(default))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn theme_updates_are_reversible_and_page_order_is_stable() {
        let base = current();
        let doc: Value = serde_json::from_str(include_str!(
            "../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let mut file: Value =
            serde_json::from_str(include_str!("../../../../catalog/ui.json")).unwrap();
        Style::parse(file.clone())
            .unwrap()
            .validate_pages(&doc)
            .unwrap();
        file["colors"]["PRIMARY"] = json!(["#102030", "#aabbcc"]);
        file["layout"]["pages"]["actuator"] =
            json!({"order":["电机参数","执行器选型"],"secondColumn":"减速器参数"});
        let next = Rc::new(Style::parse(file.clone()).unwrap());
        next.validate_pages(&doc).unwrap();
        let blocks = doc["workspaces"][0]["pages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "actuator")
            .unwrap()["blocks"]
            .as_array()
            .unwrap();
        let (order, split, wide) = next.page("actuator", blocks);
        assert!(wide);
        assert_eq!(order[0]["title"], "电机参数");
        assert_eq!(order[split]["title"], "减速器参数");
        assert_eq!(order.len(), blocks.len());
        install(next);
        assert_eq!(pal::primary(), AdaptiveColor::rgb(0x102030, 0xaabbcc));
        install(base);
        assert_eq!(pal::primary(), pal::PRIMARY);
        file["colors"]["PRIMARY"] = json!(["invalid", "#000000"]);
        assert!(Style::parse(file).is_err());
        assert!(Style::parse(json!({"schema":1,"layout":{"rowPadding":0}})).is_err());
        assert!(Style::parse(json!({"schema":1,"action":"rpc"})).is_err());
    }
}
