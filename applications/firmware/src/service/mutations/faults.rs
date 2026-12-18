use super::*;

fn assign(project: &mut Value, id: &str, code: u64, order: Option<usize>) -> Result<(), String> {
    let design = &mut project["design"];
    let rule = design["faults"].as_array_mut().and_then(|rules| rules.iter_mut()
        .find(|f| f["id"] == id)).ok_or("找不到故障，请刷新故障表")?;
    let kind = rule["detection"]["kind"].as_str().ok_or("该行缺少检测类型")?.to_owned();
    rule["code"] = json!(code);
    // Remember the slot even if this rule is later unchecked.
    let slot = &mut design["faultTable"][&kind];
    slot["code"] = json!(code);
    if let Some(index) = order {
        slot["order"] = json!(index);
    }
    Ok(())
}

impl ProjectService {
    fn accept_fault_layout(&mut self, mut next: Value) -> Result<(), String> {
        deployment::fault_codes::validate(&next)?;
        // If moving back or restoring the original number, discard redundant
        // ordering metadata so a reverted edit does not request a rebuild.
        let baseline = &self.build_baseline["firmware"];
        let original = &baseline["faultTable"];
        let mut restored = next.clone();
        if original.is_object() {
            restored["design"]["faultTable"] = original.clone();
        } else if let Some(design) = restored["design"].as_object_mut() {
            design.remove("faultTable");
        }
        let slots = |project: &Value| {
            let options = build_available_feature_options(project);
            build_fault_views(project, &options["faults"]).1
        };
        if slots(&next) == slots(&restored)
            && crate::project_v3::compact_to_v3(&restored)["firmware"]["faultRules"] == baseline["faultRules"] {
            next = restored;
        }
        self.configuration = next;
        Ok(())
    }

    pub(super) fn set_fault_code(&mut self, id: &str, value: &Value) -> Result<(), String> {
        let code = value.as_u64().or_else(|| {
            let text = value.as_str()?.trim();
            if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                u64::from_str_radix(hex, 16).ok()
            } else {
                text.parse().ok()
            }
        }).ok_or("请输入十进制整数或以 0x 开头的十六进制故障码")?;
        let mut next = self.configuration.clone();
        assign(&mut next, id, code, None)?;
        self.accept_fault_layout(next)
    }

    pub(super) fn move_fault(&mut self, params: &Value) -> Result<(), String> {
        let from = params["faultId"].as_str().ok_or("缺少要移动的故障")?;
        let to = params["targetId"].as_str().ok_or("缺少目标行")?;
        let options = build_available_feature_options(&self.configuration);
        let (_, rows, _) = build_fault_views(&self.configuration, &options["faults"]);
        let src = rows.iter().find(|r| r["id"] == from).ok_or("找不到故障")?;
        let section: Vec<_> = rows.iter().filter(|r|
            r["group"] == src["group"] && r["subgroup"] == src["subgroup"]).collect();
        let mut order: Vec<_> = section.iter().map(|r| r["id"].as_str().unwrap_or_default()).collect();
        let a = order.iter().position(|&id| id == from).ok_or("找不到故障")?;
        let b = order.iter().position(|&id| id == to).ok_or("仅支持同一组内拖动故障")?;
        if a == b { return Ok(()); }
        let moved = order.remove(a);
        order.insert(b, moved);
        let mut next = self.configuration.clone();
        for (id, position) in order.iter().zip(section) {
            let rank = configuration::items(&options["faults"]).iter()
                .position(|o| o["value"] == position["kind"]).ok_or("未知故障不能排序")?;
            assign(&mut next, id, position["code"].as_u64().ok_or("无效的故障码")?, Some(rank))?;
        }
        self.accept_fault_layout(next)
    }
}
