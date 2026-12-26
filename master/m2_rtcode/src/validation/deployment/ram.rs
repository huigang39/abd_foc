use super::*;
pub(super) fn check_shape(plan: &Value) -> Result<(), String> {
    exact(plan, &["mcu", "banks", "placements"])?;
    strings(plan, &["mcu"])?;
    rows(&plan["banks"], 64)?;
    rows(&plan["placements"], 512)?;
    for bank in array(&plan["banks"]) {
        exact(
            bank,
            &[
                "id",
                "name",
                "baseAddress",
                "sizeKiB",
                "cores",
                "executable",
                "dma",
            ],
        )?;
        strings(bank, &["name"])?;
        numbers(bank, &["baseAddress", "sizeKiB"])?;
        unique_strings(&bank["cores"], 16)?;
        if !bank["executable"].is_boolean() || !bank["dma"].is_boolean() {
            return Err("RAM 执行和 DMA 能力必须为布尔值".into());
        }
    }
    for p in array(&plan["placements"]) {
        exact(
            p,
            &[
                "id",
                "name",
                "kind",
                "coreId",
                "bankId",
                "offsetKiB",
                "sizeKiB",
                "loadBankId",
            ],
        )?;
        strings(p, &["name", "coreId", "bankId", "loadBankId"])?;
        numbers(p, &["offsetKiB", "sizeKiB"])?;
        if !matches!(
            text(&p["kind"]),
            "code" | "data" | "stack" | "heap" | "shared" | "dma"
        ) {
            return Err("RAM 用途无效".into());
        }
    }
    Ok(())
}
pub(super) fn validate(project: &Value) -> Vec<Value> {
    let Some(plan) = project["memory"].get("ram") else {
        return Vec::new();
    };
    let mut issues = Vec::new();
    let target = text(&project["target"]["mcu"]).trim().to_ascii_uppercase();
    let family = mcu(project);
    let cores: HashSet<_> = family
        .as_ref()
        .map(|m| array(&m["cores"]))
        .unwrap_or(&[])
        .iter()
        .map(|c| text(&c["id"]))
        .collect();
    if target.is_empty() {
        add(
            &mut issues,
            "ram",
            "target-missing",
            "pending",
            "RAM 尚未确定目标芯片",
            "先选择 MCU, 再核对 RAM 地址容量",
            "hw-platform",
            "",
        );
    }
    if text(&plan["mcu"]).trim().is_empty() {
        add(
            &mut issues,
            "ram",
            "target-unbound",
            "pending",
            "RAM 尚未绑定 MCU",
            "确认 RAM 布局对应的目标芯片",
            "hw-platform",
            "",
        );
    } else if text(&plan["mcu"]).trim().to_ascii_uppercase() != target {
        add(
            &mut issues,
            "ram",
            "target-mismatch",
            "error",
            "RAM 与目标 MCU 不一致",
            "原有 RAM 分配保留, 请核对实际芯片后重新绑定",
            "hw-platform",
            "",
        );
    }
    let banks = array(&plan["banks"]);
    let placements = array(&plan["placements"]);
    if banks.is_empty() {
        add(
            &mut issues,
            "ram",
            "banks-missing",
            "pending",
            "RAM 区域待定义",
            "添加实际 RAM 区域, 容量, 内核访问和执行能力",
            "hw-platform",
            "",
        );
    }
    if cores.is_empty()
        && (banks.iter().any(|b| !array(&b["cores"]).is_empty())
            || placements.iter().any(|p| !text(&p["coreId"]).is_empty()))
    {
        add(
            &mut issues,
            "ram",
            "cores-unknown",
            "pending",
            "内核信息待核对",
            "当前 MCU 没有已维护的内核信息",
            "hw-platform",
            "",
        );
    }
    let mut bank_spans = Vec::new();
    for bank in banks {
        let id = text(&bank["id"]);
        let prefix = format!("bank-{id}");
        let mut push = |suffix: &str, level: &str, message: &str| {
            add(
                &mut issues,
                "ram",
                &format!("{prefix}-{suffix}"),
                level,
                "RAM 区域配置",
                message,
                "hw-platform",
                id,
            )
        };
        if text(&bank["name"]).trim().is_empty() {
            push("name", "pending", "RAM 名称待填写");
        }
        if let Some((start, end)) = span(
            address(&bank["baseAddress"]),
            bytes(&bank["sizeKiB"], false),
        ) {
            bank_spans.push((start, end, bank));
        } else if bank["baseAddress"].is_null() || bank["sizeKiB"].is_null() {
            push("geometry-missing", "pending", "RAM 地址与容量待填写");
        } else {
            push(
                "geometry",
                "error",
                "RAM 地址须非负, 容量须为正且对应整数个字节, 结束地址不能溢出",
            );
        }
        if array(&bank["cores"]).is_empty() {
            push("cores-missing", "pending", "RAM 可访问内核待选择");
        }
        if !cores.is_empty()
            && array(&bank["cores"])
                .iter()
                .any(|core| !cores.contains(text(core)))
        {
            push("cores-invalid", "error", "RAM 可访问内核不属于当前 MCU");
        }
    }
    overlaps(&mut issues, "ram", "banks-overlap", &mut bank_spans);
    let mut placement_spans = Vec::new();
    let mut assigned = HashMap::<&str, u64>::new();
    let mut loaded = HashMap::<&str, u64>::new();
    for p in placements {
        let id = text(&p["id"]);
        let prefix = format!("placement-{id}");
        let mut push = |suffix: &str, level: &str, message: &str| {
            add(
                &mut issues,
                "ram",
                &format!("{prefix}-{suffix}"),
                level,
                "RAM 用途配置",
                message,
                "hw-platform",
                id,
            )
        };
        let bank = banks.iter().find(|b| b["id"] == p["bankId"]);
        let size = bytes(&p["sizeKiB"], false);
        let offset = bytes(&p["offsetKiB"], true);
        let relative = span(offset, size);
        if text(&p["name"]).trim().is_empty() {
            push("name", "pending", "内存用途名称待填写");
        }
        if text(&p["coreId"]).is_empty() {
            push("core-missing", "pending", "用途所属内核待选择");
        } else if !cores.is_empty() && !cores.contains(text(&p["coreId"])) {
            push("core-invalid", "error", "用途所属内核不存在");
        }
        if text(&p["bankId"]).is_empty() {
            push("bank-missing", "pending", "用途运行位置待选择");
        } else if bank.is_none() {
            push("bank-dangling", "error", "引用的 RAM 区域不存在");
        }
        if p["offsetKiB"].is_null() || p["sizeKiB"].is_null() {
            push("geometry-missing", "pending", "偏移与预算待填写");
        } else if relative.is_none() {
            push(
                "geometry",
                "error",
                "偏移须非负, 容量须为正且对应整数个字节, 结束地址不能溢出",
            );
        }
        if let Some(bank) = bank {
            if !text(&p["coreId"]).is_empty()
                && !array(&bank["cores"]).is_empty()
                && !array(&bank["cores"]).contains(&p["coreId"])
            {
                push("core-access", "error", "用途所属内核无法访问此 RAM 区域");
            }
            if p["kind"] == "code" && bank["executable"] != true {
                push("not-executable", "error", "所选 RAM 未声明可执行能力");
            }
            if p["kind"] == "dma" && bank["dma"] != true {
                push("dma-access", "error", "普通 CPU 可访问不代表 DMA 可访问");
            }
            if p["kind"] == "shared" && array(&bank["cores"]).len() == 1 {
                push(
                    "shared-access",
                    "error",
                    "跨核共享区必须由至少两个内核共同访问",
                );
            }
            if relative
                .zip(bytes(&bank["sizeKiB"], false))
                .is_some_and(|((_, end), capacity)| end > capacity)
            {
                push("bounds", "error", "用途结束偏移超出 RAM 容量");
            }
            if let Some(size) = size {
                let total = assigned.entry(text(&bank["id"])).or_default();
                *total = total.saturating_add(size);
            }
            if span(
                address(&bank["baseAddress"]),
                bytes(&bank["sizeKiB"], false),
            )
            .is_some()
                && let (Some(base), Some(offset)) = (address(&bank["baseAddress"]), offset)
                && let Some((start, end)) = span(base.checked_add(offset), size)
            {
                placement_spans.push((start, end, p));
            }
        }
        if p["kind"] == "code" && text(&p["loadBankId"]).is_empty() {
            push("load-missing", "pending", "RAM 程序加载源待选择");
        }
        if !text(&p["loadBankId"]).is_empty() {
            if !matches!(text(&p["kind"]), "code" | "data") {
                push(
                    "load-kind",
                    "error",
                    "Flash 初始镜像仅适用于程序或初始化数据",
                );
            }
            let source = array(&project["memory"]["layout"]["banks"])
                .iter()
                .find(|b| b["id"] == p["loadBankId"]);
            if let Some(source) = source {
                if span(
                    address(&source["baseAddress"]),
                    bytes(&source["sizeKiB"], false),
                )
                .is_none()
                {
                    push("load-geometry", "pending", "Flash 加载源地址尚未确定");
                } else if matches!(text(&p["kind"]), "code" | "data")
                    && let Some(size) = size
                {
                    let total = loaded.entry(text(&source["id"])).or_default();
                    *total = total.saturating_add(size);
                }
            } else {
                push("load-dangling", "error", "引用的 Flash 加载源不存在");
            }
        }
    }
    overlaps(
        &mut issues,
        "ram",
        "placements-overlap",
        &mut placement_spans,
    );
    for bank in banks {
        let id = text(&bank["id"]);
        if bytes(&bank["sizeKiB"], false)
            .is_some_and(|capacity| assigned.get(id).copied().unwrap_or(0) > capacity)
        {
            add(
                &mut issues,
                "ram",
                &format!("bank-{id}-capacity"),
                "error",
                "RAM 预算超出容量",
                "此 RAM 区域各用途预算合计超过物理容量",
                "hw-platform",
                id,
            );
        }
    }
    for (id, total) in loaded {
        let source = array(&project["memory"]["layout"]["banks"])
            .iter()
            .find(|b| b["id"] == id)
            .unwrap();
        if bytes(&source["sizeKiB"], false).is_some_and(|capacity| total > capacity) {
            add(
                &mut issues,
                "ram",
                &format!("load-{id}-capacity"),
                "error",
                "Flash 加载镜像预算超出容量",
                "RAM 初始镜像预算超过 Flash 区域容量",
                "hw-platform",
                id,
            );
        }
        add(
            &mut issues,
            "ram",
            &format!("load-{id}-link-unverified"),
            "pending",
            "Flash 加载镜像位置仍需链接分配",
            "需核对 LMA, 对齐, 擦除范围及已有固件保留区",
            "hw-platform",
            id,
        );
    }
    let ipc = &project["execution"]["ipc"];
    if ipc["transport"] == "shared_memory"
        && let Some((start, end)) = span(
            address(&ipc["sharedAddress"]),
            bytes(&ipc["sharedSizeKiB"], false),
        )
    {
        let shared = bank_spans.iter().find(|(a, b, _)| start >= *a && end <= *b);
        if shared.is_none() && !banks.is_empty() {
            add(
                &mut issues,
                "ram",
                "ipc-bank-missing",
                "pending",
                "跨核共享区尚未纳入 RAM 声明",
                "共享地址未完整包含在 RAM 区域内",
                "hw-platform",
                "",
            );
        } else if let Some((_, _, bank)) = shared
            && array(&bank["cores"]).len() == 1
        {
            add(
                &mut issues,
                "ram",
                "ipc-core-access",
                "error",
                "跨核共享范围位于单核内存",
                "共享地址需要至少两个内核共同访问",
                "hw-platform",
                text(&bank["id"]),
            );
        }
        for (a, b, p) in placement_spans {
            if a < end && start < b && !(p["kind"] == "shared" && a >= start && b <= end) {
                add(
                    &mut issues,
                    "ram",
                    &format!("placement-{}-ipc-overlap", text(&p["id"])),
                    "error",
                    "内存用途占用了跨核共享范围",
                    "execution.ipc 范围内仅可明确登记 shared 用途",
                    "hw-platform",
                    text(&p["id"]),
                );
            }
        }
    }
    issues
}
