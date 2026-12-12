#[path = "ethercat.rs"]
pub(crate) mod ethercat_cli;
pub mod format;
#[path = "jlink.rs"]
mod jlink_cli;
#[path = "profile.rs"]
mod model_cli;

use crate::{
    DebugInterface, capabilities,
    ethercat::{self, DeviceDescription, DeviceIdentity, Esi},
    flash::jlink_executable,
    jlink::list_probes,
    profile::DeviceProfile,
};
use serde_json::{Value, json};
use std::path::Path;

pub fn schema() -> Value {
    use crate::tr;
    json!({
        "tool": "rtlink",
        "version": env!("CARGO_PKG_VERSION"),
        "description": tr(
            "Universal embedded MCU & bus debugger: raw RAM/Flash read/write, unified SDO/PDO data model across J-Link (DMR/HSS/RTT/RTT-Plus) and EtherCAT, and interactive TUI",
            "通用嵌入式 MCU 与总线调试工具: 支持任意 RAM/Flash 裸读写擦除, 跨 J-Link (DMR/HSS/RTT/RTT-Plus) 与 EtherCAT 统一的 SDO/PDO 数据模型及交互式 TUI"
        ),
        "globalFlags": [
            {"flag": "--transport <jlink|ethercat|canfd>", "description": tr("Communication transport (auto-detected or from profile, default: jlink)", "通信传输层 (自动识别或读取 Profile, 默认: jlink)")},
            {"flag": "--profile <profile.json>", "description": tr("External JSON device profile defining connection defaults, SDO dictionary, and TxPDO/RxPDO mappings", "外置 JSON 设备配置, 定义连接默认项, SDO 对象字典与 TxPDO/RxPDO 映射")},
            {"flag": "--lang <en|zh>", "description": tr("CLI display language (default: en)", "命令行显示语言 (默认: en)")},
            {"flag": "--json", "description": tr("Print pretty-formatted raw JSON on stdout", "在标准输出打印格式化 JSON")},
            {"flag": "--compact", "description": tr("Print single-line JSON on stdout", "在标准输出打印单行紧凑 JSON")},
            {"flag": "--no-color", "description": tr("Disable ANSI terminal colors", "禁用终端 ANSI 颜色")},
            {"flag": "--output-file <path>", "description": tr("Write result to UTF-8 file", "将输出结果写入 UTF-8 文件")},
            {"flag": "--quiet", "description": tr("Suppress progress logs on stderr", "静默模式, 不输出 stderr 进度日志")}
        ],
        "connectionFlags": {
            "jlink": [
                {"flag": "--probe <serial>", "aliases": ["--serial"], "description": tr("J-Link USB serial number (auto-selects when only one probe is attached)", "J-Link USB 序列号 (仅连接单个探针时自动选择)")},
                {"flag": "--speed-khz <khz>", "description": tr("SWD/JTAG clock in kHz (default: 4000, auto-tunes downward on connection failure)", "SWD/JTAG 时钟频率 kHz (默认: 4000, 连接失败自动降频重试)")},
                {"flag": "--device <chip>", "description": tr("SEGGER J-Link target device/core name (e.g. STM32G474RE, STM32H745II, HPM5E3YxGNx, Cortex-M7)", "SEGGER J-Link 目标芯片或内核型号 (如 STM32G474RE, STM32H745II, HPM5E3YxGNx, Cortex-M7)")},
                {"flag": "--interface <swd|jtag>", "description": tr("Debug interface (default: swd)", "调试物理接口 (默认: swd)")},
                {"flag": "--elf <fw.elf>", "description": tr("Compiled ELF/AXF symbol file for virtual SDO/PDO DWARF resolution", "编译产物 ELF/AXF 符号文件, 用于解析 DWARF 变量地址与类型")}
            ],
            "ethercat": [
                {"flag": "--interface <nic>", "description": tr("Npcap Ethernet adapter name from `rtlink discover`", "通过 `rtlink discover` 查询到的 Npcap 网卡标识")},
                {"flag": "--slave <position>", "description": tr("1-based EtherCAT slave position on the bus (default: 1)", "总线上的 EtherCAT 从站位置序号, 从 1 开始 (默认: 1)")},
                {"flag": "--esi <xml>", "description": tr("ESI XML file(s) for slave PDO/object definitions", "从站 ESI XML 描述文件")}
            ]
        },
        "commands": [
            {"name": "schema", "aliases": ["help", "--help", "-h"], "description": tr("Show CLI command reference, flags, and examples", "显示命令行参数说明, 子命令列表与调用示例")},
            {"name": "capabilities", "description": tr("Report J-Link, EtherCAT, and CAN-FD driver availability", "检测本机 J-Link, EtherCAT 与 CAN-FD 驱动可用状态")},
            {"name": "discover", "args": ["[--transport <all|jlink|ethercat|canfd>]", "[--interface <nic>]", "[--esi <xml>...]"], "description": tr("Discover connected J-Link probes, active sessions, EtherCAT NICs, and bus slaves", "扫描已连接的 J-Link 探针, 活跃会话, EtherCAT 网卡与总线从站")},
            {"name": "connect", "args": ["[--transport <jlink|ethercat>]", "[--device <chip> --confirm-core-halt | --interface <nic> [--slave <pos>]]", "[--profile <profile.json>]", "[--elf <fw.elf>]"], "description": tr("Open persistent shared J-Link or EtherCAT background session (only J-Link requires --confirm-core-halt)", "建立驻留式共享会话 (支持 J-Link 与 EtherCAT, 仅 J-Link 需 --confirm-core-halt)")},
            {"name": "disconnect", "args": ["[--transport <jlink|ethercat>]", "[--probe <serial> | --interface <nic> | --all]"], "description": tr("Close active background J-Link or EtherCAT shared session", "断开并关闭当前活跃的 J-Link 或 EtherCAT 共享会话")},
            {"name": "symbols", "args": ["--elf <fw.elf>", "[--filter <substr>]", "[--limit <n>]"], "description": tr("Extract static RAM/Flash symbols and DWARF types from any ELF/AXF", "从 ELF/AXF 提取静态变量符号, 内存地址与 DWARF 数据类型")},
            {"name": "rtt-channels", "args": ["--device <chip>", "[--elf <fw.elf>]", "[--rtt-addr <0xHEX>]"], "description": tr("Discover SEGGER RTT Up/Down buffers on target MCU", "扫描目标 MCU 上的 SEGGER RTT 上下行通道缓冲区")},
            {"name": "reset", "args": ["--device <chip>", "[--interface <swd|jtag>]"], "description": tr("Hardware-reset and resume target MCU over J-Link", "通过 J-Link 硬件复位并恢复运行目标 MCU")},
            {"name": "alias", "args": ["--interface <nic>", "--slave <pos>", "[--set <u16>]"], "description": tr("Read or program EtherCAT ESC EEPROM station alias", "读取或烧录 EtherCAT 从站 ESC EEPROM 站点别名")},
            {"name": "foe-ota", "args": ["--interface <nic>", "--slave <pos>", "--file <ota.bin>", "[--remote-name <name>]", "[--password <u32>]", "[--no-bootstrap]"], "description": tr("Transfer EtherCAT slave firmware over FoE", "通过 EtherCAT FoE 协议升级从站固件")},
            {"name": "mem-read", "args": ["[--address <0xHEX> --bytes <len> | --elf <fw.elf> --symbol <name>]", "[--device <chip>]", "[--type <bool|u8|u16|u32|u64|i8|i16|i32|i64|f32|f64>]", "[--words]", "[--output <file.bin>]"], "description": tr("Raw target RAM/Flash/register read over J-Link without halting MCU", "通过 J-Link 无侵入直接读取任意目标 RAM, Flash 或寄存器")},
            {"name": "mem-write", "args": ["[--address <0xHEX> | --elf <fw.elf> --symbol <name>]", "[--type <type> --value <val> | --hex <HEX> | --input <file.bin>]", "[--device <chip>]", "[--verify]"], "description": tr("Raw target RAM/register write over J-Link without halting MCU", "通过 J-Link 无侵入直接写入任意目标 RAM 或寄存器")},
            {"name": "flash-inspect", "args": ["--file <fw.hex|fw.bin>", "[--address <0xHEX>]"], "description": tr("Inspect firmware segments, address spans, and SHA-256", "解析固件镜像分段, 地址范围与 SHA-256 摘要")},
            {"name": "flash-write", "args": ["[--file <fw.hex|fw.bin> | --address <0xHEX> (--hex <HEX> | --type <type> --value <val>)]", "--device <chip>", "[--protect <0xSTART:0xEND>...]", "[--backup <backup.bin>]"], "description": tr("Program and verify MCU Flash image or address patch via J-Link", "通过 J-Link 烧录并校验 MCU Flash 镜像或指定地址补丁")},
            {"name": "flash-erase", "args": ["[--address <0xSTART> --bytes <len> | --chip]", "--device <chip>", "[--protect <0xSTART:0xEND>...]"], "description": tr("Erase arbitrary MCU Flash range or full chip via J-Link", "通过 J-Link 擦除指定 MCU Flash 区间或整片擦除")},
            {"name": "flash-backup", "args": ["--output <backup.bin>", "--address <0xHEX>", "--bytes <len>", "--device <chip>"], "description": tr("Read raw MCU Flash range to binary backup file via J-Link", "通过 J-Link 读取 MCU Flash 区间并保存为二进制备份文件")},
            {"name": "flash-verify", "args": ["--file <fw.hex|fw.bin>", "[--address <0xHEX>]", "--device <chip>"], "description": tr("Non-destructively verify target MCU Flash contents byte-for-byte against HEX/BIN", "无破坏逐字节比对目标 MCU Flash 内容与本地 HEX/BIN 文件")},
            {
                "name": "sdo",
                "args": ["[--profile <profile.json>]", "[--transport <jlink|ethercat>]"],
                "description": tr("Unified Service Data Object (on-demand read/write across J-Link symbols/addresses, Profile dictionary, or EtherCAT CoE SDO)", "统一服务数据对象 SDO (跨 J-Link 符号/地址, 外置 Profile 字典或 EtherCAT CoE SDO 的按需读写与导出)"),
                "subcommands": [
                    {"name": "list", "args": ["[--group <substr>]", "[--filter <substr>]", "[--limit <n>]"], "description": tr("List and read SDO dictionary from Profile or ELF symbols", "列出并读取 Profile 或 ELF 符号中的 SDO 对象")},
                    {"name": "read", "args": ["[--id <key|symbol|0xADDR:type|0xIDX:0xSUB:type>...]", "[--index <0xHEX> --sub <0xHEX> --type <type>]"], "description": tr("Read one or more SDO objects on demand", "按需读取一个或多个 SDO 对象当前值")},
                    {"name": "write", "args": ["[--set <target=value>...]", "[--apply-file <preset.json>]", "[--index <0xHEX> --sub <0xHEX> --type <type> --value <val>]"], "description": tr("Validate and write SDO objects live with readback", "校验范围枚举并在线写入 SDO 对象且自动回读确认")},
                    {"name": "export", "args": ["--output <preset.json>"], "description": tr("Export current writable SDO objects to JSON preset", "将当前可写 SDO 对象导出为 JSON 参数预设文件")}
                ]
            },
            {
                "name": "pdo",
                "args": ["[--profile <profile.json>]", "[--transport <jlink|ethercat>]"],
                "description": tr("Unified Process Data Object (cyclic multi-rate TxPDO sampling & RxPDO signal control across J-Link HSS/DMR/RTT/RTT-Plus and EtherCAT PDO)", "统一过程数据对象 PDO (跨 J-Link HSS/DMR/RTT/RTT-Plus 与 EtherCAT 硬件周期帧的多频 TxPDO 采样与 RxPDO 激励发送)"),
                "subcommands": [
                    {"name": "map", "args": ["[--interface <nic> --slave <pos>]"], "description": tr("Inspect TxPDO and RxPDO mapping layout (Profile bindings or live EtherCAT slave PDO layout)", "查看 TxPDO 与 RxPDO 映射布局 (Profile 双传输绑定或从站实时 PDO 映射)")},
                    {"name": "read", "args": ["[--txpdo <target>...]"], "description": tr("Capture a single-frame synchronous TxPDO snapshot", "单次读取一帧 TxPDO 过程数据快照")},
                    {"name": "run", "args": ["[--txpdo <[mode:]target[@hz]>...]", "[--rxpdo <[mode:]target[@hz]=signal>...]", "[--dmr]", "[--plan <plan.json>]", "[--duration-ms <ms>]", "[--hz <default_hz>]", "[--csv <out.csv>]", "[--hold]", "[--udp <host:port>]", "[--listen-udp <port>]", "[--gui]"], "description": tr("Run cyclic TxPDO/RxPDO exchange (pass --dmr to stream directly over an existing `rtlink connect` J-Link session without re-handshaking SWD/JTAG; pass --gui to stream to abd_foc GUI)", "运行周期多频 TxPDO 采样与 RxPDO 信号发送 (传 --dmr 可直接复用现有 `rtlink connect` 会话不断开重握手 SWD/JTAG; 传 --gui 直接推流到 abd_foc GUI)")}
                ]
            },
            {"name": "gui", "args": ["[--profile <profile.json>]", "[--txpdo <[mode:]target[@hz]>...]", "[--rxpdo <[mode:]target[@hz]=signal>...]", "[--dmr]", "[--widget <key:switch|slider|select|number:...>...]", "[--controls <controls.json>]", "[--panel <c1,c2...>...]", "[--duration-ms <0>]", "[--no-open]"], "description": tr("Launch or attach to rtstudio Desktop GUI and stream live PDO telemetry, waveforms, and custom controls", "启动或附着到 rtstudio 上位机 GUI 并推流实时数据, 波形与自定义控件")},
            {"name": "daemon", "args": ["[--port <port>]", "[--profile <profile.json>]", "[--scope-port <port>]"], "description": tr("Run shared background rtlink JSON-RPC daemon for concurrent rtstudio GUI and CLI access", "运行共享后台 rtlink JSON-RPC 守护进程, 支持 rtstudio GUI 与终端 CLI 并发无冲突访问")},
            {"name": "midi", "args": ["--file <song.mid>"], "description": tr("Inspect MIDI excitation notes and piano-roll vector canvas preview", "解析 MIDI 激励乐曲音符与钢琴卷帘矢量预览帧")},
            {"name": "tui", "args": ["[--profile <profile.json>]", "[--device <chip>]", "[--elf <fw.elf>]", "[--watch <target>...]"], "description": tr("Launch interactive terminal UI for device discovery, unified SDO/PDO monitoring, and online editing", "启动交互式终端界面: 设备发现, SDO/PDO 实时监控趋势与在线改值")}
        ],
        "examples": [
            "rtlink capabilities",
            "rtlink discover",
            "rtlink connect --device STM32F407VG --elf fw.elf --confirm-core-halt",
            "rtlink connect --transport ethercat --interface \"\\Device\\NPF_{...}\" --slave 1",
            "rtlink mem-read --address 0x20000100 --bytes 16 --type f32",
            "rtlink mem-write --address 0x20000100 --type f32 --value 1.25 --verify",
            "rtlink sdo list --profile device.profile.json",
            "rtlink sdo write --set g_pid.kp=2.4",
            "rtlink sdo read --transport ethercat --interface \"\\Device\\NPF_{...}\" --slave 1 --id 0x6041:0x00:u16",
            "rtlink pdo --txpdo iq@2000 --txpdo dmr:vbus@50 --rxpdo g_iq_ref@500=sine(0,2.0,5) --duration-ms 3000 --csv pdo.csv",
            "rtlink pdo --profile device.profile.json --duration-ms 3000 --udp 127.0.0.1:9000",
            "rtlink gui --profile device.profile.json",
            "rtlink gui --txpdo iq@2000 --txpdo vbus@100 --widget \"g_enable:switch:0,1:Enable\" --widget \"g_pid.kp:slider:0:10:0.1:Kp\"",
            "rtlink tui",
            "rtlink disconnect"
        ]
    })
}

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(crate) fn decode_hex(raw: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = raw
        .trim()
        .strip_prefix("0x")
        .or_else(|| raw.trim().strip_prefix("0X"))
        .unwrap_or(raw.trim())
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != ':' && *c != '-')
        .collect();
    if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
        return Err(crate::tr(
            "Hex byte string length must be a non-empty even number (e.g. DEADBEEF or 01_02_03_04)",
            "十六进制字节串长度须为非空偶数(例如 DEADBEEF 或 01_02_03_04)",
        )
        .into());
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for idx in (0..cleaned.len()).step_by(2) {
        let byte = u8::from_str_radix(&cleaned[idx..idx + 2], 16).map_err(|_| {
            if crate::is_zh() {
                format!("无效的十六进制字节\"{}\"", &cleaned[idx..idx + 2])
            } else {
                format!("Invalid hex byte \"{}\"", &cleaned[idx..idx + 2])
            }
        })?;
        out.push(byte);
    }
    Ok(out)
}

pub(crate) fn find_option(args: &[String], name: &str) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            return args.get(index + 1).cloned();
        }
        if let Some(rest) = args[index].strip_prefix(name)
            && let Some(value) = rest.strip_prefix('=')
        {
            return Some(value.to_owned());
        }
        index += 1;
    }
    None
}

pub(crate) fn required_option(args: &[String], name: &str) -> Result<String, String> {
    find_option(args, name).ok_or_else(|| {
        if crate::is_zh() {
            format!("缺少参数 {name}, 请补充后重试")
        } else {
            format!("Missing required option {name}")
        }
    })
}

pub(crate) fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|item| item == name)
}

pub(crate) fn collect_options(args: &[String], name: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            if let Some(value) = args.get(index + 1) {
                values.push(value.clone());
                index += 2;
                continue;
            }
        } else if let Some(rest) = args[index].strip_prefix(name)
            && let Some(value) = rest.strip_prefix('=')
        {
            values.push(value.to_owned());
        }
        index += 1;
    }
    values
}

pub(crate) fn parse_u32(raw: &str, label: &str) -> Result<u32, String> {
    let trimmed = raw.trim().replace('_', "");
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16).map_err(|_| {
            if crate::is_zh() {
                format!("{label}\"{raw}\"不是有效的十六进制整数")
            } else {
                format!("{label} \"{raw}\" is not a valid hex integer")
            }
        })
    } else {
        trimmed.parse::<u32>().map_err(|_| {
            if crate::is_zh() {
                format!("{label}\"{raw}\"不是有效的无符号整数")
            } else {
                format!("{label} \"{raw}\" is not a valid unsigned integer")
            }
        })
    }
}

pub(crate) fn parse_u16(raw: &str, label: &str) -> Result<u16, String> {
    let value = parse_u32(raw, label)?;
    u16::try_from(value).map_err(|_| {
        if crate::is_zh() {
            format!("{label}\"{raw}\"超出 16 位范围")
        } else {
            format!("{label} \"{raw}\" exceeds 16-bit range")
        }
    })
}

pub(crate) fn parse_u8(raw: &str, label: &str) -> Result<u8, String> {
    let value = parse_u32(raw, label)?;
    u8::try_from(value).map_err(|_| {
        if crate::is_zh() {
            format!("{label}\"{raw}\"超出 8 位范围")
        } else {
            format!("{label} \"{raw}\" exceeds 8-bit range")
        }
    })
}

pub(crate) fn parse_f64(raw: &str, label: &str) -> Result<f64, String> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            if crate::is_zh() {
                format!("{label}\"{raw}\"不是有效的有限浮点数")
            } else {
                format!("{label} \"{raw}\" is not a valid finite number")
            }
        })
}

pub(crate) fn resolve_generic_jlink_spec(
    args: &[String],
) -> Result<(String, DebugInterface), String> {
    let profile = DeviceProfile::discover_optional(find_option(args, "--profile").as_deref())?;
    let explicit_if = match find_option(args, "--interface") {
        Some(raw) => Some(DebugInterface::parse(&raw)?),
        None => profile.as_ref().and_then(|p| p.connection.interface),
    };
    if let Some(dev) = find_option(args, "--device") {
        let trimmed = dev.trim().to_owned();
        if trimmed.is_empty() {
            return Err(crate::tr("--device cannot be empty", "--device 不能为空").into());
        }
        return Ok((trimmed, explicit_if.unwrap_or(DebugInterface::Swd)));
    }
    if let Some(dev) = profile
        .as_ref()
        .and_then(|p| p.connection.device.clone())
        .filter(|s| !s.trim().is_empty())
    {
        return Ok((dev, explicit_if.unwrap_or(DebugInterface::Swd)));
    }
    if let Ok(Some(active)) = crate::session_share::find_jlink_session(explicit_jlink_probe(args)?)
        && !active.identity.device.is_empty()
    {
        return Ok((
            active.identity.device,
            explicit_if.unwrap_or(DebugInterface::Swd),
        ));
    }
    Err(crate::tr(
        "Specify target chip via --device <JLinkChip> (or configure connection.device in --profile <profile.json>)",
        "请通过 --device <J-Link芯片型号> 指定目标芯片(或在 --profile <profile.json> 中配置 connection.device)",
    )
    .into())
}

pub(crate) fn explicit_jlink_probe(args: &[String]) -> Result<Option<u32>, String> {
    if let Some(raw) = find_option(args, "--probe").or_else(|| find_option(args, "--serial")) {
        let serial = parse_u32(&raw, crate::tr("J-Link serial", "J-Link 序列号"))?;
        if serial == 0 {
            return Err(crate::tr("J-Link serial cannot be 0", "J-Link 序列号不能为 0").into());
        }
        return Ok(Some(serial));
    }
    Ok(None)
}

pub(crate) fn resolve_jlink_probe(args: &[String]) -> Result<u32, String> {
    if let Some(serial) = explicit_jlink_probe(args)? {
        return Ok(serial);
    }
    if let Ok(Some(prof)) =
        DeviceProfile::discover_optional(find_option(args, "--profile").as_deref())
        && let Some(serial) = prof.connection.probe
    {
        return Ok(serial);
    }
    if let Ok(Some(active)) = crate::session_share::find_jlink_session(None)
        && let Some(serial) = active.identity.probe
    {
        return Ok(serial);
    }
    let probes = list_probes();
    match probes.as_slice() {
        [sole] => Ok(*sole),
        [] => Err(crate::tr(
            "No connected USB J-Link probe detected; check USB connection or pass --probe <serial>",
            "未检测到已连接的 USB J-Link 探针, 请检查连接或通过 --probe 指定序列号",
        )
        .into()),
        _ => Err(if crate::is_zh() {
            format!("检测到多个 J-Link 探针({probes:?}), 请通过 --probe <序列号> 明确指定")
        } else {
            format!("Multiple J-Link probes detected ({probes:?}); specify one via --probe <serial>")
        }),
    }
}

pub(crate) fn load_esi_catalog(args: &[String]) -> Result<Esi, String> {
    let mut catalog = Esi::default();
    for path in collect_options(args, "--esi") {
        let imported = Esi::read(Path::new(&path))?;
        for device in imported.devices {
            if !catalog
                .devices
                .iter()
                .any(|existing| existing.identity == device.identity && existing.name == device.name)
            {
                catalog.devices.push(device);
            }
        }
    }
    Ok(catalog)
}

pub(crate) fn describe_slave(
    catalog: &Esi,
    slave: &ethercat::Slave,
) -> Result<DeviceDescription, String> {
    if let Some(found) = catalog.matching(slave.vendor, slave.product, slave.revision) {
        return Ok(found.clone());
    }
    if slave.coe() {
        return Ok(DeviceDescription {
            identity: DeviceIdentity {
                vendor: slave.vendor,
                product: slave.product,
                revision: Some(slave.revision),
            },
            name: if slave.name.is_empty() {
                format!("CoE {:08X}:{:08X}", slave.vendor, slave.product)
            } else {
                slave.name.clone()
            },
            coe: true,
            foe: slave.foe(),
            dc: true,
            rx: Vec::new(),
            tx: Vec::new(),
            objects: Vec::new(),
            init_commands: Vec::new(),
            startup_error: None,
        });
    }
    Err(if crate::is_zh() {
        format!(
            "未找到与从站 {}(vendor=0x{:08X}, product=0x{:08X}, rev=0x{:08X})匹配的 ESI 定义, 请通过 --esi <file.xml> 提供",
            slave.position, slave.vendor, slave.product, slave.revision
        )
    } else {
        format!(
            "No matching ESI definition found for slave {} (vendor=0x{:08X}, product=0x{:08X}, rev=0x{:08X}); provide --esi <file.xml>",
            slave.position, slave.vendor, slave.product, slave.revision
        )
    })
}

fn run_capabilities() -> Value {
    let adapters = capabilities();
    json!({
        "transports": adapters.iter().map(|item| json!({
            "name": item.name,
            "available": item.available,
            "reason": if item.available { "" } else { item.reason }
        })).collect::<Vec<_>>(),
        "jlinkExecutable": jlink_executable().map(|path| path.display().to_string()),
        "jlinkCommunicationModes": ["dmr", "hss", "rtt", "rtt-plus"]
    })
}

fn run_discover(args: &[String]) -> Result<Value, String> {
    let filter = find_option(args, "--transport")
        .unwrap_or_else(|| "all".into())
        .to_ascii_lowercase();
    let mut output = json!({});

    if matches!(filter.as_str(), "all" | "jlink" | "j-link") {
        let capability = crate::jlink::capability();
        let active_sessions: Vec<_> = crate::session_share::list_active_sessions()
            .into_iter()
            .filter(|s| s.identity.transport == "jlink")
            .collect();
        let probes = if !active_sessions.is_empty() {
            active_sessions
                .iter()
                .filter_map(|s| s.identity.probe)
                .collect()
        } else if capability.available {
            list_probes()
        } else {
            Vec::new()
        };
        output["jlink"] = json!({
            "available": capability.available,
            "reason": if capability.available { "" } else { capability.reason },
            "executable": jlink_executable().map(|path| path.display().to_string()),
            "probes": probes,
            "activeSessions": active_sessions.iter().map(|s| json!({
                "probe": s.identity.probe,
                "device": s.identity.device,
                "owner": s.owner,
                "pid": s.pid,
                "sharedRead": s.allow_shared_reads
            })).collect::<Vec<_>>()
        });
    }

    if matches!(filter.as_str(), "all" | "ethercat") {
        let capability = crate::ethercat::capability();
        let active_sessions: Vec<_> = crate::session_share::list_active_sessions()
            .into_iter()
            .filter(|s| s.identity.transport == "ethercat")
            .collect();
        let adapters_list = if capability.available {
            ethercat::adapters().unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut ethercat_info = json!({
            "available": capability.available,
            "reason": if capability.available { "" } else { capability.reason },
            "adapters": adapters_list.iter().map(|adapter| json!({
                "name": adapter.name,
                "description": adapter.description
            })).collect::<Vec<_>>(),
            "activeSessions": active_sessions.iter().map(|s| json!({
                "interface": crate::session_share::extract_ethercat_interface(s),
                "slave": crate::session_share::extract_ethercat_slave(s),
                "owner": s.owner,
                "pid": s.pid,
                "sharedRead": s.allow_shared_reads
            })).collect::<Vec<_>>()
        });
        if let Some(interface) = find_option(args, "--interface") {
            let scanned = ethercat_cli::scan_bus(&interface, args)?;
            ethercat_info["scan"] = scanned;
        }
        output["ethercat"] = ethercat_info;
    }

    if matches!(filter.as_str(), "all" | "canfd" | "can-fd") {
        let capability = crate::canfd::capability();
        let adapters = crate::canfd::list_adapters();
        output["canfd"] = json!({
            "available": capability.available,
            "reason": capability.reason,
            "adapters": adapters
        });
    }

    if output.as_object().is_some_and(|map| map.is_empty()) {
        return Err(if crate::is_zh() {
            format!("未知 --transport\"{filter}\". 可选: all, jlink, ethercat, canfd")
        } else {
            format!("Unknown --transport \"{filter}\". Expected: all, jlink, ethercat, canfd")
        });
    }
    Ok(output)
}

pub fn run_daemon(args: &[String]) -> Result<(), String> {
    jlink_cli::run_daemon(args)
}

pub fn run_ethercat_daemon(args: &[String]) -> Result<(), String> {
    ethercat_cli::run_ethercat_daemon(args)
}

fn is_ethercat_connect(args: &[String]) -> bool {
    if let Some(tr) = find_option(args, "--transport") {
        return tr.trim().eq_ignore_ascii_case("ethercat");
    }
    if let Some(iface) = find_option(args, "--interface")
        && !iface.eq_ignore_ascii_case("swd")
        && !iface.eq_ignore_ascii_case("jtag")
    {
        return true;
    }
    if find_option(args, "--device").is_none()
        && find_option(args, "--probe").is_none()
        && let Ok(Some(prof)) =
            DeviceProfile::discover_optional(find_option(args, "--profile").as_deref())
        && prof.default_transport() == Some(crate::TransportKind::Ethercat)
    {
        return true;
    }
    false
}

pub fn run(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let command = args.first().map(String::as_str).unwrap_or("");
    match command {
        "" | "schema" | "help" | "--help" | "-h" => Ok(schema()),
        "version" | "--version" | "-V" => Ok(json!({
            "tool": "rtlink",
            "version": env!("CARGO_PKG_VERSION")
        })),
        "capabilities" => Ok(run_capabilities()),
        "discover" => run_discover(args),
        "connect" => {
            if is_ethercat_connect(&args[1..]) {
                ethercat_cli::run_connect(&args[1..])
            } else {
                jlink_cli::run(args, progress)
            }
        }
        "disconnect" => jlink_cli::run_disconnect(&args[1..]),
        "symbols" | "mem-read" | "mem-write" | "reset" | "rtt-channels" => {
            jlink_cli::run(args, progress)
        }
        "alias" | "foe-ota" => ethercat_cli::run(args, progress),
        "sdo" => model_cli::run_sdo(&args[1..], progress),
        "pdo" => model_cli::run_pdo(&args[1..], progress),
        "gui" => {
            if args.len() <= 2 && find_option(args, "--txpdo").is_none() {
                if let Some(exe) = crate::gui_bridge::find_rtstudio_executable() {
                    let mut cmd = std::process::Command::new(&exe);
                    cmd.arg("--operate");
                    if let Some(prof) = find_option(args, "--profile") {
                        cmd.arg("--profile").arg(&prof);
                    }
                    let child = cmd
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .map_err(|e| format!("启动 rtstudio ({}) 失败: {e}", exe.display()))?;
                    return Ok(json!({
                        "status": "launched",
                        "gui": "rtstudio",
                        "pid": child.id()
                    }));
                }
            }
            model_cli::run_gui(&args[1..], progress)
        }
        "daemon" => {
            let port = find_option(args, "--port")
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(0);
            let scope_port = find_option(args, "--scope-port").and_then(|s| s.parse::<u16>().ok());
            let prof = find_option(args, "--profile");
            crate::daemon::run_daemon(port, prof.as_deref().map(Path::new), scope_port)
        }
        "midi" => {
            let song = match find_option(args, "--file") {
                Some(p) => crate::midi::MidiSong::load_file(Path::new(&p))?,
                None => crate::midi::MidiSong::default(),
            };
            let track = song
                .tracks
                .first()
                .ok_or_else(|| "MIDI 文件中无可用轨道".to_owned())?;
            Ok(json!({
                "title": format!("{} · {}", song.name, track.title),
                "durationS": track.duration_s,
                "noteCount": track.notes.len(),
                "trackCount": song.tracks.len(),
                "canvas": track.build_piano_roll_canvas(0.0, false)
            }))
        }
        "tui" => crate::tui::run(&args[1..]),
        "flash-inspect" | "flash-write" | "flash-erase" | "flash-backup" | "flash-verify" => {
            let sub = command.strip_prefix("flash-").unwrap_or(command).to_owned();
            let mut forwarded = Vec::with_capacity(args.len());
            forwarded.push(sub);
            forwarded.extend_from_slice(&args[1..]);
            jlink_cli::flash::run(&forwarded, progress)
        }
        _ => Err(if crate::is_zh() {
            format!("无法识别命令\"{command}\". 运行 `rtlink schema` 查看完整命令与参数说明")
        } else {
            format!("Unknown command \"{command}\". Run `rtlink schema` for command reference")
        }),
    }
}
