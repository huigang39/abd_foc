use super::pal;
use nsh_core::prelude::AdaptiveColor;
use serde::Deserialize;
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Style {
    pub layout: Layout,
    colors: BTreeMap<String, AdaptiveColor>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResponsiveMetrics {
    pub scale: f32,
    pub sidebar_width: f32,
    pub toc_width: f32,
    pub page_padding: f32,
    pub gap: f32,
    pub nav_row_height: f32,
    pub nav_font_size: f32,
    pub show_toc: bool,
}

impl Layout {
    pub fn responsive(&self, viewport_w: f32) -> ResponsiveMetrics {
        let vw = if viewport_w > 0.0 { viewport_w } else { 1320.0 };
        let scale = (vw / 1680.0).clamp(0.74, 1.12);
        let t = (scale - 0.74) / (1.12 - 0.74);
        let base_sidebar = self.sidebar_width.map(f32::from).unwrap_or(296.0);
        let sidebar_width = (base_sidebar * scale).clamp(216.0, 328.0).round();
        let toc_width = (f32::from(self.toc_width) * scale)
            .clamp(164.0, 240.0)
            .round();
        let page_padding = (f32::from(self.page_padding) * scale)
            .clamp(8.0, 12.0)
            .round();
        let gap = (f32::from(self.gap) * scale).clamp(8.0, 12.0).round();
        let nav_row_height = (31.0 + t * 6.0).round();
        let nav_font_size = ((12.0 + t * 1.5) * 2.0).round() * 0.5;
        let show_toc = vw >= 1040.0;
        ResponsiveMetrics {
            scale,
            sidebar_width,
            toc_width,
            page_padding,
            gap,
            nav_row_height,
            nav_font_size,
            show_toc,
        }
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            sidebar_width: None,
            toc_width: 212,
            column_min_width: 540,
            column_max_width: None,
            gap: 10,
            page_padding: 10,
            row_padding: 4,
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
        return Err(format!("无效颜色 {s}, 请使用 #RRGGBB"));
    }
    u32::from_str_radix(&s[1..], 16).map_err(|e| e.to_string())
}

impl Style {
    pub fn bundled() -> Self {
        serde_json::from_str::<Value>(include_str!("../../../../workbench/ui.json"))
            .ok()
            .and_then(|value| Self::parse(value).ok())
            .unwrap_or_default()
    }

    pub fn load_initial(workbench_path: Option<&Path>) -> Self {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(dir) = workbench_path.and_then(Path::parent) {
            candidates.push(dir.join("ui.json"));
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("master/workbench/ui.json"));
            candidates.push(cwd.join("catalog/ui.json"));
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            candidates.push(dir.join("catalog/ui.json"));
            if let Some(parent) = dir.parent() {
                candidates.push(parent.join("Resources/catalog/ui.json"));
            }
            for ancestor in dir.ancestors().take(7) {
                candidates.push(ancestor.join("master/workbench/ui.json"));
            }
        }
        for path in candidates {
            if !path.is_file() {
                continue;
            }
            if let Ok(bytes) = fs::read(&path)
                && let Ok(value) = serde_json::from_slice::<Value>(&bytes)
                && let Ok(style) = Self::parse(value)
            {
                return style;
            }
        }
        Self::bundled()
    }

    pub fn parse(value: Value) -> Result<Self, String> {
        let Document {
            schema,
            colors,
            layout: l,
        } = serde_json::from_value(value).map_err(|e| e.to_string())?;
        if schema != 1
            || !matches!(l.toc_width, 128..=320)
            || l.sidebar_width.is_some_and(|w| !(156..=360).contains(&w))
            || !matches!(l.column_min_width, 480..=1080)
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
        let doc: Value = crate::ui::workbench::load_repo_workbench();
        let mut file: Value =
            serde_json::from_str(include_str!("../../../../workbench/ui.json")).unwrap();
        let default_style = Style::parse(file.clone()).unwrap();
        default_style.validate_pages(&doc).unwrap();
        let pages = doc["workspaces"][0]["pages"].as_array().unwrap();
        for single in [
            "overview",
            "app-communication",
            "app-fault",
            "app-scheduler",
        ] {
            let blocks = pages.iter().find(|p| p["id"] == single).unwrap()["blocks"]
                .as_array()
                .unwrap();
            let (_, split, _) = default_style.page(single, blocks);
            assert_eq!(split, 0, "{single} should render as single column");
        }
        for two_col in ["actuator", "board", "build"] {
            let blocks = pages.iter().find(|p| p["id"] == two_col).unwrap()["blocks"]
                .as_array()
                .unwrap();
            let (_, split, wide) = default_style.page(two_col, blocks);
            assert!(split > 0 && wide, "{two_col} should render as two columns");
        }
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
        assert!(Style::parse(json!({"schema":1,"action":"invoke"})).is_err());

        let layout = Layout::default();
        let narrow = layout.responsive(960.0);
        let medium = layout.responsive(1440.0);
        let wide = layout.responsive(1920.0);
        assert!(!narrow.show_toc);
        assert!(medium.show_toc);
        assert!(wide.show_toc);
        assert!(narrow.sidebar_width < medium.sidebar_width);
        assert!(medium.sidebar_width < wide.sidebar_width);
        assert!(narrow.toc_width < medium.toc_width);
        assert!(medium.toc_width < wide.toc_width);
        assert!(narrow.nav_row_height < wide.nav_row_height);

        let bundled = Style::bundled();
        assert_eq!(bundled, default_style);
        assert_eq!(bundled.layout.column_max_width, Some(1680));

        let temp = tempfile::tempdir().unwrap();
        let wb_file = temp.path().join("workbench.rtstudio.json");
        fs::write(&wb_file, "{}").unwrap();
        fs::write(
            temp.path().join("ui.json"),
            r#"{"schema":1,"layout":{"columnMaxWidth":1440,"gap":14}}"#,
        )
        .unwrap();
        let loaded = Style::load_initial(Some(&wb_file));
        assert_eq!(loaded.layout.column_max_width, Some(1440));
        assert_eq!(loaded.layout.gap, 14);
    }
}
