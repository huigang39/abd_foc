use super::*;

pub(super) struct EndpointTag<'a> {
    pub text: &'a str,
    pub color: [u8; 3],
    pub x: f32,
    pub y: f32,
}

fn positions(tags: &[EndpointTag<'_>], top: f32, bottom: f32, step: f32) -> Vec<f32> {
    let mut next = top + step / 2.0;
    let mut centers = Vec::with_capacity(tags.len());
    for tag in tags {
        let y = tag.y.max(next);
        centers.push(y);
        next = y + step;
    }
    let mut limit = bottom - step / 2.0;
    for center in centers.iter_mut().rev() {
        *center = center.min(limit);
        limit = *center - step;
    }
    centers
}

pub(super) fn paint_tags(
    mut painter: Painter,
    mut tags: Vec<EndpointTag<'_>>,
    right: f32,
    top: f32,
    bottom: f32,
    space: f32,
    dark: bool,
) -> Painter {
    tags.sort_by(|a, b| a.y.total_cmp(&b.y));
    let capacity = (((bottom - top) / 14.0) as usize).max(1);
    for (column, group) in tags.chunks(capacity).enumerate() {
        let step = ((bottom - top) / group.len() as f32).min(20.0);
        let h = step - 2.0;
        let x = right + 6.0 - column as f32 * space;
        for (tag, y) in group.iter().zip(positions(group, top, bottom, step)) {
            let [r, g, b] = tag.color;
            let tint = mix_rgb(
                tag.color,
                if dark { [22, 27, 37] } else { [255, 255, 255] },
                0.84,
            );
            let ink = mix_rgb(tag.color, if dark { [255; 3] } else { [0; 3] }, 0.32);
            let width = (space - 8.0).min(tag.text.chars().count() as f32 * 6.8 + 13.0);
            let size = ((width - 8.0) / (0.61 * tag.text.chars().count().max(1) as f32))
                .min(h - 2.0)
                .clamp(7.0, 11.0);
            let bounds = rect_bounds(x, y - h / 2.0, width, h);
            painter = painter
                .stroke_style(rgba_c(r, g, b, 0.72))
                .line_width(1.0)
                .begin_path()
                .move_to(tag.x, tag.y)
                .line_to(x - 5.0, tag.y)
                .line_to(x, y)
                .stroke()
                .fill_style(rgba_c(r, g, b, if dark { 0.26 } else { 0.18 }))
                .begin_path()
                .round_rect(rect_bounds(tag.x - 4.4, tag.y - 4.4, 8.8, 8.8), px(4.4))
                .fill()
                .fill_style(rgb_c(r, g, b))
                .begin_path()
                .round_rect(rect_bounds(tag.x - 2.4, tag.y - 2.4, 4.8, 4.8), px(2.4))
                .fill()
                .fill_style(rgb_c(tint[0], tint[1], tint[2]))
                .begin_path()
                .round_rect(bounds, px(4.0))
                .fill()
                .begin_path()
                .round_rect(bounds, px(4.0))
                .stroke()
                .font(&format!("600 {size:.1}px 'Consolas', monospace"))
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_style(rgb_c(ink[0], ink[1], ink[2]))
                .fill_text(tag.text, x + width * 0.5, y);
        }
    }
    painter
}

pub(super) fn paint_readout(
    mut painter: Painter,
    items: &[SeriesReadoutItem],
    x: f32,
    y: f32,
    box_width: f32,
    available: f32,
    dark: bool,
) -> Painter {
    let count = items.len().min(((available - 22.0) / 20.0) as usize);
    let bg = if dark { [28, 34, 46] } else { [255; 3] };
    let border = if dark { [62, 72, 92] } else { [218, 224, 232] };
    let ink = if dark { [226, 232, 240] } else { [39, 49, 68] };
    let card_h = 8.0 + 20.0 * count as f32;
    painter = painter
        .fill_style(rgba_c(0, 0, 0, if dark { 0.24 } else { 0.08 }))
        .begin_path()
        .round_rect(rect_bounds(x + 1.0, y + 2.0, box_width, card_h), px(6.5))
        .fill()
        .fill_style(rgba_c(bg[0], bg[1], bg[2], 0.94))
        .begin_path()
        .round_rect(rect_bounds(x, y, box_width, card_h), px(6.0))
        .fill()
        .stroke_style(rgba_c(border[0], border[1], border[2], 0.90))
        .line_width(1.0)
        .begin_path()
        .round_rect(
            rect_bounds(x + 0.5, y + 0.5, box_width - 1.0, card_h - 1.0),
            px(5.5),
        )
        .stroke()
        .text_baseline(CanvasTextBaseline::Middle);
    for (i, item) in items.iter().take(count).enumerate() {
        let rgb = parse_explicit_hex(&item.color).unwrap_or(ink);
        let cy = y + 14.0 + i as f32 * 20.0;
        let width = item.value_text.chars().count() as f32 * 7.0;
        let mut left = (box_width - 32.0 - width).max(12.0);
        let label = item
            .label
            .chars()
            .take_while(|ch| {
                left -= if ch.is_ascii() { 6.5 } else { 12.0 };
                left >= 0.0
            })
            .collect::<String>();
        painter = painter
            .fill_style(rgba_c(rgb[0], rgb[1], rgb[2], 0.24))
            .begin_path()
            .round_rect(rect_bounds(x + 5.5, cy - 4.5, 9.0, 9.0), px(4.5))
            .fill()
            .fill_style(rgb_c(rgb[0], rgb[1], rgb[2]))
            .begin_path()
            .round_rect(rect_bounds(x + 7.0, cy - 3.0, 6.0, 6.0), px(3.0))
            .fill()
            .font(&pal::canvas_font_ui(400, 12.0))
            .fill_style(rgb_c(ink[0], ink[1], ink[2]))
            .text_align(CanvasTextAlign::Left)
            .fill_text(&label, x + 18.0, cy)
            .font("600 12px 'Consolas',monospace")
            .text_align(CanvasTextAlign::Right)
            .fill_text(&item.value_text, x + box_width - 8.0, cy);
    }
    painter
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coincident_labels_stay_separate_and_inside_plot() {
        let tags = [0.0, 0.0, 1.0, 98.0, 99.0, 100.0].map(|y| EndpointTag {
            text: "1 A",
            color: [0; 3],
            x: 108.0,
            y,
        });
        let centers = positions(&tags, 0.0, 100.0, 16.0);
        assert!(centers.windows(2).all(|pair| pair[1] - pair[0] >= 16.0));
        assert!(centers[0] >= 8.0 && centers[5] <= 92.0);
    }
}
