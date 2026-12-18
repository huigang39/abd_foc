//! Shared by the project fault page, live status, and the workflow/device logs.
//! The lower byte is internal to firmware, the wire value is a complete u16.
// Bit-only reports from older firmware have no per-cause code.
pub const SENSORLESS_CONTROL_TITLE: &str = "无感控制（未提供具体原因）";
pub const PHASE_SAMPLING_TITLE: &str = "相电流采样异常";
pub const PHASE_OFFSET_TITLE: &str = "相电流零偏异常";

/// Old project catalogs and device profiles used different labels for this bit.
/// Preserve custom display names and the separate, detailed observer diagnostics.
pub fn fault_title<'a>(id: &str, title: &'a str) -> &'a str {
    if id == "adc" && matches!(title.trim(), "电流采样异常" | "ADC") {
        return PHASE_SAMPLING_TITLE;
    }
    if id == "phase_current_offset" && matches!(title.trim(), "电流采样零偏超限" | "PHASE_CURRENT_OFFSET") {
        return PHASE_OFFSET_TITLE;
    }
    if id == "sensorless"
        && matches!(title.trim(), "无感控制异常" | "无感启动 / 失锁" | "无感启动/失锁" | "无感启动失败或观测器失锁")
    {
        return SENSORLESS_CONTROL_TITLE;
    }
    title
}

// Only E1–E7 are the device's detailed calibration responses. The driver
// and control software also report their own diagnostics over the same wire.
pub const SOFTWARE: &str = "软件";
pub const CALIBRATION_ERRORS: &[(u16, &str, &str)] = &[
    (0xc0e1, "编码器标定", "气隙过近"),
    (0xc0e2, "编码器标定", "气隙过远"),
    (0xc0e3, "编码器标定", "正余弦幅值比例过低"),
    (0xc0e4, "编码器标定", "主辅码道相对位置偏差过大"),
    (0xc0e5, "编码器标定", "主辅码道方向相反"),
    (0xc0e6, "编码器标定", "转动方向未锁定"),
    (0xc0e7, "编码器标定", "编码器报告标定超时"),
    (0xc0f0, "编码器标定", "状态查询超时，查询状态或失败原因后在规定时间内未收到完整回包"),
    (0xc0f1, "编码器标定", "标定通信中断或硬件服务无响应"),
    (0xc0f2, "编码器标定", "标定应答帧异或校验失败"),
    (0xc0f3, "编码器标定", "标定应答异常，命令不匹配、状态未知或失败原因无效"),
    (0xc0f4, "编码器标定", "标定驱动不可用、启动请求被拒绝或标定配置无效"),
    (0xc0f7, "编码器标定", "标定流程超时，单轴或双轴流程未在设定时限内完成"),
    (0xc0f5, SOFTWARE, "无感控制锁定超时，未能在规定时间内稳定锁定"),
    (0xc0f6, SOFTWARE, "无感控制失锁或转速超差"),
    (0xc0f8, SOFTWARE, "无感控制配置无效，启动参数或高频注入参数未通过检查"),
    (0xc0f9, SOFTWARE, "无感控制输入无效，控制周期、目标转速、电流指令或高频注入电流采样无效"),
    (0xc0fa, SOFTWARE, "无感控制高频注入极性辨识失败，正反向有效样本不足或电流响应对比度过低"),
    (0xc001, "电角度零位校准", "校准转动反馈无效"),
    (0xc002, "电角度零位校准", "校准编码器方向不一致"),
    (0xc003, "电角度零位校准", "校准电角度偏差超限"),
    (0xc004, "电角度零位校准", "校准输出轴运动不匹配"),
    (0xc005, "电角度零位校准", "校准测量结果过于分散"),
    (0xc007, "电角度零位校准", "编码器反馈持续无效，请检查编码器通信"),
    (0xc050, "摩擦辨识", "启动条件不满足，请检查停机状态、编码器校准和辨识速度上限（至少 0.10 rad/s）"),
    (0xc051, "摩擦辨识", "未能在规定时间内完成稳定采样"),
    (0xc052, "摩擦辨识", "电流或速度超过辨识限制"),
    (0xc053, "摩擦辨识", "编码器或电流反馈无效"),
    (0xc054, "摩擦辨识", "稳定采样不足或波动过大"),
    (0xc055, "摩擦辨识", "未能拟合出有效的摩擦模型"),
    (0xc056, "摩擦辨识", "正反转一致性或拟合误差超出限制"),
    (0xc057, "摩擦辨识", "静摩擦起动确认超时，规定时间内未检测到足够的同向位移，或撤流后回弹过大"),
    (0xc058, "摩擦辨识", "多次测得的静摩擦起动电流不一致"),
    (0xc059, "摩擦辨识", "温度反馈异常、达到温度保护边界或预热超时"),
    (0xc05a, "摩擦辨识", "温点辨识需要完整九档速度和有效的电阻、电流及温升率配置"),
    (0xc05b, "摩擦辨识", "该温点未获得有效的 LuGre 动态模型"),
    (0xc05c, "摩擦辨识", "进入目标温区后未在设定时限内达到均热条件"),
    (0xc05d, "摩擦辨识", "当前绕组温度高于所选温区，请冷却后再启动"),
    (0xc090, "负载力矩倍频辨识", "启动条件或原始传感器数据无效"),
    (0xc091, "负载力矩倍频辨识", "采样间隔超限"),
    (0xc092, "负载力矩倍频辨识", "正反转扫描超时"),
    (0xc093, "负载力矩倍频辨识", "扫描速度超限"),
    (0xc094, "负载力矩倍频辨识", "正反向采样覆盖不足或无法分离各阶分量"),
    (0xc095, "负载力矩倍频辨识", "拟合残差或补偿幅值超限"),
    (0xc006, "力矩传感器标零", "标零开始前执行器尚未停稳"),
    (0xc040, "力矩传感器标零", "标零启动条件不满足，请检查配置、传感器反馈和撤流状态"),
    (0xc041, "力矩传感器标零", "运动或采样超时"),
    (0xc042, "力矩传感器标零", "未稳定回到标零采样位置"),
    (0xc043, "力矩传感器标零", "编码器或力矩传感器反馈无效"),
    (0xc044, "力矩传感器标零", "力矩采样波动过大"),
    (0xc045, "力矩传感器标零", "力矩采样持续漂移"),
    (0xc046, "力矩传感器标零", "正反方向的力矩差值过大"),
    (0xc047, "力矩传感器标零", "多次标零结果不一致"),
    (0xc048, "力矩传感器标零", "采样时未保持停稳, 或 PWM, 电流未归零"),
    (0xc049, "力矩传感器标零", "撤力后回弹超出轴承滞回模型的有效范围，或修正后零点重复性不足"),
];

pub fn calibration_detail(code: u16) -> Option<(&'static str, &'static str)> {
    // Old recordings can carry axis stages as errors. Never offer them as policies.
    match code {
        0xc036 => Some(("编码器标定", "输出轴端标定失败，未读到详细原因")),
        0xc03f => Some(("编码器标定", "电机端标定失败，未读到详细原因")),
        _ => CALIBRATION_ERRORS.iter().find(|row| row.0 == code).map(|&(_, group, reason)| (group, reason)),
    }
}

/// Resolve an on-wire fault number using the active firmware profile.
/// Zero explicitly marks a former detail slot now held by an ordinary fault.
pub fn identity(diagnostics: &serde_json::Value, code: u16) -> u16 {
    if code == 0 { return 0; }
    diagnostics["faultCodeMap"].as_object()
        .and_then(|map| map.get(&code.to_string()))
        .and_then(|v| v.as_u64()).and_then(|v| u16::try_from(v).ok()).unwrap_or(code)
}

pub fn describe(code: u16, faults: u32, warnings: u32) -> String {
    describe_mapped(code, code, faults, warnings)
}

pub fn describe_mapped(code: u16, identity: u16, faults: u32, warnings: u32) -> String {
    let mut parts = Vec::new();
    if code != 0 {
        let mut message = format!("故障码 0x{code:04X}");
        if let Some((group, reason)) = calibration_detail(identity) {
            message.push_str(&format!(" · {group} · {reason}"));
        }
        parts.push(message);
    }
    if faults != 0 {
        parts.push(format!("故障字 0x{faults:08X}"));
    }
    if warnings != 0 {
        parts.push(format!("警告字 0x{warnings:08X}"));
    }
    if parts.is_empty() { "设备错误和警告已清除".into() } else { parts.join("，") }
}

#[test]
fn every_calibration_reason_has_a_unique_wire_code() {
    for &(code, group, reason) in CALIBRATION_ERRORS {
        assert_eq!(code >> 8, 0xc0);
        assert_eq!(CALIBRATION_ERRORS.iter().filter(|row| row.0 == code).count(), 1);
        let text = describe(code, 0, 0);
        assert!(text.contains(group) && text.contains(reason) && !text.contains("0x0000"));
    }
    assert!(describe(0xc052, 0x80000080, 2).contains("0x80000080"));
    assert_eq!(describe(0, 0, 0), "设备错误和警告已清除");
}
