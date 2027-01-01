use super::*;

const TRANSPORTS: [(&str, &str, &str); 3] = [
    ("canfd", "raw", "CAN-FD"),
    ("ethercat", "ethercat", "EtherCAT"),
    ("shared_memory", "neo_shared_memory", "共享内存"),
];

const SHARED_MEMORY_BASE: u32 = 0x3800_0000;
const SHARED_MEMORY_BYTES: u32 = 0x7000;
const SHARED_MEMORY_END: u32 = SHARED_MEMORY_BASE + SHARED_MEMORY_BYTES - 1;
const SHARED_MEMORY_PROTOCOL: u32 = 0x4142_4432;
const SHARED_MEMORY_VERSION: u32 = 0x0001_0000;
const SHARED_MEMORY_DESCRIPTION: &str = "ABD-FOC CM7 shared-memory v1";

fn memory_row(
    group: &str,
    offset: impl Into<String>,
    address: u32,
    name: &str,
    data_type: &str,
    description: impl Into<String>,
) -> Value {
    json!({
        "group": group,
        "offset": offset.into(),
        "address": format!("0x{address:08X}"),
        "name": name,
        "dataType": data_type,
        "description": description.into()
    })
}

pub(super) fn shared_memory_view(config: &Value) -> Value {
    if !selection(config).contains(&"shared_memory") {
        return json!({
            "enabled": false,
            "configRows": [],
            "memoryMapRows": [],
            "specialCommandRows": []
        });
    }

    let poll_hz = config["design"]["schedule"]["tasks"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|t| t["id"] == "communication"))
        .and_then(|t| t["frequencyHz"].as_f64())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1000.0);
    let poll_rate_text = format_freq_rate_label(poll_hz);

    let timeout_us = crate::firmware_policy::command_timeout_us(config).unwrap_or(0);
    let (timeout_summary, poll_timeout_value) = if timeout_us > 0 {
        let ms = f64::from(timeout_us) / 1000.0;
        let ms_text = if (ms - ms.round()).abs() < 1e-6 {
            format!("{ms:.0} ms")
        } else {
            format!("{ms:.2} ms")
        };
        (
            format!("超时 {ms_text}"),
            format!("{poll_rate_text} · 超时 {ms_text}"),
        )
    } else {
        (
            "默认租约 100 ms".to_owned(),
            format!("{poll_rate_text} · 默认租约 100 ms"),
        )
    };

    let (host_mailbox_addr, param_mailbox_addr) = platforms::for_project(config)
        .map(|p| p.mailbox_addresses(config))
        .unwrap_or((0x3800_7100, 0x3800_7800));
    let host_mailbox_off = host_mailbox_addr
        .checked_sub(SHARED_MEMORY_BASE)
        .map(|o| format!("0x{o:04X}"))
        .unwrap_or_else(|| "-".into());
    let param_mailbox_off = param_mailbox_addr
        .checked_sub(SHARED_MEMORY_BASE)
        .map(|o| format!("0x{o:04X}"))
        .unwrap_or_else(|| "-".into());

    let active_act = crate::model::active_equipment(config, "actuators");
    let torque_calibrated =
        crate::actuator::enabled_torque_curve(active_act).is_ok_and(|pts| !pts.is_empty());
    let (torque_slot_value, torque_slot_detail) = if torque_calibrated {
        (
            "目标 0x101A · 前馈 0x1016",
            "当前执行器已启用电流力矩数据, 读取标定力矩槽位 (N·m, f16)",
        )
    } else {
        (
            "目标 0x1018 · 前馈 0x101E",
            "当前执行器未启用电流力矩数据, 读取未标定力矩/电流槽位 (f16)",
        )
    };

    let config_rows = vec![
        json!({
            "name": "共享内存区",
            "value": format!("0x{SHARED_MEMORY_BASE:08X} – 0x{SHARED_MEMORY_END:08X}"),
            "detail": format!("D3 域 SRAM4 (0x{SHARED_MEMORY_BYTES:04X} / 28 KiB), 专用于双核指令与反馈交换")
        }),
        json!({
            "name": "协议标识与版本",
            "value": format!("FSANeo / ABD2 (0x{SHARED_MEMORY_PROTOCOL:08X})"),
            "detail": format!("上电默认 FSANeo 协议 (兼容 fsa_cpp_sdk); 收到 0x60FF + CRC32 签名帧自动切换 ABD2 v1.0, 版本 0x{SHARED_MEMORY_VERSION:08X} 与描述写入 0x0080 / 0x4D00")
        }),
        json!({
            "name": "缓存与同步",
            "value": "MPU 非缓存共享 · HSEM[0]",
            "detail": "SRAM4 配置为 Normal Shareable Non-cacheable; 启动释放 HSEM 通道 0 并经 MCO2 输出 HSE 时钟"
        }),
        json!({
            "name": "轮询与超时",
            "value": poll_timeout_value,
            "detail": "通信任务按\"调度器\"频率收发; 超期未收到有效新序号指令自动撤销使能 (可在\"故障\"调整指令超时)"
        }),
        json!({
            "name": "指令校验方式",
            "value": "FSANeo 直写 / ABD2 CRC32",
            "detail": "FSANeo 模式 0x60FF=0 且 0x607A=0 直接下发 PD/启停/归零指令; ABD2 模式按 24 B 载荷 CRC32 前后双检防撕裂"
        }),
        json!({
            "name": "力矩目标槽位",
            "value": torque_slot_value,
            "detail": torque_slot_detail
        }),
        json!({
            "name": "调试邮箱避让",
            "value": format!("0x{host_mailbox_addr:08X} / 0x{param_mailbox_addr:08X}"),
            "detail": "J-Link 主机邮箱 (256 B) 与 SDO 参数邮箱 (512 B) 自动移至 SRAM4 尾端, 避免与共享区重叠"
        }),
    ];

    let active_cal_note = if torque_calibrated {
        " (当前生效)"
    } else {
        " (未启用标定表时不读)"
    };
    let active_uncal_note = if torque_calibrated {
        " (已启用标定表时不读)"
    } else {
        " (当前生效)"
    };

    let g_id = "设备标识与协议区 (CM7 启动写入)";
    let g_rx = "下行指令区 Rx (CM4 → CM7)";
    let g_tx = "上行反馈区 Tx (CM7 → CM4)";
    let g_dbg = "调试邮箱避让区 (SRAM4 尾端, J-Link / SDO)";

    let memory_map_rows = vec![
        memory_row(
            g_id,
            "0x0020 / 0x4C00",
            SHARED_MEMORY_BASE + 0x0020,
            "芯片 UID",
            "u32[3] · 12 B",
            "MCU 96 位唯一标识 (0x4C00 为镜像副本)",
        ),
        memory_row(
            g_id,
            "0x002C / 0x4C0C",
            SHARED_MEMORY_BASE + 0x002C,
            "UID 校验和",
            "u32 · 4 B",
            "UID[0] + UID[1] + UID[2] (0x4C0C 为镜像副本)",
        ),
        memory_row(
            g_id,
            "0x0080 / 0x4D00",
            SHARED_MEMORY_BASE + 0x0080,
            "协议版本号",
            "u32 · 4 B",
            "固定值 0x00010000 (v1.0, 0x4D00 为镜像副本)",
        ),
        memory_row(
            g_id,
            "0x0084 / 0x4D04",
            SHARED_MEMORY_BASE + 0x0084,
            "固件描述",
            "char[48] · 48 B",
            format!("ASCII 字符串 \"{SHARED_MEMORY_DESCRIPTION}\" (0x4D04 为镜像副本)"),
        ),
        memory_row(
            g_id,
            "0x1040",
            SHARED_MEMORY_BASE + 0x1040,
            "协议魔数 / 故障 word[4]",
            "u32 · 4 B",
            "ABD2 模式写入魔数 0x41424432 (\"ABD2\"); FSANeo 模式输出故障码 err[4] (OD 0x2040)",
        ),
        memory_row(
            g_rx,
            "0x3100",
            SHARED_MEMORY_BASE + 0x3100,
            "控制字 (0x6040)",
            "u16 · 4 B",
            "CiA 402 控制字 (32 位字低 16 位有效)",
        ),
        memory_row(
            g_rx,
            "0x3180",
            SHARED_MEMORY_BASE + 0x3180,
            "目标模式 (0x6060)",
            "i8 · 4 B",
            "CiA 402 运行模式 (1 / 3 / 4 / 6 / 8 / 9 / 10 / -128 等)",
        ),
        memory_row(
            g_rx,
            "0x1010",
            SHARED_MEMORY_BASE + 0x1010,
            "目标位置",
            "f32 · 4 B",
            "输出轴目标位置 (rad)",
        ),
        memory_row(
            g_rx,
            "0x1014",
            SHARED_MEMORY_BASE + 0x1014,
            "目标速度 (0x2014)",
            "f16 · 2 B",
            "输出轴目标速度 (rad/s); FSANeo PD 模式与 ABD2 速度模式均读取此槽位",
        ),
        memory_row(
            g_rx,
            "0x1016",
            SHARED_MEMORY_BASE + 0x1016,
            "前馈力矩 (0x2016)",
            "f16 · 2 B",
            format!("FSANeo PD 与 ABD2 位置/速度/PD 前馈力矩 (N·m) {active_cal_note}"),
        ),
        memory_row(
            g_rx,
            "0x1018",
            SHARED_MEMORY_BASE + 0x1018,
            "目标电流/力矩",
            "f16 · 2 B",
            format!("力矩 / 电流模式目标给定{active_uncal_note}"),
        ),
        memory_row(
            g_rx,
            "0x101A",
            SHARED_MEMORY_BASE + 0x101A,
            "目标力矩 (标定)",
            "f16 · 2 B",
            format!("力矩模式目标力矩 (N·m) {active_cal_note}"),
        ),
        memory_row(
            g_rx,
            "0x101C",
            SHARED_MEMORY_BASE + 0x101C,
            "前馈速度",
            "f16 · 2 B",
            "位置 / PD 模式 (1 / 8 / -128) 读取的前馈速度 (rad/s)",
        ),
        memory_row(
            g_rx,
            "0x101E",
            SHARED_MEMORY_BASE + 0x101E,
            "前馈 (未标定)",
            "f16 · 2 B",
            format!("位置 / 速度 / PD 模式前馈给定{active_uncal_note}"),
        ),
        memory_row(
            g_rx,
            "0x1080",
            SHARED_MEMORY_BASE + 0x1080,
            "特殊命令码 (0x2080)",
            "u8 · 1 B",
            "FSANeo 启停/归零/清错命令或 ABD2 校准与辨识命令 (详见下方\"特殊命令码\"表)",
        ),
        memory_row(
            g_rx,
            "0x1400",
            SHARED_MEMORY_BASE + 0x1400,
            "PD 比例增益 (0x2400)",
            "f16 · 2 B",
            "PD 阻抗模式比例增益 pd_kp (上电由固件初始化, 会话持有期间在线读写同步)",
        ),
        memory_row(
            g_rx,
            "0x1402",
            SHARED_MEMORY_BASE + 0x1402,
            "PD 微分增益 (0x2402)",
            "f16 · 2 B",
            "PD 阻抗模式微分增益 pd_kd (上电由固件初始化, 会话持有期间在线读写同步)",
        ),
        memory_row(
            g_rx,
            "0x1404",
            SHARED_MEMORY_BASE + 0x1404,
            "力矩位置环 Kp (0x2404)",
            "f32 · 4 B",
            format!("位置环比例增益 pos_tor_kp {active_cal_note}"),
        ),
        memory_row(
            g_rx,
            "0x1408",
            SHARED_MEMORY_BASE + 0x1408,
            "力矩速度环 Kp (0x2408)",
            "f32 · 4 B",
            format!("速度环比例增益 vel_tor_kp {active_cal_note}"),
        ),
        memory_row(
            g_rx,
            "0x140C",
            SHARED_MEMORY_BASE + 0x140C,
            "力矩速度环 Ki (0x240C)",
            "f32 · 4 B",
            format!("速度环积分增益 vel_tor_ki {active_cal_note}"),
        ),
        memory_row(
            g_rx,
            "0x1410",
            SHARED_MEMORY_BASE + 0x1410,
            "电流位置环 Kp (0x2410)",
            "f32 · 4 B",
            format!("位置环比例增益 pos_cur_kp{active_uncal_note}"),
        ),
        memory_row(
            g_rx,
            "0x1414",
            SHARED_MEMORY_BASE + 0x1414,
            "电流速度环 Kp (0x2414)",
            "f32 · 4 B",
            format!("速度环比例增益 vel_cur_kp{active_uncal_note}"),
        ),
        memory_row(
            g_rx,
            "0x1418",
            SHARED_MEMORY_BASE + 0x1418,
            "电流速度环 Ki (0x2418)",
            "f32 · 4 B",
            format!("速度环积分增益 vel_cur_ki{active_uncal_note}"),
        ),
        memory_row(
            g_rx,
            "0x31E8",
            SHARED_MEMORY_BASE + 0x31E8,
            "指令校验和 (0x607A)",
            "u32 · 4 B",
            "ABD2 24 字节载荷 CRC32; FSANeo 模式保持 0",
        ),
        memory_row(
            g_rx,
            "0x33FC",
            SHARED_MEMORY_BASE + 0x33FC,
            "指令序号 (0x60FF)",
            "u32 · 4 B",
            "ABD2 非零且变化触发签名接收; FSANeo 模式保持 0",
        ),
        memory_row(
            g_tx,
            "0x1000",
            SHARED_MEMORY_BASE + 0x1000,
            "输出轴位置",
            "f32 · 4 B",
            "当前输出轴角度 (rad)",
        ),
        memory_row(
            g_tx,
            "0x1004",
            SHARED_MEMORY_BASE + 0x1004,
            "输出轴速度",
            "f16 · 2 B",
            "当前输出轴角速度 (rad/s)",
        ),
        memory_row(
            g_tx,
            "0x1006",
            SHARED_MEMORY_BASE + 0x1006,
            "q 轴电流",
            "f16 · 2 B",
            "实际 q 轴电流 Iq (A)",
        ),
        memory_row(
            g_tx,
            "0x1008",
            SHARED_MEMORY_BASE + 0x1008,
            "负载力矩",
            "f16 · 2 B",
            "力矩传感器实测负载力矩 (N·m)",
        ),
        memory_row(
            g_tx,
            "0x100A",
            SHARED_MEMORY_BASE + 0x100A,
            "电磁力矩",
            "f16 · 2 B",
            "电机估算电磁力矩 (N·m)",
        ),
        memory_row(
            g_tx,
            "0x102A",
            SHARED_MEMORY_BASE + 0x102A,
            "驱动板温度",
            "f16 · 2 B",
            "驱动板 NTC 温度 (°C)",
        ),
        memory_row(
            g_tx,
            "0x102C",
            SHARED_MEMORY_BASE + 0x102C,
            "电机温度",
            "f16 · 2 B",
            "电机绕组 NTC 温度 (°C)",
        ),
        memory_row(
            g_tx,
            "0x102E",
            SHARED_MEMORY_BASE + 0x102E,
            "母线电压",
            "f16 · 2 B",
            "直流母线电压 (V)",
        ),
        memory_row(
            g_tx,
            "0x1030",
            SHARED_MEMORY_BASE + 0x1030,
            "故障位掩码 / err[0]",
            "u32 · 4 B",
            "活动故障位 word[0] (OD 0x2030); FSANeo 模式下 0x1030–0x104C 连续映射 err[0..7]",
        ),
        memory_row(
            g_tx,
            "0x1034",
            SHARED_MEMORY_BASE + 0x1034,
            "指令回显 / err[1]",
            "u32 · 4 B",
            "ABD2: 控制字/模式/标志回显; FSANeo: 故障码 err[1] (OD 0x2034)",
        ),
        memory_row(
            g_tx,
            "0x1038",
            SHARED_MEMORY_BASE + 0x1038,
            "有效与进度 / err[2]",
            "u32 · 4 B",
            "ABD2: valid 标志与校准进度 (0–1000); FSANeo: 故障码 err[2] (OD 0x2038)",
        ),
        memory_row(
            g_tx,
            "0x103C",
            SHARED_MEMORY_BASE + 0x103C,
            "能力字 / err[3]",
            "u32 · 4 B",
            "ABD2: 固件能力位掩码; FSANeo: 故障码 err[3] (OD 0x203C)",
        ),
        memory_row(
            g_tx,
            "0x1044",
            SHARED_MEMORY_BASE + 0x1044,
            "反馈序号 / err[5]",
            "u32 · 4 B",
            "ABD2: 内存屏障后最后写入的反馈序号; FSANeo: 故障码 err[5] (OD 0x2044)",
        ),
        memory_row(
            g_tx,
            "0x1048",
            SHARED_MEMORY_BASE + 0x1048,
            "时间戳 / err[6]",
            "u32 · 4 B",
            "ABD2: 采样微秒计数 (μs); FSANeo: 故障码 err[6] (OD 0x2048, 保留为 0)",
        ),
        memory_row(
            g_tx,
            "0x104C",
            SHARED_MEMORY_BASE + 0x104C,
            "扩展状态 / err[7]",
            "u32 · 4 B",
            "ABD2: 特性位/错误码/校准阶段扩展字; FSANeo: 故障码 err[7] (OD 0x204C, 保留为 0)",
        ),
        memory_row(
            g_tx,
            "0x30FC",
            SHARED_MEMORY_BASE + 0x30FC,
            "故障码 (0x603F)",
            "u32 · 4 B",
            "CiA 402 当前主故障码",
        ),
        memory_row(
            g_tx,
            "0x3104",
            SHARED_MEMORY_BASE + 0x3104,
            "状态字 (0x6041)",
            "u32 · 4 B",
            "CiA 402 驱动器状态字",
        ),
        memory_row(
            g_tx,
            "0x3184",
            SHARED_MEMORY_BASE + 0x3184,
            "当前模式 (0x6061)",
            "u32 · 4 B",
            "CiA 402 当前生效运行模式",
        ),
        memory_row(
            g_tx,
            "0x3190",
            SHARED_MEMORY_BASE + 0x3190,
            "位置显示 (0x6064)",
            "i32 · 4 B",
            "位置定点值 (position × 10⁶, 限幅 ±2147483520)",
        ),
        memory_row(
            g_tx,
            "0x31B0",
            SHARED_MEMORY_BASE + 0x31B0,
            "速度显示 (0x606C)",
            "i32 · 4 B",
            "速度定点值 (velocity × 10³)",
        ),
        memory_row(
            g_dbg,
            host_mailbox_off,
            host_mailbox_addr,
            "主机调试邮箱",
            "struct · 256 B",
            "J-Link 实时控制与反馈邮箱 (host_mailbox)",
        ),
        memory_row(
            g_dbg,
            param_mailbox_off,
            param_mailbox_addr,
            "参数读写邮箱",
            "struct · 512 B",
            "SDO 参数在线读写邮箱 (sdo_mailbox)",
        ),
    ];

    let g_fsaneo = "FSANeo 协议 (fsa_cpp_sdk)";
    let g_abd2 = "ABD2 签名协议 (RTLink)";
    let special_command_rows = vec![
        json!({"group": g_fsaneo, "code": "0", "flags": "0x06", "name": "空闲 / 保持失能", "description": "无特殊指令, 保持 CiA 402 Ready 失能态"}),
        json!({"group": g_fsaneo, "code": "1", "flags": "0x06", "name": "失能 (CMD_DISABLE)", "description": "关闭功率输出并退出运行使能 (DisableControl)"}),
        json!({"group": g_fsaneo, "code": "2", "flags": "0x06→0x0F", "name": "使能 (CMD_ENABLE)", "description": "自动步进 CiA 402 状态机进入 PD 运行使能 (EnableControl)"}),
        json!({"group": g_fsaneo, "code": "5", "flags": "16", "name": "绝编归零 (CMD_ABS_ZERO)", "description": "非使能态触发输出轴绝对编码器标零 (SetAbsEncoderZero)"}),
        json!({"group": g_fsaneo, "code": "6", "flags": "0x80", "name": "清除故障 (CMD_CLEAR_FAULT)", "description": "沿触发 CiA 402 故障复位 (0x80)"}),
        json!({"group": g_fsaneo, "code": "7", "flags": "32", "name": "力矩归零 (CMD_TOR_ZERO)", "description": "非使能态触发力矩传感器零位校准 (SetTorqueSensorZero)"}),
        json!({"group": g_abd2, "code": "0", "flags": "0 / 2", "name": "常规控制 / 中止校准", "description": "正常运动控制; 若上一帧为校准命令 (1 或 5–11), 归零即触发中止 (flags=2)"}),
        json!({"group": g_abd2, "code": "1", "flags": "8 → 1", "name": "一键联合校准", "description": "依次执行全部编码器校准 (0–500) 与电角度零位校准 (500–1000)"}),
        json!({"group": g_abd2, "code": "2", "flags": "16", "name": "输出轴标零", "description": "将当前输出轴机械角设为零位 (需非使能且非校准态)"}),
        json!({"group": g_abd2, "code": "5", "flags": "32", "name": "力矩传感器零位校准", "description": "启动负载力矩传感器零位校准流程"}),
        json!({"group": g_abd2, "code": "6", "flags": "136", "name": "电机轴编码器校准", "description": "仅执行电机侧编码器非线性校准"}),
        json!({"group": g_abd2, "code": "7", "flags": "24", "name": "输出轴编码器校准", "description": "仅执行输出侧编码器非线性校准"}),
        json!({"group": g_abd2, "code": "8", "flags": "8", "name": "全部编码器校准", "description": "执行电机侧与输出侧双编码器非线性校准"}),
        json!({"group": g_abd2, "code": "9", "flags": "1", "name": "电角度零位校准", "description": "执行电机电角度零位对齐校准"}),
        json!({"group": g_abd2, "code": "10", "flags": "128", "name": "摩擦与齿槽辨识", "description": "执行齿槽转矩扫描与摩擦参数辨识流程"}),
        json!({"group": g_abd2, "code": "11", "flags": "129", "name": "谐波减速机力矩倍频辨识", "description": "执行谐波减速机力矩倍频辨识流程"}),
        json!({"group": g_abd2, "code": "12", "flags": "130", "name": "确认写入校准结果", "description": "提交并应用当前待确认的校准或辨识结果"}),
        json!({"group": g_abd2, "code": "13", "flags": "131", "name": "放弃校准结果", "description": "放弃待确认结果或中止当前辨识流程"}),
        json!({"group": g_abd2, "code": "14", "flags": "132", "name": "保持待确认状态", "description": "校准完成后保持在待确认态, 等待写入或放弃指令"}),
    ];

    json!({
        "enabled": true,
        "baseAddress": format!("0x{SHARED_MEMORY_BASE:08X}"),
        "endAddress": format!("0x{SHARED_MEMORY_END:08X}"),
        "addressRangeText": format!("0x{SHARED_MEMORY_BASE:08X} – 0x{SHARED_MEMORY_END:08X} · 28 KiB"),
        "regionSummary": "28 KiB · SRAM4",
        "protocolMagic": "FSANeo / ABD2",
        "protocolTag": format!("双协议自动识别 · 0x{SHARED_MEMORY_PROTOCOL:08X}"),
        "pollRateText": poll_rate_text,
        "timeoutSummary": timeout_summary,
        "configRows": config_rows,
        "memoryMapRows": memory_map_rows,
        "specialCommandRows": special_command_rows
    })
}

pub(super) fn selection(project: &Value) -> Vec<&'static str> {
    let module = &project["instances"]["app-communication"];
    if module["enabled"] != true {
        return Vec::new();
    }
    let params = &module["parameters"];
    let buses = configuration::items(&params["buses"]);
    TRANSPORTS
        .iter()
        .filter_map(|&(key, _, _)| {
            (buses.iter().any(|bus| bus["transport"] == key) || params["bus"] == key).then_some(key)
        })
        .collect()
}

pub(super) fn select(project: &mut Value, requested: &[Value]) -> Result<(), String> {
    if requested
        .iter()
        .any(|v| !TRANSPORTS.iter().any(|&(key, _, _)| v == key))
    {
        return Err("通信通道无效".into());
    }
    let old = selection(project);
    let mut selected = TRANSPORTS
        .into_iter()
        .filter(|(key, _, _)| requested.iter().any(|v| v == key))
        .collect::<Vec<_>>();
    if selected.len() > 1 && selected.iter().any(|(key, _, _)| *key == "shared_memory") {
        let keep_shared = !old.contains(&"shared_memory");
        selected.retain(|(key, _, _)| (*key == "shared_memory") == keep_shared);
    }
    let timeout = project["design"]["protocol"]["timeoutMs"]
        .as_u64()
        .unwrap_or(50);
    let module = &mut project["instances"]["app-communication"];
    module["enabled"] = json!(!selected.is_empty());
    module["runtimeEnabled"] = module["enabled"].clone();
    let params = &mut module["parameters"];
    let current = configuration::items(&params["buses"]);
    let mut buses = Vec::new();
    for &(key, protocol, title) in &selected {
        let mut entry = current
            .iter()
            .find(|b| b["transport"] == key)
            .cloned()
            .unwrap_or_else(|| json!({}));
        if entry["id"].as_str().is_none_or(str::is_empty) {
            let id = (1..)
                .map(|n| format!("comms-{n}"))
                .find(|id| !current.iter().chain(&buses).any(|b| b["id"] == *id))
                .unwrap();
            entry["id"] = json!(id);
        }
        entry["transport"] = json!(key);
        entry["protocol"] = json!(protocol);
        entry["name"] = json!(title);
        entry["timeoutMs"] = json!(timeout);
        buses.push(entry);
    }
    let primary = buses
        .iter()
        .find(|b| b["transport"] == params["bus"])
        .or_else(|| buses.first());
    if let Some(bus) = primary {
        params["bus"] = bus["transport"].clone();
        params["protocol"] = bus["protocol"].clone();
        params["protocolBusId"] = bus["id"].clone();
    } else {
        params["bus"] = json!("unselected");
        params["protocol"] = json!("raw");
        params["protocolBusId"] = json!("");
    }
    params["buses"] = Value::Array(buses);
    let transport = params["bus"].clone();
    let dp = &mut project["design"]["protocol"];
    dp["transport"] = transport;
    if !selected.is_empty() {
        for (key, default) in [
            ("nodeId", 1),
            ("bitrate", 1_000_000),
            ("dataBitrate", 4_000_000),
        ] {
            if dp[key].is_null() {
                dp[key] = json!(default);
            }
        }
        dp["timeoutMs"] = json!(timeout);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independently_select_buses_and_reopen_both() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let file = root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
        let mut state = ProjectService::new(root.into(), Some(&file)).unwrap();
        for selected in [
            json!(["ethercat"]),
            json!(["canfd"]),
            json!([]),
            json!(["ethercat", "canfd"]),
        ] {
            let result = state
                .apply_mutation(&json!({"op":"set_communication_selection","buses":selected}))
                .unwrap();
            let expected = if selected.as_array().unwrap().len() == 2 {
                json!(["canfd", "ethercat"])
            } else {
                selected
            };
            assert_eq!(result["communicationSelection"], expected);
        }
        state
            .apply_mutation(&json!({"op":"set_canfd_config","nodeId":23}))
            .unwrap();
        let v3 = state.build_project_state()["project"].clone();
        let reopened = crate::project_schema::expand_project(&v3);
        assert_eq!(selection(&reopened), ["canfd", "ethercat"]);
        for transport in selection(&reopened) {
            assert!(crate::communication::enabled(&reopened, transport));
        }
        let params = &reopened["instances"]["app-communication"]["parameters"];
        assert_ne!(params["buses"][0]["id"], params["buses"][1]["id"]);
        assert_eq!(reopened["design"]["protocol"]["nodeId"], 23);
        for keep in ["canfd", "ethercat"] {
            let mut p = reopened.clone();
            select(&mut p, &[json!(keep)]).unwrap();
            assert_eq!(selection(&p), [keep]);
            assert_eq!(p["design"]["protocol"]["transport"], keep);
            assert_eq!(
                p["instances"]["app-communication"]["parameters"]["buses"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        }
    }

    #[test]
    fn shared_memory_view_populates_live_config_and_memory_map_for_neo() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let file = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
        let mut state = ProjectService::new(root.into(), Some(&file)).unwrap();
        let snapshot = state.build_project_state();
        assert_eq!(snapshot["communicationSelection"], json!(["shared_memory"]));
        let shm = &snapshot["sharedMemory"];
        assert_eq!(shm["enabled"], true);
        assert_eq!(shm["baseAddress"], "0x38000000");
        assert_eq!(shm["protocolMagic"], "FSANeo / ABD2");
        assert_eq!(shm["protocolTag"], "双协议自动识别 · 0x41424432");
        assert!(shm.get("coreTopology").is_none());
        assert_eq!(shm["timeoutSummary"], "超时 100 ms");
        let config_rows = shm["configRows"].as_array().unwrap();
        assert_eq!(config_rows.len(), 7);
        assert!(!config_rows.iter().any(|r| r["name"] == "微秒计时器"));
        assert!(!config_rows.iter().any(|r| r["name"] == "核间分工"));
        assert!(
            config_rows
                .iter()
                .any(|r| r["name"] == "调试邮箱避让" && r["value"] == "0x38007100 / 0x38007800")
        );
        let map_rows = shm["memoryMapRows"].as_array().unwrap();
        assert!(
            map_rows
                .iter()
                .any(|r| r["group"] == "下行指令区 Rx (CM4 → CM7)")
        );
        assert!(
            map_rows
                .iter()
                .any(|r| r["group"] == "上行反馈区 Tx (CM7 → CM4)")
        );
        assert!(
            map_rows
                .iter()
                .any(|r| r["offset"] == "0x1000" && r["address"] == "0x38001000")
        );
        assert!(
            map_rows
                .iter()
                .any(|r| r["offset"] == "0x31E8" && r["address"] == "0x380031E8")
        );
        assert!(
            map_rows
                .iter()
                .any(|r| r["offset"] == "0x33FC" && r["address"] == "0x380033FC")
        );
        assert!(map_rows.iter().any(|r| r["address"] == "0x38007100"));
        assert!(map_rows.iter().any(|r| r["address"] == "0x38007800"));
        let cmd_rows = shm["specialCommandRows"].as_array().unwrap();
        assert!(
            cmd_rows
                .iter()
                .any(|r| r["group"] == "FSANeo 协议 (fsa_cpp_sdk)" && r["code"] == "2")
        );
        assert!(
            cmd_rows
                .iter()
                .any(|r| r["group"] == "ABD2 签名协议 (RTLink)"
                    && r["code"] == "1"
                    && r["name"] == "一键联合校准")
        );
        assert!(cmd_rows.iter().any(|r| r["code"] == "14"));

        let updated = state
            .apply_mutation(&json!({
                "op": "set_schedule_task_freq",
                "taskId": "communication",
                "frequencyHz": 2000.0
            }))
            .unwrap();
        assert_eq!(updated["sharedMemory"]["pollRateText"], "2 kHz");

        let cleared = state
            .apply_mutation(&json!({
                "op": "set_communication_selection",
                "buses": []
            }))
            .unwrap();
        assert_eq!(cleared["sharedMemory"]["enabled"], false);
        assert!(
            cleared["sharedMemory"]["configRows"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(
            cleared["sharedMemory"]["memoryMapRows"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn yita_generates_native_hpm5e_ethercat_and_canfd_coexistence_sources() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let file = root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
        let mut state = ProjectService::new(root.into(), Some(&file)).unwrap();
        state
            .apply_mutation(
                &json!({"op":"set_communication_selection","buses":["canfd","ethercat"]}),
            )
            .unwrap();
        let project = state.profile_view();
        let board = crate::generator::hpm_board::inspect(&project);
        assert_eq!(board["ready"], true, "issues: {:?}", board["issues"]);
        let out = std::env::temp_dir().join(format!("yita_ecat_canfd_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let files =
            crate::generator::foc::write_project(&root.join("slave"), &out, &project).unwrap();
        let paths: Vec<String> = files
            .iter()
            .filter_map(|f| f["path"].as_str())
            .map(|p| p.replace('\\', "/"))
            .collect();
        assert!(
            paths
                .iter()
                .any(|p| p.ends_with("platform/hpm5e/ethercat/ethercat_port.c"))
        );
        assert!(
            paths
                .iter()
                .any(|p| p.ends_with("platform/hpm5e/ethercat/ethercat_runtime.c"))
        );
        assert!(
            paths
                .iter()
                .any(|p| p.ends_with("platform/hpm5e/async_context.c"))
        );
        assert!(paths.iter().any(|p| p.ends_with("platform/hpm5e/qspi.c")));
        assert!(
            paths
                .iter()
                .any(|p| p.ends_with("platform/hpm5e/platform_monitor.h"))
        );
        assert!(
            paths
                .iter()
                .any(|p| p.ends_with("platform/hpm5e/canfd_port.c"))
        );
        assert!(!paths.iter().any(|p| p.contains("platform/stm32h7/")));
        let comp: Value = serde_json::from_slice(
            &std::fs::read(out.join("build/reports/source-composition.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(comp["host_transport"], "ethercat_canfd");
        assert_eq!(comp["ethercat_execution"], "local");
        let _ = std::fs::remove_dir_all(&out);
    }
}
