use serde_json::Value;
use std::fmt::Write;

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

/// Convert generic `rtui/v1` `vector_canvas` 2D primitives (`rect`, `circle`, `arc`, `line`, `polygon`, `text`)
/// into crisp inline SVG markup rendered directly on Direct2D / CoreGraphics / Cairo device pixels.
pub fn render_vector_canvas_svg(node: &Value) -> String {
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
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{vw:.0}\" height=\"{vh:.0}\" viewBox=\"{vx:.1} {vy:.1} {vw:.1} {vh:.1}\">"
    );

    if let Some(prims) = node["primitives"].as_array() {
        for p in prims {
            let kind = p["kind"].as_str().unwrap_or("");
            let fill = p["fill"].as_str().unwrap_or("none");
            let stroke = p["stroke"].as_str().unwrap_or("none");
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
                "text" => {
                    let x = p["x"].as_f64().unwrap_or(0.0);
                    let y = p["y"].as_f64().unwrap_or(0.0);
                    let col = p["color"].as_str().unwrap_or("#0F172A");
                    let sz = p["size"].as_f64().unwrap_or(12.0);
                    let anchor = match p["align"].as_str().unwrap_or("left") {
                        "center" => "middle",
                        "right" => "end",
                        _ => "start",
                    };
                    let txt = xml_escape(p["text"].as_str().unwrap_or(""));
                    let _ = write!(
                        svg,
                        "<text x=\"{x:.2}\" y=\"{y:.2}\" fill=\"{col}\" font-size=\"{sz:.1}\" font-family=\"system-ui, sans-serif\" text-anchor=\"{anchor}\">{txt}</text>"
                    );
                }
                _ => {}
            }
        }
    }

    svg.push_str("</svg>");
    svg
}

/// Convert generic `rtui/v1` `chart_canvas` active tab (line/dashed/scatter series, axes, grid, cursors, legend)
/// into crisp Direct2D-accelerated inline SVG markup.
pub fn render_chart_tab_svg(tab: &Value, width: f64, height: f64) -> String {
    let pad_l = 58.0;
    let pad_r = 22.0;
    let pad_t = 32.0;
    let pad_b = 36.0;
    let plot_w = (width - pad_l - pad_r).max(80.0);
    let plot_h = (height - pad_t - pad_b).max(60.0);

    let x_label = xml_escape(tab["xLabel"].as_str().unwrap_or("X"));
    let y_label = xml_escape(tab["yLabel"].as_str().unwrap_or("Y"));
    let series_list = tab["series"].as_array().cloned().unwrap_or_default();

    let mut x_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    let mut y_min = f64::INFINITY;
    let mut y_max = f64::NEG_INFINITY;

    for s in &series_list {
        if let Some(pts) = s["points"].as_array() {
            for pt in pts {
                if let Some(pair) = pt.as_array()
                    && pair.len() >= 2
                    && let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64())
                    && x.is_finite()
                    && y.is_finite()
                {
                    x_min = x_min.min(x);
                    x_max = x_max.max(x);
                    y_min = y_min.min(y);
                    y_max = y_max.max(y);
                }
            }
        }
    }

    if !x_min.is_finite() || !x_max.is_finite() {
        x_min = 0.0;
        x_max = 10.0;
    } else if (x_max - x_min).abs() < 1e-6 {
        x_min -= 0.5;
        x_max += 0.5;
    }

    if !y_min.is_finite() || !y_max.is_finite() {
        y_min = -1.0;
        y_max = 1.0;
    } else if (y_max - y_min).abs() < 1e-6 {
        let pad = y_max.abs().max(1.0) * 0.2;
        y_min -= pad;
        y_max += pad;
    } else {
        let pad = (y_max - y_min) * 0.08;
        y_min -= pad;
        y_max += pad;
    }

    let map_x = |x: f64| -> f64 { pad_l + ((x - x_min) / (x_max - x_min)).clamp(0.0, 1.0) * plot_w };
    let map_y =
        |y: f64| -> f64 { pad_t + (1.0 - ((y - y_min) / (y_max - y_min)).clamp(0.0, 1.0)) * plot_h };

    let mut svg = String::with_capacity(8192);
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" viewBox=\"0 0 {width:.1} {height:.1}\">"
    );
    let _ = write!(
        svg,
        "<rect x=\"0\" y=\"0\" width=\"{width:.1}\" height=\"{height:.1}\" rx=\"8\" fill=\"#FFFFFF\" stroke=\"#E2E8F0\" stroke-width=\"1\"/>"
    );
    let _ = write!(
        svg,
        "<rect x=\"{pad_l:.1}\" y=\"{pad_t:.1}\" width=\"{plot_w:.1}\" height=\"{plot_h:.1}\" fill=\"#F8FAFC\" stroke=\"#CBD5E1\" stroke-width=\"1\"/>"
    );

    // Grid & tick labels
    for i in 0..=4 {
        let frac = (i as f64) / 4.0;
        let gy = pad_t + (1.0 - frac) * plot_h;
        let y_val = y_min + frac * (y_max - y_min);
        let _ = write!(
            svg,
            "<line x1=\"{pad_l:.1}\" y1=\"{gy:.1}\" x2=\"{:.1}\" y2=\"{gy:.1}\" stroke=\"#E2E8F0\" stroke-width=\"1\" stroke-dasharray=\"3,3\"/>",
            pad_l + plot_w
        );
        let _ = write!(
            svg,
            "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#64748B\" font-size=\"10.5\" font-family=\"system-ui, sans-serif\" text-anchor=\"end\">{y_val:.2}</text>",
            pad_l - 6.0,
            gy + 3.5
        );

        let gx = pad_l + frac * plot_w;
        let x_val = x_min + frac * (x_max - x_min);
        let _ = write!(
            svg,
            "<line x1=\"{gx:.1}\" y1=\"{pad_t:.1}\" x2=\"{gx:.1}\" y2=\"{:.1}\" stroke=\"#E2E8F0\" stroke-width=\"1\" stroke-dasharray=\"3,3\"/>",
            pad_t + plot_h
        );
        let _ = write!(
            svg,
            "<text x=\"{gx:.1}\" y=\"{:.1}\" fill=\"#64748B\" font-size=\"10.5\" font-family=\"system-ui, sans-serif\" text-anchor=\"middle\">{x_val:.2}</text>",
            pad_t + plot_h + 15.0
        );
    }

    // Zero axes highlight if inside domain
    if y_min < 0.0 && y_max > 0.0 {
        let zy = map_y(0.0);
        let _ = write!(
            svg,
            "<line x1=\"{pad_l:.1}\" y1=\"{zy:.1}\" x2=\"{:.1}\" y2=\"{zy:.1}\" stroke=\"#94A3B8\" stroke-width=\"1.1\"/>",
            pad_l + plot_w
        );
    }
    if x_min < 0.0 && x_max > 0.0 {
        let zx = map_x(0.0);
        let _ = write!(
            svg,
            "<line x1=\"{zx:.1}\" y1=\"{pad_t:.1}\" x2=\"{zx:.1}\" y2=\"{:.1}\" stroke=\"#94A3B8\" stroke-width=\"1.1\"/>",
            pad_t + plot_h
        );
    }

    // Axis titles & top legend
    let _ = write!(
        svg,
        "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#475569\" font-size=\"11\" font-family=\"system-ui, sans-serif\" text-anchor=\"middle\">{x_label}</text>",
        pad_l + plot_w * 0.5,
        height - 6.0
    );
    let _ = write!(
        svg,
        "<text x=\"12\" y=\"18\" fill=\"#475569\" font-size=\"11\" font-family=\"system-ui, sans-serif\">{y_label}</text>"
    );

    let mut legend_x = pad_l + 8.0;
    for s in &series_list {
        let col = s["color"].as_str().unwrap_or("#6366F1");
        let lbl = xml_escape(s["label"].as_str().unwrap_or("series"));
        let _ = write!(
            svg,
            "<circle cx=\"{legend_x:.1}\" cy=\"15\" r=\"4\" fill=\"{col}\"/>"
        );
        let _ = write!(
            svg,
            "<text x=\"{:.1}\" y=\"19\" fill=\"#334155\" font-size=\"11\" font-family=\"system-ui, sans-serif\">{lbl}</text>",
            legend_x + 8.0
        );
        legend_x += 24.0 + (lbl.chars().count() as f64) * 7.2;
    }

    if series_list.is_empty()
        || series_list
            .iter()
            .all(|s| s["points"].as_array().is_none_or(Vec::is_empty))
    {
        let _ = write!(
            svg,
            "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#94A3B8\" font-size=\"12.5\" font-family=\"system-ui, sans-serif\" text-anchor=\"middle\">等待实时采样数据流...</text>",
            pad_l + plot_w * 0.5,
            pad_t + plot_h * 0.5
        );
    }

    // Series curves & scatter points
    for s in &series_list {
        let col = s["color"].as_str().unwrap_or("#6366F1");
        let style = s["style"].as_str().unwrap_or("line");
        let dashed = s["dashed"].as_bool().unwrap_or(false);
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
                    let sy = map_y(y);
                    let _ = write!(
                        svg,
                        "<circle cx=\"{sx:.2}\" cy=\"{sy:.2}\" r=\"3.3\" fill=\"{col}\" opacity=\"0.88\"/>"
                    );
                }
            }
        } else {
            let mut path_d = String::with_capacity(pts.len() * 14);
            let mut first = true;
            for pt in pts {
                if let Some(pair) = pt.as_array()
                    && pair.len() >= 2
                    && let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64())
                    && x.is_finite()
                    && y.is_finite()
                {
                    let sx = map_x(x);
                    let sy = map_y(y);
                    if first {
                        let _ = write!(path_d, "M{sx:.2},{sy:.2}");
                        first = false;
                    } else {
                        let _ = write!(path_d, " L{sx:.2},{sy:.2}");
                    }
                }
            }
            if !path_d.is_empty() {
                if dashed {
                    let _ = write!(
                        svg,
                        "<path d=\"{path_d}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"1.8\" stroke-dasharray=\"5,4\"/>"
                    );
                } else {
                    let _ = write!(
                        svg,
                        "<path d=\"{path_d}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"1.9\" stroke-linejoin=\"round\"/>"
                    );
                }
            }
        }
    }

    // Optional cursors A / B
    for (ckey, ccol) in [("cursorA", "#F59E0B"), ("cursorB", "#EC4899")] {
        if let Some(cx_val) = tab[ckey].as_f64().filter(|v| v.is_finite()) {
            let sx = map_x(cx_val);
            let _ = write!(
                svg,
                "<line x1=\"{sx:.1}\" y1=\"{pad_t:.1}\" x2=\"{sx:.1}\" y2=\"{:.1}\" stroke=\"{ccol}\" stroke-width=\"1.4\" stroke-dasharray=\"4,2\"/>",
                pad_t + plot_h
            );
        }
    }

    svg.push_str("</svg>");
    svg
}
