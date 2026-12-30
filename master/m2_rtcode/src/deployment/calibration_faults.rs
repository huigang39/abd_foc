use rt_shared::drive_error::CALIBRATION_ERRORS;
use serde_json::{Value, json};
use std::sync::LazyLock;

pub struct Reason {
    pub code: u16,
    pub reason: u8,
    pub kind: String,
    pub project: &'static str,
    pub label: &'static str,
    pub message: &'static str,
}

pub static REASONS: LazyLock<Vec<Reason>> = LazyLock::new(|| {
    CALIBRATION_ERRORS
        .iter()
        .map(|&(code, reason, project, message)| {
            let kind = super::firmware_policy::CALIBRATION_FAULTS
                .iter()
                .find(|(id, _)| *id == reason)
                .map(|(_, name)| (*name).to_owned())
                .unwrap_or_else(|| format!("calibration_{code:04x}"));
            let label = match code {
                0x0308 => "无感控制锁定超时",
                0x030a => "无感控制配置无效",
                0x030b => "无感控制输入无效",
                0x030c => "高频注入极性辨识失败",
                0x0407 => "校准超时",
                0x0408 => "状态查询超时",
                0x0409 => "校准通信中断",
                0x040a => "校准帧校验失败",
                0x040b => "校准应答异常",
                0x040c => "驱动或校准配置不可用",
                0x040d => "校准流程超时",
                0x040e => "转动反馈无效",
                0x040f => "编码器方向不一致",
                0x0410 => "电角度偏差超限",
                0x0411 => "输出轴运动不匹配",
                0x0412 => "测量结果过于分散",
                0x0413 => "编码器反馈持续无效",
                0x0501 => "校准前未停稳",
                0x0502 => "校准启动条件不满足",
                0x0503 => "运动或采样超时",
                0x0504 => "未稳定回到目标位置",
                0x0505 => "编码器或力矩反馈无效",
                0x0506 => "力矩采样波动过大",
                0x0507 => "力矩采样持续漂移",
                0x0508 => "正反向力矩差值过大",
                0x0509 => "多次校准结果不一致",
                0x050a => "采样未停稳或电流未归零",
                0x050b => "回弹或零点重复性超限",
                0x050c => "启动条件或传感器数据无效",
                0x0510 => "角度覆盖不足或阶次分离失败",
                0x0511 => "拟合残差或补偿幅值超限",
                0x0601 => "辨识启动条件不满足",
                0x0602 => "稳定采样超时",
                0x0603 => "电流或速度超限",
                0x0604 => "编码器或电流反馈无效",
                0x0605 => "稳定采样不足或波动过大",
                0x0606 => "摩擦模型拟合失败",
                0x0607 => "正反转一致性或拟合误差超限",
                0x0608 => "静摩擦启动确认超时",
                0x0609 => "静摩擦启动电流不一致",
                0x060a => "温度异常或预热超时",
                0x060b => "温点辨识配置无效",
                0x060c => "动态摩擦模型 (LuGre) 无效",
                0x060d => "温度稳定超时",
                0x060e => "绕组温度高于所选温区",
                _ => message,
            };
            Reason {
                code,
                reason,
                kind,
                project,
                label,
                message,
            }
        })
        .collect()
});

static REASON_BY_KIND: LazyLock<std::collections::HashMap<&'static str, usize>> =
    LazyLock::new(|| {
        REASONS
            .iter()
            .enumerate()
            .map(|(i, r)| (r.kind.as_str(), i))
            .collect()
    });

pub fn explanation(r: &Reason) -> &'static str {
    match r.code {
        0x0309 => "运行中失去角度锁定, 或估算转速与目标转速偏差过大",
        0x0401 => "弓望编码器报错 E1: 安装气隙小于允许下限",
        0x0402 => "弓望编码器报错 E2: 安装气隙超过允许上限",
        0x0403 => "弓望编码器报错 E3: 正弦与余弦通道的幅值比例未达标",
        0x0404 => "弓望编码器报错 E4: 主码道与辅助码道的相对位置超出容差",
        0x0405 => "弓望编码器报错 E5: 主码道与辅助码道测得的方向相反",
        0x0406 => "弓望编码器报错 E6: 未能确认本次校准的转动方向",
        0x0407 => "弓望编码器报错 E7: 编码器内部校准超过时限",
        0x0502 => "校准配置或反馈无效, 或 PWM 未关闭, 电流未满足归零条件",
        0x0503 => "未能在规定时间内完成校准运动或采集足够样本",
        0x0504 => "执行器未回到目标位置, 或回到后未能保持稳定",
        0x0505 => "编码器或力矩数据无效, 或力矩采样序号未按时更新",
        0x0506 => "同一采样窗口内的力矩变化超过允许范围",
        0x0507 => "采样期间力矩持续向同一方向变化, 零点不稳定",
        0x0509 => "各轮测得的零点差异超出允许范围",
        0x050a => "采样时 PWM 仍开启, 或电流超过零电流判定上限",
        0x050b => "回弹修正量超限, 或修正后超出正反向差值或零点极差上限",
        0x050d => "连续两次力矩采样的时间间隔超过允许上限",
        0x050e => "正向或反向扫描未在规定时间内完成",
        0x050f => "扫描期间测得的转速超出辨识允许范围",
        0x0511 => "拟合残差或补偿幅值超限, 幅值上限按正反向较小可用力矩计算",
        0x0601 => "启动未就绪, 速度或电流过高, 或有效速度档位与齿槽参数不足",
        0x0602 => "齿槽扫描, 摩擦辨识, 停稳或降流归零超时, 或采样间隔过长",
        0x0603 => "超过校准页辨识电流或速度限制, 或预热期间堵转",
        0x0604 => "采样时未取得有效的编码器或无感角度数据与相电流反馈",
        0x0605 => "稳定段样本或 512 点角度覆盖率不足, 或样本波动超过辨识容差",
        0x0606 => "无法求解有效摩擦模型, 或偏置及峰值误差超出残差限制",
        0x0607 => "正反转不对称残差, 齿槽幅值或摩擦拟合误差超出限制",
        0x0609 => "三次静摩擦启动电流极差超过中值比例和拟合残差倍数中的较大值",
        0x060c => "温点数据异常, 温度越界, 或动态摩擦模型 (LuGre) 参数不满足约束",
        _ => r.message,
    }
}

pub fn reason(kind: &str) -> Option<&'static Reason> {
    REASON_BY_KIND.get(kind).map(|&i| &REASONS[i])
}

pub fn procedure_enabled(project: &Value, procedure: &str) -> bool {
    let calibration = &project["instances"]["algo-calibration"];
    let driver = &project["instances"]["hw-drivers"];
    let params = &driver["parameters"];
    if procedure == "torque_zero" {
        return driver["enabled"] == true
            && driver["runtimeEnabled"] == true
            && params["torqueCapability"] == "present"
            && crate::configuration::items(
                &project["instances"]["app-sdo"]["parameters"]["zeroing"],
            )
            .iter()
            .any(|item| item == procedure);
    }
    calibration["enabled"] == true
        && calibration["runtimeEnabled"] == true
        && (procedure != "motor_encoder_nonlinear" || params["motorEncoderVendor"] == "gongwang")
        && ["procedures", "enabledProcedures"].iter().all(|&key| {
            crate::configuration::items(&calibration["parameters"][key])
                .iter()
                .any(|p| p == procedure)
        })
}

pub fn applicable(project: &Value, kind: &str) -> bool {
    let Some(r) = reason(kind) else { return true };
    if r.project == rt_shared::drive_error::SOFTWARE {
        let running = crate::sensorless::selection(project) != "none";
        return match r.code {
            0x030c => {
                running
                    && project["instances"]["algo-observer"]["parameters"]["sensorlessStartup"]
                        == "hfi"
            }
            0x0308 | 0x0309 => {
                running
                    || (procedure_enabled(project, "motor_encoder_nonlinear")
                        && crate::generator::foc_flux::calibration_selected(project)
                            .is_ok_and(|v| v != 0))
            }
            _ => running,
        };
    }
    let procedure = match r.code {
        0x0401..=0x040d => "motor_encoder_nonlinear",
        0x0501..=0x050b => "torque_zero",
        0x050c..=0x0511 => "harmonic_reducer_torque_ripple",
        0x0601..=0x060e => "friction",
        _ => "electrical_zero",
    };
    procedure_enabled(project, procedure)
}

pub fn subgroup(kind: &str) -> Option<&'static str> {
    match kind {
        "gw_overvelocity" | "gw_airgap" | "gw_overtemperature" => Some("弓望"),
        _ => reason(kind).map(|r| {
            if r.project == rt_shared::drive_error::SOFTWARE {
                "无感控制"
            } else {
                r.project
            }
        }),
    }
}

pub fn child_group(kind: &str) -> Option<&'static str> {
    reason(kind)
        .filter(|r| (0x0401..=0x0407).contains(&r.code))
        .map(|_| "弓望")
}

pub fn subgroup_order(name: Option<&str>) -> u8 {
    match name {
        None => 0,
        Some("无感控制" | "弓望" | "编码器校准") => 1,
        Some("电角度零位校准") => 2,
        Some("力矩传感器零位校准") => 3,
        Some("谐波减速机力矩倍频辨识") => 4,
        Some("摩擦与齿槽辨识") => 5,
        Some(_) => 6,
    }
}

pub fn title<'a>(kind: &str, raw: &'a str) -> &'a str {
    reason(kind).map_or(raw, |r| r.label)
}

pub fn torque(code: u16) -> bool {
    (0x0501..=0x050b).contains(&code)
}

fn template(r: &Reason) -> Value {
    json!({
        "id": format!("fault-{}", r.kind),
        "name": r.label,
        "source": if r.project == rt_shared::drive_error::SOFTWARE { "app-fault" } else { "algo-calibration" },
        "action": "stop",
        "latched": true,
        "recovery": "command",
        "description": r.message,
        "detection": { "kind": r.kind }
    })
}

pub fn add_presets(catalog: &mut Value) {
    let Some(faults) = catalog["faults"].as_array_mut() else {
        return;
    };
    for r in &*REASONS {
        if faults.iter().any(|p| p["id"] == r.kind) {
            continue;
        }
        if r.project == rt_shared::drive_error::SOFTWARE {
            faults.push(json!({
                "id": r.kind,
                "title": r.label,
                "source": "app-fault",
                "fields": [],
                "template": template(r)
            }));
            continue;
        }
        let driver = if (0x0401..=0x040d).contains(&r.code) {
            Some(json!({
                "capability": "encoderCapability",
                "vendorKey": "motorEncoderVendor",
                "vendor": "gongwang"
            }))
        } else if torque(r.code) || (0x050c..=0x0511).contains(&r.code) {
            Some(json!({ "capability": "torqueCapability" }))
        } else if (0x0601..=0x0614).contains(&r.code) {
            None
        } else {
            Some(json!({ "capability": "encoderCapability" }))
        };
        let mut entry = json!({
            "id": r.kind,
            "title": r.label,
            "source": "algo-calibration",
            "fields": [],
            "template": template(r)
        });
        if let Some(drv) = driver {
            entry["requiresDriver"] = drv;
        }
        faults.push(entry);
    }
}

pub const SENSORLESS_SLOTS: [usize; 5] = [1, 2, 3, 4, 5];

pub fn sensorless_ready(
    project: &Value,
    flags: &[u8; rt_shared::drive_error::CAL_REASON_COUNT + 1],
) -> bool {
    let hfi = project["instances"]["algo-observer"]["parameters"]["sensorlessStartup"] == "hfi";
    crate::sensorless::selection(project) != "none"
        && SENSORLESS_SLOTS
            .iter()
            .all(|&i| (i == 5 && !hfi) || flags[i] & 1 != 0)
}

pub fn policy(fault: &Value) -> u8 {
    let action = match fault["action"].as_str() {
        Some("brake") => 4,
        Some("warning") => 2,
        Some("none") => 16,
        _ => 0,
    };
    1 | action | (u8::from(fault["recovery"] == "power_cycle") << 3)
}
