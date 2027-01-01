use super::*;
use std::cell::{Cell, RefCell};

const TITLEBAR_OUTER_INSET_X: f32 = 8.0;
const SUBMENU_OFFSET_PX: f32 = 4.0;
const MENU_POPOVER_PAD_PX: f32 = 4.0;
const SUBMENU_CLOSE_DELAY_MS: u64 = 160;
const SUBMENU_ITEM_LEAVE_CLOSE_MS: u64 = 140;
const SUBMENU_SAFE_GRACE_MS: u64 = 240;
const SUBMENU_TRIANGLE_VERTICAL_PAD_PX: f32 = 12.0;
const SUBMENU_TRIANGLE_APEX_BACKOFF_PX: f32 = 8.0;
const SUBMENU_TRIANGLE_MIN_ADVANCE_PX: f32 = 1.0;
const SUBMENU_ESTIMATED_ROW_HEIGHT_PX: f32 = 30.0;
const SUBMENU_ESTIMATED_PAD_PX: f32 = 12.0;
const SUBMENU_MAX_HEIGHT_PX: f32 = 340.0;
const SUBMENU_FALLBACK_TOP_OFFSET_PX: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct SubmenuEdge {
    edge_x: f32,
    top_y: f32,
    bottom_y: f32,
}

#[derive(Default)]
struct SubmenuHoverState {
    menu_width: Cell<f32>,
    pointer: Cell<Option<(f32, f32)>>,
    anchor: Cell<Option<(f32, f32)>>,
    submenu_edge: Cell<Option<SubmenuEdge>>,
    hovered_category: RefCell<Option<String>>,
    pending_target: RefCell<Option<Option<String>>>,
}

fn cross_2d(o: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

fn point_in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let d1 = cross_2d(p, a, b);
    let d2 = cross_2d(p, b, c);
    let d3 = cross_2d(p, c, a);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

fn submenu_safe_triangle_contains(
    anchor: (f32, f32),
    point: (f32, f32),
    edge: SubmenuEdge,
) -> bool {
    let opening_right = edge.edge_x >= anchor.0;
    let advancing = if opening_right {
        point.0 > anchor.0 + SUBMENU_TRIANGLE_MIN_ADVANCE_PX
    } else {
        point.0 < anchor.0 - SUBMENU_TRIANGLE_MIN_ADVANCE_PX
    };
    if !advancing {
        return false;
    }
    let apex = if opening_right {
        (anchor.0 - SUBMENU_TRIANGLE_APEX_BACKOFF_PX, anchor.1)
    } else {
        (anchor.0 + SUBMENU_TRIANGLE_APEX_BACKOFF_PX, anchor.1)
    };
    let top = (edge.edge_x, edge.top_y - SUBMENU_TRIANGLE_VERTICAL_PAD_PX);
    let bottom = (
        edge.edge_x,
        edge.bottom_y + SUBMENU_TRIANGLE_VERTICAL_PAD_PX,
    );
    point_in_triangle(point, apex, top, bottom)
}

impl SubmenuHoverState {
    fn fallback_edge(&self, project_count: usize, popover_w: f32) -> SubmenuEdge {
        let menu_w = self.menu_width.get().max(popover_w);
        let anchor_y = self
            .anchor
            .get()
            .or_else(|| self.pointer.get())
            .map_or(0.0, |p| p.1);
        let top_y = (anchor_y - SUBMENU_FALLBACK_TOP_OFFSET_PX).max(0.0);
        let height = (project_count as f32 * SUBMENU_ESTIMATED_ROW_HEIGHT_PX
            + SUBMENU_ESTIMATED_PAD_PX)
            .min(SUBMENU_MAX_HEIGHT_PX);
        SubmenuEdge {
            edge_x: menu_w + SUBMENU_OFFSET_PX,
            top_y,
            bottom_y: top_y + height,
        }
    }

    fn advancing_toward_edge(&self, col_x: f32) -> bool {
        let (Some(anchor), Some(edge)) = (self.anchor.get(), self.submenu_edge.get()) else {
            return false;
        };
        if edge.edge_x >= anchor.0 {
            col_x > anchor.0 + SUBMENU_TRIANGLE_MIN_ADVANCE_PX
        } else {
            col_x < anchor.0 - SUBMENU_TRIANGLE_MIN_ADVANCE_PX
        }
    }

    fn clear_pending(&self) {
        *self.pending_target.borrow_mut() = None;
    }
}

fn schedule_submenu_transition(
    active_submenu: Signal<Option<String>>,
    hover: &Rc<SubmenuHoverState>,
    hover_seq: &Rc<Cell<u64>>,
    target: Option<String>,
    ms: u64,
) {
    *hover.pending_target.borrow_mut() = Some(target.clone());
    let seq = hover_seq.get().wrapping_add(1);
    hover_seq.set(seq);
    let seq_chk = Rc::clone(hover_seq);
    let hover_chk = Rc::clone(hover);
    spawn(async move {
        nsh_core::element::timer(std::time::Duration::from_millis(ms)).await;
        if seq_chk.get() == seq {
            hover_chk.clear_pending();
            if target.is_none() {
                hover_chk.submenu_edge.set(None);
                hover_chk.anchor.set(None);
            } else {
                hover_chk.anchor.set(hover_chk.pointer.get());
            }
            let _ = active_submenu.try_set(target);
        }
    });
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct TopbarCompact {
    pub search_icon: bool,
    pub transport_dropdown: bool,
    pub settings_icon: bool,
}

impl TopbarCompact {
    pub(super) fn for_width(usable_w: f32) -> Self {
        Self {
            search_icon: usable_w < 1180.0,
            transport_dropdown: usable_w < 1040.0,
            settings_icon: usable_w < 920.0,
        }
    }
}

fn titlebar_control_insets(
    area: nsh_core::geometry::Edges<nsh_core::geometry::Points>,
) -> (f32, f32) {
    (
        (area.left.0 - TITLEBAR_OUTER_INSET_X).max(0.0),
        (area.right.0 - TITLEBAR_OUTER_INSET_X).max(0.0),
    )
}

fn render_titlebar_shell(
    insets: impl Fn() -> (f32, f32) + Copy + 'static,
    compact_search: Signal<bool>,
    compact: Signal<TopbarCompact>,
    left: AnyElement,
    right: AnyElement,
) -> View {
    view()
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .w_full()
        .min_h(px(46.0))
        .h(px(46.0))
        .pl(move || px(insets().0))
        .pr(move || px(insets().1))
        .rounded_lg()
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .window_drag(true)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .overflow_hidden()
                .on_layout(
                    move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        let next = TopbarCompact::for_width(bounds.size.width.0);
                        if compact.get_untracked() != next {
                            compact.set(next);
                        }
                        if compact_search.get_untracked() != next.search_icon {
                            compact_search.set(next.search_icon);
                        }
                    },
                )
                .px_3()
                .gap_3()
                .child(left)
                .child(right),
        )
}

pub(super) fn render_top_titlebar(ctx: &StudioCtx) -> AnyElement {
    let c_left = ctx.clone();
    let c_right = ctx.clone();
    let compact_search = signal(false);
    let compact = signal(TopbarCompact::default());
    let win = desktop::current_window();
    let insets = computed(move || titlebar_control_insets(win.title_bar()));

    render_titlebar_shell(
        move || insets.get(),
        compact_search,
        compact,
        render_inline_menubar_and_title(&c_left),
        render_right_toolbar_strip(&c_right, compact_search, compact),
    )
    .into_element()
}

fn render_inline_menubar_and_title(ctx: &StudioCtx) -> AnyElement {
    let open_menu_id = signal(current_launch_config().initial_open_menu);
    let c_menus = ctx.clone();
    let c_title = ctx.clone();

    view()
        .flex()
        .flex_row()
        .flex_grow(0.0)
        .flex_shrink(1.0)
        .items_center()
        .gap_2p5()
        .min_w(px(0.0))
        .overflow_hidden()
        .window_drag(false)
        .child(dynamic(move || {
            let wb = c_menus.workbench.get();
            let dev_mode = c_menus.developer_mode.get();
            let topbar = &wb["topbar"];
            let menus: Vec<Value> = topbar["menus"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| dev_mode || m["developerOnly"] != true)
                .cloned()
                .collect();
            let ws_proj_path = topbar["workspaceProjectsPath"]
                .as_str()
                .unwrap_or("$code/workspaceProjects")
                .to_owned();

            let mut menubar = view()
                .flex()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap_0p5()
                .window_drag(false);

            for menu_spec in menus {
                let mid = menu_spec["id"]
                    .as_str()
                    .or_else(|| menu_spec["title"].as_str())
                    .unwrap_or("menu")
                    .to_owned();
                let mtitle = menu_spec["title"].as_str().unwrap_or(&mid).to_owned();
                let mkind = menu_spec["kind"].as_str().unwrap_or("items").to_owned();
                let mut mitems = menu_spec["items"].as_array().cloned().unwrap_or_default();
                if mid == "help"
                    && let Some(heading) =
                        mitems.iter_mut().find(|item| item["heading"].is_string())
                {
                    heading["showVersion"] = Value::Bool(true);
                }
                let inc_projects = menu_spec["includeWorkspaceProjects"]
                    .as_bool()
                    .unwrap_or(false);

                let mid_open = mid.clone();
                let mid_chg = mid.clone();
                let c_pop = c_menus.clone();
                let proj_path_cp = ws_proj_path.clone();

                menubar = menubar.child(
                    popover()
                        .open(move || open_menu_id.get().as_deref() == Some(mid_open.as_str()))
                        .placement(Placement::Bottom)
                        .align(Align::Start)
                        .offset(px(4.0))
                        .on_open_change(move |ev: &PopoverEvent| {
                            if let PopoverEvent::OpenChange(next, _) = ev {
                                if *next {
                                    open_menu_id.set(Some(mid_chg.clone()));
                                } else if open_menu_id.get_untracked().as_deref()
                                    == Some(mid_chg.as_str())
                                {
                                    open_menu_id.set(None);
                                }
                            }
                        })
                        .trigger(
                            view()
                                .focusable(true)
                                .role(AccessibilityRole::Button)
                                .app_class(
                                    "transition-all duration-150 ease-out active:scale-[0.97]",
                                )
                                .flex()
                                .items_center()
                                .h(px(28.0))
                                .px_2p5()
                                .rounded_md()
                                .cursor(Cursor::Pointer)
                                .hover(|h| h.bg(pal::HOVER_SURFACE))
                                .child(
                                    text(mtitle)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .child(if mkind == "window_menu" {
                            render_window_menu_popover(&c_pop, move || open_menu_id.set(None))
                        } else {
                            render_declarative_menu_popover_reactive(
                                &c_pop,
                                &mitems,
                                if inc_projects {
                                    Some(proj_path_cp)
                                } else {
                                    None
                                },
                                open_menu_id,
                            )
                        }),
                );
            }
            menubar.into_element()
        }))
        .child(
            view()
                .w(px(1.0))
                .h(px(18.0))
                .flex_shrink_0()
                .bg(pal::BORDER),
        )
        .child(dynamic(move || {
            let wb = c_title.workbench.get();
            let topbar = &wb["topbar"];
            let st = c_title.code_state.get();
            let active_ws = c_title.active_workspace.get();
            let lf = c_title.link_full.get();
            let lfast = c_title.link_fast.get_untracked();
            let sc = c_title.scope_frame.get_untracked();
            let ui = c_title.ui_state.get_untracked();
            let dc = DataContext {
                code: &st,
                link_full: &lf,
                link_fast: &lfast,
                scope: &sc,
                ui: &ui,
                aliases: &wb["aliases"],
            };
            let show_device_target = active_ws == "operate"
                && (lf["deviceProjectBound"] == false || lfast["connected"] == true)
                && lf["deviceTargetName"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty());
            let disp_title = if show_device_target {
                lf["deviceTargetName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("外部设备")
                    .to_owned()
            } else {
                let label_tpl = topbar["projectLabel"]
                    .as_str()
                    .unwrap_or("{{$code/projectName}}");
                dc.interpolate(label_tpl)
            };
            let dirty = !show_device_target
                && c_title.developer_mode.get()
                && topbar["dirtyPath"]
                    .as_str()
                    .is_some_and(|p| dc.resolve(p).as_bool() == Some(true));
            let c_qsave = c_title.clone();

            view()
                .flex()
                .flex_row()
                .flex_grow(0.0)
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .overflow_hidden()
                .items_center()
                .gap_2()
                .window_drag(false)
                .child(
                    text(disp_title)
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .when(dirty, |r| {
                    r.child(view().flex_shrink_0().child(action_btn(
                        "保存",
                        None,
                        BtnTone::Primary,
                        false,
                        move || c_qsave.save_project(false),
                    )))
                })
                .into_element()
        }))
        .into_element()
}

fn render_declarative_menu_popover_reactive(
    ctx: &StudioCtx,
    items: &[Value],
    ws_projects_path: Option<String>,
    open_sig: Signal<Option<String>>,
) -> AnyElement {
    let c = ctx.clone();
    let items_vec = items.to_vec();
    let active_submenu = signal(None::<String>);
    let hover_seq = Rc::new(Cell::new(0u64));
    effect(move || {
        if open_sig.get().is_none() && active_submenu.get_untracked().is_some() {
            active_submenu.set(None);
        }
    });
    dynamic(move || {
        let st = c.code_state.get();
        let _ = c.appearance_pref.get();
        let _ = c.developer_mode.get();
        let wb = c.workbench.get_untracked();
        let lf = c.link_full.get_untracked();
        let lfast = c.link_fast.get_untracked();
        let sc = c.scope_frame.get_untracked();
        let ui = c.ui_state.get_untracked();
        let dc = DataContext {
            code: &st,
            link_full: &lf,
            link_fast: &lfast,
            scope: &sc,
            ui: &ui,
            aliases: &wb["aliases"],
        };
        let ws_projects = ws_projects_path
            .as_deref()
            .map(|p| dc.rows(p))
            .unwrap_or_default();
        render_declarative_menu_popover(
            &c,
            &items_vec,
            ws_projects,
            open_sig,
            active_submenu,
            &hover_seq,
        )
    })
    .into_element()
}

fn natural_project_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < ab.len() && j < bb.len() {
        if ab[i].is_ascii_digit() && bb[j].is_ascii_digit() {
            let i_start = i;
            while i < ab.len() && ab[i] == b'0' {
                i += 1;
            }
            let i_nz = i;
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            let j_start = j;
            while j < bb.len() && bb[j] == b'0' {
                j += 1;
            }
            let j_nz = j;
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let ord = (i - i_nz)
                .cmp(&(j - j_nz))
                .then_with(|| ab[i_nz..i].cmp(&bb[j_nz..j]))
                .then_with(|| (i - i_start).cmp(&(j - j_start)));
            if !ord.is_eq() {
                return ord;
            }
        } else {
            let ord = ab[i].to_ascii_uppercase().cmp(&bb[j].to_ascii_uppercase());
            if !ord.is_eq() {
                return ord;
            }
            i += 1;
            j += 1;
        }
    }
    ab.len().cmp(&bb.len()).then_with(|| a.cmp(b))
}

fn project_category(item: &Value) -> Option<&'static str> {
    let mfr = item["manufacturer"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if mfr == "FFTAI" {
        return Some("FFTAI");
    }
    if mfr == "YITA" {
        return Some("YITA");
    }
    let stem = item["value"].as_str().unwrap_or("");
    let upper = stem.trim().to_ascii_uppercase();
    if upper == "FFTAI"
        || upper.starts_with("FFTAI_")
        || upper.starts_with("FFTAI-")
        || upper == "NEO"
        || upper.starts_with("NEO_")
        || upper.starts_with("NEO-")
    {
        Some("FFTAI")
    } else if upper == "YITA" || upper.starts_with("YITA_") || upper.starts_with("YITA-") {
        Some("YITA")
    } else {
        None
    }
}

fn group_workspace_projects(
    ws_projects: &[Value],
) -> (Vec<(&'static str, Vec<Value>)>, Vec<Value>) {
    let mut fftai = Vec::new();
    let mut yita = Vec::new();
    let mut others = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for item in ws_projects {
        let stem = item["value"].as_str().unwrap_or("");
        if !stem.is_empty() && !seen.insert(stem.to_ascii_lowercase()) {
            continue;
        }
        match project_category(item) {
            Some("FFTAI") => fftai.push(item.clone()),
            Some("YITA") => yita.push(item.clone()),
            _ => others.push(item.clone()),
        }
    }
    let sort_bucket = |bucket: &mut Vec<Value>| {
        bucket.sort_by(|lhs, rhs| {
            natural_project_cmp(
                lhs["value"].as_str().unwrap_or(""),
                rhs["value"].as_str().unwrap_or(""),
            )
        });
    };
    sort_bucket(&mut fftai);
    sort_bucket(&mut yita);
    sort_bucket(&mut others);
    if fftai.is_empty() && yita.is_empty() {
        return (Vec::new(), others);
    }
    let mut groups = Vec::new();
    if !fftai.is_empty() {
        groups.push(("FFTAI", fftai));
    }
    if !yita.is_empty() {
        groups.push(("YITA", yita));
    }
    if !others.is_empty() {
        groups.push(("其他", others));
    }
    (groups, Vec::new())
}

fn estimate_menu_text_width(text: &str) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { 7.5 } else { 12.5 })
        .sum::<f32>()
        .ceil()
}

fn declarative_menu_popover_width(items: &[Value], ws_projects: &[Value]) -> f32 {
    let mut width = 228.0_f32;
    for item in items {
        let lbl = item["label"].as_str().unwrap_or("");
        let sc = format_platform_shortcut(item["shortcut"].as_str().unwrap_or(""));
        if !lbl.is_empty() {
            let row_w = estimate_menu_text_width(lbl)
                + if sc.is_empty() {
                    0.0
                } else {
                    16.0 + estimate_menu_text_width(&sc)
                }
                + 52.0;
            width = width.max(row_w);
        }
    }
    for p in ws_projects {
        let stem = p["value"].as_str().unwrap_or("");
        let note = p["note"].as_str().unwrap_or("");
        let row_w = estimate_menu_text_width(stem)
            + if note.is_empty() {
                0.0
            } else {
                16.0 + estimate_menu_text_width(note)
            }
            + 72.0;
        width = width.max(row_w);
    }
    width.clamp(228.0, 360.0)
}

fn schedule_submenu_close(
    active_submenu: Signal<Option<String>>,
    hover_seq: &Rc<Cell<u64>>,
    ms: u64,
) {
    let seq = hover_seq.get().wrapping_add(1);
    hover_seq.set(seq);
    let seq_chk = Rc::clone(hover_seq);
    spawn(async move {
        nsh_core::element::timer(std::time::Duration::from_millis(ms)).await;
        if seq_chk.get() == seq {
            active_submenu.set(None);
        }
    });
}

fn workspace_project_row(
    ctx: &StudioCtx,
    p: &Value,
    cur_name: &str,
    open_sig: Signal<Option<String>>,
    active_submenu: Signal<Option<String>>,
) -> AnyElement {
    let stem = p["value"].as_str().unwrap_or("").to_owned();
    let note = p["note"].as_str().unwrap_or("").to_owned();
    let is_cur = stem == cur_name;
    let c_sw = ctx.clone();
    let s_cp = stem.clone();
    menu_row(&stem, &note, is_cur, true, move || {
        active_submenu.set(None);
        open_sig.set(None);
        if is_cur {
            return;
        }
        c_sw.confirm_or_run_unsaved_action(PendingUnsavedAction::OpenWorkspace(s_cp.clone()));
    })
}

#[allow(clippy::too_many_arguments)]
fn workspace_category_submenu_row(
    ctx: &StudioCtx,
    menu_ref: ElementRef,
    popover_w: f32,
    category: &'static str,
    projects: Vec<Value>,
    cur_name: &str,
    open_sig: Signal<Option<String>>,
    active_submenu: Signal<Option<String>>,
    hover: &Rc<SubmenuHoverState>,
    hover_seq: &Rc<Cell<u64>>,
) -> AnyElement {
    let row_ref = element_ref();
    let has_current = projects
        .iter()
        .any(|p| p["value"].as_str() == Some(cur_name));
    let project_count = projects.len();
    let count_label = project_count.to_string();
    let cat_open = category.to_owned();
    let cat_enter = category.to_owned();
    let cat_leave = category.to_owned();
    let cat_press = category.to_owned();
    let seq_enter = Rc::clone(hover_seq);
    let seq_leave = Rc::clone(hover_seq);
    let seq_press = Rc::clone(hover_seq);
    let seq_card_enter = Rc::clone(hover_seq);
    let seq_card_leave = Rc::clone(hover_seq);
    let hover_enter = Rc::clone(hover);
    let hover_leave = Rc::clone(hover);
    let hover_press = Rc::clone(hover);
    let hover_card_enter = Rc::clone(hover);
    let hover_card_leave = Rc::clone(hover);
    let hover_card_layout = Rc::clone(hover);
    let cur_owned = cur_name.to_owned();
    let ctx_sub = ctx.clone();

    let trigger = button()
        .element_ref(&row_ref)
        .role(AccessibilityRole::Menuitem)
        .app_class("transition-colors duration-100 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_1p5()
        .w_full()
        .min_w(px(0.0))
        .overflow_hidden()
        .px(px(6.0))
        .py(px(6.0))
        .rounded(px(6.5))
        .cursor(Cursor::Pointer)
        .bg(move || {
            if has_current {
                pal::brand_soft()
            } else if active_submenu.get().as_deref() == Some(category) {
                pal::HOVER_SURFACE
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .hover(move |h| {
            h.bg(if has_current {
                pal::brand_soft()
            } else {
                pal::HOVER_SURFACE
            })
        })
        .on_mouse_enter(move |e: &MouseEvent| {
            *hover_enter.hovered_category.borrow_mut() = Some(cat_enter.clone());
            let current = active_submenu.get_untracked();
            if current.as_deref() == Some(cat_enter.as_str()) {
                hover_enter.clear_pending();
                seq_enter.set(seq_enter.get().wrapping_add(1));
                return;
            }
            let col_x = e.position.x.0 + MENU_POPOVER_PAD_PX;
            if current.is_some() && hover_enter.advancing_toward_edge(col_x) {
                schedule_submenu_transition(
                    active_submenu,
                    &hover_enter,
                    &seq_enter,
                    Some(cat_enter.clone()),
                    SUBMENU_SAFE_GRACE_MS,
                );
                return;
            }
            hover_enter.clear_pending();
            seq_enter.set(seq_enter.get().wrapping_add(1));
            hover_enter.anchor.set(hover_enter.pointer.get());
            hover_enter
                .submenu_edge
                .set(Some(hover_enter.fallback_edge(project_count, popover_w)));
            active_submenu.set(Some(cat_enter.clone()));
        })
        .on_mouse_leave(move |_: &MouseEvent| {
            let mut hovered = hover_leave.hovered_category.borrow_mut();
            if hovered.as_deref() == Some(cat_leave.as_str()) {
                *hovered = None;
            }
            drop(hovered);
            if hover_leave.pending_target.borrow().is_none() {
                schedule_submenu_close(active_submenu, &seq_leave, SUBMENU_CLOSE_DELAY_MS);
            }
        })
        .on_press(move || {
            hover_press.clear_pending();
            seq_press.set(seq_press.get().wrapping_add(1));
            hover_press.anchor.set(hover_press.pointer.get());
            hover_press
                .submenu_edge
                .set(Some(hover_press.fallback_edge(project_count, popover_w)));
            active_submenu.set(Some(cat_press.clone()));
        })
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .gap_2()
                .child(
                    text(category.to_owned())
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_left()
                        .text_xs()
                        .font_weight(if has_current {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(
                    text(count_label)
                        .flex_shrink_0()
                        .text_right()
                        .text_size(px(11.0))
                        .app_class("tabular-nums")
                        .text_color(pal::TEXT_FAINT),
                ),
        )
        .child(
            view()
                .w(px(15.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("chevron-right", 12.5).text_color(if has_current {
                    pal::brand_ink()
                } else {
                    pal::TEXT_MUTED
                })),
        )
        .into_element();

    view()
        .w_full()
        .child(trigger)
        .child(when(
            move || active_submenu.get().as_deref() == Some(cat_open.as_str()),
            move || {
                let sub_w = declarative_menu_popover_width(&[], &projects);
                let mut list = view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .min_w(px(0.0))
                    .gap(px(2.0));
                for p in &projects {
                    list = list.child(workspace_project_row(
                        &ctx_sub,
                        p,
                        &cur_owned,
                        open_sig,
                        active_submenu,
                    ));
                }
                let seq_in = Rc::clone(&seq_card_enter);
                let seq_out = Rc::clone(&seq_card_leave);
                let hover_in = Rc::clone(&hover_card_enter);
                let hover_out = Rc::clone(&hover_card_leave);
                let hover_lay = Rc::clone(&hover_card_layout);
                let sub_ref = element_ref();
                overlay()
                    .anchor_beside(&row_ref, &menu_ref)
                    .placement(Placement::Right)
                    .align(Align::Start)
                    .offset(px(SUBMENU_OFFSET_PX))
                    .role(AccessibilityRole::Menu)
                    .on_cancel(move || active_submenu.set(None))
                    .on_mouse_enter(move |_: &MouseEvent| {
                        hover_in.clear_pending();
                        *hover_in.hovered_category.borrow_mut() = None;
                        seq_in.set(seq_in.get().wrapping_add(1));
                    })
                    .on_mouse_leave(move |_: &MouseEvent| {
                        hover_out.clear_pending();
                        schedule_submenu_close(active_submenu, &seq_out, SUBMENU_CLOSE_DELAY_MS);
                    })
                    .child(
                        view()
                            .element_ref(&sub_ref)
                            .on_layout(
                                move |_: &nsh_core::geometry::Bounds<
                                    nsh_core::geometry::Points,
                                >| {
                                    let hover_m = Rc::clone(&hover_lay);
                                    let m_ref = menu_ref;
                                    let s_ref = sub_ref;
                                    spawn(async move {
                                        let (Some(menu_m), Some(sub_m)) =
                                            (m_ref.measure().await, s_ref.measure().await)
                                        else {
                                            return;
                                        };
                                        let rel_left = sub_m.page.x.0 - menu_m.page.x.0;
                                        let rel_right = rel_left + sub_m.frame.size.width.0;
                                        let edge_x = if rel_left >= menu_m.frame.size.width.0 * 0.5
                                        {
                                            rel_left
                                        } else {
                                            rel_right
                                        };
                                        let top_y = sub_m.page.y.0 - menu_m.page.y.0;
                                        let bottom_y = top_y + sub_m.frame.size.height.0;
                                        hover_m.submenu_edge.set(Some(SubmenuEdge {
                                            edge_x,
                                            top_y,
                                            bottom_y,
                                        }));
                                    });
                                },
                            )
                            .app_class(crate::ui::theme::POPOVER_CLASS)
                            .flex()
                            .flex_col()
                            .w(px(sub_w))
                            .p(px(MENU_POPOVER_PAD_PX))
                            .rounded(px(10.0))
                            .bg(pal::POPOVER_BG)
                            .border_1()
                            .border_color(pal::control_border())
                            .child(
                                scroll()
                                    .w_full()
                                    .max_h(px(SUBMENU_MAX_HEIGHT_PX))
                                    .child(list),
                            ),
                    )
            },
        ))
        .into_element()
}

fn render_declarative_menu_popover(
    ctx: &StudioCtx,
    items: &[Value],
    ws_projects: &[Value],
    open_sig: Signal<Option<String>>,
    active_submenu: Signal<Option<String>>,
    hover_seq: &Rc<Cell<u64>>,
) -> AnyElement {
    let (grouped_projects, ungrouped_projects) = group_workspace_projects(ws_projects);
    let popover_w = declarative_menu_popover_width(items, &ungrouped_projects);
    let menu_ref = element_ref();
    let hover = Rc::new(SubmenuHoverState::default());
    hover.menu_width.set(popover_w);
    let hover_layout = Rc::clone(&hover);
    let hover_move = Rc::clone(&hover);
    let seq_move = Rc::clone(hover_seq);
    let mut col = view()
        .element_ref(&menu_ref)
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                hover_layout.menu_width.set(b.size.width.0);
            },
        )
        .on_mouse_move(move |e: &MouseEvent| {
            let point = (e.position.x.0, e.position.y.0);
            let prev = hover_move.pointer.replace(Some(point));
            let active = active_submenu.get_untracked();
            let pending = hover_move.pending_target.borrow().clone();
            if let Some(target) = pending {
                let Some(anchor) = hover_move.anchor.get() else {
                    hover_move.clear_pending();
                    seq_move.set(seq_move.get().wrapping_add(1));
                    active_submenu.set(target);
                    return;
                };
                let Some(edge) = hover_move.submenu_edge.get() else {
                    hover_move.clear_pending();
                    seq_move.set(seq_move.get().wrapping_add(1));
                    active_submenu.set(target);
                    return;
                };
                let moving_away = prev.is_some_and(|p| {
                    if edge.edge_x >= anchor.0 {
                        point.0 < p.0 - SUBMENU_TRIANGLE_MIN_ADVANCE_PX
                    } else {
                        point.0 > p.0 + SUBMENU_TRIANGLE_MIN_ADVANCE_PX
                    }
                });
                if !moving_away && submenu_safe_triangle_contains(anchor, point, edge) {
                    schedule_submenu_transition(
                        active_submenu,
                        &hover_move,
                        &seq_move,
                        target,
                        SUBMENU_SAFE_GRACE_MS,
                    );
                } else {
                    hover_move.clear_pending();
                    seq_move.set(seq_move.get().wrapping_add(1));
                    if target.is_none() {
                        hover_move.submenu_edge.set(None);
                        hover_move.anchor.set(None);
                    } else {
                        hover_move.anchor.set(Some(point));
                    }
                    active_submenu.set(target);
                }
            } else if active.is_some()
                && hover_move.hovered_category.borrow().as_deref() == active.as_deref()
            {
                hover_move.anchor.set(Some(point));
            }
        })
        .app_class(crate::ui::theme::POPOVER_CLASS)
        .flex()
        .flex_col()
        .w(px(popover_w))
        .p(px(MENU_POPOVER_PAD_PX))
        .gap(px(2.0))
        .rounded(px(10.0))
        .bg(pal::POPOVER_BG)
        .border_1()
        .border_color(pal::control_border());

    let dev_mode = ctx.developer_mode.get_untracked();
    let has_selectable_item = items.iter().any(|item| {
        (dev_mode || item["developerOnly"] != true)
            && matches!(
                item["onClick"]["action"].as_str(),
                Some("set_appearance" | "toggle_developer_mode")
            )
    });
    for item in items {
        if !dev_mode && item["developerOnly"] == true {
            continue;
        }
        if item["separator"].as_bool() == Some(true) {
            col = col.child(view().h(px(1.0)).my_1().bg(pal::BORDER));
            continue;
        }
        if let Some(hdr) = item["heading"].as_str() {
            col = col.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2p5()
                    .py_1()
                    .child(
                        text(hdr.to_owned())
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_MUTED),
                    )
                    .when(item["showVersion"] == true, |row| {
                        row.child(
                            text(format!("v{}", crate::ui::APP_VERSION))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::brand_ink()),
                        )
                    }),
            );
            continue;
        }
        let lbl = item["label"].as_str().unwrap_or("").to_owned();
        let mut sc = format_platform_shortcut(item["shortcut"].as_str().unwrap_or(""));
        let on_clk = item["onClick"].clone();
        let selected = match on_clk["action"].as_str() {
            Some("set_appearance") => {
                AppearanceMode::from_action_str(on_clk["mode"].as_str().unwrap_or("system"))
                    == ctx.appearance_pref.get_untracked()
            }
            Some("toggle_developer_mode") => {
                let enabled = ctx.developer_mode.get_untracked();
                if sc.is_empty() {
                    sc = if enabled { "已开启" } else { "已关闭" }.to_owned();
                }
                enabled
            }
            _ => false,
        };
        let c_act = ctx.clone();
        let seq_item = Rc::clone(hover_seq);
        let hover_item = Rc::clone(&hover);
        col = col.child(
            view()
                .w_full()
                .on_mouse_enter(move |e: &MouseEvent| {
                    *hover_item.hovered_category.borrow_mut() = None;
                    if active_submenu.get_untracked().is_some() {
                        let col_x = e.position.x.0 + MENU_POPOVER_PAD_PX;
                        if hover_item.advancing_toward_edge(col_x) {
                            schedule_submenu_transition(
                                active_submenu,
                                &hover_item,
                                &seq_item,
                                None,
                                SUBMENU_SAFE_GRACE_MS,
                            );
                        } else {
                            hover_item.clear_pending();
                            schedule_submenu_close(
                                active_submenu,
                                &seq_item,
                                SUBMENU_ITEM_LEAVE_CLOSE_MS,
                            );
                        }
                    }
                })
                .child(menu_row(
                    &lbl,
                    &sc,
                    selected,
                    has_selectable_item,
                    move || {
                        active_submenu.set(None);
                        open_sig.set(None);
                        c_act.execute_action(&on_clk, Value::Null, None);
                    },
                )),
        );
    }

    if !ws_projects.is_empty() {
        col = col.child(view().h(px(1.0)).my_1().bg(pal::BORDER)).child(
            view().px(px(6.0)).pt(px(4.0)).pb(px(2.0)).child(
                text("工作区工程")
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            ),
        );
        let cur_name = ctx.code_state.get_untracked()["projectName"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        if !grouped_projects.is_empty() {
            let mut cat_list = view()
                .flex()
                .flex_col()
                .w_full()
                .min_w(px(0.0))
                .gap(px(2.0));
            for (category, projects) in grouped_projects {
                cat_list = cat_list.child(workspace_category_submenu_row(
                    ctx,
                    menu_ref,
                    popover_w,
                    category,
                    projects,
                    &cur_name,
                    open_sig,
                    active_submenu,
                    &hover,
                    hover_seq,
                ));
            }
            col = col.child(cat_list);
        } else {
            let mut proj_list = view()
                .flex()
                .flex_col()
                .w_full()
                .min_w(px(0.0))
                .gap(px(2.0));
            for p in &ungrouped_projects {
                proj_list = proj_list.child(workspace_project_row(
                    ctx,
                    p,
                    &cur_name,
                    open_sig,
                    active_submenu,
                ));
            }
            col = col.child(scroll().w_full().max_h(px(180.0)).child(proj_list));
        }
    }

    col.into_element()
}

pub(super) fn render_window_menu_popover(
    ctx: &StudioCtx,
    on_close: impl Fn() + Clone + 'static,
) -> AnyElement {
    let c = ctx.clone();
    dynamic(move || {
        let wb = c.workbench.get();
        let ws_id = c.active_workspace.get();
        let layouts = c.dock_layouts.get();
        let ws_spec = wb["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&ws_id)));

        let mut col = view()
            .app_class(crate::ui::theme::POPOVER_CLASS)
            .flex()
            .flex_col()
            .w(px(228.0))
            .p_1p5()
            .gap_0p5()
            .rounded_lg()
            .bg(pal::POPOVER_BG)
            .border_1()
            .border_color(pal::BORDER_STRONG);

        let mut panels = ws_spec
            .map(|w| crate::ui::workbench::panels::dock_panels(&wb, w))
            .unwrap_or_default();
        if panels.is_empty() {
            let target_dock_ws = wb["workspaces"]
                .as_array()
                .and_then(|arr| arr.iter().find(|w| w["kind"].as_str() == Some("dock_area")))
                .and_then(|w| w["id"].as_str())
                .unwrap_or("operate")
                .to_owned();
            let c_go = c.clone();
            let cls = on_close.clone();
            col = col.child(menu_row(
                "切换到运行视图",
                "",
                false,
                false,
                move || {
                    cls();
                    c_go.active_workspace.set(target_dock_ws.clone());
                },
            ));
            return col.into_element();
        }

        let ws_spec = ws_spec.unwrap();
        let cur_layout = layouts.get(&ws_id);
        if let Some(layout) = cur_layout {
            for pid in collect_layout_panels(layout) {
                if !panels.iter().any(|panel| panel["id"] == pid)
                    && let Some(title) = c.history_scope_title(&pid).or_else(|| {
                        crate::ui::workbench::panels::dynamic_title(
                            &panels,
                            &pid,
                            &c.scope_buf.borrow(),
                            &c.link_fast.get_untracked(),
                        )
                    })
                {
                    panels.push(json!({"id":pid,"icon":"scope","title":title}));
                }
            }
        }
        let mut grid = view().flex().flex_col().w_full().gap_1();
        for pair in panels.chunks(2) {
            let mut row = view().flex().flex_row().w_full().gap_1();
            for panel in pair {
                let pid = panel["id"].as_str().unwrap_or("").to_owned();
                let title = panel["title"].as_str().unwrap_or(&pid);
                let icon = panel["icon"].as_str().unwrap_or("window-panels");
                let shown = cur_layout.is_some_and(|l| layout_has_panel(l, &pid));
                let closable = panel["closable"] != false;
                let area = c.dock_ref;
                let target = c.clone();
                let pid_click = pid.clone();
                row = row.child(window_menu_item(icon, title, Some(shown), move || {
                    if shown && closable {
                        if let Some(api) = area.api::<DockAreaApi>() {
                            api.remove_panel(PanelId::new(pid_click.clone()));
                        }
                    } else {
                        target.focus_or_open_dock_panel(None, &pid_click);
                    }
                }));
            }
            if pair.len() == 1 {
                row = row.child(view().flex_1());
            }
            grid = grid.child(row);
        }
        col = col
            .w(px(304.))
            .p_2()
            .gap_1()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px_1()
                    .py_1()
                    .child(
                        text("面板")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .when(
                        crate::ui::workbench::panels::find(&wb, "oscilloscope", &ws_id)
                            .is_some_and(|scope| scope.workspace == ws_id),
                        |header| {
                            let target = c.clone();
                            let close = on_close.clone();
                            header.child(action_btn(
                                "新建示波器",
                                Some("plus"),
                                BtnTone::Outline,
                                false,
                                move || {
                                    close();
                                    target.open_scope_panel();
                                },
                            ))
                        },
                    ),
            )
            .child(view().h(px(1.)).my_1().bg(pal::BORDER))
            .child(scroll().w_full().max_h(px(274.)).child(grid));
        let mut first = true;
        for preset in ws_spec["presets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["showInMenu"] != false)
        {
            if first {
                col = col.child(view().h(px(1.)).my_1().bg(pal::BORDER));
                first = false;
            }
            let id = preset["id"].as_str().unwrap_or("").to_owned();
            let title = preset["title"].as_str().unwrap_or(&id).to_owned();
            let target = c.clone();
            let ws = ws_id.clone();
            let close = on_close.clone();
            col = col.child(window_menu_item("rotate-ccw", &title, None, move || {
                close();
                target.apply_dock_preset(&ws, &id);
            }));
        }

        col.into_element()
    })
    .into_element()
}

fn window_menu_item(
    icon: &str,
    label: &str,
    shown: Option<bool>,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let active = shown == Some(true);
    button()
        .selected(active)
        .app_class("transition-all duration-100 ease-out active:scale-[0.98]")
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .when(shown.is_some(), |b| b.flex_1().min_w(px(0.)))
        .when(shown.is_none(), |b| b.w_full())
        .h(px(30.))
        .px_2()
        .rounded(px(6.))
        .cursor(Cursor::Pointer)
        .bg(if active {
            pal::RAISED_BG
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|h| h.bg(pal::HOVER_SURFACE))
        .on_press(on_click)
        .child(icon_svg(icon, 13.).text_color(pal::TEXT_MUTED))
        .child(
            text(label.to_owned())
                .flex_1()
                .truncate()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if shown == Some(false) {
                    pal::TEXT_MUTED
                } else {
                    pal::TEXT_PRIMARY
                }),
        )
        .when(active, |b| {
            b.child(icon_svg("check", 13.).text_color(pal::brand_ink()))
        })
        .into_element()
}

fn format_platform_shortcut(shortcut: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        shortcut.to_owned()
    }
    #[cfg(not(target_os = "macos"))]
    {
        shortcut
            .replace('⌘', "Ctrl+")
            .replace('⌥', "Alt+")
            .replace('⇧', "Shift+")
    }
}

fn menu_row(
    label: &str,
    shortcut: &str,
    selected: bool,
    check_slot: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let lbl = label.to_owned();
    let sc = shortcut.to_owned();
    button()
        .app_class("transition-colors duration-100 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_1p5()
        .w_full()
        .min_w(px(0.0))
        .overflow_hidden()
        .px(px(6.0))
        .py(px(6.0))
        .rounded(px(6.5))
        .cursor(Cursor::Pointer)
        .bg(if selected {
            pal::brand_soft()
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(move |h| {
            h.bg(if selected {
                pal::brand_soft()
            } else {
                pal::HOVER_SURFACE
            })
        })
        .on_press(on_click)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .gap_2()
                .child(
                    text(lbl)
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_left()
                        .text_xs()
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(pal::TEXT_PRIMARY),
                )
                .when(!sc.is_empty(), |v| {
                    v.child(
                        text(sc)
                            .flex_shrink_0()
                            .text_right()
                            .text_size(px(11.0))
                            .text_color(pal::TEXT_FAINT),
                    )
                }),
        )
        .when(check_slot, |r| {
            r.child(
                view()
                    .w(px(15.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selected, |v| {
                        v.child(icon_svg("check", 12.5).text_color(pal::brand_ink()))
                    }),
            )
        })
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Core, MountItem,
        element::Root,
        geometry::{Edges, Points},
    };
    use std::cell::Cell;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct TitlebarLayoutProps {}

    #[component]
    fn TitlebarLayoutTest(_props: TitlebarLayoutProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let compact_search = signal(false);
        let compact = signal(TopbarCompact::default());
        let win_area = Edges {
            top: Points(62.0),
            right: Points(147.0),
            bottom: Points::ZERO,
            left: Points::ZERO,
        };
        let insets = titlebar_control_insets(win_area);
        view()
            .flex()
            .flex_col()
            .size_full()
            .pt_2()
            .px_2()
            .child(render_titlebar_shell(
                move || insets,
                compact_search,
                compact,
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(text("NEO_75H_KW").text_sm())
                    .into_element(),
                view()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .child(text("连接设置").text_xs())
                    .into_element(),
            ))
    }

    #[test]
    fn titlebar_control_insets_stay_bounded_and_right_toolbar_aligns_right() {
        assert_eq!(
            titlebar_control_insets(Edges {
                top: Points(62.0),
                right: Points(147.0),
                bottom: Points::ZERO,
                left: Points::ZERO,
            }),
            (0.0, 139.0)
        );
        assert_eq!(
            titlebar_control_insets(Edges {
                top: Points(54.0),
                right: Points::ZERO,
                bottom: Points::ZERO,
                left: Points(78.0),
            }),
            (70.0, 0.0)
        );
        assert_eq!(titlebar_control_insets(Edges::default()), (0.0, 0.0));

        let viewport_w = 1600.0_f32;
        let mut core = Core::new(ApproxTextEngine, Size::new(px(viewport_w), px(120.0)));
        core.mount_root(&Root::new::<TitlebarLayoutTest>(
            TitlebarLayoutProps::default,
        ));
        let mount = core.commit().unwrap();

        let mut left_x = None;
        let mut right_edge = None;
        for item in &mount.items {
            let MountItem::Text { id, text, .. } = item else {
                continue;
            };
            let bounds = core.measure(*id).unwrap();
            match text.text.as_str() {
                "NEO_75H_KW" => left_x = Some(bounds.page.x.0),
                "连接设置" => right_edge = Some(bounds.page.x.0 + bounds.frame.size.width.0),
                _ => {}
            }
        }

        let left_x = left_x.expect("left title measured");
        let right_edge = right_edge.expect("right toolbar measured");
        assert!(left_x < 40.0, "left title should stay on left: {left_x}");
        let expected_right = viewport_w - 160.0;
        assert!(
            (right_edge - expected_right).abs() < 4.0,
            "right toolbar should align flush to right inset (~{expected_right}), got {right_edge}"
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct NarrowFullTitlebarProps {}

    #[component]
    fn NarrowFullTitlebarTest(
        _props: NarrowFullTitlebarProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let wb = json!({
            "aliases": {},
            "topbar": {
                "projectLabel": "{{$code/projectName}}",
                "menus": [
                    {"id": "project", "title": "工程", "items": []},
                    {"id": "build", "title": "构建", "items": []},
                    {"id": "appearance", "title": "外观", "items": []},
                    {"id": "settings", "title": "设置", "items": []},
                    {"id": "help", "title": "帮助", "items": []}
                ],
                "transport": {
                    "valuePath": "$link/transport",
                    "options": [
                        {"value": "debugger", "label": "调试器"},
                        {"value": "ethernet", "label": "以太网"},
                        {"value": "can", "label": "CAN"},
                        {"value": "serial", "label": "串口"}
                    ],
                    "onChange": {}
                },
                "connectButton": {
                    "connectedPath": "$link/connected",
                    "connectLabel": "连接设备",
                    "disconnectLabel": "断开设备",
                    "onClick": {}
                },
                "settingsButton": {
                    "label": "连接设置",
                    "icon": "settings",
                    "popover": {}
                }
            },
            "workspaces": []
        });
        let ctx = StudioCtx::new_headless(wb, true);
        ctx.code_state
            .set(Rc::new(json!({"projectName": "NEO_80E_GaN_FLYROUN_5010"})));
        ctx.link_fast.set(Rc::new(
            json!({"transport": "debugger", "connected": false}),
        ));
        let compact_search = signal(false);
        let compact = signal(TopbarCompact::default());
        let insets = titlebar_control_insets(Edges {
            top: Points(62.0),
            right: Points(147.0),
            bottom: Points::ZERO,
            left: Points::ZERO,
        });
        view()
            .flex()
            .flex_col()
            .size_full()
            .pt_2()
            .px_2()
            .child(render_titlebar_shell(
                move || insets,
                compact_search,
                compact,
                render_inline_menubar_and_title(&ctx),
                render_right_toolbar_strip(&ctx, compact_search, compact),
            ))
    }

    #[test]
    fn narrow_titlebar_collapses_controls_and_clears_window_caption_inset() {
        for viewport_w in [1020.0_f32, 920.0] {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(viewport_w), px(120.0)));
            core.mount_root(&Root::new::<NarrowFullTitlebarTest>(
                NarrowFullTitlebarProps::default,
            ));
            let mut all_items = core.commit().unwrap().items;
            for _ in 0..4 {
                let mut events = Vec::new();
                core.take_events(&mut events);
                if events.is_empty() {
                    break;
                }
                for ev in events {
                    if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                        core.component_event(id, kind, &payload);
                    }
                }
                if let Some(batch) = core.commit() {
                    all_items.extend(batch.items);
                }
            }

            let caption_guard_x = viewport_w - 8.0 - 139.0;
            let mut saw_jlink = false;
            let mut saw_connect = false;
            let mut title_right = None;
            let mut connect_left = None;
            for item in &all_items {
                if let MountItem::Text { id, text, .. } = item
                    && let Some(b) = core.measure(*id)
                {
                    let right = b.page.x.0 + b.frame.size.width.0;
                    assert!(
                        right <= caption_guard_x + 1.0,
                        "width={viewport_w}: text {:?} right {right} intrudes on window caption area (> {caption_guard_x})",
                        text.text
                    );
                    assert!(
                        !matches!(text.text.as_str(), "以太网" | "CAN" | "串口" | "连接设置"),
                        "width={viewport_w}: {:?} should have collapsed in narrow titlebar",
                        text.text
                    );
                    match text.text.as_str() {
                        "调试器" => saw_jlink = true,
                        "连接设备" => {
                            saw_connect = true;
                            connect_left = Some(b.page.x.0);
                        }
                        s if s.starts_with("NEO_80E") => title_right = Some(right),
                        _ => {}
                    }
                }
            }
            assert!(
                saw_jlink && saw_connect,
                "width={viewport_w}: missing core controls"
            );
            if let (Some(tr), Some(cl)) = (title_right, connect_left) {
                assert!(
                    tr < cl - 80.0,
                    "width={viewport_w}: project title right {tr} overlaps right toolbar (connect_left={cl})"
                );
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct MenuRowLayoutProps {}

    #[component]
    fn MenuRowLayoutTest(_props: MenuRowLayoutProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let projects = vec![
            json!({"value": "NEO_80E", "note": "STM32H745"}),
            json!({"value": "NEO_80E_GaN_FLYROUN_5010", "note": "STM32H745"}),
        ];
        let w = declarative_menu_popover_width(&[], &projects);
        view()
            .flex()
            .flex_col()
            .w(px(w))
            .p(px(4.0))
            .child(menu_row(
                "NEO_80E_GaN_FLYROUN_5010",
                "STM32H745",
                true,
                true,
                || {},
            ))
            .child(menu_row(
                "NEO_80E_GaN_FLYROUN_5010_EXTRA_LONG_CUSTOM_PROJECT_NAME",
                "HPM5E31",
                false,
                true,
                || {},
            ))
    }

    #[test]
    fn menu_row_separates_long_project_name_from_mcu_note() {
        let projects = vec![json!({"value": "NEO_80E_GaN_FLYROUN_5010", "note": "STM32H745"})];
        let popover_w = declarative_menu_popover_width(&[], &projects);
        assert!(popover_w > 260.0 && popover_w <= 360.0, "got {popover_w}");

        let mut core = Core::new(ApproxTextEngine, Size::new(px(500.0), px(200.0)));
        core.mount_root(&Root::new::<MenuRowLayoutTest>(MenuRowLayoutProps::default));
        let mount = core.commit().unwrap();

        let bounds_for = |needle: &str| {
            mount
                .items
                .iter()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. } if text.text == needle => {
                        Some(core.measure(*id).unwrap())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing text {needle}"))
        };

        let name = bounds_for("NEO_80E_GaN_FLYROUN_5010");
        let mcu = bounds_for("STM32H745");
        assert!(
            name.page.x.0 + name.frame.size.width.0 + 4.0 <= mcu.page.x.0,
            "project name overlaps mcu note: name=({}, {}), mcu=({}, {})",
            name.page.x.0,
            name.frame.size.width.0,
            mcu.page.x.0,
            mcu.frame.size.width.0
        );
        assert!(
            mcu.page.x.0 + mcu.frame.size.width.0 <= popover_w,
            "mcu note clipped past popover width {popover_w}: {}",
            mcu.page.x.0 + mcu.frame.size.width.0
        );

        let long_name = bounds_for("NEO_80E_GaN_FLYROUN_5010_EXTRA_LONG_CUSTOM_PROJECT_NAME");
        let long_mcu = bounds_for("HPM5E31");
        assert!(
            long_name.page.x.0 + long_name.frame.size.width.0 + 4.0 <= long_mcu.page.x.0,
            "truncated long project name overlaps mcu note"
        );
        assert!(
            long_mcu.page.x.0 + long_mcu.frame.size.width.0 <= popover_w,
            "mcu note clipped on long row"
        );
        let sel_right = mcu.page.x.0 + mcu.frame.size.width.0;
        let unsel_right = long_mcu.page.x.0 + long_mcu.frame.size.width.0;
        assert!(
            (sel_right - unsel_right).abs() < 1.0,
            "right note should align across selected ({sel_right}) and unselected ({unsel_right}) rows"
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct GroupedMenuProps {}

    #[component]
    fn GroupedMenuTest(_props: GroupedMenuProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let ctx = StudioCtx::new_headless(json!({}), true);
        ctx.code_state
            .set(Rc::new(json!({"projectName": "YITA_100P_C"})));
        let items = vec![
            json!({"label": "打开工程...", "shortcut": "⌘O", "onClick": {}}),
            json!({"label": "保存工程", "shortcut": "⌘S", "onClick": {}}),
        ];
        let projects = vec![
            json!({"value": "NEO_125E", "note": "STM32H745"}),
            json!({"value": "NEO_45E", "note": "STM32H745"}),
            json!({"value": "YITA_122P_C", "note": "HPM5E3Y"}),
            json!({"value": "YITA_100P_C", "note": "HPM5E3Y"}),
            json!({"value": "YITA_50P_C", "note": "HPM5E3Y"}),
        ];
        let open_sig = signal(Some("project".to_owned()));
        let active_sub = signal(Some("YITA".to_owned()));
        let hover_seq = Rc::new(Cell::new(0u64));
        view()
            .flex()
            .flex_row()
            .items_start()
            .p(px(16.0))
            .child(render_declarative_menu_popover(
                &ctx, &items, &projects, open_sig, active_sub, &hover_seq,
            ))
    }

    #[test]
    fn workspace_projects_group_into_neo_and_yita_and_flyout_to_the_right() {
        let projects = vec![
            json!({"value": "NEO_125E", "note": "STM32H745"}),
            json!({"value": "NEO_45E", "note": "STM32H745"}),
            json!({"value": "YITA_122P_C", "note": "HPM5E3Y"}),
            json!({"value": "YITA_100P_C", "note": "HPM5E3Y"}),
            json!({"value": "YITA_50P_C", "note": "HPM5E3Y"}),
        ];
        let (groups, ungrouped) = group_workspace_projects(&projects);
        assert!(ungrouped.is_empty());
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "FFTAI");
        assert_eq!(groups[0].1[0]["value"], "NEO_45E");
        assert_eq!(groups[0].1[1]["value"], "NEO_125E");
        assert_eq!(groups[1].0, "YITA");
        assert_eq!(groups[1].1[0]["value"], "YITA_50P_C");
        assert_eq!(groups[1].1[1]["value"], "YITA_100P_C");
        assert_eq!(groups[1].1[2]["value"], "YITA_122P_C");

        let mut core = Core::new(ApproxTextEngine, Size::new(px(900.0), px(500.0)));
        core.mount_root(&Root::new::<GroupedMenuTest>(GroupedMenuProps::default));
        let mut all_items = core.commit().unwrap().items;
        for _ in 0..4 {
            let mut events = Vec::new();
            core.take_events(&mut events);
            if events.is_empty() {
                break;
            }
            for ev in events {
                if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                    core.component_event(id, kind, &payload);
                }
            }
            if let Some(batch) = core.commit() {
                all_items.extend(batch.items);
            }
        }

        let bounds_for = |needle: &str| {
            all_items
                .iter()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. } if text.text == needle => core.measure(*id),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing text {needle}"))
        };
        assert!(
            !all_items
                .iter()
                .any(|item| matches!(item, MountItem::Text { text, .. } if text.text == "NEO_45E")),
            "unhovered NEO submenu items must remain collapsed"
        );
        let yita_cat = bounds_for("YITA");
        let yita_50 = bounds_for("YITA_50P_C");
        let yita_100 = bounds_for("YITA_100P_C");
        let yita_122 = bounds_for("YITA_122P_C");
        assert!(
            yita_50.page.x.0 > yita_cat.page.x.0 + 180.0,
            "YITA submenu should fly out to the right of main menu: cat_x={}, sub_x={}",
            yita_cat.page.x.0,
            yita_50.page.x.0
        );
        assert!(yita_50.page.y.0 < yita_100.page.y.0 && yita_100.page.y.0 < yita_122.page.y.0);
    }

    #[test]
    fn submenu_safe_triangle_protects_diagonal_path_and_switches_on_vertical() {
        let right_edge = SubmenuEdge {
            edge_x: 232.0,
            top_y: 106.0,
            bottom_y: 420.0,
        };
        let anchor = (70.0, 120.0);
        assert!(submenu_safe_triangle_contains(
            anchor,
            (95.0, 148.0),
            right_edge
        ));
        assert!(submenu_safe_triangle_contains(
            anchor,
            (180.0, 260.0),
            right_edge
        ));
        assert!(!submenu_safe_triangle_contains(
            anchor,
            (70.0, 148.0),
            right_edge
        ));
        assert!(!submenu_safe_triangle_contains(
            anchor,
            (60.0, 148.0),
            right_edge
        ));
        assert!(!submenu_safe_triangle_contains(
            anchor,
            (80.0, 440.0),
            right_edge
        ));

        let left_edge = SubmenuEdge {
            edge_x: -4.0,
            top_y: 106.0,
            bottom_y: 420.0,
        };
        let left_anchor = (160.0, 120.0);
        assert!(submenu_safe_triangle_contains(
            left_anchor,
            (120.0, 160.0),
            left_edge
        ));
        assert!(!submenu_safe_triangle_contains(
            left_anchor,
            (160.0, 160.0),
            left_edge
        ));
    }
}
