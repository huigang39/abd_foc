pub const PHASE_SAMPLING_TITLE: &str = "相电流采样异常";
pub const PHASE_OFFSET_TITLE: &str = "相电流零偏异常";

pub const SOFTWARE: &str = "软件";

pub const FAULT_WORD_COUNT: usize = 5;
pub const FAULT_SLOT_COUNT: usize = FAULT_WORD_COUNT * 32;
pub const FAULT_CANONICAL_COUNT: usize = 77;

pub const FAULT_WORD_TITLES: [&str; FAULT_WORD_COUNT] =
    ["执行器", "驱动板", "软件", "校准", "辨识"];
pub const FAULT_WORD_KEYS: [&str; FAULT_WORD_COUNT] = [
    "actuator",
    "board",
    "software",
    "calibration",
    "identification",
];
pub const FAULT_WORD_SIGNAL_IDS: [&str; FAULT_WORD_COUNT] = [
    "fault_bits",
    "fault_bits_1",
    "fault_bits_2",
    "fault_bits_3",
    "fault_bits_4",
];

pub const DEFAULT_MOTOR_TEMP_SLOT: usize = 1;
pub const DEFAULT_ELECTRICAL_OFFSET_SLOT: usize = 2;
pub const DEFAULT_INVERTER_TEMP_SLOT: usize = 36;

pub type FaultWords = [u32; FAULT_WORD_COUNT];

pub const CORE_FAULT_ERRORS: &[(u16, &str, &str)] = &[
    (0x2320, "电流", "电机缺相"),
    (0x4310, "温度", "电机过温"),
    (0x7122, "传感器", "电角度零位未校准"),
    (0x7301, "传感器", "编码器通信超时"),
    (0x7302, "传感器", "编码器数据校验失败"),
    (0x7311, "传感器", "力矩传感器通信超时"),
    (0x7312, "传感器", "力矩传感器数据校验失败"),
    (0x7321, "传感器", "电机超速"),
    (0x7322, "传感器", "电机轴气隙异常"),
    (0x7323, "传感器", "编码器过温"),
    (0x2210, "电流", PHASE_OFFSET_TITLE),
    (0x2310, "电流", "相电流过流"),
    (0x3210, "电压", "母线过压"),
    (0x3220, "电压", "母线欠压"),
    (0x4210, "温度", "驱动板过温"),
    (0x5210, "硬件", PHASE_SAMPLING_TITLE),
    (0x5410, "硬件", "栅极驱动故障"),
    (0x6101, SOFTWARE, "控制数值异常"),
    (0x6102, SOFTWARE, "控制周期异常"),
    (0x8110, "监控", "控制指令超时或无效"),
    (0x8401, "监控", "超速保护"),
    (0x8611, "监控", "振荡保护"),
];

pub const CALIBRATION_ERRORS: &[(u16, u8, &str, &str)] = &[
    (
        0x6201,
        0xf5,
        SOFTWARE,
        "无感控制锁定超时, 未能在规定时间内稳定锁定",
    ),
    (0x6202, 0xf6, SOFTWARE, "无感控制失锁或转速超差"),
    (
        0x6203,
        0xf8,
        SOFTWARE,
        "无感控制配置无效, 启动参数或高频注入参数未通过检查",
    ),
    (
        0x6204,
        0xf9,
        SOFTWARE,
        "无感控制输入无效, 控制周期, 目标转速, 电流指令或高频注入电流采样无效",
    ),
    (
        0x6205,
        0xfa,
        SOFTWARE,
        "无感控制高频注入极性辨识失败, 正反向有效样本不足或电流响应对比度过低",
    ),
    (0xff01, 0xe1, "编码器标定", "气隙过近"),
    (0xff02, 0xe2, "编码器标定", "气隙过远"),
    (0xff03, 0xe3, "编码器标定", "正余弦幅值比例过低"),
    (0xff04, 0xe4, "编码器标定", "主辅码道相对位置偏差过大"),
    (0xff05, 0xe5, "编码器标定", "主辅码道方向相反"),
    (0xff06, 0xe6, "编码器标定", "转动方向未锁定"),
    (0xff07, 0xe7, "编码器标定", "编码器报告标定超时"),
    (
        0xff08,
        0xf0,
        "编码器标定",
        "状态查询超时, 查询状态或失败原因后在规定时间内未收到完整回包",
    ),
    (0xff09, 0xf1, "编码器标定", "标定通信中断或硬件服务无响应"),
    (0xff0a, 0xf2, "编码器标定", "标定应答帧异或校验失败"),
    (
        0xff0b,
        0xf3,
        "编码器标定",
        "标定应答异常, 命令不匹配, 状态未知或失败原因无效",
    ),
    (
        0xff0c,
        0xf4,
        "编码器标定",
        "标定驱动不可用, 启动请求被拒绝或标定配置无效",
    ),
    (
        0xff0d,
        0xf7,
        "编码器标定",
        "标定流程超时, 单轴或双轴流程未在设定时限内完成",
    ),
    (0xff21, 0x01, "电角度零位校准", "校准转动反馈无效"),
    (0xff22, 0x02, "电角度零位校准", "校准编码器方向不一致"),
    (0xff23, 0x03, "电角度零位校准", "校准电角度偏差超限"),
    (0xff24, 0x04, "电角度零位校准", "校准输出轴运动不匹配"),
    (0xff25, 0x05, "电角度零位校准", "校准测量结果过于分散"),
    (
        0xff26,
        0x07,
        "电角度零位校准",
        "编码器反馈持续无效, 请检查编码器通信",
    ),
    (
        0xff41,
        0x50,
        "摩擦辨识",
        "启动条件不满足, 请检查停机状态, 编码器校准和辨识速度上限 (至少 0.10 rad/s)",
    ),
    (0xff42, 0x51, "摩擦辨识", "未能在规定时间内完成稳定采样"),
    (0xff43, 0x52, "摩擦辨识", "电流或速度超过辨识限制"),
    (0xff44, 0x53, "摩擦辨识", "编码器或电流反馈无效"),
    (0xff45, 0x54, "摩擦辨识", "稳定采样不足或波动过大"),
    (0xff46, 0x55, "摩擦辨识", "未能拟合出有效的摩擦模型"),
    (0xff47, 0x56, "摩擦辨识", "正反转一致性或拟合误差超出限制"),
    (
        0xff48,
        0x57,
        "摩擦辨识",
        "静摩擦启动确认超时: 规定时间内未检测到足够同向位移, 或断电后回弹过大",
    ),
    (0xff49, 0x58, "摩擦辨识", "多次测得的静摩擦启动电流不一致"),
    (
        0xff4a,
        0x59,
        "摩擦辨识",
        "温度反馈异常, 达到温度保护边界或预热超时",
    ),
    (
        0xff4b,
        0x5a,
        "摩擦辨识",
        "温点辨识需要完整九档速度和有效的电阻, 电流及温升率配置",
    ),
    (
        0xff4c,
        0x5b,
        "摩擦辨识",
        "该温点未获得有效的动态摩擦模型 (LuGre)",
    ),
    (
        0xff4d,
        0x5c,
        "摩擦辨识",
        "进入目标温区后未在设定时限内达到温度稳定条件",
    ),
    (
        0xff4e,
        0x5d,
        "摩擦辨识",
        "当前绕组温度高于所选温区, 请冷却后再启动",
    ),
    (
        0xff61,
        0x90,
        "负载力矩倍频辨识",
        "启动条件或原始传感器数据无效",
    ),
    (0xff62, 0x91, "负载力矩倍频辨识", "采样间隔超限"),
    (0xff63, 0x92, "负载力矩倍频辨识", "正反转扫描超时"),
    (0xff64, 0x93, "负载力矩倍频辨识", "辨识速度超限"),
    (
        0xff65,
        0x94,
        "负载力矩倍频辨识",
        "正反向采样覆盖不足或无法分离各阶分量",
    ),
    (0xff66, 0x95, "负载力矩倍频辨识", "拟合残差或补偿幅值超限"),
    (0xff81, 0x06, "力矩传感器标零", "标零开始前执行器尚未停稳"),
    (
        0xff82,
        0x40,
        "力矩传感器标零",
        "标零启动条件不满足, 请检查配置, 传感器反馈和零电流状态",
    ),
    (0xff83, 0x41, "力矩传感器标零", "运动或采样超时"),
    (0xff84, 0x42, "力矩传感器标零", "未稳定回到标零采样位置"),
    (0xff85, 0x43, "力矩传感器标零", "编码器或力矩传感器反馈无效"),
    (0xff86, 0x44, "力矩传感器标零", "力矩采样波动过大"),
    (0xff87, 0x45, "力矩传感器标零", "力矩采样持续漂移"),
    (0xff88, 0x46, "力矩传感器标零", "正反方向的力矩差值过大"),
    (0xff89, 0x47, "力矩传感器标零", "多次标零结果不一致"),
    (
        0xff8a,
        0x48,
        "力矩传感器标零",
        "采样时未保持静止, 或 PWM 与电流未归零",
    ),
    (
        0xff8b,
        0x49,
        "力矩传感器标零",
        "断电后回弹超出轴承滞回模型的有效范围, 或修正后零点重复性不足",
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

pub fn fault_by_code<'a>(
    diagnostics_or_defs: &'a serde_json::Value,
    code: u16,
) -> Option<(Option<&'a str>, &'a str)> {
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

pub fn code_detail<'a>(
    diagnostics_or_defs: &'a serde_json::Value,
    code: u16,
) -> Option<(Option<&'a str>, &'a str)> {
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
            {"word": 0, "bitIndex": 2, "bit": 1u32 << 2, "slot": 2, "id": "encoder_electrical_offset", "title": "电角度零位未校准"},
            {"word": 0, "bitIndex": 1, "bit": 1u32 << 1, "slot": 1, "id": "motor_overtemperature", "title": "电机过温"},
            {"word": 2, "bitIndex": 1, "bit": 1u32 << 1, "slot": 65, "id": "timing", "title": "控制周期异常"},
            {"word": 2, "bitIndex": 6, "bit": 1u32 << 6, "slot": 70, "id": "calibration_6202", "title": "无感控制失锁或转速超差"},
            {"word": 3, "bitIndex": 21, "bit": 1u32 << 21, "slot": 117, "id": "calibration_ff83", "title": "运动或采样超时"}
        ]
    });
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0x6102, &[1 << 2, 0, 1 << 1, 0, 0], &[0; 5]),
        "故障码 0x6102, 故障: 电角度零位未校准 · 控制周期异常 (W0:0x00000004 W2:0x00000002)"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0x6202, &[0, 0, 1 << 6, 0, 0], &[0; 5]),
        "故障码 0x6202, 故障: 无感控制失锁或转速超差 (W2:0x00000040)"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0xff83, &[0, 0, 0, 1 << 21, 0], &[0; 5]),
        "故障码 0xFF83, 故障: 运动或采样超时 (W3:0x00200000)"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0, &[0; 5], &[1 << 1, 0, 0, 0, 0]),
        "警告: 电机过温 (W0:0x00000002)"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0, &[0; 5], &[0; 5]),
        "设备错误和警告已清除"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0x8110, &[0; 5], &[0; 5]),
        "故障码 0x8110 · 监控 · 控制指令超时或无效"
    );
    assert_eq!(
        describe_with_diagnostics(&diagnostics, 0x9999, &[0; 5], &[0; 5]),
        "故障码 0x9999"
    );
    let with_custom_code = serde_json::json!({
        "faults": [
            {"word": 2, "bitIndex": 2, "bit": 4, "slot": 66, "id": "custom", "title": "自定义指令故障", "category": "监控", "code": 0x8111u32}
        ]
    });
    assert_eq!(
        describe_with_diagnostics(&with_custom_code, 0x8111, &[0; 5], &[0; 5]),
        "故障码 0x8111 · 监控 · 自定义指令故障"
    );
}

#[test]
fn every_calibration_reason_has_a_unique_wire_code_and_reason_byte() {
    for &(code, reason_byte, group, reason) in CALIBRATION_ERRORS {
        assert!(
            (0x6201..=0x6205).contains(&code) || (0xff01..=0xff8b).contains(&code),
            "unexpected code 0x{code:04X}"
        );
        assert_eq!(
            CALIBRATION_ERRORS
                .iter()
                .filter(|row| row.0 == code)
                .count(),
            1
        );
        assert_eq!(
            CALIBRATION_ERRORS
                .iter()
                .filter(|row| row.1 == reason_byte)
                .count(),
            1
        );
        let text = describe(code, &[0; 5], &[0; 5]);
        assert!(text.contains(group) && text.contains(reason) && !text.contains("0x0000"));
    }
    assert!(describe(0xff43, &[0, 0, 0, 0, 4], &[0, 2, 0, 0, 0]).contains("W4:0x00000004"));
    assert_eq!(describe(0, &[0; 5], &[0; 5]), "设备错误和警告已清除");
}
