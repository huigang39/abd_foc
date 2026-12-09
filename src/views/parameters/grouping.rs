pub(super) const LAYERS: [&str; 3] = ["硬件", "算法", "应用"];

pub(super) fn layer(group: &str) -> &'static str {
    match group {
        "执行器" | "电机" | "驱动板" | "驱动" | "编码器" | "输出轴编码器" | "力矩传感器" | "位置" => "硬件",
        "电流环" | "调制器" | "观测器" | "滤波器" | "补偿器" => "算法",
        _ => "应用",
    }
}

pub(super) fn path(id: u32, group: &str) -> (&str, Option<&str>) {
    if matches!(id, 0x5031 | 0x5032) { return ("校准", Some("负载力矩倍频")); }
    match group {
        "位置环" | "速度环" | "力矩环" | "PD 环" => ("控制环", Some(group)),
        "校准" | "电角度校准" | "编码器校准" if id == 0x5001 || id == 0x5002 =>
            ("校准", Some("电角度零位")),
        "弓望标定" | "非线性校准" | "摩擦辨识" | "摩擦" | "负载力矩倍频辨识" => ("校准", Some(group)),
        "摩擦补偿" | "负载力矩倍频" | "负载力矩动态惯量" | "动态惯量前馈" => ("补偿器", Some(group)),
        "温度低通" | "负载力矩低通" | "负载力矩跟踪陷波" => ("滤波器", Some(group)),
        "无感" | "磁链观测器" | "滑模观测器" => ("观测器", Some("无感")),
        "负载力矩扰动观测器" => ("观测器", Some(group)),
        "调制" => ("调制器", None),
        _ => (group, None),
    }
}

pub(super) fn order(group: &str) -> usize {
    ["执行器", "驱动板", "电流环", "调制器", "观测器", "滤波器", "补偿器", "控制环", "校准",
     "编码器", "输出轴编码器", "力矩传感器", "电机", "运行", "故障", "其他"]
        .iter().position(|name| *name == group).unwrap_or(10)
}

pub(super) fn section_order(group: &str) -> usize {
    ["位置环", "速度环", "力矩环", "PD 环", "电角度零位", "弓望标定", "非线性校准"]
        .iter().position(|name| *name == group).unwrap_or(8)
}
