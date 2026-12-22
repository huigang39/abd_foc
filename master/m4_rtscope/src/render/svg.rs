use super::{
    LinePattern,
    plot::{
        PlotColor, PlotCurve, PlotFont, PlotPanelSpec, PlotRect, PlotSurface, PlotTheme,
        paint_panel,
    },
};
use std::fmt::Write;
use std::sync::OnceLock;

pub struct FigureSeries {
    pub label: String,
    pub summary_badge: Option<String>,
    pub points: Vec<[f64; 2]>,
    pub color: PlotColor,
    pub width: f32,
    pub pattern: LinePattern,
    pub point_size: Option<f32>,
    pub spectrum: bool,
}

pub struct FigurePanel {
    pub title: String,
    pub x_unit: String,
    pub y_unit: String,
    pub x_range: (f64, f64),
    pub y_range: (f64, f64),
    pub cursor: Option<f64>,
    pub grid: bool,
    pub series: Vec<FigureSeries>,
}

pub struct FigureSpec {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub width: u32,
    pub panel_height: u32,
    pub theme: PlotTheme,
    pub panels: Vec<FigurePanel>,
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn svg_color(color: PlotColor) -> String {
    if color.a == 255 {
        format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
    } else {
        format!(
            "rgba({},{},{},{:.3})",
            color.r,
            color.g,
            color.b,
            f32::from(color.a) / 255.0
        )
    }
}

fn estimate_text_width(font: PlotFont, text: &str) -> f32 {
    let units: f32 = text
        .chars()
        .map(|ch| if ch.is_ascii() { 0.6 } else { 1.05 })
        .sum();
    units * font.size
}

struct SvgPanelSurface<'a> {
    buffer: &'a mut String,
    offset_x: f32,
    offset_y: f32,
    width: f32,
    height: f32,
    theme: PlotTheme,
}

impl PlotSurface for SvgPanelSurface<'_> {
    fn size(&self) -> (f32, f32) {
        (self.width, self.height)
    }

    fn theme(&self) -> PlotTheme {
        self.theme
    }

    fn measure_text(&self, font: PlotFont, text: &str) -> f32 {
        estimate_text_width(font, text)
    }

    fn fill_rect(&mut self, rect: PlotRect, radius: f32, color: PlotColor) {
        let x = self.offset_x + rect.min_x;
        let y = self.offset_y + rect.min_y;
        let w = rect.width();
        let h = rect.height();
        let fill = svg_color(color);
        if radius > 0.0 {
            let _ = writeln!(
                self.buffer,
                "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" rx=\"{radius:.2}\" ry=\"{radius:.2}\" fill=\"{fill}\"/>"
            );
        } else {
            let _ = writeln!(
                self.buffer,
                "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" fill=\"{fill}\"/>"
            );
        }
    }

    fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: PlotColor) {
        let x1 = self.offset_x + from.0;
        let y1 = self.offset_y + from.1;
        let x2 = self.offset_x + to.0;
        let y2 = self.offset_y + to.1;
        let stroke = svg_color(color);
        let _ = writeln!(
            self.buffer,
            "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"{stroke}\" stroke-width=\"{width:.2}\" stroke-linecap=\"round\"/>"
        );
    }

    fn dashed_line(
        &mut self,
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        dash: (f32, f32),
        color: PlotColor,
    ) {
        let x1 = self.offset_x + from.0;
        let y1 = self.offset_y + from.1;
        let x2 = self.offset_x + to.0;
        let y2 = self.offset_y + to.1;
        let stroke = svg_color(color);
        let _ = writeln!(
            self.buffer,
            "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"{stroke}\" stroke-width=\"{width:.2}\" stroke-dasharray=\"{:.1},{:.1}\"/>",
            dash.0, dash.1
        );
    }

    fn text(&mut self, font: PlotFont, position: (f32, f32), text: &str, color: PlotColor) {
        if text.is_empty() {
            return;
        }
        let x = self.offset_x + position.0;
        let y = self.offset_y + position.1 + font.size * 0.88;
        let fill = svg_color(color);
        let weight = if font.bold { "700" } else { "400" };
        let escaped = xml_escape(text);
        let _ = writeln!(
            self.buffer,
            "<text x=\"{x:.2}\" y=\"{y:.2}\" fill=\"{fill}\" font-family=\"Maple Mono CN, monospace\" font-size=\"{:.1}\" font-weight=\"{weight}\">{escaped}</text>",
            font.size
        );
    }
}

pub fn render_svg(figure: &FigureSpec) -> String {
    let margin = 16.0f32;
    let gap = 14.0f32;
    let header_height = match (&figure.title, &figure.subtitle) {
        (Some(_), Some(_)) => 54.0,
        (Some(_), None) | (None, Some(_)) => 34.0,
        (None, None) => 0.0,
    };
    let panel_count = figure.panels.len().max(1);
    let panel_w = (figure.width as f32 - margin * 2.0).max(240.0);
    let panel_h = figure.panel_height.max(160) as f32;
    let total_height = (margin * 2.0
        + header_height
        + panel_count as f32 * panel_h
        + (panel_count.saturating_sub(1)) as f32 * gap)
        .round() as u32;
    let total_width = figure.width.max(320);

    let mut svg = String::with_capacity(65_536);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{total_width}\" height=\"{total_height}\" viewBox=\"0 0 {total_width} {total_height}\">"
    );
    let _ = writeln!(
        svg,
        "<rect x=\"0\" y=\"0\" width=\"{total_width}\" height=\"{total_height}\" fill=\"{}\"/>",
        svg_color(figure.theme.background)
    );

    let mut cursor_y = margin;
    if let Some(title) = &figure.title {
        let _ = writeln!(
            svg,
            "<text x=\"{margin:.1}\" y=\"{:.1}\" fill=\"{}\" font-family=\"Maple Mono CN, sans-serif\" font-size=\"17\" font-weight=\"700\">{}</text>",
            cursor_y + 18.0,
            svg_color(figure.theme.foreground),
            xml_escape(title)
        );
        cursor_y += 24.0;
    }
    if let Some(subtitle) = &figure.subtitle {
        let _ = writeln!(
            svg,
            "<text x=\"{margin:.1}\" y=\"{:.1}\" fill=\"{}\" font-family=\"Maple Mono CN, monospace\" font-size=\"12\" font-weight=\"400\">{}</text>",
            cursor_y + 14.0,
            svg_color(figure.theme.muted_foreground),
            xml_escape(subtitle)
        );
        cursor_y += 22.0;
    }
    if header_height > 0.0 {
        cursor_y = margin + header_height;
    }

    for panel in &figure.panels {
        let curves: Vec<PlotCurve<'_>> = panel
            .series
            .iter()
            .map(|item| PlotCurve {
                label: &item.label,
                points: &item.points,
                overview: &[],
                color: item.color,
                width: item.width,
                pattern: item.pattern,
                point_size: item.point_size,
                spectrum: item.spectrum,
            })
            .collect();

        let legend_rows = ((panel.series.len().max(1) - 1) / 3) + 1;
        let top_padding = 32.0 + (legend_rows.saturating_sub(1) as f32) * 18.0;
        let x_ticks = ((panel_w - 82.0) / 110.0).floor().clamp(4.0, 10.0) as usize;

        let spec = PlotPanelSpec {
            x_range: panel.x_range,
            y_range: panel.y_range,
            curves: &curves,
            unit: &panel.x_unit,
            y_unit: &panel.y_unit,
            cursor: panel.cursor,
            grid: panel.grid,
            minimap: false,
            top_padding,
            x_ticks,
            x_label_formatter: None,
        };

        let mut surface = SvgPanelSurface {
            buffer: &mut svg,
            offset_x: margin,
            offset_y: cursor_y,
            width: panel_w,
            height: panel_h,
            theme: figure.theme,
        };
        paint_panel(&mut surface, &spec);

        let border_color = svg_color(figure.theme.border);
        let _ = writeln!(
            svg,
            "<rect x=\"{margin:.2}\" y=\"{cursor_y:.2}\" width=\"{panel_w:.2}\" height=\"{panel_h:.2}\" rx=\"6\" ry=\"6\" fill=\"none\" stroke=\"{border_color}\" stroke-width=\"1\"/>"
        );

        let mut legend_x = margin + 70.0;
        let mut legend_y = cursor_y + 10.0;
        if !panel.title.is_empty() {
            let title_font = PlotFont::ui_bold(12.0);
            let title_w = estimate_text_width(title_font, &panel.title);
            let _ = writeln!(
                svg,
                "<text x=\"{legend_x:.2}\" y=\"{:.2}\" fill=\"{}\" font-family=\"Maple Mono CN, sans-serif\" font-size=\"12\" font-weight=\"700\">{}</text>",
                legend_y + 10.0,
                svg_color(figure.theme.foreground),
                xml_escape(&panel.title)
            );
            legend_x += title_w + 18.0;
        }

        let max_x = margin + panel_w - 48.0;
        for series in &panel.series {
            let text_content = match &series.summary_badge {
                Some(badge) => format!("{} ({badge})", series.label),
                None => series.label.clone(),
            };
            let item_w = 22.0 + estimate_text_width(PlotFont::mono(10.5), &text_content) + 16.0;
            if legend_x + item_w > max_x && legend_x > margin + 80.0 {
                legend_x = margin + 70.0;
                legend_y += 16.0;
            }
            let swatch_y = legend_y + 6.0;
            let color_str = svg_color(series.color);
            let dash_attr = match series.pattern {
                LinePattern::Solid => "",
                LinePattern::Dashed => " stroke-dasharray=\"5,3\"",
                LinePattern::Dotted => " stroke-dasharray=\"1.5,2.5\"",
            };
            let _ = writeln!(
                svg,
                "<line x1=\"{legend_x:.2}\" y1=\"{swatch_y:.2}\" x2=\"{:.2}\" y2=\"{swatch_y:.2}\" stroke=\"{color_str}\" stroke-width=\"2.4\"{dash_attr}/>",
                legend_x + 16.0
            );
            let _ = writeln!(
                svg,
                "<text x=\"{:.2}\" y=\"{:.2}\" fill=\"{}\" font-family=\"Maple Mono CN, monospace\" font-size=\"10.5\">{}</text>",
                legend_x + 21.0,
                legend_y + 10.0,
                svg_color(figure.theme.foreground),
                xml_escape(&text_content)
            );
            legend_x += item_w;
        }

        cursor_y += panel_h + gap;
    }

    svg.push_str("</svg>\n");
    svg
}

fn font_database() -> &'static std::sync::Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<std::sync::Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        for family in [
            "Maple Mono CN",
            "Microsoft YaHei",
            "PingFang SC",
            "Noto Sans CJK SC",
            "Segoe UI",
            "DejaVu Sans",
        ] {
            if db
                .faces()
                .any(|f| f.families.iter().any(|(name, _)| name == family))
            {
                db.set_sans_serif_family(family);
                db.set_serif_family(family);
                break;
            }
        }
        for family in [
            "Maple Mono CN",
            "Consolas",
            "Cascadia Mono",
            "Menlo",
            "DejaVu Sans Mono",
            "Microsoft YaHei",
        ] {
            if db
                .faces()
                .any(|f| f.families.iter().any(|(name, _)| name == family))
            {
                db.set_monospace_family(family);
                break;
            }
        }
        std::sync::Arc::new(db)
    })
}

pub fn render_png(svg: &str, scale: f32) -> Result<Vec<u8>, String> {
    let scale = scale.clamp(0.5, 4.0);
    let options = resvg::usvg::Options {
        font_family: "sans-serif".into(),
        font_size: 12.0,
        fontdb: std::sync::Arc::clone(font_database()),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_str(svg, &options)
        .map_err(|error| format!("SVG 解析失败: {error}"))?;
    let size = tree.size();
    let pixel_w = ((size.width() * scale).round() as u32).max(1);
    let pixel_h = ((size.height() * scale).round() as u32).max(1);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pixel_w, pixel_h)
        .ok_or_else(|| "无法分配 PNG 画布内存".to_owned())?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap
        .encode_png()
        .map_err(|error| format!("PNG 编码失败: {error}"))
}
