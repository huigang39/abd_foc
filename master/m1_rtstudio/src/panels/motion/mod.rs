use super::*;
use crate::ui::{
    canvas_plot::{WavePreviewCurve, paint_multi_waveform_preview_canvas},
    format::format_range_bounds,
    state::{live_switch, sdo},
    theme::{dark, icon_svg, pal},
    widgets::{
        BtnTone, Segment, action_btn, action_btn_flex, choice_or_dropdown_select,
        dropdown_select_plain_with_commit, readonly_dropdown, section_card, segment_tabs,
        tabs_bar_reactive, toggle_reactive, value_slider_box_opts,
        value_slider_box_with_commit_mode,
    },
};
use nsh_base::button;
use nsh_core::element::canvas;

mod manual;
mod model;
mod switches;
mod tuning;
mod waveform;
use model::MotionMeta;

pub(super) fn render(ctx: &StudioCtx, block: &Value) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_3()
        .child(command_card(ctx, switches::configs(block)))
        .child(tuning::panel(ctx, &block["tuning"]))
        .into_element()
}

fn reset_command(ctx: &StudioCtx, selected_mode: Option<Value>) {
    let state = ctx.link_fast.get_untracked();
    ctx.call_rtlink(
        "pdo.zero",
        json!({"expectedMode":state["effectiveMode"], "deviceSessionId":state["deviceSessionId"],
               "mode":selected_mode}),
        None,
    );
}

fn command_card(ctx: &StudioCtx, switches: Vec<Value>) -> AnyElement {
    let input_mode = ctx.motion_input_mode;
    let wave_ch = ctx.motion_wave_channel;
    let draft = manual::Draft::new();
    let preview_w = signal(240.0_f32);

    let fast = ctx.link_fast;
    let full = ctx.link_full;
    let reset = computed(move || {
        let state = fast.get();
        (
            state["connected"] == true,
            state["deviceSessionId"].as_i64(),
            state["effectiveMode"].as_i64(),
            state["motionResetRevision"].as_u64(),
        )
    });
    effect(move || {
        let (connected, _, _, _) = reset.get();
        if connected {
            draft.sync(&fast.get_untracked()["rxpdoValues"]);
        }
    });
    let connected = computed(move || fast.get()["connected"] == true);
    let meta_memo = computed(move || Rc::new(MotionMeta::read(&full.get(), connected.get())));
    let mode_ctrl_memo = computed(move || {
        let m = meta_memo.get();
        (m.is_conn, m.eff_mode.clone(), m.mode_opts.clone())
    });

    let c_zero = ctx.clone();
    let hdr_right = Some(
        dynamic(move || {
            let is_conn = connected.get();
            let c_z = c_zero.clone();
            action_btn(
                "归零",
                Some("target"),
                BtnTone::Outline,
                !is_conn,
                move || reset_command(&c_z, None),
            )
        })
        .into_element(),
    );

    let c_mode_wrap = ctx.clone();
    let mode_ctrl = dynamic(move || {
        let (is_conn, eff_mode, mode_opts) = mode_ctrl_memo.get();
        if !is_conn {
            readonly_dropdown(&eff_mode, &mode_opts, "选择控制模式", 0.)
        } else {
            let c_mode = c_mode_wrap.clone();
            dropdown_select_plain_with_commit(
                &eff_mode,
                &mode_opts,
                "选择控制模式",
                0.0,
                false,
                move |v| {
                    reset_command(&c_mode, Some(v));
                },
            )
        }
    });

    let mode_field = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_1()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_2()
                .child(
                    text("控制模式")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(switches::render_row(ctx, &switches)),
        )
        .child(mode_ctrl);

    let is_asc = computed(move || meta_memo.get().is_asc);
    let mode_tabs = dynamic(move || {
        if is_asc.get() {
            return view().into_element();
        }
        tabs_bar_reactive(
            move || input_mode.get(),
            &[("manual", "手动"), ("waveform", "波形")],
            false,
            true,
            move |m| input_mode.set(m),
        )
    });

    let c_body = ctx.clone();
    let sub_body = dynamic(move || {
        if !is_asc.get() && input_mode.get() == "waveform" {
            waveform::render(&c_body, meta_memo, wave_ch, preview_w)
        } else {
            let c_man = c_body.clone();
            dynamic(move || manual::render(&c_man, &meta_memo.get(), draft)).into_element()
        }
    });

    let body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_3()
        .child(mode_field)
        .child(mode_tabs)
        .child(sub_body)
        .into_element();

    section_card("指令", "", hdr_right, body)
}
