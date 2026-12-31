#[path = "ethercat.rs"]
pub(crate) mod ethercat_cli;
pub mod format;
#[path = "jlink.rs"]
mod jlink_cli;
#[path = "profile.rs"]
mod model_cli;

use crate::tool::{
    DebugInterface, capabilities,
    ethercat::{self, DeviceDescription, DeviceIdentity, Esi},
    flash::jlink_executable,
    jlink::list_probes,
    profile::DeviceProfile,
};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

pub fn schema() -> Value {
    use crate::tool::tr;
    let schema = json!({
        "tool": "rtlink",
        "version": env!("CARGO_PKG_VERSION"),
        "description": tr(
            "Universal embedded MCU & bus debugger: raw RAM/Flash read/write, unified SDO/PDO data model across Debugger (DMR/HSS/RTT/RTT-Plus), Ethernet (EtherCAT/FSA v3/FSA v2), CAN (CAN-FD/CANopen), Serial, and interactive TUI",
            "通用嵌入式 MCU 与总线调试工具: 支持任意 RAM/Flash 裸读写擦除, 跨调试器 (DMR/HSS/RTT/RTT-Plus), 以太网 (EtherCAT/FSA v3/FSA v2), CAN (CAN-FD/CANopen) 与串口统一的 SDO/PDO 数据模型及交互式 TUI"
        ),
        "globalFlags": [
            {"flag": "--transport <debugger|ethernet|can|serial>", "description": tr("Communication transport (auto-detected or from profile, default: debugger)", "通信传输层 (自动识别或读取 Profile, 默认: debugger)")},
            {"flag": "--protocol <ethercat|fsa_v3|fsa_v2|canfd|canopen>", "description": tr("Sub-protocol for Ethernet or CAN transports", "以太网或 CAN 传输层子协议")},
            {"flag": "--profile <profile.json>", "description": tr("External JSON device profile defining connection defaults, SDO dictionary, and TxPDO/RxPDO mappings", "外置 JSON 设备配置, 定义连接默认项, SDO 对象字典与 TxPDO/RxPDO 映射")},
            {"flag": "--lang <en|zh>", "description": tr("CLI display language (default: en, env: RTLINK_LANG)", "命令行显示语言 (默认: en, 环境变量: RTLINK_LANG)")},
            {"flag": "--json", "description": tr("Print pretty-formatted raw JSON on stdout", "在标准输出打印格式化 JSON")},
            {"flag": "--compact", "description": tr("Print single-line JSON on stdout", "在标准输出打印单行紧凑 JSON")},
            {"flag": "--no-color", "description": tr("Disable ANSI terminal colors", "禁用终端 ANSI 颜色")},
            {"flag": "--output-file <path>", "description": tr("Write result to UTF-8 file", "将输出结果写入 UTF-8 文件")},
            {"flag": "--quiet", "description": tr("Suppress progress logs on stderr", "静默模式, 不输出 stderr 进度日志")}
        ],
        "connectionFlags": {
            "debugger": [
                {"flag": "--probe <serial>", "aliases": ["--serial"], "description": tr("Debugger USB serial number (auto-selects when only one probe is attached)", "调试器 USB 序列号 (仅连接单个调试器时自动选择)")},
                {"flag": "--speed-khz <khz>", "description": tr("SWD/JTAG clock in kHz (default: 4000, auto-tunes downward on connection failure)", "SWD/JTAG 时钟频率 kHz (默认: 4000, 连接失败自动降频重试)")},
                {"flag": "--device <chip>", "description": tr("Target MCU device/core name", "目标芯片或内核型号")},
                {"flag": "--interface <swd|jtag>", "description": tr("Debug interface (default: swd)", "调试物理接口 (默认: swd)")},
                {"flag": "--elf <fw.elf>", "description": tr("Compiled ELF/AXF symbol file for virtual SDO/PDO DWARF resolution", "编译产物 ELF/AXF 符号文件, 用于解析 DWARF 变量地址与类型")}
            ],
            "ethernet": [
                {"flag": "--protocol <ethercat|fsa_v3|fsa_v2>", "description": tr("Ethernet protocol (default: ethercat)", "以太网协议类型 (默认: ethercat)")},
                {"flag": "--interface <nic>", "description": tr("Npcap Ethernet adapter name from `rtlink discover`", "通过 `rtlink discover` 查询到的 Npcap 网卡标识")},
                {"flag": "--slave <position>", "description": tr("1-based EtherCAT slave position on the bus (default: 1)", "总线上的 EtherCAT 从站位置序号, 从 1 开始 (默认: 1)")},
                {"flag": "--host <ip[:port]>", "description": tr("Target FSA Ethernet actuator IP address (and optional base port)", "目标 FSA 以太网执行器 IP 地址 (及可选基准端口)")},
                {"flag": "--esi <xml>", "description": tr("ESI XML file(s) for slave PDO/object definitions", "从站 ESI XML 描述文件")}
            ],
            "can": [
                {"flag": "--protocol <canfd|canopen>", "description": tr("CAN protocol (default: canfd)", "CAN 协议类型 (默认: canfd)")},
                {"flag": "--adapter <id>", "description": tr("CAN adapter identifier from `rtlink discover`", "通过 `rtlink discover` 查询到的 CAN 适配器标识")},
                {"flag": "--node <id>", "description": tr("CAN-FD (1..31) or CANopen (1..127) slave node ID", "CAN-FD (1..31) 或 CANopen (1..127) 从站节点号")}
            ]
        },
        "commands": [
            {"name": "schema", "aliases": ["help", "--help", "-h"], "description": tr("Show CLI command reference, flags, and examples", "显示命令行参数说明, 子命令列表与调用示例")},
            {"name": "capabilities", "description": tr("Report Debugger, Ethernet, CAN, and Serial driver availability", "检测本机调试器, 以太网, CAN 与串口驱动可用状态")},
            {"name": "discover", "args": ["[--transport <all|debugger|ethernet|can|serial>]", "[--protocol <ethercat|fsa_v3|fsa_v2|canfd|canopen>]", "[--interface <nic>]", "[--host <ip>]", "[--adapter <id>]", "[--esi <xml>...]"], "description": tr("Discover connected debuggers, active sessions, Ethernet NICs/slaves/FSA actuators, CAN adapters/nodes, and serial ports", "扫描已连接的调试器, 活跃会话, 以太网网卡/从站/FSA 执行器, CAN 适配器/节点与串口")},
            {"name": "connect", "args": ["[--transport <debugger|ethernet>]", "[--device <chip> --confirm-core-halt | --interface <nic> [--slave <pos>]]", "[--profile <profile.json>]", "[--elf <fw.elf>]"], "description": tr("Open persistent shared Debugger or Ethernet (EtherCAT) background session (only Debugger requires --confirm-core-halt)", "建立驻留式共享会话 (支持调试器与以太网 EtherCAT, 仅调试器需 --confirm-core-halt)")},
            {"name": "disconnect", "args": ["[--transport <debugger|ethernet>]", "[--probe <serial> | --interface <nic> | --all]"], "description": tr("Close active background Debugger or Ethernet shared session", "断开并关闭当前活跃的调试器或以太网共享会话")},
            {"name": "symbols", "args": ["--elf <fw.elf>", "[--filter <substr>]", "[--limit <n>]"], "description": tr("Extract static RAM/Flash symbols and DWARF types from any ELF/AXF", "从 ELF/AXF 提取静态变量符号, 内存地址与 DWARF 数据类型")},
            {"name": "rtt-channels", "args": ["--device <chip>", "[--elf <fw.elf>]", "[--rtt-addr <0xHEX>]"], "description": tr("Discover SEGGER RTT Up/Down buffers on target MCU", "扫描目标 MCU 上的 SEGGER RTT 上下行通道缓冲区")},
            {"name": "reset", "args": ["--device <chip>", "[--interface <swd|jtag>]"], "description": tr("Hardware-reset and resume target MCU over Debugger", "通过调试器硬件复位并恢复运行目标 MCU")},
            {"name": "alias", "args": ["--interface <nic>", "--slave <pos>", "[--set <u16>]"], "description": tr("Read or program EtherCAT ESC EEPROM station alias", "读取或烧录 EtherCAT 从站 ESC EEPROM 站点别名")},
            {"name": "foe-ota", "args": ["--interface <nic>", "--slave <pos>", "--file <ota.bin>", "[--remote-name <name>]", "[--password <u32>]", "[--no-bootstrap]"], "description": tr("Transfer EtherCAT slave firmware over FoE", "通过 EtherCAT FoE 协议升级从站固件")},
            {"name": "ota", "args": ["[--list-versions]", "[--protocol <fsa_v3|fsa_v2>]", "[--host <ip[:port]>]", "[--target <comm|driver>]", "[--version <ver> | --file <ota.bin>]"], "description": tr("Fetch cloud OTA firmware version catalog or upgrade FSA v3 (MCU) / FSA v2 (independent ESP32 comm & STM32 driver chips) over Ethernet", "拉取云端 OTA 版本列表或通过以太网升级 FSA v3 (单芯片 MCU) / FSA v2 (通信芯片 ESP32 与驱动芯片 STM32 独立升级)")},
            {"name": "mem-read", "args": ["[--address <0xHEX> --bytes <len> | --elf <fw.elf> --symbol <name>]", "[--device <chip>]", "[--type <bool|u8|u16|u32|u64|i8|i16|i32|i64|f32|f64>]", "[--words]", "[--output <file.bin>]"], "description": tr("Raw target RAM/Flash/register read over Debugger without halting MCU", "通过调试器无侵入直接读取任意目标 RAM, Flash 或寄存器")},
            {"name": "mem-write", "args": ["[--address <0xHEX> | --elf <fw.elf> --symbol <name>]", "[--type <type> --value <val> | --hex <HEX> | --input <file.bin>]", "[--device <chip>]", "[--verify]"], "description": tr("Raw target RAM/register write over Debugger without halting MCU", "通过调试器无侵入直接写入任意目标 RAM 或寄存器")},
            {"name": "flash-inspect", "args": ["--file <fw.hex|fw.bin>", "[--address <0xHEX>]"], "description": tr("Inspect firmware segments, address spans, and SHA-256", "解析固件镜像分段, 地址范围与 SHA-256 摘要")},
            {"name": "flash-write", "args": ["[--file <fw.hex|fw.bin> | --address <0xHEX> (--hex <HEX> | --type <type> --value <val>)]", "--device <chip>", "[--protect <0xSTART:0xEND>...]", "[--backup <backup.bin>]"], "description": tr("Program and verify MCU Flash image or address patch via Debugger", "通过调试器烧录并校验 MCU Flash 镜像或指定地址补丁")},
            {"name": "flash-erase", "args": ["[--address <0xSTART> --bytes <len> | --chip]", "--device <chip>", "[--protect <0xSTART:0xEND>...]"], "description": tr("Erase arbitrary MCU Flash range or full chip via Debugger", "通过调试器擦除指定 MCU Flash 区间或整片擦除")},
            {"name": "flash-backup", "args": ["--output <backup.bin>", "--address <0xHEX>", "--bytes <len>", "--device <chip>"], "description": tr("Read raw MCU Flash range to binary backup file via Debugger", "通过调试器读取 MCU Flash 区间并保存为二进制备份文件")},
            {"name": "flash-verify", "args": ["--file <fw.hex|fw.bin>", "[--address <0xHEX>]", "--device <chip>"], "description": tr("Non-destructively verify target MCU Flash contents byte-for-byte against HEX/BIN", "无破坏逐字节比对目标 MCU Flash 内容与本地 HEX/BIN 文件")},
            {
                "name": "sdo",
                "args": ["[--profile <profile.json>]", "[--transport <debugger|ethernet>]"],
                "description": tr("Unified Service Data Object (on-demand read/write across Debugger symbols/addresses, Profile dictionary, or Ethernet CoE SDO)", "统一服务数据对象 SDO (跨调试器符号/地址, 外置 Profile 字典或以太网 CoE SDO 的按需读写与导出)"),
                "subcommands": [
                    {"name": "list", "args": ["[--group <substr>]", "[--filter <substr>]", "[--limit <n>]"], "description": tr("List and read SDO dictionary from Profile or ELF symbols", "列出并读取 Profile 或 ELF 符号中的 SDO 对象")},
                    {"name": "read", "args": ["[--id <key|symbol|0xADDR:type|0xIDX:0xSUB:type>...]", "[--index <0xHEX> --sub <0xHEX> --type <type>]"], "description": tr("Read one or more SDO objects on demand", "按需读取一个或多个 SDO 对象当前值")},
                    {"name": "write", "args": ["[--set <target=value>...]", "[--apply-file <preset.json>]", "[--index <0xHEX> --sub <0xHEX> --type <type> --value <val>]"], "description": tr("Validate and write SDO objects live with readback", "校验范围枚举并在线写入 SDO 对象且自动回读确认")},
                    {"name": "export", "args": ["--output <preset.json>"], "description": tr("Export current writable SDO objects to JSON preset", "将当前可写 SDO 对象导出为 JSON 参数预设文件")}
                ]
            },
            {
                "name": "pdo",
                "args": ["[--profile <profile.json>]", "[--transport <debugger|ethernet>]"],
                "description": tr("Unified Process Data Object (cyclic multi-rate TxPDO sampling & RxPDO signal control across Debugger HSS/DMR/RTT/RTT-Plus and Ethernet PDO)", "统一过程数据对象 PDO (跨调试器 HSS/DMR/RTT/RTT-Plus 与以太网硬件周期帧的多频 TxPDO 采样与 RxPDO 激励发送)"),
                "subcommands": [
                    {"name": "map", "args": ["[--interface <nic> --slave <pos>]"], "description": tr("Inspect TxPDO and RxPDO mapping layout (Profile bindings or live EtherCAT slave PDO layout)", "查看 TxPDO 与 RxPDO 映射布局 (Profile 双传输绑定或从站实时 PDO 映射)")},
                    {"name": "read", "args": ["[--txpdo <target>...]"], "description": tr("Capture a single-frame synchronous TxPDO snapshot", "单次读取一帧 TxPDO 过程数据快照")},
                    {"name": "run", "args": ["[--txpdo <[mode:]target[@hz]>...]", "[--rxpdo <[mode:]target[@hz]=signal>...]", "[--dmr]", "[--plan <plan.json>]", "[--duration-ms <ms>]", "[--hz <default_hz>]", "[--csv <out.csv>]", "[--hold]", "[--udp <host:port>]", "[--listen-udp <port>]"], "description": tr("Run cyclic TxPDO/RxPDO exchange (pass --dmr to stream directly over an existing `rtlink connect` Debugger session without re-handshaking SWD/JTAG)", "运行周期多频 TxPDO 采样与 RxPDO 信号发送 (传 --dmr 可直接复用现有 `rtlink connect` 会话不断开重握手 SWD/JTAG)")}
                ]
            },
            {"name": "gui", "args": ["[--profile <profile.json>]", "[--virtual]", "[--port <daemon_port>]"], "description": tr("Launch rtstudio Desktop GUI workbench in operate mode", "启动 rtstudio 桌面工作台运行调参界面")},
            {"name": "tui", "args": ["[--profile <profile.json>]", "[--device <chip>]", "[--elf <fw.elf>]", "[--watch <target>...]"], "description": tr("Launch interactive terminal UI for device discovery, unified SDO/PDO monitoring, and online editing", "启动交互式终端界面: 设备发现, SDO/PDO 实时监控趋势与在线改值")}
        ],
        "examples": [
            "rtlink capabilities",
            "rtlink discover",
            "rtlink connect --device Cortex-M4 --elf fw.elf --confirm-core-halt",
            "rtlink connect --transport ethernet --interface \"\\Device\\NPF_{...}\" --slave 1",
            "rtlink ota --list-versions",
            "rtlink ota --protocol fsa_v3 --host 192.168.137.101 --version 0.4.1.8",
            "rtlink ota --protocol fsa_v2 --host 192.168.137.101 --target comm --version 0.3.12.9",
            "rtlink ota --protocol fsa_v2 --host 192.168.137.101 --target driver --version 0.2.15.11",
            "rtlink mem-read --address 0x20000100 --bytes 16 --type f32",
            "rtlink mem-write --address 0x20000100 --type f32 --value 1.25 --verify",
            "rtlink sdo list --profile device.profile.json",
            "rtlink sdo write --set g_pid.kp=2.4",
            "rtlink sdo read --transport ethernet --interface \"\\Device\\NPF_{...}\" --slave 1 --id 0x6041:0x00:u16",
            "rtlink pdo --txpdo iq@2000 --txpdo dmr:vbus@50 --rxpdo g_iq_ref@500=sine(0,2.0,5) --duration-ms 3000 --csv pdo.csv",
            "rtlink pdo --profile device.profile.json --duration-ms 3000 --udp 127.0.0.1:9000",
            "rtlink gui --profile device.profile.json",
            "rtlink tui",
            "rtlink disconnect"
        ]
    });
    schema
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
        return Err(crate::tool::tr(
            "Hex byte string length must be a non-empty even number (e.g. DEADBEEF or 01_02_03_04)",
            "十六进制字节串长度须为非空偶数 (例如 DEADBEEF 或 01_02_03_04)",
        )
        .into());
    }
    if !cleaned.is_ascii() {
        return Err(crate::tool::tr(
            "Hex byte string must contain only ASCII hex digits",
            "十六进制字节串只能包含 ASCII 十六进制字符",
        )
        .into());
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for idx in (0..cleaned.len()).step_by(2) {
        let byte = u8::from_str_radix(&cleaned[idx..idx + 2], 16).map_err(|_| {
            if crate::tool::is_zh() {
                format!("无效的十六进制字节\"{}\"", &cleaned[idx..idx + 2])
            } else {
                format!("Invalid hex byte \"{}\"", &cleaned[idx..idx + 2])
            }
        })?;
        out.push(byte);
    }
    Ok(out)
}

pub(crate) use rt_shared::terminal::options::{
    collect_options, find_option, has_flag, required_option,
};

pub(crate) fn parse_u64(raw: &str, label: &str) -> Result<u64, String> {
    let trimmed = rt_shared::strip_number_separators(raw);
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).map_err(|_| {
            if crate::tool::is_zh() {
                format!("{label} \"{raw}\" 不是有效的十六进制整数")
            } else {
                format!("{label} \"{raw}\" is not a valid hex integer")
            }
        })
    } else {
        trimmed.parse::<u64>().map_err(|_| {
            if crate::tool::is_zh() {
                format!("{label} \"{raw}\" 不是有效的无符号整数")
            } else {
                format!("{label} \"{raw}\" is not a valid unsigned integer")
            }
        })
    }
}

pub(crate) fn parse_u32(raw: &str, label: &str) -> Result<u32, String> {
    let trimmed = rt_shared::strip_number_separators(raw);
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16).map_err(|_| {
            if crate::tool::is_zh() {
                format!("{label}\"{raw}\"不是有效的十六进制整数")
            } else {
                format!("{label} \"{raw}\" is not a valid hex integer")
            }
        })
    } else {
        trimmed.parse::<u32>().map_err(|_| {
            if crate::tool::is_zh() {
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
        if crate::tool::is_zh() {
            format!("{label}\"{raw}\"超出 16 位范围")
        } else {
            format!("{label} \"{raw}\" exceeds 16-bit range")
        }
    })
}

pub(crate) fn parse_u8(raw: &str, label: &str) -> Result<u8, String> {
    let value = parse_u32(raw, label)?;
    u8::try_from(value).map_err(|_| {
        if crate::tool::is_zh() {
            format!("{label}\"{raw}\"超出 8 位范围")
        } else {
            format!("{label} \"{raw}\" exceeds 8-bit range")
        }
    })
}

pub(crate) fn parse_f64(raw: &str, label: &str) -> Result<f64, String> {
    rt_shared::strip_number_separators(raw)
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            if crate::tool::is_zh() {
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
            return Err(crate::tool::tr("--device cannot be empty", "--device 不能为空").into());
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
    if let Ok(Some(active)) =
        crate::tool::session_share::find_jlink_session(explicit_jlink_probe(args)?)
        && !active.identity.device.is_empty()
    {
        return Ok((
            active.identity.device,
            explicit_if.unwrap_or(DebugInterface::Swd),
        ));
    }
    Err(crate::tool::tr(
        "Specify target chip via --device <JLinkChip> (or configure connection.device in --profile <profile.json>)",
        "请通过 --device <J-Link芯片型号> 指定目标芯片 (或在 --profile <profile.json> 中配置 connection.device)",
    )
    .into())
}

pub(crate) fn explicit_jlink_probe(args: &[String]) -> Result<Option<u32>, String> {
    if let Some(raw) = find_option(args, "--probe").or_else(|| find_option(args, "--serial")) {
        let serial = parse_u32(&raw, crate::tool::tr("J-Link serial", "J-Link 序列号"))?;
        if serial == 0 {
            return Err(
                crate::tool::tr("J-Link serial cannot be 0", "J-Link 序列号不能为 0").into(),
            );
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
    if let Ok(Some(active)) = crate::tool::session_share::find_jlink_session(None)
        && let Some(serial) = active.identity.probe
    {
        return Ok(serial);
    }
    let probes = list_probes();
    match probes.as_slice() {
        [sole] => Ok(*sole),
        [] => Err(crate::tool::tr(
            "No connected USB J-Link probe detected; check USB connection or pass --probe <serial>",
            "未检测到已连接的 USB J-Link 调试器, 请检查连接或通过 --probe 指定序列号",
        )
        .into()),
        _ => {
            let joined = probes
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            Err(if crate::tool::is_zh() {
                format!("检测到多个 J-Link 调试器 ({joined}), 请通过 --probe <序列号> 明确指定")
            } else {
                format!(
                    "Multiple J-Link probes detected ({joined}); specify one via --probe <serial>"
                )
            })
        }
    }
}

pub(crate) fn load_esi_catalog(args: &[String]) -> Result<Esi, String> {
    let mut catalog = Esi::default();
    for path in collect_options(args, "--esi") {
        let imported = Esi::read(Path::new(&path))?;
        for device in imported.devices {
            if !catalog.devices.iter().any(|existing| {
                existing.identity == device.identity && existing.name == device.name
            }) {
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
    Err(if crate::tool::is_zh() {
        format!(
            "未找到与从站 {} (vendor=0x{:08X}, product=0x{:08X}, rev=0x{:08X}) 匹配的 ESI 定义, 请通过 --esi <file.xml> 提供",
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
        "jlinkLibrary": crate::tool::jlink::jlink_library(),
        "jlinkVersion": crate::tool::jlink::jlink_version(),
        "jlinkCommunicationModes": ["dmr", "hss", "rtt", "rtt-plus"]
    })
}

fn run_discover(args: &[String]) -> Result<Value, String> {
    let filter = find_option(args, "--transport")
        .unwrap_or_else(|| "all".into())
        .to_ascii_lowercase();
    let proto = find_option(args, "--protocol").map(|s| s.to_ascii_lowercase());
    let mut output = json!({});

    if matches!(filter.as_str(), "all" | "debugger") {
        let capability = crate::tool::jlink::capability();
        let active_sessions: Vec<_> = crate::tool::session_share::list_active_sessions()
            .into_iter()
            .filter(|s| s.identity.transport == "debugger")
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
        let devices = crate::tool::jlink::list_debugger_probes();
        output["debugger"] = json!({
            "available": capability.available || !devices.is_empty(),
            "reason": if capability.available || !devices.is_empty() { "" } else { capability.reason },
            "executable": jlink_executable().map(|path| path.display().to_string()),
            "probes": probes,
            "devices": devices,
            "activeSessions": active_sessions.iter().map(|s| json!({
                "probe": s.identity.probe,
                "device": s.identity.device,
                "owner": s.owner,
                "pid": s.pid,
                "sharedRead": s.allow_shared_reads
            })).collect::<Vec<_>>()
        });
    }

    if matches!(filter.as_str(), "all" | "ethernet") {
        let capability = crate::tool::ethercat::capability();
        let active_sessions: Vec<_> = crate::tool::session_share::list_active_sessions()
            .into_iter()
            .filter(|s| s.identity.transport == "ethernet")
            .collect();
        let adapters_list = if capability.available {
            ethercat::adapters().unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut ethernet_info = json!({
            "available": true,
            "ethercatAvailable": capability.available,
            "reason": if capability.available { "" } else { capability.reason },
            "protocols": ["ethercat", "fsa_v3", "fsa_v2"],
            "adapters": adapters_list.iter().map(|adapter| json!({
                "name": adapter.name,
                "friendlyName": adapter.friendly_name,
                "description": adapter.description,
                "displayName": adapter.display_name(),
                "linkUp": adapter.link_up
            })).collect::<Vec<_>>(),
            "activeSessions": active_sessions.iter().map(|s| json!({
                "interface": crate::tool::session_share::extract_ethercat_interface(s),
                "slave": crate::tool::session_share::extract_ethercat_slave(s),
                "owner": s.owner,
                "pid": s.pid,
                "sharedRead": s.allow_shared_reads
            })).collect::<Vec<_>>()
        });
        if let Some(interface) = find_option(args, "--interface") {
            let scanned = ethercat_cli::scan_bus(&interface, args)?;
            ethernet_info["scan"] = scanned;
        }
        let fsa_host = find_option(args, "--host");
        if matches!(proto.as_deref(), Some("fsa_v3" | "fsa_v2" | "fsa"))
            || fsa_host.is_some()
            || has_flag(args, "--broadcast")
        {
            let proto_filter = match proto.as_deref() {
                Some("fsa_v3" | "v3") => Some(crate::transport::ethernet::EthernetProtocol::FsaV3),
                Some("fsa_v2" | "v2") => Some(crate::transport::ethernet::EthernetProtocol::FsaV2),
                _ => None,
            };
            let devices = crate::transport::ethernet::discover_fsa_devices(
                fsa_host.as_deref(),
                proto_filter,
                Duration::from_millis(600),
            );
            ethernet_info["fsaDevices"] = json!(devices);
        }
        output["ethernet"] = ethernet_info;
    }

    if matches!(filter.as_str(), "all" | "can") {
        let capability = crate::tool::canfd::capability();
        let adapters = crate::tool::canfd::list_adapters();
        let mut can_info = json!({
            "available": capability.available,
            "reason": capability.reason,
            "protocols": ["canfd", "canopen"],
            "adapters": adapters
        });
        if matches!(proto.as_deref(), Some("canopen"))
            && let Some(adapter_id) = find_option(args, "--adapter")
        {
            let bitrate = match find_option(args, "--bitrate") {
                Some(raw) => parse_u32(&raw, "--bitrate")?,
                None => 1_000_000,
            };
            let preferred_node = match find_option(args, "--node") {
                Some(raw) => Some(parse_u8(&raw, "--node")?.clamp(1, 127)),
                None => None,
            };
            let bus = crate::canfd::ZlgCanFdChannel::open_classic(
                &adapter_id,
                bitrate,
                !has_flag(args, "--no-termination"),
            )?;
            let nodes = crate::transport::canfd::canopen::scan_canopen_nodes(bus, preferred_node);
            can_info["canopenNodes"] = json!(nodes);
        }
        output["can"] = can_info;
    }

    if matches!(filter.as_str(), "all" | "serial" | "rs485" | "uart") {
        let capability = crate::tool::serial::capability();
        let ports = crate::tool::serial::list_ports();
        output["serial"] = json!({
            "available": capability.available,
            "reason": capability.reason,
            "ports": ports
        });
    }

    if output.as_object().is_some_and(|map| map.is_empty()) {
        return Err(if crate::tool::is_zh() {
            format!("未知 --transport \"{filter}\". 可选: all, debugger, ethernet, can, serial")
        } else {
            format!(
                "Unknown --transport \"{filter}\". Expected: all, debugger, ethernet, can, serial"
            )
        });
    }
    Ok(output)
}

fn run_ota(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    use crate::transport::ethernet::{
        EthernetProtocol,
        ota::{
            FsaV2OtaTarget, execute_fsa_v2_ota, execute_fsa_v3_ota, fetch_cloud_version_catalog,
        },
    };
    let proto_opt = find_option(args, "--protocol").map(|s| s.to_ascii_lowercase());
    if has_flag(args, "--list-versions") {
        let catalog = fetch_cloud_version_catalog()?;
        return match proto_opt.as_deref() {
            Some("fsa_v3" | "v3") => Ok(json!({
                "baseUrl": catalog.base_url,
                "protocol": "fsa_v3",
                "v3Versions": catalog.v3_versions
            })),
            Some("fsa_v2" | "v2") => Ok(json!({
                "baseUrl": catalog.base_url,
                "protocol": "fsa_v2",
                "v2CommVersions": catalog.v2_comm_versions,
                "v2DriverVersions": catalog.v2_driver_versions
            })),
            _ => Ok(json!({
                "baseUrl": catalog.base_url,
                "v3Versions": catalog.v3_versions,
                "v2CommVersions": catalog.v2_comm_versions,
                "v2DriverVersions": catalog.v2_driver_versions
            })),
        };
    }

    let host = required_option(args, "--host")?;
    let timeout_s = match find_option(args, "--timeout-s") {
        Some(raw) => u64::from(parse_u32(&raw, "--timeout-s")?).max(5),
        None => 180,
    };
    let proto = match proto_opt.as_deref() {
        Some(raw) => EthernetProtocol::try_parse(raw).ok_or_else(|| {
            if crate::tool::is_zh() {
                format!("未知以太网 OTA 协议 \"{raw}\". 可选: fsa_v3, fsa_v2")
            } else {
                format!("Unknown Ethernet OTA protocol \"{raw}\". Expected: fsa_v3, fsa_v2")
            }
        })?,
        None => EthernetProtocol::FsaV3,
    };
    let mut report_cb = |phase: &str, done: usize, total: usize, detail: &str| {
        if let Some(report) = progress {
            if total > 0 {
                let pct = done.saturating_mul(100) / total;
                report(&format!("[OTA:{phase}] {pct}% {detail}"));
            } else {
                report(&format!("[OTA:{phase}] {detail}"));
            }
        }
    };

    match proto {
        EthernetProtocol::FsaV3 => {
            let version = find_option(args, "--version");
            let file = find_option(args, "--file");
            let dev = execute_fsa_v3_ota(
                &host,
                version.as_deref(),
                file.as_deref().map(Path::new),
                Duration::from_secs(timeout_s),
                &mut report_cb,
            )?;
            Ok(json!({
                "status": "upgraded",
                "protocol": "fsa_v3",
                "host": dev.ip,
                "firmwareVersion": dev.firmware_version,
                "device": dev
            }))
        }
        EthernetProtocol::FsaV2 => {
            let target_raw = required_option(args, "--target")?;
            let target = FsaV2OtaTarget::parse(&target_raw)?;
            let version = required_option(args, "--version")?;
            let dev = execute_fsa_v2_ota(
                &host,
                target,
                &version,
                Duration::from_secs(timeout_s),
                &mut report_cb,
            )?;
            Ok(json!({
                "status": "upgraded",
                "protocol": "fsa_v2",
                "otaTarget": target.as_str(),
                "chip": target.chip_label(),
                "host": dev.ip,
                "firmwareVersion": dev.firmware_version,
                "driverVersion": dev.driver_version,
                "device": dev
            }))
        }
        EthernetProtocol::Ethercat => Err(crate::tool::tr(
            "For EtherCAT slave firmware upgrade, use `rtlink foe-ota --interface <nic> --slave <pos> --file <ota.bin>`",
            "EtherCAT 从站固件升级请使用 `rtlink foe-ota --interface <nic> --slave <pos> --file <ota.bin>`",
        )
        .into()),
    }
}

pub fn run_daemon(args: &[String]) -> Result<(), String> {
    jlink_cli::run_daemon(args)
}

pub fn run_ethercat_daemon(args: &[String]) -> Result<(), String> {
    ethercat_cli::run_ethercat_daemon(args)
}

fn is_ethercat_connect(args: &[String]) -> bool {
    if let Some(tr) = find_option(args, "--transport") {
        return tr.trim().eq_ignore_ascii_case("ethernet");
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
        && prof.default_transport() == Some(crate::tool::TransportKind::Ethernet)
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
        "ota" => run_ota(&args[1..], progress),
        "sdo" => model_cli::run_sdo(&args[1..], progress),
        "pdo" => model_cli::run_pdo(&args[1..], progress),
        "gui" => crate::tool::terminal::launch_studio(
            rt_shared::gui::find_rtstudio_executable(),
            "operate",
            &args[1..],
        ),
        "tui" => crate::tool::tui::run(&args[1..]),
        "flash-inspect" | "flash-write" | "flash-erase" | "flash-backup" | "flash-verify" => {
            let sub = command.strip_prefix("flash-").unwrap_or(command).to_owned();
            let mut forwarded = Vec::with_capacity(args.len());
            forwarded.push(sub);
            forwarded.extend_from_slice(&args[1..]);
            jlink_cli::flash::run(&forwarded, progress)
        }
        _ => Err(if crate::tool::is_zh() {
            format!("无法识别命令\"{command}\". 运行 `rtlink schema` 查看完整命令与参数说明")
        } else {
            format!("Unknown command \"{command}\". Run `rtlink schema` for command reference")
        }),
    }
}
