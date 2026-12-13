use super::*;

pub(super) fn render_catalog_module_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mod_id = block["moduleId"].as_str().unwrap_or("").to_owned();
    let only_grouped = block["onlyGrouped"].as_bool().unwrap_or(false);
    let groups = block["groups"].as_array().cloned().unwrap_or_default();
    let c = ctx.clone();
    let saved_toc = use_context::<PageTocRegistry>();

    dynamic(move || {
        if let Some(ref t) = saved_toc {
            provide_context(t.clone());
        }
        with_tracked_data(&c, false, false, |dc| {
            let Some(mod_doc) = dc.code["moduleCatalog"]
                .as_array()
                .and_then(|arr| arr.iter().find(|m| m["id"].as_str() == Some(&mod_id)))
                .cloned()
            else {
                return view().into_element();
            };

            let title = mod_doc["title"].as_str().unwrap_or(&mod_id);
            let all_params = mod_doc["params"].as_array().cloned().unwrap_or_default();
            let children = mod_doc["children"].as_array().cloned().unwrap_or_default();

            let mut multiselect_params = Vec::new();
            let mut params = Vec::new();
            for p in all_params {
                if matches!(p["type"].as_str(), Some("multiselect" | "array")) {
                    multiselect_params.push(p);
                } else {
                    params.push(p);
                }
            }

            let mut stack = view().flex().flex_col().w_full().gap_3p5();

            if !only_grouped {
                for mp in &multiselect_params {
                    let mp_title = mp["label"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(title);
                    stack = stack.child(section_card(
                        mp_title,
                        "",
                        None,
                        render_schema_descriptor_control(&c, mp, false),
                    ));
                }
            }

            if !groups.is_empty() && !params.is_empty() {
                let mut claimed = std::collections::HashSet::new();
                for g in &groups {
                    let g_keys: Vec<&str> = g["keys"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    let g_prefixes: Vec<&str> = g["prefixes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    for p in &params {
                        let k = p["key"].as_str().unwrap_or("");
                        if g_keys.contains(&k) || g_prefixes.iter().any(|pre| k.starts_with(pre)) {
                            claimed.insert(k.to_owned());
                        }
                    }
                }

                let mut used = std::collections::HashSet::new();
                for g in &groups {
                    if !dc.eval_when(&g["when"]) {
                        continue;
                    }
                    let g_title = dc.interpolate(g["title"].as_str().unwrap_or(title));
                    let g_keys: Vec<&str> = g["keys"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    let g_prefixes: Vec<&str> = g["prefixes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    let g_excludes: Vec<&str> = g["excludeKeys"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();

                    let mut matched = Vec::new();
                    for p in &params {
                        let k = p["key"].as_str().unwrap_or("");
                        if used.contains(k) || g_excludes.contains(&k) {
                            continue;
                        }
                        if g_keys.contains(&k) || g_prefixes.iter().any(|pre| k.starts_with(pre)) {
                            used.insert(k.to_owned());
                            matched.push(p);
                        }
                    }
                    if matched.is_empty() {
                        continue;
                    }
                    let g_right = g["rightText"].as_str().filter(|s| !s.is_empty()).map(|rt| {
                        text(dc.interpolate(rt))
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED)
                            .into_element()
                    });
                    let matched_vals: Vec<Value> = matched.into_iter().cloned().collect();
                    stack = stack.child(section_card(
                        g_title,
                        "",
                        g_right,
                        build_schema_param_table(&c, &matched_vals, false),
                    ));
                }

                if !only_grouped {
                    let unclaimed: Vec<Value> = params
                        .iter()
                        .filter(|p| {
                            let k = p["key"].as_str().unwrap_or("");
                            !k.is_empty() && !claimed.contains(k)
                        })
                        .cloned()
                        .collect();
                    if !unclaimed.is_empty() {
                        stack = stack.child(section_card(
                            title,
                            "",
                            None,
                            build_schema_param_table(&c, &unclaimed, false),
                        ));
                    }
                }
            } else if !only_grouped
                && (!params.is_empty() || (children.is_empty() && multiselect_params.is_empty()))
            {
                let body = if params.is_empty() {
                    text("无可调参数")
                        .text_xs()
                        .text_color(pal::TEXT_MUTED)
                        .into_element()
                } else {
                    build_schema_param_table(&c, &params, false)
                };
                stack = stack.child(section_card(title, "", None, body));
            }

            for ch in &children {
                let c_title = ch["title"].as_str().unwrap_or("子模块");
                let c_fields = ch["fields"].as_array().cloned().unwrap_or_default();
                let body = if c_fields.is_empty() {
                    text("-")
                        .text_xs()
                        .text_color(pal::TEXT_FAINT)
                        .into_element()
                } else {
                    build_schema_param_table(&c, &c_fields, false)
                };
                stack = stack.child(section_card(c_title, "", None, body));
            }

            stack.into_element()
        })
    })
    .into_element()
}
