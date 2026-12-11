pub mod cli_client;
pub mod shell;
pub mod svg_canvas;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn svg_renderers_produce_valid_markup_for_charts_and_2d_vectors() {
        let chart = json!({
            "xLabel": "角速度 (rad/s)",
            "yLabel": "电流 (A)",
            "series": [
                {"id": "s1", "label": "拟合", "color": "#EF4444", "style": "line", "points": [[-5.0, -0.3], [0.0, 0.0], [5.0, 0.3]]},
                {"id": "s2", "label": "实测", "color": "#0EA5E9", "style": "scatter", "points": [[-4.0, -0.25], [4.0, 0.25]]}
            ]
        });
        let svg_chart = svg_canvas::render_chart_tab_svg(&chart, 640.0, 280.0);
        assert!(svg_chart.starts_with("<svg"));
        assert!(svg_chart.contains("<path"));
        assert!(svg_chart.contains("<circle"));

        let vec_doc = json!({
            "viewBox": [0.0, 0.0, 400.0, 120.0],
            "primitives": [
                {"kind": "rect", "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0, "radius": 6.0, "fill": "#FFFFFF", "stroke": "#CBD5E1"},
                {"kind": "text", "x": 50.0, "y": 35.0, "align": "center", "text": "Block A"}
            ]
        });
        let svg_vec = svg_canvas::render_vector_canvas_svg(&vec_doc);
        assert!(svg_vec.contains("Block A"));
    }
}
