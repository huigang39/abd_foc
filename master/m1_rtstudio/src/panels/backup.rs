use super::*;
use crate::ui::{
    theme::pal,
    widgets::{
        BtnTone, action_btn, action_btn_fixed, choice_bar_reactive, dropdown_select, empty_state,
        empty_state_warning, estimate_action_btn_width, page_header_bar, readonly_dropdown,
        search_filter_box, sidebar_toggle_btn,
    },
};
use nsh_base::{PopoverEvent, popover};
use nsh_core::element::blocking;
use std::cell::Cell;
use std::time::Duration;

type Device = (i64, Option<u64>);

fn device(link: &Value) -> Option<Device> {
    if link["connected"] != true {
        return None;
    }
    Some((
        link["deviceSessionId"].as_i64()?,
        link["diagnostics"]["sample"]["boot"].as_u64(),
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Offline,
    Waiting,
    Unavailable,
    Failed,
    Ready(Device),
}

fn source(fast: &Value, full: &Value) -> Source {
    let Some(d) = device(fast) else {
        return Source::Offline;
    };
    if full["connected"] != true || full["deviceSessionId"].as_i64() != Some(d.0) {
        return Source::Waiting;
    }
    match full["sdoSource"].as_str() {
        Some("firmware") => Source::Ready(d),
        Some("profile" | "unsupported") => Source::Unavailable,
        Some("failed") => Source::Failed,
        _ => Source::Waiting,
    }
}

#[derive(Clone, Copy)]
struct Cache {
    source: Memo<Source>,
    pages: [Signal<Rc<Value>>; 3],
    groups: [Signal<String>; 3],
    layers: [Signal<String>; 3],
    loading: Signal<Option<usize>>,
    erasing: Signal<bool>,
    request: Signal<Option<(usize, Option<String>)>>,
    selected: Signal<usize>,
}

fn region_label(index: usize) -> &'static str {
    match index {
        0 => "参数区",
        1 => "校准区",
        _ => "日志区",
    }
}

impl Cache {
    fn get(ctx: &StudioCtx) -> Self {
        ctx.app_owner
            .run(use_context::<Cache>)
            .expect("backup bound at startup")
    }

    fn read(&self, index: usize, sequence: Option<String>) {
        if self.loading.get_untracked().is_none()
            && !self.erasing.get_untracked()
            && matches!(self.source.get_untracked(), Source::Ready(_))
        {
            self.request.set(Some((index, sequence)));
        }
    }

    fn erase(self, ctx: &StudioCtx, index: usize) {
        if self.erasing.get_untracked() || self.loading.get_untracked().is_some() {
            return;
        }
        let fast = ctx.link_fast.get_untracked();
        if fast["transport"] != "debugger" || fast["enabled"] == true {
            return;
        }
        let was_connected = fast["connected"] == true;
        let device_sn = fast["deviceSn"].clone();
        let label = region_label(index);
        let Some(updates) = ctx.start_job(
            "device.erase_backup",
            "job:erase_backup",
            format!("正在擦除{label}..."),
        ) else {
            return;
        };
        self.erasing.set(true);
        let orch = ctx.orch.clone();
        let ctx_task = ctx.clone();
        ctx.spawn_task(async move {
            let result = blocking(move || {
                let erased =
                    orch.run_job("device.erase_backup", json!({"region": index}), &updates)?;
                let state = if was_connected {
                    let _ = updates.send(crate::ui::cli_client::JobUpdate {
                        percent: 96,
                        detail: "擦除完成, 正在重新连接设备...".into(),
                    });
                    let connect_params = if device_sn.is_string() {
                        json!({"deviceSn": device_sn})
                    } else {
                        json!({})
                    };
                    let reconnected = orch.call("rtlink", "device.connect", connect_params);
                    match reconnected {
                        Ok(v) if v["connected"] == true => orch
                            .call("rtlink", "device.query", json!({}))
                            .ok()
                            .or(Some(v)),
                        _ => orch.call("rtlink", "device.query", json!({})).ok(),
                    }
                } else {
                    erased.get("state").filter(|v| v.is_object()).cloned()
                };
                Ok::<_, String>((erased, state))
            })
            .await;
            self.erasing.set(false);
            match result {
                Ok(Ok((erased, state))) => {
                    let msg = erased["message"]
                        .as_str()
                        .unwrap_or("分区已擦除")
                        .to_owned();
                    if let Some(full) = state {
                        let reconnected = full["connected"] == true;
                        ctx_task.apply_rtlink_payload(full, None);
                        if !was_connected || reconnected {
                            ctx_task.finish_job(
                                "job:erase_backup",
                                "success",
                                &format!("已擦除{label}"),
                                msg,
                            );
                        } else {
                            ctx_task.finish_job(
                                "job:erase_backup",
                                "warning",
                                &format!("已擦除{label}, 请手动重新连接"),
                                msg,
                            );
                        }
                    } else {
                        ctx_task.finish_job(
                            "job:erase_backup",
                            "success",
                            &format!("已擦除{label}"),
                            msg,
                        );
                    }
                }
                Ok(Err(err)) => ctx_task.finish_job(
                    "job:erase_backup",
                    "danger",
                    &format!("擦除{label}失败"),
                    err,
                ),
                Err(_) => ctx_task.finish_job(
                    "job:erase_backup",
                    "danger",
                    &format!("擦除{label}失败"),
                    "擦除任务异常退出",
                ),
            }
        });
    }

    async fn load(self, ctx: &StudioCtx, attached: Device, index: usize, sequence: Option<String>) {
        if self.source.get_untracked() != Source::Ready(attached) {
            return;
        }
        self.loading.set(Some(index));
        let orch = ctx.orch.clone();
        let args = json!({"session":attached.0,"region":index,"sequence":sequence});
        let result=blocking(move || {
            let call=||orch.call("rtlink","sdo.history",args.clone());
            let mut reply=call();
            for delay in [80,160,320] {
                if !matches!(&reply,Err(error) if error.contains("设备正在读写") || error.contains("设备正忙")) {break;}
                std::thread::sleep(Duration::from_millis(delay));
                reply=call();
            }
            reply
        }).await;
        if self.source.get_untracked() != Source::Ready(attached) {
            return;
        }
        let next = match result {
            Ok(Ok(value)) if value["region"] == index && value["rows"].is_array() => value,
            Ok(Err(error)) => json!({"error":error}),
            _ => json!({"error":"读取备份失败, 请重新读取"}),
        };
        self.pages[index].set(Rc::new(next));
    }
}

pub(super) fn bind(ctx: &StudioCtx) {
    let fast = ctx.link_fast;
    let full = ctx.link_full;
    let source = computed(move || source(&fast.get(), &full.get()));
    let cache = Cache {
        source,
        pages: std::array::from_fn(|_| signal(Rc::new(Value::Null))),
        groups: std::array::from_fn(|_| signal("全部".to_owned())),
        layers: std::array::from_fn(|_| signal("全部".to_owned())),
        loading: signal(None),
        erasing: signal(false),
        request: signal(None),
        selected: signal(0),
    };
    ctx.app_owner.run(|| provide_context(cache));
    let ctx = ctx.clone();
    let last_session = Cell::new(None::<i64>);
    effect(move || {
        let state = source.get();
        cache.request.set(None);
        cache.loading.set(None);
        let clear_pages = match state {
            Source::Ready((sid, _)) => last_session.replace(Some(sid)) != Some(sid),
            Source::Waiting => false,
            Source::Offline | Source::Unavailable | Source::Failed => {
                last_session.set(None);
                true
            }
        };
        if clear_pages {
            for page in cache.pages {
                page.set(Rc::new(Value::Null));
            }
            for grp in cache.groups {
                grp.set("全部".to_owned());
            }
            for lyr in cache.layers {
                lyr.set("全部".to_owned());
            }
        }
        let Source::Ready(attached) = state else {
            return;
        };
        let init = ctx.clone();
        let first = cache.selected.get_untracked();
        cache.loading.set(Some(first));
        spawn(async move {
            for i in [first, (first + 1) % 3, (first + 2) % 3] {
                cache.load(&init, attached, i, None).await;
            }
            if source.get_untracked() == Source::Ready(attached) {
                cache.loading.set(None);
            }
        });
        let manual = ctx.clone();
        effect(move || {
            let Some((i, seq)) = cache.request.get() else {
                return;
            };
            let manual = manual.clone();
            cache.loading.set(Some(i));
            spawn(async move {
                cache.load(&manual, attached, i, seq).await;
                if source.get_untracked() == Source::Ready(attached) {
                    cache.loading.set(None);
                    cache.request.set(None);
                }
            });
        });
    });
}

pub(super) fn snapshot(ctx: &StudioCtx) -> Value {
    let cache = Cache::get(ctx);
    let parts = cache.pages.map(|page| {
        let data = page.get_untracked();
        json!({"sequence":data["sequence"],"count":data["rows"].as_array().map(Vec::len),
            "issues":data["issues"],"error":data["error"]})
    });
    json!({"regions":parts,"loading":cache.loading.get_untracked(),"selected":cache.selected.get_untracked()})
}

pub(super) fn render(ctx: &StudioCtx, _: &Value) -> AnyElement {
    let cache = Cache::get(ctx);
    let region = cache.selected;
    let query = signal(String::new());
    let confirm_erase = signal(None::<usize>);
    let erase_ctx = ctx.clone();
    let fast = ctx.link_fast;
    let can_erase_link = computed(move || {
        let link = fast.get();
        link["transport"] == "debugger" && link["enabled"] != true
    });
    let bar = page_header_bar()
        .child(sidebar_toggle_btn(ctx, "backup", "分组栏"))
        .child(choice_bar_reactive(
            move || region.get().to_string(),
            &[("0", "参数区"), ("1", "校准区"), ("2", "日志区")],
            true,
            false,
            move |key| {
                if let Ok(id @ 0..=2) = key.parse::<usize>()
                    && region.get_untracked() != id
                {
                    query.set(String::new());
                    confirm_erase.set(None);
                    region.set(id);
                }
            },
        ))
        .child(view().w(px(185.0)).flex_shrink_0().child(dynamic(move || {
            let i = region.get();
            let data = cache.pages[i].get();
            let options = versions(&data);
            if options.is_empty() {
                return readonly_dropdown(&Value::Null, &[], "暂无版本", 185.);
            }
            let latest = data["versions"][0]["sequence"].clone();
            if cache.loading.get().is_some() {
                return readonly_dropdown(&data["sequence"], &options, "选择版本", 185.);
            }
            dropdown_select(
                &data["sequence"],
                &options,
                "选择版本",
                185.,
                move |v| {
                    if let Some(seq) = v.as_str() {
                        cache.read(i, (latest != seq).then(|| seq.to_owned()));
                    }
                },
            )
        })))
        .child(view().flex_1().min_w(px(140.)).child(search_filter_box(
            query,
            "搜索名称, 分组或索引",
            30.0,
            "backup",
            None,
        )))
        .child({
            let read_w = estimate_action_btn_width(&["读取", "读取中..."], true, false);
            dynamic(move || {
                let loading = cache.loading.get().is_some();
                let erasing = cache.erasing.get();
                action_btn_fixed(
                    read_w,
                    if loading { "读取中..." } else { "读取" },
                    Some("upload"),
                    BtnTone::Outline,
                    loading || erasing || !matches!(cache.source.get(), Source::Ready(_)),
                    move || {
                        confirm_erase.set(None);
                        cache.read(region.get_untracked(), None);
                    },
                )
            })
        })
        .child({
            let erase_w = estimate_action_btn_width(&["擦除", "擦除中..."], true, false);
            popover()
                .open(move || {
                    let i = region.get();
                    let loading = cache.loading.get().is_some();
                    let erasing = cache.erasing.get();
                    let busy_job = erase_ctx.active_job.get().is_some();
                    let can_erase = !loading && !erasing && !busy_job && can_erase_link.get();
                    confirm_erase.get() == Some(i) && can_erase
                })
                .placement(Placement::Bottom)
                .align(Align::End)
                .offset(px(6.0))
                .on_open_change(move |ev: &PopoverEvent| {
                    if let PopoverEvent::OpenChange(false, _) = ev {
                        confirm_erase.set(None);
                    }
                })
                .trigger(dynamic(move || {
                    let i = region.get();
                    let loading = cache.loading.get().is_some();
                    let erasing = cache.erasing.get();
                    let busy_job = erase_ctx.active_job.get().is_some();
                    let can_erase = !loading && !erasing && !busy_job && can_erase_link.get();
                    action_btn_fixed(
                        erase_w,
                        if erasing { "擦除中..." } else { "擦除" },
                        Some("trash"),
                        BtnTone::Danger,
                        !can_erase,
                        move || {
                            if confirm_erase.get_untracked() == Some(i) {
                                confirm_erase.set(None);
                            } else {
                                confirm_erase.set(Some(i));
                            }
                        },
                    )
                }))
                .child(dynamic(move || {
                    let i = region.get();
                    let c = erase_ctx.clone();
                    view()
                        .app_class("shadow-lg")
                        .flex()
                        .flex_col()
                        .w(px(236.0))
                        .p_3()
                        .gap_2p5()
                        .rounded(px(10.0))
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .child(
                            text(format!("确定擦除{}备份? 此操作不可恢复", region_label(i)))
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap_1p5()
                                .child(action_btn(
                                    "取消",
                                    None,
                                    BtnTone::Outline,
                                    false,
                                    move || confirm_erase.set(None),
                                ))
                                .child(action_btn(
                                    format!("确认擦除{}", region_label(i)),
                                    Some("trash"),
                                    BtnTone::Danger,
                                    false,
                                    move || {
                                        confirm_erase.set(None);
                                        cache.erase(&c, i);
                                    },
                                )),
                        )
                        .into_element()
                }))
        });
    let ctx = ctx.clone();
    let compute_body_mode = move || {
        let i = region.get();
        let v = cache.pages[i].get();
        let has_rows = v["rows"].as_array().is_some_and(|rows| !rows.is_empty());
        match cache.source.get() {
            Source::Offline => Err((
                "unlink",
                "未连接设备, 请先连接设备查看备份记录".to_owned(),
                false,
            )),
            Source::Unavailable => Err(("database", "当前连接不支持设备备份".to_owned(), false)),
            Source::Failed => Err((
                "triangle-alert",
                "未能读取 SDO, 请在 SDO 页重新读取".to_owned(),
                true,
            )),
            Source::Waiting if !has_rows => {
                Err(("loader-circle", "等待读取 SDO...".to_owned(), false))
            }
            Source::Waiting | Source::Ready(_) => {
                if v.is_null() {
                    Err(("loader-circle", "正在读取备份...".to_owned(), false))
                } else if let Some(err) = v["error"].as_str() {
                    Err(("triangle-alert", err.to_owned(), true))
                } else if !has_rows {
                    if let Some(w) = issue_message(&v) {
                        Err(("triangle-alert", w, true))
                    } else {
                        Err(("archive", empty_message(i, &v).to_owned(), false))
                    }
                } else {
                    Ok(i)
                }
            }
        }
    };
    let body_mode = signal(nsh_core::element::untracked(&compute_body_mode));
    effect(move || {
        let next = compute_body_mode();
        if body_mode.get_untracked() != next {
            body_mode.set(next);
        }
    });
    let c_issue_toast = ctx.clone();
    let last_backup_issue = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    effect(move || {
        let msg = match body_mode.get() {
            Ok(i) => issue_message(&cache.pages[i].get()).unwrap_or_default(),
            Err(_) => String::new(),
        };
        let mut prev = last_backup_issue.borrow_mut();
        if msg != *prev {
            *prev = msg.clone();
            if !msg.is_empty() {
                c_issue_toast.push_keyed_toast(
                    "backup-partition-issue",
                    "warning",
                    "备份分区提示",
                    msg,
                );
            }
        }
    });
    view()
        .flex()
        .flex_col()
        .size_full()
        .min_h(px(0.))
        .bg(pal::app_bg())
        .child(bar)
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .child(dynamic(move || match body_mode.get() {
                    Err((icon, msg, warn)) => {
                        if warn {
                            empty_state_warning(icon, msg)
                        } else {
                            empty_state(icon, msg)
                        }
                    }
                    Ok(i) => {
                        let page_sig = cache.pages[i];
                        view()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h(px(0.))
                            .w_full()
                            .child(crate::ui::renderer::render_backup_table(
                                &ctx,
                                page_sig,
                                cache.groups[i],
                                cache.layers[i],
                                query,
                                "configure",
                            ))
                            .into_element()
                    }
                })),
        )
        .into_element()
}

fn empty_message(region: usize, data: &Value) -> &'static str {
    if region != 0 {
        return "该分区暂无记录";
    }
    let historical = data["sequence"].is_string()
        && data["versions"][0]["sequence"].is_string()
        && data["sequence"] != data["versions"][0]["sequence"];
    if historical {
        "该版本暂无覆盖记录 (使用固件默认参数)"
    } else {
        "暂无覆盖记录 (当前使用固件默认参数)"
    }
}

fn issue_message(data: &Value) -> Option<String> {
    let n = data["invalid"].as_u64().unwrap_or_default();
    if n == 0 {
        return None;
    }
    let issues = data["issues"].as_array().map_or(&[][..], Vec::as_slice);
    let empty = data["versions"].as_array().is_none_or(|v| v.is_empty());
    let unknown = issues.iter().any(|v| v["code"] == 2);
    if data["region"] == 1 && empty && unknown {
        return Some(
            "校准区存在不兼容数据, 已只读保护, 无法写入新的校准结果; 请擦除该分区后重试".into(),
        );
    }
    if data["region"] == 2 && empty && unknown {
        return Some(
            "日志区存在不兼容数据, 已只读保护, 暂无可读取的日志, 且无法写入新日志; 请擦除该分区后重试"
                .into(),
        );
    }
    let mut reasons = Vec::new();
    for issue in issues {
        if let Some(reason) = issue["reason"].as_str()
            && !reasons.contains(&reason)
        {
            reasons.push(reason);
        }
    }
    let detail = if reasons.is_empty() {
        String::new()
    } else {
        format!(" ({})", reasons.join(", "))
    };
    Some(format!("已跳过 {n} 个无效记录槽{detail}"))
}

fn versions(v: &Value) -> Vec<Value> {
    v["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, slot)| {
            let seq = slot["sequence"].as_str()?;
            let latest = if i == 0 { " · 最新" } else { "" };
            Some(json!({"value":seq,"label":format!("版本 {seq}{latest}")}))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_data_is_scoped_to_a_live_boot_and_versions_keep_exact_ids() {
        let mut link =
            json!({"connected":true,"deviceSessionId":77,"diagnostics":{"sample":{"boot":11}}});
        let first = device(&link).unwrap();
        link["diagnostics"]["sample"]["boot"] = json!(12);
        assert_ne!(device(&link), Some(first));
        link["connected"] = json!(false);
        assert_eq!(device(&link), None);
        let doc = json!({"versions":[{"sequence":"9007199254741001"},{"sequence":"42"}]});
        let options = versions(&doc);
        assert_eq!(options[0]["value"], "9007199254741001");
        assert!(options[0]["label"].as_str().unwrap().contains("最新"));
        assert_eq!(options[1]["label"], "版本 42");
        let mut full = json!({"connected":true,"deviceSessionId":77,"sdoSource":"pending"});
        link["connected"] = json!(true);
        assert_eq!(source(&link, &full), Source::Waiting);
        full["sdoSource"] = json!("firmware");
        assert_eq!(source(&link, &full), Source::Ready((77, Some(12))));
        link["deviceSessionId"] = json!(78);
        assert_eq!(source(&link, &full), Source::Waiting);
        let old = json!({"region":2,"versions":[],"invalid":2,"issues":[{"code":2}]});
        assert!(issue_message(&old).unwrap().contains("只读"));
        let mut cal = json!({"region":1,"versions":[],"invalid":16,"issues":[{"code":2}]});
        assert!(
            issue_message(&cal)
                .unwrap()
                .contains("无法写入新的校准结果")
        );
        cal["versions"] = json!([{"sequence":1}]);
        assert!(!issue_message(&cal).unwrap().contains("只读"));
        cal["versions"] = json!([]);
        cal["issues"][0]["code"] = json!(3);
        assert!(!issue_message(&cal).unwrap().contains("只读"));
        assert!(issue_message(&json!({"invalid":0})).is_none());
        assert_eq!(
            empty_message(0, &json!({"versions":[],"sequence":null})),
            "暂无覆盖记录 (当前使用固件默认参数)"
        );
        assert_eq!(
            empty_message(
                0,
                &json!({"versions":[{"sequence":"5"},{"sequence":"4"}],"sequence":"5"})
            ),
            "暂无覆盖记录 (当前使用固件默认参数)"
        );
        assert_eq!(
            empty_message(
                0,
                &json!({"versions":[{"sequence":"5"},{"sequence":"4"}],"sequence":"4"})
            ),
            "该版本暂无覆盖记录 (使用固件默认参数)"
        );
        assert_eq!(empty_message(1, &json!({"versions":[]})), "该分区暂无记录");
        assert_eq!(empty_message(2, &json!({"versions":[]})), "该分区暂无记录");
    }
}
