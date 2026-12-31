use super::*;

fn boot_addresses(plan: &Value) -> Option<[(&'static str, String); 2]> {
    let base = plan["imageBase"].as_u64()?;
    if let Some(expected) = plan["expectedEntry"].as_u64() {
        let offset = expected.checked_sub(base)?;
        Some([
            ("镜像基址", format!("0x{base:08X}")),
            ("入口偏移", format!("+0x{offset:X}")),
        ])
    } else {
        let reset = plan["entry"].as_u64().map(|entry| format!("0x{entry:08X}"));
        Some([
            (
                if plan["bootVectorAddress"].is_number() {
                    "镜像基址"
                } else {
                    "向量表"
                },
                format!("0x{base:08X}"),
            ),
            ("复位入口", reset.unwrap_or_else(|| "编译后显示".into())),
        ])
    }
}

#[test]
fn boot_addresses_follow_the_fresh_image_and_distinguish_hpm_offsets() {
    let stm = boot_addresses(&json!({"imageBase":0x08080000,"entry":0x08080365})).unwrap();
    assert_eq!(stm[0].1, "0x08080000");
    assert_eq!(stm[1].1, "0x08080365");
    let stale = boot_addresses(&json!({"imageBase":0x08040000})).unwrap();
    assert_eq!(stale[1].1, "编译后显示");
    let hpm =
        boot_addresses(&json!({"imageBase":0x8000d000u64,"expectedEntry":0x80010000u64})).unwrap();
    assert_eq!(hpm[1].1, "+0x3000");
    assert!(boot_addresses(&Value::Null).is_none());
}

pub(super) fn render_boot_details(ctx: &StudioCtx) -> AnyElement {
    let code = ctx.code_state;
    dynamic(move || {
        let state = code.get();
        let env = &state["buildEnv"];
        if env["bootMode"] == "external"
            && let Some(addresses) = boot_addresses(&state["flashPlan"])
        {
            let mut row = view()
                .flex()
                .flex_row()
                .flex_wrap()
                .flex_grow(2.)
                .min_w(px(160.))
                .gap_3();
            for (label, value) in addresses {
                row = row.child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(148.))
                        .gap_1()
                        .child(
                            text(label)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(
                            view().flex().items_center().h(px(30.)).child(
                                text(value)
                                    .text_sm()
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_PRIMARY),
                            ),
                        ),
                );
            }
            return row.into_element();
        }
        let summary = env["bootSummary"].as_str().unwrap_or_default();
        if summary.is_empty() {
            return view().into_element();
        }
        text(summary.to_owned())
            .text_xs()
            .text_color(if env["bootMode"] == "external" {
                pal::WARNING
            } else {
                pal::TEXT_SECONDARY
            })
            .into_element()
    })
    .into_element()
}

pub(super) fn render_env_checks_grid_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items_path = block["itemsPath"]
        .as_str()
        .unwrap_or("$code/buildEnv/envChecks")
        .to_owned();
    let c = ctx.clone();
    dynamic(move || {
        with_tracked_data(&c, false, false, |dc| {
            let mut row = view().flex().flex_row().flex_wrap().w_full().gap_2();
            for item in dc.rows(&items_path) {
                let name = item["name"].as_str().unwrap_or("").to_owned();
                let status = item["status"].as_str().unwrap_or("").to_owned();
                let ready = item["ready"].as_bool().unwrap_or(true);
                row = row.child(
                    view()
                        .app_class(crate::ui::theme::SUBCARD_HOVER_CLASS)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .flex_1()
                        .min_w(px(140.0))
                        .px_3()
                        .py_2p5()
                        .rounded_md()
                        .bg(pal::card_subtle())
                        .border_1()
                        .border_color(pal::BORDER)
                        .hover(|h| h.border_color(pal::brand_border()).bg(pal::CARD_HOVER_BG))
                        .child(
                            text(name)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(status)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if ready { pal::SUCCESS } else { pal::WARNING }),
                        ),
                );
            }
            row.into_element()
        })
    })
    .into_element()
}

fn component_check(checked: bool, enabled: bool, toggle: impl Fn() + 'static) -> AnyElement {
    let control = view()
        .app_class("transition-all duration-150 ease-out active:scale-90")
        .w(px(17.))
        .h(px(17.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(if checked {
            pal::primary_border()
        } else {
            pal::control_border()
        })
        .bg(if checked {
            pal::primary()
        } else {
            pal::POPOVER_BG
        })
        .when(checked, |v| {
            v.child(
                view()
                    .app_class(
                        "transition-transform ease-spring-[560,32] starting:scale-75 flex items-center justify-center",
                    )
                    .child(icon_svg("check", 13.).text_color(pal::primary_fg())),
            )
        });
    if enabled {
        control
            .cursor(Cursor::Pointer)
            .on_press(toggle)
            .into_element()
    } else {
        control.opacity(0.35).into_element()
    }
}

fn component_versions(item: &Value) -> Vec<Value> {
    let mut options = vec![json!({
        "value":"current", "label":item["installed"],
        "note": if item["ready"] == true { "当前" } else { "" }
    })];
    let saved = item["versions"].as_array().map_or(&[][..], Vec::as_slice);
    if item["available"] == true
        && item["id"] != "app"
        && !saved.iter().any(|v| v["latest"] == true)
    {
        options.push(json!({"value":"online","label":item["version"],"note":"在线"}));
    }
    options.extend_from_slice(saved);
    options
}

#[test]
fn component_picker_distinguishes_current_saved_and_online_versions() {
    let mut item = json!({"id":"codebase","ready":true,"available":true,
        "installed":"2.8.0","version":"2.8.1",
        "versions":[{"value":"saved","label":"2.7.0+225c33a","note":"已安装"}]});
    let options = component_versions(&item);
    assert_eq!(options[0]["note"], "当前");
    assert_eq!(options[1]["value"], "online");
    assert_eq!(options[2]["label"], "2.7.0+225c33a");
    item["versions"][0] = json!({"value":"cached","label":"2.8.1","latest":true});
    let options = component_versions(&item);
    assert_eq!(options.len(), 2);
    assert_eq!(options[1]["value"], "cached");
}

pub(super) fn render_component_updates(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items = block["itemsPath"].as_str().unwrap_or_default().to_owned();
    let c = ctx.clone();
    let selection = signal(std::collections::BTreeSet::<String>::new());
    let targets = signal(std::collections::BTreeMap::<String, String>::new());
    dynamic(move || {
        with_tracked_data(&c, false, false, |dc| {
            let entries = dc.rows(&items);
            if entries.is_empty() {
                return view().into_element();
            }
            let jobs = c.component_jobs.get();
            let busy = c.active_job.get().is_some();
            let locked = busy && jobs.running.is_empty();
            let picked = targets.get();
            let eligible = |row: &Value| {
                let id = row["id"].as_str().unwrap_or_default();
                row["available"] == true
                    && row["id"] != "app"
                    && !locked
                    && jobs.status(id).is_none()
                    && !picked.get(id).is_some_and(|key| {
                        row["versions"]
                            .as_array()
                            .is_some_and(|list| list.iter().any(|v| v["value"] == key.as_str()))
                    })
            };
            let chosen = selection.get();
            let selectable = entries
                .iter()
                .filter(|r| eligible(r) && r["local"] != true)
                .filter_map(|r| r["id"].as_str().map(str::to_owned))
                .collect::<Vec<_>>();
            let checked = !selectable.is_empty() && selectable.iter().all(|k| chosen.contains(k));
            let batch = entries
                .iter()
                .filter(|r| eligible(r) && chosen.contains(r["id"].as_str().unwrap_or_default()))
                .map(|r| json!({"component":r["id"]}))
                .collect::<Vec<_>>();
            let apply = c.clone();
            let install = if jobs.running.is_empty() {
                "安装所选"
            } else {
                "加入队列"
            };
            let status = if jobs.running.is_empty() {
                String::new()
            } else {
                format!(
                    "安装中 {}  ·  排队 {}",
                    jobs.running.len(),
                    jobs.queued.len()
                )
            };
            let batch_btn_w =
                estimate_action_btn_width(&["安装所选 (99)", "加入队列 (99)"], true, false);
            let mut list = view().flex().flex_col().w_full().gap_2().child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .child(component_check(
                        checked,
                        !selectable.is_empty(),
                        move || {
                            selection.update(|set| {
                                for k in &selectable {
                                    if checked {
                                        set.remove(k);
                                    } else {
                                        set.insert(k.clone());
                                    }
                                }
                            });
                        },
                    ))
                    .child(
                        text("全选")
                            .flex_shrink_0()
                            .text_sm()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(
                        text(status)
                            .flex_1()
                            .min_w(px(0.0))
                            .whitespace_nowrap()
                            .truncate()
                            .text_xs()
                            .text_color(pal::TEXT_MUTED),
                    )
                    .child(action_btn_fixed(
                        batch_btn_w,
                        format!("{install} ({})", batch.len()),
                        Some("download"),
                        BtnTone::Primary,
                        batch.is_empty(),
                        move || {
                            selection.set(Default::default());
                            apply.install_components(batch.clone());
                        },
                    )),
            );
            let installed_updater = crate::ui::extension::current()
                .updates
                .and_then(|u| (u.installed_base)())
                .is_some();
            for item in entries {
                let available = item["available"] == true;
                if item["id"] == "app" && (!available || installed_updater) {
                    continue;
                }
                let name = item["label"].as_str().unwrap_or_default().to_owned();
                let installed = item["installed"].as_str().unwrap_or_default();
                let version = item["version"].as_str().unwrap_or_default();
                let size = item["size"].as_u64().unwrap_or(0) as f64 / 1048576.0;
                let ready = item["ready"] == true;
                let id = item["id"].as_str().unwrap_or_default().to_owned();
                let pending = jobs.status(&id);
                let disabled = locked || pending.is_some();
                let mut actions = view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_1p5();
                let options = component_versions(item);
                let selected = picked
                    .get(&id)
                    .map(String::as_str)
                    .filter(|key| options.iter().any(|v| v["value"] == *key))
                    .unwrap_or("current");
                let local_switch = !matches!(selected, "current" | "online");
                let pick_id = id.clone();
                let picker = if item["id"] == "app" {
                    text(installed.to_owned())
                        .text_xs()
                        .text_color(pal::TEXT_SECONDARY)
                        .into_element()
                } else if busy || options.len() == 1 {
                    crate::ui::widgets::readonly_dropdown(
                        &json!(selected),
                        &options,
                        "选择版本",
                        180.,
                    )
                } else {
                    crate::ui::widgets::dropdown_select(
                        &json!(selected),
                        &options,
                        "选择版本",
                        180.,
                        move |v| {
                            let Some(key) = v.as_str() else { return };
                            targets.update(|map| {
                                if key == "current" {
                                    map.remove(&pick_id);
                                } else {
                                    map.insert(pick_id.clone(), key.to_owned());
                                }
                            });
                            if !matches!(key, "current" | "online") {
                                selection.update(|set| {
                                    set.remove(&pick_id);
                                });
                            }
                        },
                    )
                };
                if item["id"] != "app" {
                    let picker = c.clone();
                    let target = id.clone();
                    actions = actions.child(view().flex().flex_col().w(px(82.)).child(action_btn(
                        "离线安装",
                        None,
                        BtnTone::Outline,
                        disabled,
                        move || {
                            picker.pick_component_files(target.clone());
                        },
                    )));
                }
                let action = if local_switch {
                    let switch = c.clone();
                    let key = id.clone();
                    let version_id = selected.to_owned();
                    Some(action_btn(
                        "切换版本",
                        None,
                        BtnTone::Primary,
                        busy,
                        move || {
                            targets.update(|map| {
                                map.remove(&key);
                            });
                            switch.call_rtcode(
                                "components.switch",
                                json!({"component":key,"versionId":version_id}),
                                None,
                            );
                        },
                    ))
                } else if available {
                    let label = if item["id"] == "app" {
                        "下载安装程序"
                    } else if !ready {
                        "在线安装"
                    } else if item["local"] == true {
                        "切换至发布版"
                    } else {
                        "在线更新"
                    };
                    let tone = if item["local"] == true {
                        BtnTone::Outline
                    } else {
                        BtnTone::Primary
                    };
                    let target = item["id"].clone();
                    let download = c.clone();
                    Some(action_btn(
                        label,
                        None,
                        tone,
                        disabled || (busy && target == "app"),
                        move || {
                            if target == "app" {
                                download.call_rtcode(
                                    "components.update",
                                    json!({"component":target}),
                                    None,
                                );
                            } else {
                                targets.update(|map| {
                                    map.remove(target.as_str().unwrap_or_default());
                                });
                                download.install_components(vec![json!({"component":target})]);
                            }
                        },
                    ))
                } else {
                    let external = match item["id"].as_str() {
                        Some("ethercat-ssc") => Some(("官方申请", "https://www.ethercat.org/ssc/")),
                        _ => None,
                    };
                    external.map(|(label, url)| {
                        action_btn(label, None, BtnTone::Outline, false, move || {
                            spawn(async move {
                                let _ = nsh_core::element::open_url(url).await;
                            });
                        })
                    })
                };
                if let Some(action) = action {
                    actions = actions.child(view().flex().flex_col().w(px(102.)).child(action));
                } else {
                    let (status_label, up_to_date) = component_idle_status(ready, version);
                    actions = actions.child(
                        view()
                            .w(px(102.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(text(status_label).text_xs().text_color(if up_to_date {
                                pal::SUCCESS
                            } else {
                                pal::TEXT_MUTED
                            })),
                    );
                }
                let target = if selected != "current" && ready {
                    format!("当前 {installed}")
                } else if available && selected == "current" {
                    format!("→  {version}")
                } else {
                    String::new()
                };
                let amount = if available && !local_switch {
                    format!("{size:.1} MB")
                } else {
                    String::new()
                };
                let drop_ctx = c.clone();
                let drop_id = id.clone();
                let key = id.clone();
                let result = jobs.results.get(&id);
                let badge = pending.unwrap_or(match result {
                    Some(true) => "已安装",
                    Some(false) => "失败",
                    None => "",
                });
                let row = view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(pal::card_subtle())
                    .on_file_drop(move |event: &nsh_core::element::FileDropEvent| {
                        if disabled || drop_id == "app" {
                            return;
                        }
                        let paths = event
                            .uris
                            .iter()
                            .filter_map(|uri| nsh_core::access::file_url_path(uri))
                            .collect();
                        drop_ctx.install_component_files(&drop_id, paths);
                    })
                    .child(component_check(
                        chosen.contains(&id) && eligible(item),
                        eligible(item),
                        move || {
                            selection.update(|values| {
                                if !values.remove(&key) {
                                    values.insert(key.clone());
                                }
                            });
                        },
                    ))
                    .child(
                        text(name)
                            .w(px(106.))
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(view().w(px(180.)).child(picker))
                    .child(
                        text(target)
                            .w(px(96.))
                            .truncate()
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(
                        text(amount)
                            .w(px(54.))
                            .truncate()
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(text(badge).w(px(46.)).text_xs().text_color(
                        if result == Some(&false) && pending.is_none() {
                            pal::DANGER
                        } else {
                            pal::brand_ink()
                        },
                    ))
                    .child(actions);
                list = list.child(row);
            }
            list.into_element()
        })
    })
    .into_element()
}

pub(super) fn render_status_banner_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let path = block["textPath"].as_str().unwrap_or("").to_owned();
    let toast_key = format!("status-banner:{path}");
    let c_track = ctx.clone();
    let c_toast = ctx.clone();
    let prev_txt = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    effect(move || {
        let txt = with_tracked_data(&c_track, false, false, |dc| {
            value_to_plain_str(dc.resolve_ref(&path))
        });
        let mut prev = prev_txt.borrow_mut();
        if txt != *prev {
            *prev = txt.clone();
            if !txt.is_empty() {
                c_toast.push_keyed_toast(&toast_key, "warning", "环境检查提示", txt);
            }
        }
    });
    view().into_element()
}

pub(super) fn render_status_control_box_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let title = block["title"].as_str().unwrap_or("").trim().to_owned();
    let lbl_path = block["badgeLabelPath"].as_str().unwrap_or("").to_owned();
    let tone_path = block["badgeTonePath"].as_str().unwrap_or("").to_owned();
    let btns = block["buttons"].as_array().cloned().unwrap_or_default();

    let mut btn_row = view().flex().flex_row().items_center().w_full().gap_1p5();
    for b in &btns {
        btn_row = btn_row.child(render_button_spec_opts(ctx, b, true, true));
    }

    let mut card = view()
        .flex()
        .flex_col()
        .w_full()
        .p_2p5()
        .gap_2()
        .rounded_lg()
        .bg(pal::card_subtle())
        .border_1()
        .border_color(pal::BORDER);

    if !title.is_empty() {
        let c = ctx.clone();
        card = card.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .when(!lbl_path.is_empty(), |hdr| {
                    hdr.child(dynamic(move || {
                        with_tracked_data(&c, true, false, |dc| {
                            let l = dc.resolve(&lbl_path).as_str().unwrap_or("-").to_owned();
                            let t = dc
                                .resolve(&tone_path)
                                .as_str()
                                .unwrap_or("neutral")
                                .to_owned();
                            status_badge(l, &t)
                        })
                    }))
                }),
        );
    }

    card.child(btn_row).into_element()
}

pub(super) fn render_kpi_grid_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items = block["items"].as_array().cloned().unwrap_or_default();
    let min_w = block["minItemWidth"].as_f64().unwrap_or(128.0) as f32;
    let conn_path = block["connectedPath"].as_str().map(str::to_owned);
    let track_fast = conn_path.as_deref().is_some_and(path_needs_fast_link)
        || items.iter().any(|it| {
            ["valuePath", "subValuePath", "unitPath", "captionPath"]
                .iter()
                .any(|k| it[*k].as_str().is_some_and(path_needs_fast_link))
                || [
                    "formula",
                    "subFormula",
                    "value",
                    "subValue",
                    "unit",
                    "caption",
                ]
                .iter()
                .any(|k| it[*k].as_str().is_some_and(template_needs_fast_link))
        });

    let c = ctx.clone();
    dynamic(move || {
        with_tracked_data(&c, track_fast, false, |dc| {
            let connected = conn_path
                .as_ref()
                .map(|cp| dc.resolve(cp).as_bool() == Some(true))
                .unwrap_or(true);

            let mut row = view().flex().flex_row().flex_wrap().w_full().gap_2();
            for it in &items {
                let lbl = it["label"].as_str().unwrap_or("");
                let raw_unit = it["unit"].as_str().unwrap_or("");
                let unit_owned = if let Some(up) = it["unitPath"].as_str() {
                    value_to_plain_str(dc.resolve_ref(up))
                } else if raw_unit.contains("{{") {
                    dc.interpolate(raw_unit)
                } else {
                    raw_unit.to_owned()
                };
                let unit = unit_owned.as_str();
                let caption_owned = if let Some(cp) = it["captionPath"].as_str() {
                    value_to_plain_str(dc.resolve_ref(cp))
                } else if let Some(raw_caption) = it["caption"].as_str() {
                    if raw_caption.contains("{{") {
                        dc.interpolate(raw_caption)
                    } else {
                        raw_caption.to_owned()
                    }
                } else {
                    String::new()
                };
                let caption = (!caption_owned.is_empty()).then_some(caption_owned);
                let prefix = it["prefix"].as_str().unwrap_or("");
                let sub_prefix = it["subPrefix"].as_str().unwrap_or("");
                let dec_opt = it["decimals"].as_u64().map(|d| d as usize);

                let eval_item_val = |formula_opt: Option<&str>,
                                     vp_opt: Option<&str>,
                                     tpl_opt: Option<&str>|
                 -> String {
                    if !connected {
                        "-".into()
                    } else if let Some(formula) = formula_opt {
                        let dec = dec_opt.unwrap_or(2);
                        dc.eval_formula(formula)
                            .map(|v| format!("{v:.dec$}"))
                            .unwrap_or_else(|| "-".into())
                    } else if let Some(vp) = vp_opt {
                        let raw = dc.resolve(vp);
                        if let Some(d) = dec_opt {
                            raw.as_f64()
                                .map(|v| format!("{v:.d$}"))
                                .unwrap_or_else(|| "0".into())
                        } else {
                            value_to_plain_str(&raw)
                        }
                    } else if let Some(tpl) = tpl_opt {
                        dc.interpolate(tpl)
                    } else {
                        "-".into()
                    }
                };

                let val_str = eval_item_val(
                    it["formula"].as_str(),
                    it["valuePath"].as_str(),
                    it["value"].as_str(),
                );
                let has_sub = it.get("subFormula").is_some_and(|v| !v.is_null())
                    || it.get("subValuePath").is_some_and(|v| !v.is_null())
                    || it.get("subValue").is_some_and(|v| !v.is_null());

                if has_sub {
                    let sub_val_str = eval_item_val(
                        it["subFormula"].as_str(),
                        it["subValuePath"].as_str(),
                        it["subValue"].as_str(),
                    );
                    let mk_line = |tag: &str, v_txt: String| {
                        view()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .justify_between()
                            .w_full()
                            .gap_2()
                            .child(text(tag.to_owned()).text_xs().text_color(pal::TEXT_MUTED))
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_baseline()
                                    .gap_1()
                                    .child(
                                        text(v_txt)
                                            .app_class("tabular-nums")
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .when(!unit.is_empty(), |s| {
                                        s.child(
                                            text(unit.to_owned())
                                                .text_xs()
                                                .text_color(pal::TEXT_MUTED),
                                        )
                                    }),
                            )
                    };
                    row = row.child(
                        view()
                            .app_class(crate::ui::theme::SUBCARD_HOVER_CLASS)
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(min_w.max(150.0)))
                            .px_3()
                            .py_2()
                            .gap_1()
                            .rounded_md()
                            .bg(pal::card_bg())
                            .border_1()
                            .border_color(pal::BORDER)
                            .hover(|h| h.border_color(pal::brand_border()).bg(pal::CARD_HOVER_BG))
                            .when(!lbl.is_empty(), |card| {
                                card.child(
                                    text(lbl.to_owned())
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_SECONDARY),
                                )
                            })
                            .child(mk_line(prefix, val_str))
                            .child(mk_line(sub_prefix, sub_val_str)),
                    );
                } else if (min_w - 128.0).abs() > 1.0 {
                    row = row.child(
                        view()
                            .app_class(crate::ui::theme::SUBCARD_HOVER_CLASS)
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(min_w))
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(pal::card_bg())
                            .border_1()
                            .border_color(pal::BORDER)
                            .hover(|h| h.border_color(pal::brand_border()).bg(pal::CARD_HOVER_BG))
                            .child(text(lbl.to_owned()).text_xs().text_color(pal::TEXT_FAINT))
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_baseline()
                                    .gap_1()
                                    .child(
                                        text(val_str)
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .when(!unit.is_empty(), |s| {
                                        s.child(
                                            text(unit.to_owned())
                                                .text_xs()
                                                .text_color(pal::TEXT_MUTED),
                                        )
                                    }),
                            ),
                    );
                } else {
                    row = row.child(kpi_tile(lbl, val_str, unit, caption));
                }
            }
            row.into_element()
        })
    })
    .into_element()
}

fn component_idle_status(ready: bool, version: &str) -> (&'static str, bool) {
    if version.is_empty() {
        ("", false)
    } else if ready {
        ("已是最新", true)
    } else {
        ("暂不可用", false)
    }
}

#[cfg(test)]
mod tests {
    use super::component_idle_status;

    #[test]
    fn uninstalled_component_never_displays_up_to_date_label() {
        assert_eq!(component_idle_status(true, "0.0.2"), ("已是最新", true));
        assert_eq!(component_idle_status(false, "0.0.1"), ("暂不可用", false));
        assert_eq!(component_idle_status(false, ""), ("", false));
        assert_eq!(component_idle_status(true, ""), ("", false));
    }
}
