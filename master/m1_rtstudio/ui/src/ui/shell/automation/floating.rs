use super::*;

use nsh_core::geometry::Bounds;

impl StudioCtx {
    pub fn show_history_plot(&self, mut data: Value) -> Result<Value, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SERIAL: AtomicUsize = AtomicUsize::new(1);
        let plot = crate::ui::renderer::HistoryPlot::new(&mut data, &self.scope_buf.borrow())?;
        let scope_data = {
            let live = self.scope_buf.borrow();
            let frame = self.scope_frame.get_untracked();
            plot.into_scope_data(&data, &live, &frame)
        };
        let key = format!("a{}", SERIAL.fetch_add(1, Ordering::Relaxed));
        let active_ws = self.active_workspace.get_untracked();
        let panel_id = self.open_history_scope(&key, scope_data, Some(&active_ws))?;
        data["window"] = panel_id.into();
        Ok(data)
    }
}

fn placement(at: Point<Points>, size: Size<Points>, area: Bounds<Points>) -> Point<Points> {
    let x = area.origin.x.0;
    let y = area.origin.y.0;
    Point::new(
        px((at.x.0 - size.width.0.min(200.) * 0.5)
            .clamp(x, x + (area.size.width.0 - size.width.0).max(0.))),
        px((at.y.0 - 16.).clamp(y, y + (area.size.height.0 - size.height.0).max(0.))),
    )
}

pub fn detach(ctx: &StudioCtx, panel: &str, at: Option<Point<Points>>) {
    let ctx = ctx.clone();
    let id = panel.to_owned();
    set_timeout(Duration::from_millis(1), move || {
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
        .ok_or("找不到此面板, 请先查询面板列表")?;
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
    let close_ctx = ctx.clone();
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
                if !close_ctx.is_history_scope_open(&on_close) {
                    close_ctx.release_history_scope(&on_close);
                }
            }
        })
        .content(move || {
            let id = body_id.clone();
            let workspace = ws.clone();
            let view_ctx = c.clone();
            provide_context(view_ctx.clone());
            if let Some(ws_id) = workspace.as_str() {
                view_ctx.bind_floating_scope_clear_key(ws_id, &id);
            }
            let c_cap = view_ctx.clone();
            let c_kdown = view_ctx.clone();
            let c_kup = view_ctx.clone();
            view()
                .size_full()
                .capture_keys(move || {
                    if c_cap.piano_keys.active.get() && !c_cap.has_blocking_modal() {
                        nsh_core::KeyCapture::All
                    } else {
                        nsh_core::KeyCapture::None
                    }
                })
                .on_key_down(move |e: &nsh_core::KeyEvent| {
                    if c_kdown.piano_keys.active.get_untracked()
                        && !c_kdown.has_blocking_modal()
                        && e.default_prevented
                    {
                        c_kdown.piano_keys.handle_down(e);
                    }
                })
                .on_key_up(move |e: &nsh_core::KeyEvent| {
                    if c_kup.piano_keys.active.get_untracked() {
                        c_kup.piano_keys.handle_up(e);
                    }
                })
                .child(dynamic(move || {
                    let doc = view_ctx.workbench.get();
                    let style = view_ctx
                        .preview_design
                        .get()
                        .unwrap_or_else(|| view_ctx.design.get());
                    crate::ui::theme::live::install(style);
                    let specs = doc["workspaces"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|w| w["id"] == workspace)
                        .map(|w| crate::ui::workbench::panels::dock_panels(&doc, w))
                        .unwrap_or_else(|| {
                            crate::ui::workbench::panels::shared_dock_panels(&doc).to_vec()
                        });
                    let Some(spec) =
                        crate::ui::workbench::panels::resolve(&specs, &id).map(|s| s.into_owned())
                    else {
                        return text("当前工作台没有此面板").into_element();
                    };
                    let body = nsh_core::element::untracked(|| {
                        crate::ui::renderer::render_dock_panel_body(&view_ctx, &spec)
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
                }))
                .into_element()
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
