//! 0xC0xx identifies the internal reason, independently of the reported number. Protection
//! settings are indexed by the low byte, independently of the 32 trip bits.
use rt_shared::drive_error::CALIBRATION_ERRORS;
use serde_json::{Value, json};
use std::sync::LazyLock;

pub struct Reason {
    pub code: u16,
    pub kind: String,
    pub project: &'static str,
    pub label: &'static str,
    pub message: &'static str,
}

pub static REASONS: LazyLock<Vec<Reason>> = LazyLock::new(|| {
    CALIBRATION_ERRORS
        .iter()
        .map(|&(code, project, message)| {
            let kind = super::firmware_policy::CALIBRATION_FAULTS
                .iter()
                .find(|(id, _)| *id == code as u8)
                .map(|(_, name)| (*name).to_owned())
                .unwrap_or_else(|| format!("calibration_{code:04x}"));
            let label = match code {
                0xc0e7 => "编码器报告标定超时",
                0xc0f0 => "状态查询超时",
                0xc0f1 => "标定通信中断",
                0xc0f7 => "标定流程超时",
                0xc0f2 => "标定帧校验失败",
                0xc0f3 => "标定应答异常",
                0xc0f4 => "驱动或标定配置不可用",
                0xc0f5 => "无感控制锁定超时",
                0xc0f8 => "无感控制配置无效",
                0xc0f9 => "无感控制输入无效",
                0xc0fa => "高频注入极性辨识失败",
                0xc001 => "转动反馈无效",
                0xc002 => "编码器方向不一致",
                0xc003 => "电角度偏差超限",
                0xc004 => "输出轴运动不匹配",
                0xc005 => "测量结果过于分散",
                0xc007 => "编码器反馈持续无效",
                0xc050 => "辨识启动条件不满足",
                0xc051 => "稳定采样超时",
                0xc052 => "电流或速度超限",
                0xc053 => "编码器或电流反馈无效",
                0xc054 => "稳定采样不足或波动过大",
                0xc055 => "摩擦模型拟合失败",
                0xc056 => "正反转一致性或拟合误差超限",
                0xc057 => "静摩擦起动确认超时",
                0xc058 => "静摩擦起动电流不一致",
                0xc059 => "温度异常或预热超时",
                0xc05a => "温点辨识配置无效",
                0xc05b => "LuGre 动态模型无效",
                0xc05c => "均热超时",
                0xc05d => "绕组温度高于所选温区",
                0xc090 => "启动条件或传感器数据无效",
                0xc094 => "角度覆盖不足或阶次分离失败",
                0xc095 => "拟合残差或补偿幅值超限",
                0xc006 => "标零前未停稳",
                0xc040 => "标零启动条件不满足",
                0xc041 => "运动或采样超时",
                0xc042 => "未稳定回到标零位置",
                0xc043 => "编码器或力矩反馈无效",
                0xc044 => "力矩采样波动过大",
                0xc045 => "力矩采样持续漂移",
                0xc046 => "正反向力矩差值过大",
                0xc047 => "多次标零结果不一致",
                0xc048 => "采样未停稳或未撤流",
                0xc049 => "回弹或零点重复性超限",
                _ => message,
            };
            Reason {
                code,
                kind,
                project,
                label,
                message,
            }
        })
        .collect()
});

pub fn explanation(r: &Reason) -> &'static str {
    match r.code {
        0xc0e1 => "弓望返回 E1，安装气隙小于允许下限",
        0xc0e2 => "弓望返回 E2，安装气隙超过允许上限",
        0xc0e3 => "弓望返回 E3，正弦与余弦通道的幅值比例未达标",
        0xc0e4 => "弓望返回 E4，主码道与辅助码道的相对位置超出容差",
        0xc0e5 => "弓望返回 E5，主码道与辅助码道测得的方向相反",
        0xc0e6 => "弓望返回 E6，未能确认本次标定的转动方向",
        0xc0e7 => "弓望返回 E7，编码器内部标定超过时限",
        0xc0f6 => "运行中失去角度锁定，或估算转速与目标转速偏差过大",
        0xc040 => "标零配置或反馈无效，或 PWM 未关闭、电流未满足撤流条件",
        0xc043 => "编码器或力矩数据无效，或力矩采样序号未按时更新",
        0xc048 => "采样时 PWM 仍开启，或电流超过撤流上限",
        0xc049 => "回弹修正量超限，或修正后超出正反向差值或零点极差上限",
        0xc050 => "启动未就绪、速度或电流过高，或有效速度档位不足",
        0xc051 => "辨识、停稳或撤流超时，或采样间隔过长",
        0xc052 => "超过校准页辨识电流或速度限制，或预热期间堵转",
        0xc055 => "无法求解有效摩擦模型，或偏置及峰值误差超出残差限制",
        0xc058 => "三次起动电流极差超过中值比例和拟合残差倍数中的较大值",
        0xc05b => "温点数据非有限值、温度越界，或 LuGre 参数不满足模型约束",
        0xc095 => "拟合残差或补偿幅值超限，幅值上限按正反向较小可用力矩计算",
        0xc053 => "采样时未取得有效的编码器数据或相电流反馈",
        0xc054 => "稳定段样本不足，或样本波动超过辨识容差",
        0xc091 => "连续两次力矩采样的时间间隔超过允许上限",
        0xc092 => "正向或反向扫描未在规定时间内完成",
        0xc093 => "扫描期间测得的转速超出辨识允许范围",
        0xc041 => "未能在规定时间内完成标零运动或采集足够样本",
        0xc042 => "执行器未回到目标位置，或回到后未能保持稳定",
        0xc044 => "同一采样窗口内的力矩变化超过允许范围",
        0xc045 => "采样期间力矩持续向同一方向变化，零点不稳定",
        0xc047 => "各轮测得的零点差异超出允许范围",
        _ => r.message,
    }
}

pub fn reason(kind: &str) -> Option<&'static Reason> {
    if !kind.starts_with("calibration_") {
        return None;
    }
    REASONS.iter().find(|r| r.kind == kind)
}

/// Use the same procedure switches for the selector and the generated firmware.
pub fn procedure_enabled(project: &Value, procedure: &str) -> bool {
    let calibration = &project["instances"]["app-calibration"];
    let driver = &project["instances"]["hw-drivers"];
    let params = &driver["parameters"];
    if procedure == "torque_zero" {
        return driver["enabled"] == true && driver["runtimeEnabled"] == true
            && params["torqueCapability"] == "present"
            && crate::configuration::items(&project["instances"]["app-params"]["parameters"]["zeroing"])
                .iter().any(|item| item == procedure);
    }
    calibration["enabled"] == true && calibration["runtimeEnabled"] == true
        && (procedure != "motor_encoder_nonlinear" || params["motorEncoderVendor"] == "gongwang")
        && ["procedures", "enabledProcedures"].iter().all(|&key|
            crate::configuration::items(&calibration["parameters"][key]).iter().any(|p| p == procedure))
}

// Inactive policies stay in the project so switching calibration methods
// never destroys an operator's selections or their response settings.
pub fn applicable(project: &Value, kind: &str) -> bool {
    let Some(r) = reason(kind) else { return true };
    if r.project == rt_shared::drive_error::SOFTWARE {
        let running = crate::sensorless::selection(project) != "none";
        return match r.code {
            0xc0fa => running && project["instances"]["algo-observer"]["parameters"]["sensorlessStartup"] == "hfi",
            // Only the lock checks are also used when calibrating with sensorless feedback.
            0xc0f5 | 0xc0f6 => running || (procedure_enabled(project, "motor_encoder_nonlinear")
                && crate::generator::foc_flux::calibration_selected(project).is_ok_and(|v| v != 0)),
            _ => running,
        };
    }
    let procedure = match r.code {
        0xc0e1..=0xc0e7 | 0xc0f0..=0xc0f7 => "motor_encoder_nonlinear",
        0xc050..=0xc05d => "friction",
        0xc090..=0xc095 => "torque_ripple",
        code if torque(code) => "torque_zero",
        _ => "electrical_zero",
    };
    procedure_enabled(project, procedure)
}

pub fn subgroup(kind: &str) -> Option<&'static str> {
    match kind {
        "gw_overspeed" | "gw_airgap" | "gw_overtemperature" => Some("弓望"),
        "encoder_electrical_offset" => Some("电角度零位校准"),
        _ => reason(kind).map(|r| r.project).filter(|&name| name != rt_shared::drive_error::SOFTWARE),
    }
}

pub fn title<'a>(kind: &str, raw: &'a str) -> &'a str {
    if let Some(r) = reason(kind) {
        return r.label;
    }
    if kind.starts_with("gw_")
        && let Some(value) = raw.trim_start().strip_prefix("弓望")
        && let Some(name) = value.trim_start().strip_prefix([':', '：'])
        && !name.trim().is_empty()
    {
        return name.trim();
    }
    rt_shared::drive_error::fault_title(kind, raw)
}

fn torque(code: u16) -> bool {
    matches!(code, 0xc006 | 0xc040..=0xc049)
}

fn template(r: &Reason) -> Value {
    json!({
        "id":format!("fault-{}",r.kind), "name":r.label, "code":r.code,
        "source":if r.project == rt_shared::drive_error::SOFTWARE { "app-fault" } else { "app-calibration" },
        "severity":"error", "action":"stop",
        "latched":true, "recovery":"command", "description":r.message,
        "detection":{"kind":r.kind}
    })
}

// Enrich both the installed and embedded catalogs from the same dictionary as
// live diagnostics. Existing rules for the five alignment bits keep their ids.
pub fn add_presets(catalog: &mut Value) {
    let Some(faults) = catalog["faults"].as_array_mut() else {
        return;
    };
    // An installed catalog may still contain the retired blanket selection.
    faults.retain(|f| f["id"] != "sensorless");
    for r in &*REASONS {
        if faults.iter().any(|p| p["id"] == r.kind) {
            continue;
        }
        if r.project == rt_shared::drive_error::SOFTWARE {
            faults.push(json!({
                "id": r.kind, "title": r.label, "source":"app-fault", "fields":[],
                "template":template(r)
            }));
            continue;
        }
        let driver = if matches!(r.code, 0xc0e1..=0xc0e7 | 0xc0f0..=0xc0f7) {
            json!({"capability":"encoderCapability","vendorKey":"motorEncoderVendor","vendor":"gongwang"})
        } else if torque(r.code) || matches!(r.code, 0xc090..=0xc095) {
            json!({"capability":"torqueCapability"})
        } else {
            json!({"capability":"encoderCapability"})
        };
        faults.push(json!({
            "id": r.kind, "title": r.label, "source":"app-calibration", "fields":[],
            "requiresDriver":driver, "template":template(r)
        }));
    }
}

const INVALID_REPLY: &str = "calibration_c0f3";
pub const REPLY_CONFLICT: &str =
    "旧工程对标定应答异常设置了不同的响应，请在故障页面重新选择该项的失能动作";

pub fn legacy_axis(kind: &str) -> bool {
    matches!(kind, "calibration_c036" | "calibration_c03f")
}

// Compact legacy projects may name an enabled rule without a custom template.
pub fn legacy_axis_rule(kind: &str) -> Option<Value> {
    if !legacy_axis(kind) {
        return None;
    }
    let mut rule = template(reason(INVALID_REPLY)?);
    rule["detection"]["kind"] = json!(kind);
    rule["id"] = json!(format!("fault-{kind}"));
    rule["code"] = json!(if kind == "calibration_c036" { 0xc036 } else { 0xc03f });
    Some(rule)
}

// Both axis markers now use the driver's invalid-reply policy. Preserve a
// shared response, but never silently pick between different stop actions.
pub fn merge_encoder_replies(rules: &mut Vec<Value>) {
    let kind = |rule: &Value| legacy_axis(rule["detection"]["kind"].as_str().unwrap_or(""));
    if !rules.iter().any(kind) {
        return;
    }
    let prior: Vec<_> = rules.iter()
        .filter(|r| kind(r) || r["detection"]["kind"] == INVALID_REPLY)
        .cloned().collect();
    let first = prior.iter().find(|r| r["detection"]["kind"] == INVALID_REPLY).unwrap_or(&prior[0]);
    let r = reason(INVALID_REPLY).expect("invalid reply policy");
    let mut merged = first.clone();
    merged["name"] = json!(r.label);
    merged["description"] = json!(r.message);
    merged["code"] = json!(r.code);
    merged["detection"]["kind"] = json!(r.kind);
    if prior.iter().any(|rule| policy(rule) != policy(first)) {
        merged["legacyReplyRules"] = Value::Array(prior);
    }
    let index = rules.iter().position(|r| kind(r) || r["detection"]["kind"] == INVALID_REPLY).unwrap();
    rules.retain(|r| !kind(r) && r["detection"]["kind"] != INVALID_REPLY);
    rules.insert(index, merged);
}

// Ordinary sensorless operation is advertised only if every protection needed
// by the selected startup method has a response. No extra rule is exposed.
pub const SENSORLESS_SLOTS: [usize; 5] = [0xf5, 0xf6, 0xf8, 0xf9, 0xfa];

pub fn sensorless_ready(project: &Value, flags: &[u8; 256]) -> bool {
    let hfi = project["instances"]["algo-observer"]["parameters"]["sensorlessStartup"] == "hfi";
    crate::sensorless::selection(project) != "none"
        && SENSORLESS_SLOTS.iter().all(|&i| (i == 0xfa && !hfi) || flags[i] & 1 != 0)
}

// Old compact projects may have only the active kind, without a custom rule.
pub fn legacy_sensorless_rule(kind: &str) -> Option<Value> {
    (kind == "sensorless").then(|| json!({
        "detection":{"kind":kind}, "severity":"error", "action":"stop",
        "latched":true, "recovery":"command"
    }))
}

pub fn expand_sensorless(rules: &mut Vec<Value>) {
    let Some(old) = rules.iter().find(|f| f["detection"]["kind"] == "sensorless").cloned() else { return };
    rules.retain(|f| f["detection"]["kind"] != "sensorless");
    // Store the HFI choice as well, even in forced-start projects. Switching
    // startup method must not lose a previously configured brake/restart.
    for r in REASONS.iter().filter(|r| SENSORLESS_SLOTS.contains(&usize::from(r.code as u8))) {
        if rules.iter().any(|f| f["detection"]["kind"] == r.kind) { continue; }
        let mut expanded = template(r);
        for key in ["severity", "action", "latched", "recovery"] {
            if let Some(value) = old.get(key) { expanded[key] = value.clone(); }
        }
        rules.push(expanded);
    }
}

// Expand a previous blanket policy only on load. A saved list of individual
// rules is authoritative, including any reasons the operator has deselected.
pub fn expand_legacy(rules: &mut Vec<Value>) {
    merge_encoder_replies(rules);
    expand_sensorless(rules);
    let old = std::mem::take(rules);
    for rule in &old {
        let kind = rule["detection"]["kind"].as_str().unwrap_or_default();
        if !matches!(kind, "torque_zero" | "calibration") {
            rules.push(rule.clone());
            continue;
        }
        for r in REASONS
            .iter()
            .filter(|r| torque(r.code) == (kind == "torque_zero"))
            .filter(|r| r.project != rt_shared::drive_error::SOFTWARE || matches!(r.code, 0xc0f5 | 0xc0f6))
        {
            if old.iter().any(|item| item["detection"]["kind"] == r.kind) {
                continue;
            }
            let mut expanded = template(r);
            for key in ["severity", "action", "latched", "recovery"] {
                expanded[key] = rule[key].clone();
            }
            rules.push(expanded);
        }
    }
}

// Mirrors CAL_POLICY_* in fault_flags.h. A disabled protection never turns
// an unsuccessful measurement into a successful calibration.
pub fn policy(fault: &Value) -> u8 {
    let action = match fault["action"].as_str() {
        Some("brake") => 4,
        Some("none") => 2,
        _ => 0,
    };
    1 | action
        | (u8::from(fault["recovery"] == "power_cycle") << 3)
        | (u8::from(matches!(
            fault["severity"].as_str(),
            Some("info" | "warning")
        )) << 4)
}
