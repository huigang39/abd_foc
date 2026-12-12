use serde_json::Value;
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub struct SeriesReadoutItem {
    pub label: String,
    pub color: String,
    pub value_text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChartHoverReadout {
    pub x_text: String,
    pub items: Vec<SeriesReadoutItem>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartAxisOverlay {
    pub width: f64,
    pub height: f64,
    pub has_points: bool,
    pub has_right_axis: bool,
    pub pad_l: f64,
    pub pad_r: f64,
    pub pad_t: f64,
    pub pad_b: f64,
    pub plot_w: f64,
    pub plot_h: f64,
    pub x_label: String,
    pub y1_label: String,
    pub y2_label: Option<String>,
    pub y1_ticks: Vec<(f64, String)>,
    pub y2_ticks: Vec<(f64, String)>,
    pub x_ticks: Vec<(f64, String)>,
    pub legend: Vec<(String, String, bool)>,
    pub cursor_badges: Vec<(f64, f64, String, String)>,
    pub trigger_badge_y: Option<f64>,
}

fn xml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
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

fn adapt_svg_color<'a>(raw: &'a str, is_dark: bool) -> &'a str {
    if !is_dark {
        return raw;
    }
    if raw.eq_ignore_ascii_case("#FFFFFF") || raw.eq_ignore_ascii_case("#FFF") {
        "#141821"
    } else if raw.eq_ignore_ascii_case("#F8FAFC") || raw.eq_ignore_ascii_case("#FAFAFA") {
        "#0F131A"
    } else if raw.eq_ignore_ascii_case("#F1F5F9") || raw.eq_ignore_ascii_case("#F5F5F5") {
        "#1B212E"
    } else if raw.eq_ignore_ascii_case("#E2E8F0") || raw.eq_ignore_ascii_case("#E5E5E5") {
        "#262626"
    } else if raw.eq_ignore_ascii_case("#CBD5E1") || raw.eq_ignore_ascii_case("#D4D4D4") {
        "#383838"
    } else if raw.eq_ignore_ascii_case("#94A3B8") || raw.eq_ignore_ascii_case("#A3A3A3") {
        "#737373"
    } else if raw.eq_ignore_ascii_case("#64748B") || raw.eq_ignore_ascii_case("#737373") {
        "#A3A3A3"
    } else if raw.eq_ignore_ascii_case("#475569") || raw.eq_ignore_ascii_case("#525252") {
        "#D4D4D4"
    } else if raw.eq_ignore_ascii_case("#334155")
        || raw.eq_ignore_ascii_case("#1E293B")
        || raw.eq_ignore_ascii_case("#0F172A")
        || raw.eq_ignore_ascii_case("#171717")
    {
        "#F5F5F5"
    } else {
        raw
    }
}

pub fn format_eng_num(v: f64, span: f64) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    let abs_v = v.abs();
    if abs_v < 1e-12 {
        return "0".into();
    }
    let ref_scale = span.abs().max(abs_v);
    if ref_scale >= 10_000.0 || ref_scale < 0.001 {
        format!("{v:.2e}")
    } else if span.abs() < 0.02 {
        format!("{v:.4}")
    } else if span.abs() < 0.2 {
        format!("{v:.3}")
    } else if span.abs() < 20.0 {
        format!("{v:.2}")
    } else if span.abs() < 200.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

/// Convert generic `rtui/v1` `vector_canvas` 2D primitives (`rect`, `circle`, `arc`, `line`, `polygon`, `path`, `text`)
/// into crisp inline SVG markup rendered directly on CoreGraphics / Direct2D / Cairo device pixels.
pub fn render_vector_canvas_svg(node: &Value) -> String {
    render_vector_canvas_svg_themed(node, false)
}

pub fn render_vector_canvas_svg_themed(node: &Value, is_dark: bool) -> String {
    let vb = node["viewBox"].as_array();
    let (vx, vy, vw, vh) = match vb {
        Some(a) if a.len() == 4 => (
            a[0].as_f64().unwrap_or(0.0),
            a[1].as_f64().unwrap_or(0.0),
            a[2].as_f64().unwrap_or(720.0).max(10.0),
            a[3].as_f64().unwrap_or(160.0).max(10.0),
        ),
        _ => (0.0, 0.0, 720.0, 160.0),
    };

    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{vw:.0}\" height=\"{vh:.0}\" viewBox=\"{vx:.1} {vy:.1} {vw:.1} {vh:.1}\" preserveAspectRatio=\"xMidYMid meet\">"
    );

    if let Some(prims) = node["primitives"].as_array() {
        for p in prims {
            let kind = p["kind"].as_str().unwrap_or("");
            let fill = adapt_svg_color(p["fill"].as_str().unwrap_or("none"), is_dark);
            let stroke = adapt_svg_color(p["stroke"].as_str().unwrap_or("none"), is_dark);
            let sw = p["strokeWidth"].as_f64().unwrap_or(1.0);
            let opacity = p["opacity"].as_f64().unwrap_or(1.0);

            match kind {
                "rect" => {
                    let x = p["x"].as_f64().unwrap_or(0.0);
                    let y = p["y"].as_f64().unwrap_or(0.0);
                    let w = p["w"].as_f64().unwrap_or(0.0);
                    let h = p["h"].as_f64().unwrap_or(0.0);
                    let r = p["radius"].as_f64().unwrap_or(0.0);
                    let _ = write!(
                        svg,
                        "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" rx=\"{r:.2}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\" opacity=\"{opacity:.2}\"/>"
                    );
                }
                "circle" => {
                    let cx = p["cx"].as_f64().unwrap_or(0.0);
                    let cy = p["cy"].as_f64().unwrap_or(0.0);
                    let r = p["r"].as_f64().unwrap_or(1.0);
                    let _ = write!(
                        svg,
                        "<circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"{r:.2}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\" opacity=\"{opacity:.2}\"/>"
                    );
                }
                "arc" => {
                    let cx = p["cx"].as_f64().unwrap_or(0.0);
                    let cy = p["cy"].as_f64().unwrap_or(0.0);
                    let r = p["r"].as_f64().unwrap_or(10.0).max(0.5);
                    let (a0, a1) = if let (Some(d0), Some(d1)) =
                        (p["startDeg"].as_f64(), p["endDeg"].as_f64())
                    {
                        (d0.to_radians(), d1.to_radians())
                    } else {
                        let s = p["startAngle"].as_f64().unwrap_or(0.0);
                        let e = p["endAngle"]
                            .as_f64()
                            .unwrap_or(std::f64::consts::PI);
                        (s, e)
                    };
                    let span = (a1 - a0).abs();
                    if span >= std::f64::consts::TAU - 1e-4 {
                        let _ = write!(
                            svg,
                            "<circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"{r:.2}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\" opacity=\"{opacity:.2}\"/>"
                        );
                    } else if span > 1e-5 {
                        let x0 = cx + r * a0.cos();
                        let y0 = cy + r * a0.sin();
                        let x1 = cx + r * a1.cos();
                        let y1 = cy + r * a1.sin();
                        let large_arc = i32::from(span > std::f64::consts::PI);
                        let sweep = i32::from(a1 >= a0);
                        let _ = write!(
                            svg,
                            "<path d=\"M{x0:.2},{y0:.2} A{r:.2},{r:.2} 0 {large_arc},{sweep} {x1:.2},{y1:.2}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\" stroke-linecap=\"round\" opacity=\"{opacity:.2}\"/>"
                        );
                    }
                }
                "line" => {
                    let x1 = p["x1"].as_f64().unwrap_or(0.0);
                    let y1 = p["y1"].as_f64().unwrap_or(0.0);
                    let x2 = p["x2"].as_f64().unwrap_or(0.0);
                    let y2 = p["y2"].as_f64().unwrap_or(0.0);
                    let _ = write!(
                        svg,
                        "<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\" stroke-linecap=\"round\" opacity=\"{opacity:.2}\"/>"
                    );
                }
                "polygon" => {
                    if let Some(pts) = p["points"].as_array() {
                        let mut coords = String::new();
                        for pt in pts {
                            if let Some(pair) = pt.as_array()
                                && pair.len() >= 2
                            {
                                let px = pair[0].as_f64().unwrap_or(0.0);
                                let py = pair[1].as_f64().unwrap_or(0.0);
                                let _ = write!(coords, "{px:.2},{py:.2} ");
                            }
                        }
                        let _ = write!(
                            svg,
                            "<polygon points=\"{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\" opacity=\"{opacity:.2}\"/>",
                            coords.trim()
                        );
                    }
                }
                "path" => {
                    if let Some(d) = p["d"].as_str() {
                        let d_esc = xml_escape(d);
                        let _ = write!(
                            svg,
                            "<path d=\"{d_esc}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\" opacity=\"{opacity:.2}\"/>"
                        );
                    }
                }
                "text" => {
                    let x = p["x"].as_f64().unwrap_or(0.0);
                    let y = p["y"].as_f64().unwrap_or(0.0);
                    let col = adapt_svg_color(p["color"].as_str().unwrap_or("#0F172A"), is_dark);
                    let sz = p["size"].as_f64().unwrap_or(12.0);
                    let anchor = match p["align"].as_str().unwrap_or("left") {
                        "center" => "middle",
                        "right" => "end",
                        _ => "start",
                    };
                    let txt = xml_escape(p["text"].as_str().unwrap_or(""));
                    let _ = write!(
                        svg,
                        "<text x=\"{x:.2}\" y=\"{y:.2}\" fill=\"{col}\" font-size=\"{sz:.1}\" font-family=\"-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'Segoe UI', system-ui, sans-serif\" text-anchor=\"{anchor}\">{txt}</text>"
                    );
                }
                _ => {}
            }
        }
    }

    svg.push_str("</svg>");
    svg
}

fn pad_y_domain(lo: f64, hi: f64) -> (f64, f64) {
    if !lo.is_finite() || !hi.is_finite() {
        (-1.0, 1.0)
    } else if (hi - lo).abs() < 1e-9 {
        let pad = hi.abs().max(1.0) * 0.22;
        (lo - pad, hi + pad)
    } else {
        let pad = (hi - lo) * 0.11;
        (lo - pad, hi + pad)
    }
}

/// Computes horizontal plot geometry `(pad_l, plot_w, x_min, x_max)` so pointer clicks map
/// directly to exact oscilloscope timestamps / X coordinates.
pub fn chart_plot_x_bounds(tab: &Value, width: f64) -> (f64, f64, f64, f64) {
    let width = width.max(220.0);
    let series_list = tab["series"].as_array().cloned().unwrap_or_default();
    let has_right_axis = tab.get("y2Label").is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty()))
        || series_list.iter().any(|s| s["yAxis"].as_str() == Some("right"));
    let pad_l = 62.0;
    let pad_r = if has_right_axis { 62.0 } else { 20.0 };
    let plot_w = (width - pad_l - pad_r).max(80.0);

    let mut x_min = tab["xMin"].as_f64().unwrap_or(f64::INFINITY);
    let mut x_max = tab["xMax"].as_f64().unwrap_or(f64::NEG_INFINITY);
    if !x_min.is_finite() || !x_max.is_finite() {
        x_min = f64::INFINITY;
        x_max = f64::NEG_INFINITY;
        for s in &series_list {
            if let Some(pts) = s["points"].as_array() {
                for pt in pts {
                    if let Some(pair) = pt.as_array()
                        && pair.len() >= 2
                        && let Some(x) = pair[0].as_f64()
                        && x.is_finite()
                    {
                        x_min = x_min.min(x);
                        x_max = x_max.max(x);
                    }
                }
            }
        }
    }
    if !x_min.is_finite() || !x_max.is_finite() {
        x_min = 0.0;
        x_max = 2.0;
    } else if (x_max - x_min).abs() < 1e-9 {
        x_min -= 0.5;
        x_max += 0.5;
    }
    (pad_l, plot_w, x_min, x_max)
}

/// Convert oscilloscope plot state into pure vector `<svg>` markup plus native text overlay coordinates.
pub fn render_chart_tab_svg(tab: &Value, width: f64, height: f64) -> String {
    render_chart_tab_svg_interactive(tab, width, height, false, None).0
}

pub fn render_chart_tab_svg_interactive(
    tab: &Value,
    width: f64,
    height: f64,
    is_dark: bool,
    hover_x_px: Option<f64>,
) -> (String, Option<ChartHoverReadout>, ChartAxisOverlay) {
    let width = width.max(220.0);
    let height = height.max(160.0);

    let series_list = tab["series"].as_array().cloned().unwrap_or_default();
    let y2_label_opt = tab["y2Label"].as_str().filter(|s| !s.is_empty());
    let has_right_axis =
        y2_label_opt.is_some() || series_list.iter().any(|s| s["yAxis"].as_str() == Some("right"));

    let pad_l = 62.0;
    let pad_r = if has_right_axis { 62.0 } else { 20.0 };
    let pad_t = 32.0;
    let pad_b = 36.0;
    let plot_w = (width - pad_l - pad_r).max(80.0);
    let plot_h = (height - pad_t - pad_b).max(60.0);

    // Official NSH neutral instrument color tokens
    let (
        bg_outer,
        border_outer,
        bg_plot,
        border_plot,
        grid_major,
        grid_minor,
        zero_col,
    ) = if is_dark {
        (
            "#141414",
            "#262626",
            "#0A0A0A",
            "#262626",
            "#1E1E1E",
            "#141414",
            "#404040",
        )
    } else {
        (
            "#FFFFFF",
            "#E5E5E5",
            "#FAFAFA",
            "#D4D4D4",
            "#EAEAEA",
            "#F3F3F3",
            "#A3A3A3",
        )
    };

    let x_label_raw = tab["xLabel"].as_str().unwrap_or("时间 (s)");
    let y1_label_raw = tab["yLabel"].as_str().unwrap_or("Y1");
    let y2_label_raw = y2_label_opt.map(str::to_owned);

    let mut x_min = tab["xMin"].as_f64().unwrap_or(f64::INFINITY);
    let mut x_max = tab["xMax"].as_f64().unwrap_or(f64::NEG_INFINITY);
    let explicit_x = x_min.is_finite() && x_max.is_finite() && x_max > x_min;
    if !explicit_x {
        x_min = f64::INFINITY;
        x_max = f64::NEG_INFINITY;
    }

    let mut y1_min = f64::INFINITY;
    let mut y1_max = f64::NEG_INFINITY;
    let mut y2_min = f64::INFINITY;
    let mut y2_max = f64::NEG_INFINITY;
    let mut point_count = 0usize;

    for s in &series_list {
        let on_right = has_right_axis && s["yAxis"].as_str() == Some("right");
        if let Some(pts) = s["points"].as_array() {
            for pt in pts {
                if let Some(pair) = pt.as_array()
                    && pair.len() >= 2
                    && let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64())
                    && x.is_finite()
                    && y.is_finite()
                {
                    point_count += 1;
                    if !explicit_x {
                        x_min = x_min.min(x);
                        x_max = x_max.max(x);
                    }
                    if on_right {
                        y2_min = y2_min.min(y);
                        y2_max = y2_max.max(y);
                    } else {
                        y1_min = y1_min.min(y);
                        y1_max = y1_max.max(y);
                    }
                }
            }
        }
    }

    let has_points = point_count > 0;

    if !x_min.is_finite() || !x_max.is_finite() {
        x_min = 0.0;
        x_max = 2.0;
    } else if (x_max - x_min).abs() < 1e-9 {
        x_min -= 0.5;
        x_max += 0.5;
    }

    if tab["scaleMode"].as_str() == Some("normalized") {
        y1_min = -105.0;
        y1_max = 105.0;
    } else {
        (y1_min, y1_max) = pad_y_domain(y1_min, y1_max);
    }
    (y2_min, y2_max) = pad_y_domain(y2_min, y2_max);

    let x_span = (x_max - x_min).max(1e-12);
    let y1_span = (y1_max - y1_min).max(1e-12);
    let y2_span = (y2_max - y2_min).max(1e-12);

    let map_x = |x: f64| -> f64 { pad_l + ((x - x_min) / x_span).clamp(0.0, 1.0) * plot_w };
    let map_y1 =
        |y: f64| -> f64 { pad_t + (1.0 - ((y - y1_min) / y1_span).clamp(0.0, 1.0)) * plot_h };
    let map_y2 =
        |y: f64| -> f64 { pad_t + (1.0 - ((y - y2_min) / y2_span).clamp(0.0, 1.0)) * plot_h };

    let mut svg = String::with_capacity(16384);
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" viewBox=\"0 0 {width:.1} {height:.1}\">"
    );

    // Clip path & subtle single-axis area gradient
    svg.push_str("<defs>");
    let _ = write!(
        svg,
        "<clipPath id=\"plot-clip\"><rect x=\"{pad_l:.1}\" y=\"{pad_t:.1}\" width=\"{plot_w:.1}\" height=\"{plot_h:.1}\"/></clipPath>"
    );
    if !has_right_axis && series_list.len() <= 2 {
        for (idx, s) in series_list.iter().enumerate() {
            let col = s["color"].as_str().unwrap_or("#0EA5E9");
            let top_op = if is_dark { 0.18 } else { 0.12 };
            let _ = write!(
                svg,
                "<linearGradient id=\"area-grad-{idx}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0%\" stop-color=\"{col}\" stop-opacity=\"{top_op}\"/><stop offset=\"100%\" stop-color=\"{col}\" stop-opacity=\"0.0\"/></linearGradient>"
            );
        }
    }
    svg.push_str("</defs>");

    // Outer frame & oscilloscope graticule surface
    let _ = write!(
        svg,
        "<rect x=\"0.5\" y=\"0.5\" width=\"{:.1}\" height=\"{:.1}\" rx=\"8\" fill=\"{bg_outer}\" stroke=\"{border_outer}\" stroke-width=\"1\"/>",
        width - 1.0,
        height - 1.0
    );
    let _ = write!(
        svg,
        "<rect x=\"{pad_l:.1}\" y=\"{pad_t:.1}\" width=\"{plot_w:.1}\" height=\"{plot_h:.1}\" rx=\"4\" fill=\"{bg_plot}\" stroke=\"{border_plot}\" stroke-width=\"1\"/>"
    );

    // Oscilloscope Graticule (8x4 or 6x4 divisions with subtle mid-subdivisions)
    let x_ticks = if plot_w >= 680.0 {
        8
    } else if plot_w >= 460.0 {
        6
    } else {
        4
    };
    let y_ticks = 4;

    // Minor horizontal subdivisions
    for i in 0..(y_ticks * 2) {
        if i % 2 == 1 {
            let frac = (i as f64) / ((y_ticks * 2) as f64);
            let gy = pad_t + (1.0 - frac) * plot_h;
            let _ = write!(
                svg,
                "<line x1=\"{pad_l:.1}\" y1=\"{gy:.1}\" x2=\"{:.1}\" y2=\"{gy:.1}\" stroke=\"{grid_minor}\" stroke-width=\"1\"/>",
                pad_l + plot_w
            );
        }
    }

    let mut y1_tick_items = Vec::with_capacity(y_ticks + 1);
    let mut y2_tick_items = Vec::with_capacity(y_ticks + 1);
    let mut x_tick_items = Vec::with_capacity(x_ticks + 1);

    // Major horizontal grid + Left Y1 (& optional Right Y2) tick coordinates
    for i in 0..=y_ticks {
        let frac = (i as f64) / (y_ticks as f64);
        let gy = pad_t + (1.0 - frac) * plot_h;
        if i > 0 && i < y_ticks {
            let _ = write!(
                svg,
                "<line x1=\"{pad_l:.1}\" y1=\"{gy:.1}\" x2=\"{:.1}\" y2=\"{gy:.1}\" stroke=\"{grid_major}\" stroke-width=\"1\" stroke-dasharray=\"3,3\"/>",
                pad_l + plot_w
            );
        }
        let y1_val = y1_min + frac * y1_span;
        y1_tick_items.push((gy, format_eng_num(y1_val, y1_span)));

        if has_right_axis {
            let y2_val = y2_min + frac * y2_span;
            y2_tick_items.push((gy, format_eng_num(y2_val, y2_span)));
        }
    }

    // Major vertical grid + X timebase tick coordinates
    for i in 0..=x_ticks {
        let frac = (i as f64) / (x_ticks as f64);
        let gx = pad_l + frac * plot_w;
        let x_val = x_min + frac * x_span;
        if i > 0 && i < x_ticks {
            let _ = write!(
                svg,
                "<line x1=\"{gx:.1}\" y1=\"{pad_t:.1}\" x2=\"{gx:.1}\" y2=\"{:.1}\" stroke=\"{grid_major}\" stroke-width=\"1\" stroke-dasharray=\"3,3\"/>",
                pad_t + plot_h
            );
        }
        x_tick_items.push((gx, format_eng_num(x_val, x_span)));
    }

    // Zero reference lines
    if y1_min < 0.0 && y1_max > 0.0 {
        let zy = map_y1(0.0);
        let _ = write!(
            svg,
            "<line x1=\"{pad_l:.1}\" y1=\"{zy:.1}\" x2=\"{:.1}\" y2=\"{zy:.1}\" stroke=\"{zero_col}\" stroke-width=\"1\" opacity=\"0.7\"/>",
            pad_l + plot_w
        );
    }
    if x_min < 0.0 && x_max > 0.0 {
        let zx = map_x(0.0);
        let _ = write!(
            svg,
            "<line x1=\"{zx:.1}\" y1=\"{pad_t:.1}\" x2=\"{zx:.1}\" y2=\"{:.1}\" stroke=\"{zero_col}\" stroke-width=\"1\" opacity=\"0.7\"/>",
            pad_t + plot_h
        );
    }

    let mut legend_items = Vec::new();
    for s in &series_list {
        let col = s["color"].as_str().unwrap_or("#0EA5E9").to_owned();
        let raw_lbl = s["shortLabel"]
            .as_str()
            .or_else(|| s["label"].as_str())
            .unwrap_or("series");
        let on_right = has_right_axis && s["yAxis"].as_str() == Some("right");
        let lbl = if on_right {
            format!("{raw_lbl} [右轴]")
        } else {
            raw_lbl.to_owned()
        };
        let dashed = s["dashed"].as_bool().unwrap_or(false);
        legend_items.push((lbl, col, dashed));
    }

    let mut trigger_badge_y: Option<f64> = None;
    let mut cursor_badges = Vec::new();

    // Clipped plot interior: traces, trigger lines, dual cursors, and hover crosshair
    svg.push_str("<g clip-path=\"url(#plot-clip)\">");

    // 1. Trigger Level & Trigger Instant markers
    if let Some(trig) = tab.get("triggerMarker").filter(|v| v.is_object()) {
        let trig_ch = trig["channel"].as_str().unwrap_or("");
        let trig_on_right = has_right_axis
            && series_list
                .iter()
                .find(|s| s["id"].as_str() == Some(trig_ch))
                .is_some_and(|s| s["yAxis"].as_str() == Some("right"));
        if let Some(lvl) = trig["level"].as_f64().filter(|v| v.is_finite()) {
            let ty = if trig_on_right {
                map_y2(lvl)
            } else {
                map_y1(lvl)
            };
            if ty >= pad_t && ty <= pad_t + plot_h {
                let _ = write!(
                    svg,
                    "<line x1=\"{pad_l:.1}\" y1=\"{ty:.1}\" x2=\"{:.1}\" y2=\"{ty:.1}\" stroke=\"#F97316\" stroke-width=\"1.1\" stroke-dasharray=\"5,3\" opacity=\"0.85\"/>",
                    pad_l + plot_w
                );
                trigger_badge_y = Some((ty - 6.5).clamp(pad_t, pad_t + plot_h - 13.0));
            }
        }
        if trig["locked"].as_bool() == Some(true)
            && let Some(tt) = trig["t"].as_f64().filter(|v| v.is_finite())
        {
            let tx = map_x(tt);
            let _ = write!(
                svg,
                "<line x1=\"{tx:.1}\" y1=\"{pad_t:.1}\" x2=\"{tx:.1}\" y2=\"{:.1}\" stroke=\"#F97316\" stroke-width=\"1.1\" stroke-dasharray=\"2,3\" opacity=\"0.8\"/>",
                pad_t + plot_h
            );
            let _ = write!(
                svg,
                "<polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"#F97316\"/>",
                tx - 4.5,
                pad_t,
                tx + 4.5,
                pad_t,
                tx,
                pad_t + 7.0
            );
        }
    }

    // 2. Shaded span between Cursor A and Cursor B
    let ca_opt = tab["cursorA"].as_f64().filter(|v| v.is_finite());
    let cb_opt = tab["cursorB"].as_f64().filter(|v| v.is_finite());
    if let (Some(ca), Some(cb)) = (ca_opt, cb_opt) {
        let xa = map_x(ca);
        let xb = map_x(cb);
        let left_x = xa.min(xb);
        let span_w = (xb - xa).abs();
        if span_w > 1.0 {
            let band_fill = if is_dark { "#F59E0B" } else { "#D97706" };
            let _ = write!(
                svg,
                "<rect x=\"{left_x:.1}\" y=\"{pad_t:.1}\" width=\"{span_w:.1}\" height=\"{plot_h:.1}\" fill=\"{band_fill}\" opacity=\"0.06\"/>"
            );
        }
    }

    // 3. Series curves & scatter points
    let baseline_y1 = if y1_min < 0.0 && y1_max > 0.0 {
        map_y1(0.0)
    } else {
        pad_t + plot_h
    };

    for (s_idx, s) in series_list.iter().enumerate() {
        let col = s["color"].as_str().unwrap_or("#0EA5E9");
        let style = s["style"].as_str().unwrap_or("line");
        let dashed = s["dashed"].as_bool().unwrap_or(false);
        let on_right = has_right_axis && s["yAxis"].as_str() == Some("right");
        let Some(pts) = s["points"].as_array() else {
            continue;
        };
        if style == "scatter" {
            for pt in pts {
                if let Some(pair) = pt.as_array()
                    && pair.len() >= 2
                    && let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64())
                    && x.is_finite()
                    && y.is_finite()
                {
                    let sx = map_x(x);
                    let sy = if on_right { map_y2(y) } else { map_y1(y) };
                    let _ = write!(
                        svg,
                        "<circle cx=\"{sx:.2}\" cy=\"{sy:.2}\" r=\"3.2\" fill=\"{col}\" opacity=\"0.9\"/>"
                    );
                }
            }
        } else {
            let mut path_d = String::with_capacity(pts.len() * 14);
            let mut first_sx = 0.0;
            let mut last_sx = 0.0;
            let mut first = true;
            for pt in pts {
                if let Some(pair) = pt.as_array()
                    && pair.len() >= 2
                    && let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64())
                    && x.is_finite()
                    && y.is_finite()
                {
                    let sx = map_x(x);
                    let sy = if on_right { map_y2(y) } else { map_y1(y) };
                    if first {
                        first_sx = sx;
                        let _ = write!(path_d, "M{sx:.2},{sy:.2}");
                        first = false;
                    } else {
                        let _ = write!(path_d, " L{sx:.2},{sy:.2}");
                    }
                    last_sx = sx;
                }
            }
            if !path_d.is_empty() {
                if !has_right_axis
                    && series_list.len() <= 2
                    && !dashed
                    && (last_sx - first_sx).abs() > 2.0
                {
                    let _ = write!(
                        svg,
                        "<path d=\"{path_d} L{last_sx:.2},{baseline_y1:.2} L{first_sx:.2},{baseline_y1:.2} Z\" fill=\"url(#area-grad-{s_idx})\"/>"
                    );
                }
                if dashed {
                    let _ = write!(
                        svg,
                        "<path d=\"{path_d}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"1.75\" stroke-dasharray=\"5,4\"/>"
                    );
                } else {
                    let _ = write!(
                        svg,
                        "<path d=\"{path_d}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"1.85\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/>"
                    );
                }
            }
        }
    }

    // 4. Cursor A & Cursor B vertical lines + header flag badges
    for (tag, cval_opt, ccol) in [("A", ca_opt, "#F59E0B"), ("B", cb_opt, "#EC4899")] {
        if let Some(cx_val) = cval_opt {
            let sx = map_x(cx_val);
            let _ = write!(
                svg,
                "<line x1=\"{sx:.1}\" y1=\"{pad_t:.1}\" x2=\"{sx:.1}\" y2=\"{:.1}\" stroke=\"{ccol}\" stroke-width=\"1.45\" stroke-dasharray=\"4,2\"/>",
                pad_t + plot_h
            );
            let badge_x = (sx - 9.0).clamp(pad_l + 1.0, pad_l + plot_w - 19.0);
            let badge_y = if tag == "A" { pad_t + 3.0 } else { pad_t + 19.0 };
            cursor_badges.push((badge_x, badge_y, tag.to_owned(), ccol.to_owned()));
        }
    }

    // 5. Interactive hover crosshair & snapped trace markers
    let mut readout: Option<ChartHoverReadout> = None;
    let is_normalized = tab["scaleMode"].as_str() == Some("normalized");
    if has_points
        && let Some(hx) = hover_x_px
        && hx >= pad_l
        && hx <= pad_l + plot_w
    {
        let norm = ((hx - pad_l) / plot_w).clamp(0.0, 1.0);
        let target_x = x_min + norm * x_span;
        let cross_col = if is_dark { "#A3A3A3" } else { "#525252" };
        let _ = write!(
            svg,
            "<line x1=\"{hx:.1}\" y1=\"{pad_t:.1}\" x2=\"{hx:.1}\" y2=\"{:.1}\" stroke=\"{cross_col}\" stroke-width=\"1\" stroke-dasharray=\"3,3\" opacity=\"0.8\"/>",
            pad_t + plot_h
        );

        let mut items = Vec::new();
        for s in &series_list {
            let col = s["color"].as_str().unwrap_or("#0EA5E9");
            let lbl = s["shortLabel"]
                .as_str()
                .or_else(|| s["label"].as_str())
                .unwrap_or("series");
            let unit = s["unit"].as_str().unwrap_or("");
            let on_right = has_right_axis && s["yAxis"].as_str() == Some("right");
            let Some(pts) = s["points"].as_array() else {
                continue;
            };
            let mut best: Option<(f64, f64, f64)> = None;
            for pt in pts {
                if let Some(pair) = pt.as_array()
                    && pair.len() >= 2
                    && let (Some(px_val), Some(py_val)) = (pair[0].as_f64(), pair[1].as_f64())
                    && px_val.is_finite()
                    && py_val.is_finite()
                {
                    let dist = (px_val - target_x).abs();
                    if best.is_none_or(|b| dist < b.0) {
                        best = Some((dist, px_val, py_val));
                    }
                }
            }
            if let Some((_, bx, by)) = best {
                let sx = map_x(bx);
                let sy = if on_right { map_y2(by) } else { map_y1(by) };
                let ring_fill = if is_dark { "#0A0A0A" } else { "#FFFFFF" };
                let _ = write!(
                    svg,
                    "<circle cx=\"{sx:.2}\" cy=\"{sy:.2}\" r=\"4.5\" fill=\"{ring_fill}\" stroke=\"{col}\" stroke-width=\"2\"/>"
                );
                // Reconstruct physical value when in normalized mode if rawMin/rawMax are present
                let (disp_y, disp_span) = if is_normalized
                    && let (Some(rmin), Some(rmax)) =
                        (s["rawMin"].as_f64(), s["rawMax"].as_f64())
                {
                    let mid = (rmin + rmax) * 0.5;
                    let half = ((rmax - rmin) * 0.5).max(1e-6);
                    (mid + (by / 85.0) * half, (rmax - rmin).max(1e-3))
                } else {
                    (by, if on_right { y2_span } else { y1_span })
                };
                let val_str = if unit.is_empty() {
                    format_eng_num(disp_y, disp_span)
                } else {
                    format!("{} {unit}", format_eng_num(disp_y, disp_span))
                };
                items.push(SeriesReadoutItem {
                    label: lbl.to_owned(),
                    color: col.to_owned(),
                    value_text: val_str,
                });
            }
        }
        readout = Some(ChartHoverReadout {
            x_text: format!("{x_label_raw}: {}", format_eng_num(target_x, x_span)),
            items,
        });
    }

    svg.push_str("</g></svg>");
    let overlay = ChartAxisOverlay {
        width,
        height,
        has_points,
        has_right_axis,
        pad_l,
        pad_r,
        pad_t,
        pad_b,
        plot_w,
        plot_h,
        x_label: x_label_raw.to_owned(),
        y1_label: y1_label_raw.to_owned(),
        y2_label: y2_label_raw,
        y1_ticks: y1_tick_items,
        y2_ticks: y2_tick_items,
        x_ticks: x_tick_items,
        legend: legend_items,
        cursor_badges,
        trigger_badge_y,
    };
    (svg, readout, overlay)
}
