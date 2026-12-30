use super::*;
use std::collections::HashSet;

pub(super) struct CatalogGroup {
    when: Value,
    pub(super) title: Option<String>,
    right_text: Option<String>,
    keys: Vec<String>,
    prefixes: Vec<String>,
    excludes: Vec<String>,
}

impl CatalogGroup {
    pub(super) fn parse(group: &Value) -> Self {
        let strings = |key: &str| {
            group[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        };
        Self {
            when: group["when"].clone(),
            title: group["title"].as_str().map(str::to_owned),
            right_text: group["rightText"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            keys: strings("keys"),
            prefixes: strings("prefixes"),
            excludes: strings("excludeKeys"),
        }
    }

    fn claims(&self, key: &str) -> bool {
        self.keys.iter().any(|k| k == key) || self.prefixes.iter().any(|p| key.starts_with(p))
    }
}

pub(super) fn group_parameters<'a>(
    params: &[&'a Value],
    groups: &[CatalogGroup],
    visible: impl Fn(&Value) -> bool,
) -> (Vec<Vec<&'a Value>>, Vec<&'a Value>) {
    let mut claimed = HashSet::new();
    let mut used = HashSet::new();
    let mut sections = Vec::with_capacity(groups.len());
    for group in groups {
        let mut selected = Vec::new();
        let show = visible(&group.when);
        for &param in params {
            let key = param["key"].as_str().unwrap_or("");
            if group.claims(key) {
                claimed.insert(key);
                if show && !group.excludes.iter().any(|k| k == key) && used.insert(key) {
                    selected.push(param);
                }
            }
        }
        sections.push(selected);
    }
    let remaining = params
        .iter()
        .copied()
        .filter(|p| {
            let key = p["key"].as_str().unwrap_or("");
            !key.is_empty() && !claimed.contains(key)
        })
        .collect();
    (sections, remaining)
}

pub(super) fn catalog_selection(field: &Value) -> bool {
    matches!(field["type"].as_str(), Some("multiselect" | "array"))
}

pub(super) fn render_catalog_module_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let mod_id = block["moduleId"].as_str().unwrap_or("").to_owned();
    let only_grouped = block["onlyGrouped"].as_bool().unwrap_or(false);
    let groups: Vec<_> = block["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .map(CatalogGroup::parse)
        .collect();
    let c = ctx.clone();
    let saved_toc = use_context::<PageTocRegistry>();
    let saved_cols = use_context::<PageParamColumns>().unwrap_or_else(PageParamColumns::new);

    dynamic(move || {
        if let Some(ref t) = saved_toc {
            provide_context(t.clone());
        }
        provide_context(saved_cols.clone());
        with_tracked_data(&c, false, false, |dc| {
            let Some(mod_doc) = dc.code["moduleCatalog"]
                .as_array()
                .and_then(|arr| arr.iter().find(|m| m["id"].as_str() == Some(&mod_id)))
            else {
                return view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .min_h(px(240.0))
                    .child(empty_state("settings", "当前工程暂无此模块配置"))
                    .into_element();
            };

            let title = mod_doc["title"].as_str().unwrap_or(&mod_id);
            let all_params = mod_doc["params"].as_array().into_iter().flatten();
            let children = mod_doc["children"]
                .as_array()
                .map_or(&[][..], Vec::as_slice);

            let mut multiselect_params = Vec::new();
            let mut params = Vec::new();
            for p in all_params {
                if catalog_selection(p) {
                    multiselect_params.push(p);
                } else {
                    params.push(p);
                }
            }

            let mut selection_cards = Vec::new();
            let mut stack = Vec::new();

            if !only_grouped {
                for &mp in &multiselect_params {
                    let mp_title = mp["label"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(title);
                    selection_cards.push(section_card(
                        mp_title,
                        "",
                        None,
                        render_schema_descriptor_control(&c, mp, false),
                    ));
                }
            }

            if !groups.is_empty() && !params.is_empty() {
                let (sections, unclaimed) =
                    group_parameters(&params, &groups, |when| dc.eval_when(when));
                for (group, matched) in groups.iter().zip(sections) {
                    if matched.is_empty() {
                        continue;
                    }
                    let g_title = dc.interpolate(group.title.as_deref().unwrap_or(title));
                    let g_right = group.right_text.as_deref().map(|rt| {
                        text(dc.interpolate(rt))
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED)
                            .into_element()
                    });
                    stack.push((
                        matched.len(),
                        section_card(
                            g_title,
                            "",
                            g_right,
                            build_schema_param_table(&c, matched, false),
                        ),
                    ));
                }

                if !only_grouped && !unclaimed.is_empty() {
                    stack.push((
                        unclaimed.len(),
                        section_card(
                            title,
                            "",
                            None,
                            build_schema_param_table(&c, unclaimed, false),
                        ),
                    ));
                }
            } else if !only_grouped
                && (!params.is_empty() || (children.is_empty() && multiselect_params.is_empty()))
            {
                let count = params.len();
                let body = if params.is_empty() {
                    empty_state_compact("sliders", "无可调参数")
                } else {
                    build_schema_param_table(&c, params, false)
                };
                stack.push((count, section_card(title, "", None, body)));
            }

            for ch in children {
                let c_title = ch["title"].as_str().unwrap_or("子模块");
                let c_fields = ch["fields"].as_array().map_or(&[][..], Vec::as_slice);
                let body = if c_fields.is_empty() {
                    text("-")
                        .text_xs()
                        .text_color(pal::TEXT_FAINT)
                        .into_element()
                } else {
                    build_schema_param_table(&c, c_fields, false)
                };
                stack.push((c_fields.len(), section_card(c_title, "", None, body)));
            }

            if selection_cards.is_empty() {
                grouped_configuration_cards(stack)
            } else {
                let style = crate::ui::theme::live::current();
                let gap = px(f32::from(style.layout.gap));
                let mut col = view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(gap)
                    .children(selection_cards);
                if !stack.is_empty() {
                    col = col.child(grouped_configuration_cards(stack));
                }
                col.into_element()
            }
        })
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouping_keeps_order_and_hides_claimed_fields() {
        let fields = [
            json!({"key":"p2"}),
            json!({"key":"p1"}),
            json!({"key":"p3"}),
            json!({"key":"hidden"}),
            json!({"key":"free"}),
            json!({"key":"p4"}),
        ];
        let groups = [
            CatalogGroup::parse(&json!({"prefixes":["p"], "excludeKeys":["p3","p4"]})),
            CatalogGroup::parse(&json!({"keys":["p1","p3"]})),
            CatalogGroup::parse(&json!({"keys":["hidden"],"when":false})),
        ];
        let (sections, rest) =
            group_parameters(&fields.iter().collect::<Vec<_>>(), &groups, |when| {
                *when != false
            });
        assert_eq!(sections[0], [&fields[0], &fields[1]]);
        assert_eq!(sections[1], [&fields[2]]);
        assert!(sections[2].is_empty());
        assert_eq!(rest, [&fields[4]]);
    }
}
