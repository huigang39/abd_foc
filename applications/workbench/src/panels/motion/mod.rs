use super::*;
use nsh_core::element::canvas;
use rtstudio_ui::{
    canvas_plot::{WavePreviewCurve, paint_multi_waveform_preview_canvas},
    format::format_range_bounds,
    state::{live_switch, sdo},
    theme::{dark, pal},
    widgets::{
        BtnTone, action_btn, action_btn_flex, dropdown_select, num_input_box, readonly_dropdown,
        section_card, tabs_bar_reactive, toggle, value_slider_box_opts,
    },
};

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
        .child(command_card(ctx, block["switch"].clone()))
        .child(tuning::panel(ctx, &block["tuning"]))
        .into_element()
}

fn command_card(ctx: &StudioCtx, switch: Value) -> AnyElement {
    let input_mode = signal("manual".to_owned());
    let wave_ch = signal("target".to_owned());
    let draft = manual::Draft::new();
    let preview_w = signal(240.0_f32);

    let fast = ctx.link_fast;
    let full = ctx.link_full;
    let connected = computed(move || fast.get()["connected"] == true);
    let meta_memo = computed(move || Rc::new(MotionMeta::read(&full.get(), connected.get())));
    let c = ctx.clone();
    dynamic(move || {
        let meta = meta_memo.get();
        let is_conn = meta.is_conn;
        let eff_mode = &meta.eff_mode;
        let mode_opts = &meta.mode_opts;
        let wave_running = meta.waveforms["running"] == true;

        let c_zero = c.clone();
        let hdr_right = Some(action_btn(
            "归零",
            None,
            BtnTone::Outline,
            !is_conn,
            move || {
                draft.reset();
                if wave_running {
                    c_zero.call_rtlink("waveform.toggle", json!({"running": false}), None);
                }
                c_zero.call_rtlink(
                    "control.write",
                    json!({
                        "writes": {
                            "rxpdo.target": 0.0,
                            "rxpdo.velocity_ff": 0.0,
                            "rxpdo.torque_ff": 0.0
                        },
                        "log": "目标与前馈已归零"
                    }),
                    None,
                );
            },
        ));

        let mode_ctrl = if !is_conn {
            readonly_dropdown(eff_mode, mode_opts, "选择控制模式", 0.)
        } else {
            let c_mode = c.clone();
            dropdown_select(eff_mode, mode_opts, "选择控制模式", 0.0, move |v| {
                draft.reset();
                c_mode.call_rtlink(
                    "control.write",
                    json!({
                        "writes": {
                            "rxpdo.mode": v,
                            "rxpdo.target": 0.0,
                            "rxpdo.velocity_ff": 0.0,
                            "rxpdo.torque_ff": 0.0
                        }
                    }),
                    None,
                );
            })
        };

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
                    .gap_1()
                    .child(
                        text("控制模式")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(switches::render(&c, &switch)),
            )
            .child(mode_ctrl);

        let mode_tabs = tabs_bar_reactive(
            move || input_mode.get(),
            &[("manual", "手动"), ("waveform", "波形")],
            false,
            true,
            move |m| input_mode.set(m),
        );

        let c = c.clone();
        let sub_body = dynamic(move || {
            if input_mode.get() == "waveform" {
                waveform::render(&c, &meta, wave_ch, preview_w)
            } else {
                manual::render(&c, &meta, draft)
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
    })
    .into_element()
}
