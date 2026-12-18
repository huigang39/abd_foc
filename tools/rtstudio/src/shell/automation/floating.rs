//! Independent native views share the active project and telemetry stream.
//! Dock layout and toolbar state in the main window stay intact.
use super::*;

use nsh_core::geometry::Bounds;

impl StudioCtx {
    pub fn show_history_plot(&self, mut data: Value) -> Result<Value, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SERIAL: AtomicUsize = AtomicUsize::new(1);
        let plot = crate::renderer::HistoryPlot::new(&mut data, &self.scope_buf.borrow())?;
        let id = format!("history::{}", SERIAL.fetch_add(1, Ordering::Relaxed));
        let open = self.floating_panels;
        let on_close = id.clone();
        let child = desktop::window()
            .id(format!("rtstudio-{id}"))
            .title("历史波形 · ABD-FOC")
            .default_size(Size::new(px(1080.), px(740.)))
            .default_position(WindowPosition::Center)
            .restore_bounds(false)
            .on_open_change(move |event| {
                if !event.open {
                    open.update(|windows| {
                        windows.remove(&on_close);
                    });
                }
            })
            .content(move || plot.render());
        let w = self
            .app_owner
            .run(|| desktop::open_window(child))
            .ok_or("当前平台不支持独立窗口")?;
        open.update(|windows| {
            windows.insert(id.clone(), w);
        });
        data["window"] = id.into();
        Ok(data)
    }
}

// The pointer and the surface frame are both expressed in logical points.
// Keep the title bar reachable even on a display left of the primary one.
fn placement(at: Point<Points>, size: Size<Points>, area: Bounds<Points>) -> Point<Points> {
    let x = area.origin.x.0;
    let y = area.origin.y.0;
    Point::new(
        px((at.x.0 - size.width.0.min(200.) * 0.5)
            .clamp(x, x + (area.size.width.0 - size.width.0).max(0.))),
        px((at.y.0 - 16.).clamp(y, y + (area.size.height.0 - size.height.0).max(0.))),
    )
}

pub(crate) fn detach(ctx: &StudioCtx, panel: &str, at: Option<Point<Points>>) {
    let ctx = ctx.clone();
    let id = panel.to_owned();
    // Finish the DockArea responder's drop before changing tab visibility.
    let _ = set_timeout(Duration::from_millis(1), move || {
        if let Err(reason) = open(&ctx, &id, at) {
            ctx.push_toast("warning", "无法悬浮面板", reason);
        }
    });
}

pub(super) fn handle(ctx: &StudioCtx, spec: &Value) -> Result<Value, String> {
    let id = spec["panel"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() < 128)
        .ok_or("请指定面板")?;
    if spec["action"] == "close_float" {
        if let Some(w) = ctx.floating_panels.get_untracked().get(id) {
            w.close()
        }
        return Ok(json!({"panel":id,"floating":false}));
    }
    open(ctx, id, None)
}

fn open(ctx: &StudioCtx, id: &str, at: Option<Point<Points>>) -> Result<Value, String> {
    let existing = ctx.floating_panels.get_untracked();
    if let Some(w) = existing.get(id) {
        w.focus();
        return Ok(json!({"panel":id,"floating":true}));
    }
    let dest = catalog::list(ctx, "panels")?;
    let item = dest["items"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["id"] == id)
        .ok_or("找不到此面板，请先查询面板列表")?;
    let name = item["title"].as_str().unwrap_or(id);
    let (width, height) = match id {
        "op::pdo" | "op::control" => (425., 760.),
        "op::logs" | "op::stats" => (880., 420.),
        _ => (1040., 680.),
    };
    let mut size = Size::new(px(width), px(height));
    let mut position = WindowPosition::Center;
    let mut display_id = None;
    if let Some(point) = at {
        let screens = desktop::displays();
        if let Some(display) = screens
            .iter()
            .find(|d| {
                let delta = point - d.bounds.origin;
                delta.x >= px(0.)
                    && delta.y >= px(0.)
                    && delta.x < d.bounds.size.width
                    && delta.y < d.bounds.size.height
            })
            .or_else(|| screens.iter().find(|d| d.primary))
        {
            let area = display.visible_bounds;
            size.width = px(width.min(area.size.width.0));
            size.height = px(height.min(area.size.height.0));
            position = WindowPosition::At(placement(point, size, area));
            display_id = Some(display.id);
        }
    }
    let open = ctx.floating_panels;
    let on_close = id.to_owned();
    let body_id = id.to_owned();
    let ws = item["workspace"].clone();
    let c = ctx.clone();
    let mut child = desktop::window()
        .id(format!("rtstudio-panel-{id}"))
        .title(format!("{name} · ABD-FOC"))
        .default_size(size)
        .default_position(position)
        .restore_bounds(at.is_none())
        .on_open_change(move |event| {
            if !event.open {
                open.update(|windows| {
                    windows.remove(&on_close);
                });
            }
        })
        .content(move || {
            let id = body_id.clone();
            let workspace = ws.clone();
            let view_ctx = c.clone();
            dynamic(move || {
                let doc = view_ctx.workbench.get();
                let style = view_ctx
                    .preview_design
                    .get()
                    .unwrap_or_else(|| view_ctx.design.get());
                crate::theme::live::install(style);
                let specs = doc["workspaces"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|w| w["id"] == workspace)
                    .and_then(|w| w["panels"].as_array())
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                let Some(spec) =
                    crate::workbench::panels::resolve(specs, &id).map(|s| s.into_owned())
                else {
                    return text("当前工作台没有此面板").into_element();
                };
                let body = nsh_core::element::untracked(|| {
                    crate::renderer::render_dock_panel_body(&view_ctx, &spec)
                });
                view()
                    .flex()
                    .flex_col()
                    .size_full()
                    .font_family(pal::FONT_UI)
                    .text_color(pal::TEXT_PRIMARY)
                    .overflow_hidden()
                    .bg(pal::card_bg())
                    .child(body)
                    .child(view_ctx.pdo_drag.indicator())
                    .into_element()
            })
        });
    if let Some(display) = display_id {
        child = child.display(display);
    }
    let w = ctx
        .app_owner
        .run(|| desktop::open_window(child))
        .ok_or("当前平台不支持独立窗口")?;
    open.update(|map| {
        map.insert(id.to_owned(), w);
    });
    Ok(json!({"panel":id,"floating":true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dropped_windows_fit_the_selected_screen() {
        let area = Bounds {
            origin: Point::new(px(-1600.), px(-50.)),
            size: Size::new(px(1600.), px(900.)),
        };
        let size = Size::new(px(1040.), px(680.));
        assert_eq!(placement(area.origin, size, area), area.origin);
        assert_eq!(
            placement(Point::new(px(-1.), px(830.)), size, area),
            Point::new(px(-1040.), px(170.))
        );
    }
}
