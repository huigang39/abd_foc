pub const PHASE_SAMPLING_TITLE: &str = "相电流采样异常";
pub const PHASE_OFFSET_TITLE: &str = "相电流零偏异常";

pub const SOFTWARE: &str = "软件";

pub const FAULT_WORD_COUNT: usize = 6;
pub const FAULT_SLOT_COUNT: usize = FAULT_WORD_COUNT * 32;
pub const FAULT_CANONICAL_COUNT: usize = 78;
pub const CAL_REASON_COUNT: usize = 55;

pub const FAULT_WORD_TITLES: [&str; FAULT_WORD_COUNT] = [
    "执行器",
    "驱动板",
    "软件",
    "校准 · 编码器",
    "校准 · 力矩传感器",
    "校准 · 摩擦与齿槽",
];
pub const FAULT_WORD_KEYS: [&str; FAULT_WORD_COUNT] = [
    "actuator",
    "board",
    "software",
    "calibration_encoder",
    "calibration_torque",
    "calibration_friction",
];
pub const FAULT_WORD_SIGNAL_IDS: [&str; FAULT_WORD_COUNT] = [
    "fault_bits",
    "fault_bits_1",
    "fault_bits_2",
    "fault_bits_3",
    "fault_bits_4",
    "fault_bits_5",
];

pub const DEFAULT_MOTOR_TEMP_SLOT: usize = 1;
pub const DEFAULT_ELECTRICAL_OFFSET_SLOT: usize = 66;
pub const DEFAULT_INVERTER_TEMP_SLOT: usize = 36;

pub type FaultWords = [u32; FAULT_WORD_COUNT];

pub fn canonical_slot(index: usize) -> usize {
    if index < 9 {
        index
    } else if index < 16 {
        32 + (index - 9)
    } else if index < 28 {
        64 + (index - 16)
    } else if index < 47 {
        96 + (index - 28)
    } else if index < 64 {
        128 + (index - 47)
    } else {
        160 + (index - 64)
    }
}

pub const CORE_FAULT_ERRORS: &[(u16, &str, &str)] = &[
    (0x2320, "电流", "电机缺相"),
    (0x4310, "温度", "电机过温"),
    (0x7301, "传感器", "编码器通信超时"),
    (0x7302, "传感器", "编码器数据校验失败"),
    (0x7311, "传感器", "力矩传感器通信超时"),
    (0x7312, "传感器", "力矩传感器数据校验失败"),
    (0x7321, "传感器", "电机超速"),
    (0x7322, "传感器", "电机轴气隙异常"),
    (0x7323, "传感器", "编码器过温"),
    (0x5211, "硬件", PHASE_OFFSET_TITLE),
    (0x2310, "电流", "相电流过流"),
    (0x3210, "电压", "母线过压"),
    (0x3220, "电压", "母线欠压"),
    (0x4210, "温度", "驱动板过温"),
    (0x5210, "硬件", PHASE_SAMPLING_TITLE),
    (0x5410, "硬件", "栅极驱动故障"),
    (0x6101, SOFTWARE, "数值异常"),
    (0x6102, SOFTWARE, "FOC 周期异常"),
    (0x6120, SOFTWARE, "电角度零位未校准"),
    (0x8110, "监控", "指令超时或无效"),
    (0x8401, "监控", "超速"),
    (0x8611, "监控", "振荡"),
    (0x8311, "监控", "堵转"),
];

pub const CALIBRATION_ERRORS: &[(u16, u8, &str, &str)] = &[
    (
        0x6201,
        0x01,
        SOFTWARE,
        "无感控制锁定超时, 未能在规定时间内稳定锁定",
    ),
    (0x6202, 0x02, SOFTWARE, "无感控制失锁或转速超差"),
    (
        0x6203,
        0x03,
        SOFTWARE,
        "无感控制配置无效, 启动参数或高频注入参数未通过检查",
    ),
    (
        0x6204,
        0x04,
        SOFTWARE,
        "无感控制输入无效, 控制周期, 目标转速, 电流指令或高频注入电流采样无效",
    ),
    (
        0x6205,
        0x05,
        SOFTWARE,
        "无感控制高频注入极性辨识失败, 正反向有效样本不足或电流响应对比度过低",
    ),
    (0xff11, 0x06, "编码器校准", "气隙过近"),
    (0xff12, 0x07, "编码器校准", "气隙过远"),
    (0xff13, 0x08, "编码器校准", "正余弦幅值比例过低"),
    (0xff14, 0x09, "编码器校准", "主辅码道相对位置偏差过大"),
    (0xff15, 0x0a, "编码器校准", "主辅码道方向相反"),
    (0xff16, 0x0b, "编码器校准", "转动方向未锁定"),
    (0xff17, 0x0c, "编码器校准", "校准超时"),
    (
        0xff01,
        0x0d,
        "编码器校准",
        "状态查询超时, 查询状态或失败原因后在规定时间内未收到完整回包",
    ),
    (0xff02, 0x0e, "编码器校准", "校准通信中断或硬件服务无响应"),
    (0xff03, 0x0f, "编码器校准", "校准应答帧异或校验失败"),
    (
        0xff04,
        0x10,
        "编码器校准",
        "校准应答异常, 命令不匹配, 状态未知或失败原因无效",
    ),
    (
        0xff05,
        0x11,
        "编码器校准",
        "校准驱动不可用, 启动请求被拒绝或校准配置无效",
    ),
    (
        0xff06,
        0x12,
        "编码器校准",
        "校准流程超时, 单轴或双轴流程未在设定时限内完成",
    ),
    (0xff21, 0x13, "电角度零位校准", "校准转动反馈无效"),
    (0xff22, 0x14, "电角度零位校准", "校准编码器方向不一致"),
    (0xff23, 0x15, "电角度零位校准", "校准电角度偏差超限"),
    (0xff24, 0x16, "电角度零位校准", "校准输出轴运动不匹配"),
    (0xff25, 0x17, "电角度零位校准", "校准测量结果过于分散"),
    (
        0xff26,
        0x18,
        "电角度零位校准",
        "编码器反馈持续无效, 请检查编码器通信",
    ),
    (
        0xff81,
        0x19,
        "力矩传感器零位校准",
        "校准开始前执行器尚未停稳",
    ),
    (
        0xff82,
        0x1a,
        "力矩传感器零位校准",
        "校准启动条件不满足, 请检查配置, 传感器反馈和零电流状态",
    ),
    (0xff83, 0x1b, "力矩传感器零位校准", "运动或采样超时"),
    (0xff84, 0x1c, "力矩传感器零位校准", "未稳定回到目标采样位置"),
    (
        0xff85,
        0x1d,
        "力矩传感器零位校准",
        "编码器或力矩传感器反馈无效",
    ),
    (0xff86, 0x1e, "力矩传感器零位校准", "力矩采样波动过大"),
    (0xff87, 0x1f, "力矩传感器零位校准", "力矩采样持续漂移"),
    (0xff88, 0x20, "力矩传感器零位校准", "正反方向的力矩差值过大"),
    (0xff89, 0x21, "力矩传感器零位校准", "多次校准结果不一致"),
    (
        0xff8a,
        0x22,
        "力矩传感器零位校准",
        "采样时未保持静止, 或 PWM 与电流未归零",
    ),
    (
        0xff8b,
        0x23,
        "力矩传感器零位校准",
        "断电后回弹超出轴承滞回模型的有效范围, 或修正后零点重复性不足",
    ),
    (
        0xff61,
        0x24,
        "谐波减速机力矩倍频辨识",
        "启动条件或原始传感器数据无效",
    ),
    (0xff62, 0x25, "谐波减速机力矩倍频辨识", "采样间隔超限"),
    (0xff63, 0x26, "谐波减速机力矩倍频辨识", "正反转扫描超时"),
    (0xff64, 0x27, "谐波减速机力矩倍频辨识", "辨识速度超限"),
    (
        0xff65,
        0x28,
        "谐波减速机力矩倍频辨识",
        "正反向采样覆盖不足或无法分离各阶分量",
    ),
    (
        0xff66,
        0x29,
        "谐波减速机力矩倍频辨识",
        "拟合残差或补偿幅值超限",
    ),
    (
        0xff41,
        0x2a,
        "摩擦与齿槽辨识",
        "启动条件不满足, 请检查停机状态, 编码器校准和辨识速度上限 (至少 0.10 rad/s)",
    ),
    (
        0xff42,
        0x2b,
        "摩擦与齿槽辨识",
        "未能在规定时间内完成稳定采样",
    ),
    (0xff43, 0x2c, "摩擦与齿槽辨识", "电流或速度超过辨识限制"),
    (0xff44, 0x2d, "摩擦与齿槽辨识", "编码器或电流反馈无效"),
    (0xff45, 0x2e, "摩擦与齿槽辨识", "稳定采样不足或波动过大"),
    (0xff46, 0x2f, "摩擦与齿槽辨识", "未能拟合出有效的摩擦模型"),
    (
        0xff47,
        0x30,
        "摩擦与齿槽辨识",
        "正反转一致性或拟合误差超出限制",
    ),
    (
        0xff48,
        0x31,
        "摩擦与齿槽辨识",
        "静摩擦启动确认超时: 规定时间内未检测到足够同向位移, 或断电后回弹过大",
    ),
    (
        0xff49,
        0x32,
        "摩擦与齿槽辨识",
        "多次测得的静摩擦启动电流不一致",
    ),
    (
        0xff4a,
        0x33,
        "摩擦与齿槽辨识",
        "温度反馈异常, 达到温度保护边界或预热超时",
    ),
    (
        0xff4b,
        0x34,
        "摩擦与齿槽辨识",
        "温点辨识需要完整九档速度和有效的电阻, 电流及温升率配置",
    ),
    (
        0xff4c,
        0x35,
        "摩擦与齿槽辨识",
        "该温点未获得有效的动态摩擦模型 (LuGre)",
    ),
    (
        0xff4d,
        0x36,
        "摩擦与齿槽辨识",
        "进入目标温区后未在设定时限内达到温度稳定条件",
    ),
    (
        0xff4e,
        0x37,
        "摩擦与齿槽辨识",
        "当前绕组温度高于所选温区, 请冷却后再启动",
    ),
];

pub fn words_any(words: &FaultWords) -> bool {
    words.iter().any(|&w| w != 0)
}

pub fn words_or(a: FaultWords, b: FaultWords) -> FaultWords {
    std::array::from_fn(|i| a[i] | b[i])
}

pub fn words_has_slot(words: &FaultWords, slot: usize) -> bool {
    slot < FAULT_SLOT_COUNT && (words[slot >> 5] & (1u32 << (slot & 31))) != 0
}

pub fn words_set_slot(words: &mut FaultWords, slot: usize) {
    if slot < FAULT_SLOT_COUNT {
        words[slot >> 5] |= 1u32 << (slot & 31);
    }
}

pub fn words_clear_slot(words: &mut FaultWords, slot: usize) {
    if slot < FAULT_SLOT_COUNT {
        words[slot >> 5] &= !(1u32 << (slot & 31));
    }
}

pub fn words_only_slot(words: &FaultWords, slot: usize) -> bool {
    let mut expected = [0u32; FAULT_WORD_COUNT];
    words_set_slot(&mut expected, slot);
    *words == expected
}

pub fn words_from_value(value: &serde_json::Value) -> FaultWords {
    let mut out = [0u32; FAULT_WORD_COUNT];
    if let Some(arr) = value.as_array() {
        for (i, item) in arr.iter().take(FAULT_WORD_COUNT).enumerate() {
            out[i] = item.as_u64().unwrap_or(0) as u32;
        }
    } else if let Some(v) = value.as_u64() {
        out[0] = v as u32;
    }
    out
}

pub fn format_words(words: &FaultWords) -> String {
    let parts: Vec<String> = words
        .iter()
        .enumerate()
        .filter(|&(_, &w)| w != 0)
        .map(|(i, w)| format!("W{i}:0x{w:08X}"))
        .collect();
    if parts.is_empty() {
        "0x00000000".into()
    } else {
        parts.join(" ")
    }
}

pub fn canonical_slot_detail(slot: usize) -> Option<(&'static str, &'static str)> {
    (0..FAULT_CANONICAL_COUNT)
        .find(|&idx| canonical_slot(idx) == slot)
        .map(|idx| {
            if idx < CORE_FAULT_ERRORS.len() {
                (CORE_FAULT_ERRORS[idx].1, CORE_FAULT_ERRORS[idx].2)
            } else {
                let row = CALIBRATION_ERRORS[idx - CORE_FAULT_ERRORS.len()];
                (row.2, row.3)
            }
        })
}

pub fn core_fault_detail(code: u16) -> Option<(&'static str, &'static str)> {
    CORE_FAULT_ERRORS
        .iter()
        .find(|row| row.0 == code)
        .map(|&(_, category, title)| (category, title))
}

pub fn calibration_detail(code: u16) -> Option<(&'static str, &'static str)> {
    CALIBRATION_ERRORS
        .iter()
        .find(|row| row.0 == code)
        .map(|&(_, _, group, reason)| (group, reason))
}

pub fn fault_by_code(
    diagnostics_or_defs: &serde_json::Value,
    code: u16,
) -> Option<(Option<&str>, &str)> {
    if code == 0 {
        return None;
    }
    fault_defs(diagnostics_or_defs)?.iter().find_map(|def| {
        let entry_code = def["code"].as_u64().and_then(|v| u16::try_from(v).ok())?;
        if entry_code != code {
            return None;
        }
        let title = def["title"].as_str().filter(|s| !s.is_empty())?;
        let category = def["category"].as_str().filter(|s| !s.is_empty());
        Some((category, title))
    })
}

pub fn code_detail(
    diagnostics_or_defs: &serde_json::Value,
    code: u16,
) -> Option<(Option<&str>, &str)> {
    if let Some((group, reason)) = calibration_detail(code) {
        return Some((Some(group), reason));
    }
    if let Some(found) = fault_by_code(diagnostics_or_defs, code) {
        return Some(found);
    }
    core_fault_detail(code).map(|(category, title)| (Some(category), title))
}

pub fn is_calibration_error(code: u16) -> bool {
    calibration_detail(code).is_some()
}

fn fault_defs(value: &serde_json::Value) -> Option<&[serde_json::Value]> {
    value
        .as_array()
        .or_else(|| value.get("faults").and_then(serde_json::Value::as_array))
        .map(Vec::as_slice)
}

pub fn def_slot(def: &serde_json::Value) -> Option<usize> {
    if let Some(slot) = def["slot"].as_u64() {
        let slot = usize::try_from(slot).ok()?;
        return (slot < FAULT_SLOT_COUNT).then_some(slot);
    }
    let word = def["word"].as_u64().unwrap_or(0) as usize;
    if word >= FAULT_WORD_COUNT {
        return None;
    }
    if let Some(bit_idx) = def["bitIndex"].as_u64() {
        let b = bit_idx as usize;
        return (b < 32).then_some(word * 32 + b);
    }
    let bit = def["bit"].as_u64().and_then(|v| u32::try_from(v).ok())?;
    (bit != 0 && bit.is_power_of_two()).then_some(word * 32 + bit.trailing_zeros() as usize)
}

pub fn fault_slot(diagnostics_or_defs: &serde_json::Value, id: &str, fallback: usize) -> usize {
    fault_defs(diagnostics_or_defs)
        .and_then(|defs| {
            defs.iter()
                .find(|d| d["id"].as_str() == Some(id))
                .and_then(def_slot)
        })
        .unwrap_or(fallback)
}

pub fn identity(diagnostics: &serde_json::Value, code: u16) -> u16 {
    if code == 0 {
        return 0;
    }
    diagnostics["faultCodeMap"]
        .as_object()
        .and_then(|map| map.get(&code.to_string()))
        .and_then(|v| v.as_u64())
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(code)
}

pub fn describe(code: u16, faults: &FaultWords, warnings: &FaultWords) -> String {
    describe_mapped(code, code, faults, warnings)
}

pub fn describe_mapped(
    code: u16,
    identity: u16,
    faults: &FaultWords,
    warnings: &FaultWords,
) -> String {
    let mut parts = Vec::new();
    if code != 0 {
        let mut message = format!("故障码 0x{code:04X}");
        if let Some((group, reason)) =
            calibration_detail(identity).or_else(|| core_fault_detail(identity))
        {
            message.push_str(&format!(" · {group} · {reason}"));
        }
        parts.push(message);
    }
    if words_any(faults) {
        parts.push(format!("故障字 {}", format_words(faults)));
    }
    if words_any(warnings) {
        parts.push(format!("警告字 {}", format_words(warnings)));
    }
    if parts.is_empty() {
        "设备错误和警告已清除".into()
    } else {
        parts.join(", ")
    }
}

pub fn fault_titles<'a>(
    diagnostics: &'a serde_json::Value,
    words: &FaultWords,
) -> (Vec<&'a str>, FaultWords) {
    let mut remaining = *words;
    let mut titles = Vec::new();
    for def in fault_defs(diagnostics).into_iter().flatten() {
        let Some(slot) = def_slot(def) else {
            continue;
        };
        if words_has_slot(&remaining, slot)
            && let Some(title) = def["title"].as_str().filter(|s| !s.is_empty())
        {
            titles.push(title);
            words_clear_slot(&mut remaining, slot);
        }
    }
    (titles, remaining)
}

fn format_word_hex(raw: u32) -> String {
    if raw <= 0xFFFF {
        format!("0x{raw:04X}")
    } else {
        format!("0x{raw:08X}")
    }
}

pub fn describe_word(diagnostics: &serde_json::Value, word_idx: usize, raw: u32) -> String {
    if raw == 0 {
        return "无".into();
    }
    let raw_hex = format_word_hex(raw);
    if word_idx >= FAULT_WORD_COUNT {
        return raw_hex;
    }
    let has_defs = fault_defs(diagnostics).is_some_and(|defs| !defs.is_empty());
    let (mut names, remaining) = if has_defs {
        let mut words = [0u32; FAULT_WORD_COUNT];
        words[word_idx] = raw;
        let (titles, rem) = fault_titles(diagnostics, &words);
        (
            titles.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            rem[word_idx],
        )
    } else {
        let mut names = Vec::new();
        let mut rem = raw;
        for bit in 0..32usize {
            let mask = 1u32 << bit;
            if rem & mask == 0 {
                continue;
            }
            let slot = word_idx * 32 + bit;
            if let Some((_, title)) = canonical_slot_detail(slot) {
                names.push(title.to_owned());
                rem &= !mask;
            }
        }
        (names, rem)
    };
    if names.is_empty() {
        format!("未知故障位 ({raw_hex})")
    } else {
        if remaining != 0 {
            names.push(format!("未知位 {}", format_word_hex(remaining)));
        }
        format!("{} ({raw_hex})", names.join(" · "))
    }
}

pub fn describe_torque_reason(raw: u32) -> String {
    if raw == 0 {
        return "无".into();
    }
    const BITS: &[(u32, &str)] = &[
        (1 << 0, "力矩采样缺失"),
        (1 << 1, "力矩数值无效"),
        (1 << 2, "采样周期异常"),
        (1 << 3, "电机编码器反馈无效"),
        (1 << 4, "输出轴编码器反馈无效"),
        (1 << 5, "谐波减速机力矩倍频补偿异常"),
        (1 << 6, "力矩滤波异常"),
        (1 << 7, "力矩控制器异常"),
        (1 << 8, "力矩电流换算异常"),
        (1 << 9, "扰动观测器异常"),
        (1 << 10, "力矩传感器热梯度补偿异常"),
    ];
    let mut names = Vec::new();
    let mut remaining = raw;
    for &(mask, label) in BITS {
        if remaining & mask != 0 {
            names.push(label.to_owned());
            remaining &= !mask;
        }
    }
    let raw_hex = format_word_hex(raw);
    if names.is_empty() {
        format!("未知原因 ({raw_hex})")
    } else {
        if remaining != 0 {
            names.push(format!("未知位 {}", format_word_hex(remaining)));
        }
        format!("{} ({raw_hex})", names.join(" · "))
    }
}

pub fn describe_with_diagnostics(
    diagnostics: &serde_json::Value,
    code: u16,
    faults: &FaultWords,
    warnings: &FaultWords,
) -> String {
    let id = identity(diagnostics, code);
    let mut parts = Vec::new();
    if code != 0 {
        let mut message = format!("故障码 0x{code:04X}");
        if !words_any(faults)
            && let Some((group, reason)) = code_detail(diagnostics, id)
        {
            match group {
                Some(group) => message.push_str(&format!(" · {group} · {reason}")),
                None => message.push_str(&format!(" · {reason}")),
            }
        }
        parts.push(message);
    }
    if words_any(faults) {
        let (names, _) = fault_titles(diagnostics, faults);
        if names.is_empty() {
            parts.push(format!("故障字 {}", format_words(faults)));
        } else {
            parts.push(format!(
                "故障: {} ({})",
                names.join(" · "),
                format_words(faults)
            ));
        }
    }
    if words_any(warnings) {
        let (names, _) = fault_titles(diagnostics, warnings);
        if names.is_empty() {
            parts.push(format!("警告字 {}", format_words(warnings)));
        } else {
            parts.push(format!(
                "警告: {} ({})",
                names.join(" · "),
                format_words(warnings)
            ));
        }
    }
    if parts.is_empty() {
        "设备错误和警告已清除".into()
    } else {
        parts.join(", ")
    }
}

#[test]
fn describe_with_diagnostics_handles_multi_word_faults() {
    let diagnostics = serde_json::json!({
        "faults": [
            {"word": 0, "bitIndex": 1, "bit": 1u32 << 1, "slot": 1, "id": "motor_overtemperature", "title": "电机过温"},
            {"word": 2, "bitIndex": 1, "bit": 1u32 << 1, "slot": 65, "id": "timing", "title": "FOC 周期异常"},
            {"word": 2, "bitIndex": 2, "bit": 1u32 << 2, "slot": 66, "id": "encoder_electrical_offset", "title": "电角度零位未校准"},
            {"word": 2, "bitIndex": 7, "bit": 1u32 << 7, "slot": 71, "id": "calibration_6202", "title": "无感控制失锁或转速超差"},
            {"word": 4, "bitIndex": 2, "bit": 1u32 << 2, "slot": 130, "id": "calibration_ff83", "title": "运动或采样超时"}
        ]
    });
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0x6102, &[1 << 1, 0, 1 << 2, 0, 0, 0], &[0; 6]),
        "故障码 0x6102, 故障: 电机过温 · 电角度零位未校准 (W0:0x00000002 W2:0x00000004)"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0x6202, &[0, 0, 1 << 7, 0, 0, 0], &[0; 6]),
        "故障码 0x6202, 故障: 无感控制失锁或转速超差 (W2:0x00000080)"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0xff83, &[0, 0, 0, 0, 1 << 2, 0], &[0; 6]),
        "故障码 0xFF83, 故障: 运动或采样超时 (W4:0x00000004)"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0, &[0; 6], &[1 << 1, 0, 0, 0, 0, 0]),
        "警告: 电机过温 (W0:0x00000002)"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0, &[0; 6], &[0; 6]),
        "设备错误和警告已清除"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0x8110, &[0; 6], &[0; 6]),
        "故障码 0x8110 · 监控 · 指令超时或无效"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0x9999, &[0; 6], &[0; 6]),
        "故障码 0x9999"
    );
    let with_custom_code = serde_json::json!({
        "faults": [
            {"word": 2, "bitIndex": 2, "bit": 4, "slot": 66, "id": "custom", "title": "自定义指令故障", "category": "监控", "code": 0x8111u32}
        ]
    });
    assert_eq!(
        describe_with_diagnostics(&with_custom_code, 0x8111, &[0; 6], &[0; 6]),
        "故障码 0x8111 · 监控 · 自定义指令故障"
    );
}

#[test]
fn every_calibration_reason_has_a_unique_wire_code_and_reason_byte() {
    for (idx, &(code, reason_byte, group, reason)) in CALIBRATION_ERRORS.iter().enumerate() {
        assert_eq!(reason_byte as usize, idx + 1);
        assert!(
            (0x6201..=0x6205).contains(&code)
                || (0xff01..=0xff06).contains(&code)
                || (0xff11..=0xff17).contains(&code)
                || (0xff21..=0xff26).contains(&code)
                || (0xff41..=0xff4e).contains(&code)
                || (0xff61..=0xff66).contains(&code)
                || (0xff81..=0xff8b).contains(&code),
            "unexpected code 0x{code:04X}"
        );
        assert_eq!(
            CALIBRATION_ERRORS
                .iter()
                .filter(|row| row.0 == code)
                .count(),
            1
        );
        let text = describe(code, &[0; 6], &[0; 6]);
        assert!(text.contains(group) && text.contains(reason) && !text.contains("0x0000"));
    }
    assert!(describe(0xff43, &[0, 0, 0, 0, 0, 4], &[0, 2, 0, 0, 0, 0]).contains("W5:0x00000004"));
    assert_eq!(describe(0, &[0; 6], &[0; 6]), "设备错误和警告已清除");
}

#[test]
fn describe_word_and_torque_reason_decode_canonical_and_custom_bits() {
    assert_eq!(describe_word(&serde_json::Value::Null, 0, 0), "无");
    assert_eq!(
        describe_word(&serde_json::Value::Null, 0, 0x0011),
        "电机缺相 · 力矩传感器通信超时 (0x0011)"
    );
    assert_eq!(
        describe_word(&serde_json::Value::Null, 1, 1 << 2),
        "母线过压 (0x0004)"
    );
    assert_eq!(
        describe_word(&serde_json::Value::Null, 5, 1 << 2),
        "电流或速度超过辨识限制 (0x0004)"
    );
    assert_eq!(
        describe_word(&serde_json::Value::Null, 0, 0x8000),
        "未知故障位 (0x8000)"
    );
    assert_eq!(
        describe_word(&serde_json::Value::Null, 0, 0x8001),
        "电机缺相 · 未知位 0x8000 (0x8001)"
    );
    let custom = serde_json::json!({
        "faults": [
            {"word": 0, "bitIndex": 4, "bit": 1u32 << 4, "slot": 4, "id": "custom", "title": "自定义故障"}
        ]
    });
    assert_eq!(describe_word(&custom, 0, 1 << 4), "自定义故障 (0x0010)");

    assert_eq!(describe_torque_reason(0), "无");
    assert_eq!(
        describe_torque_reason(1 | 4),
        "力矩采样缺失 · 采样周期异常 (0x0005)"
    );
    assert_eq!(describe_torque_reason(0x8000), "未知原因 (0x8000)");
}
