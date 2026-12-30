use super::*;
use crate::ui::widgets::section_card_with_toc;

pub(super) fn render_card_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let raw_title = block["title"].as_str().unwrap_or("").to_owned();
    let actions = block["headerActions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let badge_spec = block["headerBadge"].clone();
    let toggle_spec = block["enableToggle"].clone();
    let children = block["children"].as_array().cloned().unwrap_or_default();

    if toggle_spec.is_object() {
        let val_path = toggle_spec["valuePath"].as_str().unwrap_or("").to_owned();
        let true_val = if toggle_spec.get("trueValue").is_some() {
            toggle_spec["trueValue"].clone()
        } else {
            json!(true)
        };
        let false_val = if toggle_spec.get("falseValue").is_some() {
            toggle_spec["falseValue"].clone()
        } else {
            json!(false)
        };
        let on_chg = toggle_spec["onChange"].clone();
        let needs_fast = path_needs_fast_link(&val_path);
        let c_memo = ctx.clone();
        let tv_memo = true_val.clone();
        let state_memo = computed(move || {
            with_tracked_data(&c_memo, needs_fast, false, |dc| {
                let cv = dc.resolve(&val_path);
                let is_on = cv == tv_memo || cv.as_bool() == Some(true);
                let t = if raw_title.contains("{{") {
                    dc.interpolate(&raw_title)
                } else {
                    raw_title.clone()
                };
                (is_on, t)
            })
        });
        let is_on_memo = computed(move || state_memo.get().0);
        let c_tog = ctx.clone();
        let act_cp = on_chg;
        let tv = true_val;
        let fv = false_val;
        let hdr_right = Some(enable_select_reactive(
            move || is_on_memo.get(),
            92.0,
            || false,
            move |next| {
                let out_v = if next { tv.clone() } else { fv.clone() };
                c_tog.execute_action(&act_cp, out_v, None);
            },
        ));
        let c = ctx.clone();
        let saved_toc = use_context::<PageTocRegistry>();
        let saved_cols = use_context::<PageParamColumns>();
        let body = dynamic(move || {
            if let Some(ref t) = saved_toc {
                provide_context(t.clone());
            }
            if let Some(ref cols) = saved_cols {
                provide_context(cols.clone());
            }
            let is_on = is_on_memo.get();
            let mut body = view().flex().flex_col().w_full().gap_3();
            for ch in &children {
                if is_on {
                    body = body.child(render_block(&c, ch));
                } else {
                    let locked_ch = mark_block_readonly(ch);
                    body = body.child(render_block(&c, &locked_ch));
                }
            }
            body.into_element()
        })
        .into_element();
        return section_card_reactive(
            move || state_memo.get().1,
            hdr_right,
            body,
            move || is_on_memo.get(),
        );
    }

    let raw_right = block["rightText"].as_str().unwrap_or("").to_owned();
    let header_right = if block["headerControl"].is_object() {
        Some(render_block(ctx, &block["headerControl"]))
    } else if !actions.is_empty() {
        let mut r = view().flex().flex_row().items_center().gap_1p5();
        for a in actions {
            r = r.child(render_button_spec(ctx, &a));
        }
        Some(r.into_element())
    } else if badge_spec.is_object() {
        let c_b = ctx.clone();
        Some(
            dynamic(move || {
                with_tracked_data(&c_b, false, false, |dc| {
                    let cnt = badge_spec["countPath"]
                        .as_str()
                        .and_then(|p| dc.resolve(p).as_u64())
                        .unwrap_or(0);
                    if cnt == 0 && badge_spec["hideWhenZero"] == true {
                        view().into_element()
                    } else if cnt == 0 {
                        let lbl = badge_spec["zeroLabel"].as_str().unwrap_or("0");
                        status_badge(lbl, "success")
                    } else {
                        let tpl = badge_spec["nonZeroTemplate"].as_str().unwrap_or("!");
                        status_badge(dc.interpolate(tpl), "danger")
                    }
                })
            })
            .into_element(),
        )
    } else if !raw_right.is_empty() {
        let c_rt = ctx.clone();
        Some(
            dynamic(move || {
                let txt = with_tracked_data(&c_rt, false, false, |dc| dc.interpolate(&raw_right));
                text(txt)
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_MUTED)
                    .into_element()
            })
            .into_element(),
        )
    } else {
        children
            .iter()
            .find_map(|ch| {
                (ch["kind"] == "data_table")
                    .then(|| ch["detailCardsPath"].as_str())
                    .flatten()
            })
            .map(|cards_path| render_table_details_toggle(ctx, cards_path))
    };

    let mut body = view().flex().flex_col().w_full().gap_3();
    for ch in &children {
        body = body.child(render_block(ctx, ch));
    }

    let title = if raw_title.contains("{{") {
        ctx.with_data_untracked(|dc| dc.interpolate(&raw_title))
    } else {
        raw_title
    };
    let toc_group = block["tocGroup"].as_str().map(str::to_owned);
    let toc_title = block["tocTitle"].as_str().map(str::to_owned);

    section_card_with_toc(
        move || title.clone(),
        toc_group,
        toc_title,
        header_right,
        body.into_element(),
        || true,
    )
}

pub(super) fn render_grid_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mut g = view().flex().flex_row().flex_wrap().w_full().gap_3();
    if let Some(children) = block["children"].as_array() {
        for ch in children {
            g = g.child(render_block(ctx, ch));
        }
    }
    g.into_element()
}

pub(super) fn render_row_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mut r = view().flex().flex_row().items_center().w_full().gap_2();
    if let Some(children) = block["children"].as_array() {
        for ch in children {
            r = r.child(render_block(ctx, ch));
        }
    }
    r.into_element()
}

pub(super) fn render_stack_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mut s = view().flex().flex_col().w_full().gap_3();
    if let Some(children) = block["children"].as_array() {
        for ch in children {
            s = s.child(render_block(ctx, ch));
        }
    }
    s.into_element()
}
