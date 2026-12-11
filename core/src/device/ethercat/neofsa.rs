use super::{DataType, Layout};

pub const SHARED_V1: u32 = 0x4142_4453;
pub const SHARED_V2: u32 = 0x4142_4432;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Firmware {
    Original,
    SharedV1,
    SharedV2,
}

pub fn word(layout: &Layout, data: &[u8], index: u16) -> Option<u32> {
    let mut entry = layout
        .entries
        .iter()
        .find(|entry| entry.index == index && entry.subindex == 0)?
        .clone();
    entry.data_type = DataType::Unsigned;
    entry.read(data).ok()?.parse().ok()
}

pub fn firmware(layout: &Layout, data: &[u8]) -> Firmware {
    match word(layout, data, 0x2040) {
        Some(SHARED_V1) => Firmware::SharedV1,
        Some(SHARED_V2) => Firmware::SharedV2,
        _ => Firmware::Original,
    }
}

pub fn statusword(raw: u16) -> u16 {
    raw
}

pub fn capabilities() -> u32 {
    0x4400_0000
        | crate::CommissioningAction::OriginalEncoder.capability_bit()
        | crate::CommissioningAction::OutputZero.capability_bit()
        | crate::ControlModes::SPEED_BIT
        | crate::ControlModes::TORQUE_UNITS_BIT
        | 0x003f_f000
}

pub fn faults(status: u16, pages: [u32; 4]) -> u32 {
    if status & 8 == 0 {
        return 0;
    }
    let mut result = 0;
    for (page, source, target) in [
        (0, 1, 1024),
        (0, 2, 2),
        (0, 4, crate::temperature::MOTOR_FAULT),
        (1, 1, 8),
        (1, 2, 268435456),
        (1, 1 << 8, 2),
        (1, 1 << 9, 512),
        (1, 1 << 10, crate::temperature::INVERTER_FAULT),
        (1, (1 << 16) | (1 << 18), 4096),
        (1, (1 << 17) | (1 << 19), 8192),
        (1, 1 << 24, 67108864),
        (1, 1 << 25, 134217728),
        (2, 1 << 4, 2048),
        (2, 1 << 8, 16),
        (2, (1 << 12) | (1 << 31), 64),
        (2, 1 << 13, 536870912),
        (2, 1 << 26, 1),
        (3, 1 << 11, 33554432),
        (3, 0x17ff, 128),
    ] {
        if pages[page] & source != 0 {
            result |= target;
        }
    }
    if result == 0 { 256 } else { result }
}

pub fn original_command(action: crate::CommissioningAction) -> Option<u8> {
    match action {
        crate::CommissioningAction::OriginalEncoder => Some(3),
        crate::CommissioningAction::OutputZero => Some(5),
        crate::CommissioningAction::LoadTorqueZero => Some(7),
        _ => None,
    }
}

pub fn fault_message(pages: [u32; 4]) -> String {
    let definitions: [&[(u8, &str)]; 4] = [
        &[
            (0, "电机缺相"),
            (1, "电机相间短路"),
            (2, "电机过温"),
            (3, "电机堵转"),
            (8, "负载力矩超过峰值"),
            (9, "负载力矩突变"),
        ],
        &[
            (0, "母线欠压"),
            (1, "母线过压"),
            (2, "掉电锁存"),
            (8, "相电流过流"),
            (9, "相电流采样零偏异常"),
            (10, "逆变器过温"),
            (11, "预驱初始化失败"),
            (12, "预驱故障"),
            (16, "电机编码器通信超时"),
            (17, "电机编码器数据校验失败"),
            (18, "输出轴编码器通信超时"),
            (19, "输出轴编码器数据校验失败"),
            (24, "力矩传感器通信超时"),
            (25, "力矩传感器数据校验失败"),
        ],
        &[
            (0, "参数目录异常"),
            (1, "参数配置异常"),
            (2, "参数数据异常"),
            (3, "参数版本不兼容"),
            (4, "电角度零位无效"),
            (8, "共享内存通信异常"),
            (9, "内存访问异常"),
            (10, "固件断言失败"),
            (11, "调度器配置异常"),
            (12, "调度任务超时"),
            (13, "FOC 中断超时"),
            (16, "电气参数检查失败"),
            (17, "相序检查失败"),
            (18, "转子初始化失败"),
            (19, "定子初始化失败"),
            (24, "控制配置异常"),
            (25, "控制状态异常"),
            (26, "ADC 采样异常"),
            (27, "转子采样异常"),
            (28, "电压指令异常"),
            (29, "调制器异常"),
            (30, "PWM 输出异常"),
            (31, "控制周期超时"),
        ],
        &[
            (0, "校准配置异常"),
            (1, "校准超时"),
            (2, "校准操作不受支持"),
            (3, "校准未检测到转动"),
            (4, "校准采样异常"),
            (5, "校准覆盖不足"),
            (6, "校准结果无效"),
            (7, "校准保存失败"),
            (8, "校准任务未配置"),
            (9, "校准周期不一致"),
            (10, "校准通信异常"),
            (11, "力矩传感器标零失败"),
            (12, "输出轴编码器标零失败"),
        ],
    ];
    let mut messages = Vec::new();
    for (page, entries) in pages.into_iter().zip(definitions) {
        for &(bit, label) in entries {
            if page & (1 << bit) != 0 {
                messages.push(label);
            }
        }
    }
    if messages.is_empty() {
        messages.push("设备故障");
    }
    crate::diagnostics::message(
        messages.join(","),
        "",
        format!(
            "原版固件故障页: 机械 {:08X}, 硬件 {:08X}, 软件 {:08X}, 校准 {:08X}",
            pages[0], pages[1], pages[2], pages[3]
        ),
    )
}

pub fn command(action: crate::CommissioningAction) -> u8 {
    use crate::CommissioningAction::*;
    match action {
        OriginalEncoder => 1,
        OutputZero => 2,
        LoadTorqueZero => 5,
        EncoderMotor => 6,
        EncoderOutput => 7,
        Gongwang | Jingang => 8,
        ElectricalZero => 9,
        Friction => 10,
        TorqueRipple => 11,
    }
}

pub fn checksum(sequence: u32, controlword: u16, mode: u8, targets: &[u8; 16], command: u8) -> u32 {
    let mut crc = u32::MAX;
    for byte in sequence
        .to_le_bytes()
        .into_iter()
        .chain(controlword.to_le_bytes())
        .chain([mode])
        .chain(targets.iter().copied())
        .chain([command])
    {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}

pub fn output_checksum(layout: &Layout, data: &[u8]) -> Result<u32, String> {
    let get =
        |index| word(layout, data, index).ok_or_else(|| format!("缺少共享内存对象 {index:04X}"));
    let mut targets = [0; 16];
    targets[..4].copy_from_slice(&get(0x2010)?.to_le_bytes());
    for (offset, index) in [0x2014, 0x2016, 0x2018, 0x201a, 0x201c, 0x201e]
        .into_iter()
        .enumerate()
    {
        targets[4 + offset * 2..6 + offset * 2]
            .copy_from_slice(&(get(index)? as u16).to_le_bytes());
    }
    Ok(checksum(
        get(0x60ff)?,
        get(0x6040)? as u16,
        get(0x6060)? as u8,
        &targets,
        get(0x2080)? as u8,
    ))
}
