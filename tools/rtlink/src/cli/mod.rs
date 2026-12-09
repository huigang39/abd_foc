mod device;
mod ethercat_cmd;
mod flash_cmd;
mod jlink_cmd;

use crate::{
    TransportKind, capabilities,
    ethercat::{
        self, DeviceDescription, DeviceIdentity, Esi,
        device::EthercatDevice,
        session::{Command as EthercatCommand, Controller as EthercatController},
    },
    flash::jlink_executable,
    jlink::{JlinkDevice, Target, list_probes},
};
use crate::{CommissioningAction, ControlMode, DevicePort, RuntimeSettings};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

pub fn schema() -> Value {
    json!({
        "tool": "rtlink",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "Unified FOC communication, online parameter configuration, motion control, high-speed sampling, and firmware flashing CLI over J-Link, EtherCAT, and CAN-FD",
        "globalFlags": [
            {"flag": "--transport <jlink|ethercat|canfd>", "description": "Communication transport (default: jlink)"},
            {"flag": "--json", "description": "Print pretty-formatted raw JSON on stdout instead of human-readable tables"},
            {"flag": "--compact", "description": "Print single-line JSON on stdout"},
            {"flag": "--no-color", "description": "Disable ANSI terminal colors in formatted output"},
            {"flag": "--output-file <path>", "description": "Write result to UTF-8 file (JSON when path ends in .json)"},
            {"flag": "--quiet", "description": "Suppress progress logs on stderr"}
        ],
        "connectionFlags": {
            "jlink": [
                {"flag": "--probe <serial>", "aliases": ["--serial"], "description": "J-Link USB serial number (auto-selects when only one probe is attached)"},
                {"flag": "--speed-khz <khz>", "description": "SWD/JTAG clock in kHz (default: 20000 for runtime, 4000 for flash)"},
                {"flag": "--mcu <id>", "description": "Target MCU or platform id, e.g. stm32h745, hpm5e3y, STM32H745IIK6 (default: stm32h745)"}
            ],
            "ethercat": [
                {"flag": "--interface <nic>", "description": "Npcap Ethernet adapter name from `rtlink discover --transport ethercat`"},
                {"flag": "--slave <position>", "description": "1-based EtherCAT slave position on the bus (default: 1)"},
                {"flag": "--cycle-us <us>", "description": "Cyclic process data period in microseconds (default: 1000)"},
                {"flag": "--dc / --no-dc", "description": "Enable or disable Distributed Clocks Sync0 (default: enabled if ESI supports DC)"},
                {"flag": "--esi <xml>", "description": "Additional ESI XML file(s) for slave PDO/object definitions"}
            ],
            "canfd": [
                {"flag": "--channel <index>", "description": "CAN-FD adapter channel index (default: 0)"},
                {"flag": "--arb-bps <bps>", "description": "Arbitration bit rate (default: 1000000)"},
                {"flag": "--data-bps <bps>", "description": "Data phase bit rate (default: 5000000)"}
            ]
        },
        "commands": [
            {
                "name": "schema",
                "aliases": ["help", "--help", "-h"],
                "description": "Return machine-readable CLI schema, flags, and examples"
            },
            {
                "name": "capabilities",
                "description": "Report J-Link, EtherCAT, and CAN-FD driver availability and supported MCU debug targets"
            },
            {
                "name": "discover",
                "aliases": ["probes", "adapters"],
                "args": ["[--transport <all|jlink|ethercat|canfd>]", "[--interface <nic>]"],
                "description": "Discover connected J-Link probes, EtherCAT NICs (and bus slaves if --interface is given), and CAN-FD adapters"
            },
            {
                "name": "status",
                "aliases": ["info"],
                "args": ["[connection flags]"],
                "description": "Read firmware build_id, CiA-402/device statusword, fault bitmask, capabilities, live telemetry sample, and driver diagnostics without enabling power"
            },
            {
                "name": "params",
                "subcommands": [
                    {"name": "list", "args": ["[--group <substr>]", "[--filter <substr>]", "[--dirty-only]"], "description": "Read full online parameter catalog, RAM/Flash values, limits, and Flash usage"},
                    {"name": "get", "args": ["--id <0xHEX|name>...", "[--instance <n>]"], "description": "Read specific parameters by hex ID or name substring"},
                    {"name": "set", "args": ["[--set <0xHEX=value>...]", "[--apply-file <preset.json>]", "[--save]"], "description": "Batch-write parameters to RAM (validating types and bounds) and optionally persist to Flash"},
                    {"name": "save", "description": "Persist current RAM parameters to MCU Flash"},
                    {"name": "restore-saved", "description": "Reload saved Flash parameters into RAM"},
                    {"name": "restore-defaults", "args": ["[--save]"], "description": "Reset parameters to compiled firmware defaults"},
                    {"name": "export", "args": ["--output <preset.json>", "[--changed-only]"], "description": "Export parameters to reusable JSON preset"},
                    {"name": "backups", "args": ["[--read-region <0..2> --read-slot <n>]"], "description": "Inspect Flash parameter backup slots or read a specific backup record"}
                ]
            },
            {
                "name": "control",
                "subcommands": [
                    {"name": "disable", "aliases": ["stop"], "description": "Immediately disable inverter power stage and confirm output off"},
                    {"name": "reset-fault", "description": "Send fault reset pulse and report updated fault/statusword state"},
                    {"name": "reset-target", "description": "Safely disable power output and hardware-reset MCU"},
                    {"name": "run", "args": ["--mode <cst|csv|pd|pp|pv|pt|csp|if|vf|asc>", "--target <val>", "--duration-ms <ms>", "[--vel-ff <rpm>]", "[--effort-ff <val>]", "[--sample-hz <hz>]", "[--csv <file.csv>]", "[--guard-speed-rad-s <lim>]", "[--guard-torque-nm <lim>]", "[--guard-iq-a <lim>]"], "description": "Execute bounded closed-loop/open-loop/ASC command with safety guards, telemetry capture, and guaranteed disable on exit"},
                    {"name": "step", "args": ["--mode <cst|csv|...>", "--from <val>", "--to <val>", "--pre-ms <ms>", "--step-ms <ms>", "[--post-ms <ms>]", "[--fast-torque]", "[--elf <fw.axf>]", "[--watch <sym>...]", "[--csv <file.csv>]"], "description": "Run automated step response test (supports 2 kHz HostFastTorque + 2 kHz HSS on J-Link CST) and auto-disable"},
                    {"name": "sine", "args": ["--mode <cst|csv|...>", "--bias <val>", "--amplitude <val>", "--freq-hz <hz>", "--duration-ms <ms>", "[--ramp-ms <ms>]", "[--fast-torque]", "[--elf <fw.axf>]", "[--watch <sym>...]", "[--csv <file.csv>]"], "description": "Run biased sine excitation / sweep point with smooth preload ramp and auto-disable"}
                ]
            },
            {
                "name": "commission",
                "subcommands": [
                    {"name": "list", "description": "List commissioning/calibration procedures supported by the running firmware"},
                    {"name": "run", "args": ["--action <torque_zero|output_zero|friction|torque_ripple|electrical_zero|encoder_motor|encoder_output|gongwang|original_encoder>", "[--timeout-s <sec>]", "[--save]"], "description": "Execute calibration/zeroing procedure to completion and report status"},
                    {"name": "backup", "args": ["--output <backup.json>"], "description": "Read motor/encoder calibration backup record from MCU"},
                    {"name": "restore", "args": ["--input <backup.json>"], "description": "Restore motor/encoder calibration backup record to MCU"}
                ]
            },
            {
                "name": "sample",
                "args": ["--duration-ms <ms>", "[--hz <hz>]", "[--hss]", "[--elf <fw.axf>]", "[--watch <symbol>...]", "[--csv <samples.csv>]"],
                "description": "Passively capture telemetry and optional DWARF RAM variables via mailbox or J-Link HSS, compute channel statistics, and export CSV"
            },
            {
                "name": "flash",
                "subcommands": [
                    {"name": "inspect", "args": ["--file <fw.hex|fw.bin|manifest.json>", "[--address <0xHEX>]"], "description": "Inspect firmware segments, address spans, build_id, and SHA-256"},
                    {"name": "write", "args": ["[--file <fw.hex|fw.bin> | --build-report <manifest.json>]", "[--probe <serial>]", "[--device <chip> | --mcu <id>]", "[--speed-khz <khz>]", "[--address <0xHEX>]", "[--cm7-only]", "[--protect <0xSTART:0xEND>...]", "[--backup <backup.bin>]"], "description": "Program and verify MCU Flash via J-Link with protected-region enforcement and optional pre-flash backup"},
                    {"name": "backup", "args": ["--output <backup.bin>", "[--address <0x08000000>]", "[--bytes <0x200000>]", "[--probe <serial>]", "[--mcu <id>]", "[--speed-khz <khz>]"], "description": "Read raw MCU Flash range to binary backup file via J-Link"},
                    {"name": "verify", "args": ["--file <fw.hex|fw.bin>", "[--address <0xHEX>]", "[--probe <serial>]", "[--mcu <id>]", "[--speed-khz <khz>]"], "description": "Non-destructively verify target MCU Flash contents byte-for-byte against HEX/BIN image"}
                ]
            },
            {
                "name": "jlink",
                "subcommands": [
                    {"name": "probes", "description": "List connected USB J-Link probes and executable path"},
                    {"name": "symbols", "args": ["--elf <fw.axf|.elf>", "[--filter <substr>]", "[--limit <n>]"], "description": "Extract static RAM/Flash symbols and DWARF types from compiled ELF/AXF"},
                    {"name": "read-mem", "args": ["--address <0xHEX>", "--bytes <len>", "[--output <file.bin>]", "[--words]"], "description": "Read arbitrary target memory over J-Link without halting MCU"}
                ]
            },
            {
                "name": "ethercat",
                "subcommands": [
                    {"name": "adapters", "description": "List Npcap network adapters"},
                    {"name": "scan", "args": ["--interface <nic>", "[--esi <xml>...]"], "description": "Scan EtherCAT bus slaves, mailbox protocols, ESI match, and 0x100A software version"},
                    {"name": "sdo-read", "args": ["--interface <nic>", "--slave <pos>", "--index <0xHEX>", "--sub <0xHEX>", "[--type <u8|u16|u32|i8|i16|i32|f32|string|hex>]"], "description": "Read CoE SDO object"},
                    {"name": "sdo-write", "args": ["--interface <nic>", "--slave <pos>", "--index <0xHEX>", "--sub <0xHEX>", "--type <u8|u16|u32|i8|i16|i32|f32|string|hex>", "--value <val>"], "description": "Write CoE SDO object"},
                    {"name": "alias", "args": ["--interface <nic>", "--slave <pos>", "[--set <u16>]"], "description": "Read or program ESC EEPROM station alias"},
                    {"name": "pdo", "args": ["--interface <nic>", "--slave <pos>", "[--esi <xml>...]"], "description": "Inspect slave RxPDO and TxPDO mapping layout"},
                    {"name": "foe-ota", "args": ["--interface <nic>", "--slave <pos>", "--file <ota.bin>", "[--remote-name <name>]", "[--password <u32>]", "[--no-bootstrap]", "[--timeout-ms <ms>]"], "description": "Upgrade slave firmware over EtherCAT FoE with preflight and version check"}
                ]
            },
            {
                "name": "canfd",
                "subcommands": [
                    {"name": "status", "description": "Query CAN-FD transport driver readiness and planned CLI options"}
                ]
            }
        ],
        "examples": [
            "rtlink capabilities",
            "rtlink discover",
            "rtlink status --probe 175070275",
            "rtlink params list --group 力矩环",
            "rtlink params set --set 0x6001=2.4 --set 0x6003=65 --save",
            "rtlink sample --duration-ms 2000 --hz 2000 --hss --csv samples.csv",
            "rtlink control sine --mode cst --bias 10 --amplitude 5 --freq-hz 10 --duration-ms 3000 --fast-torque --elf target/fw/cm7.axf --csv sweep_10hz.csv",
            "rtlink flash write --build-report target/fw/manifest.json --cm7-only --backup target/flash_before.bin",
            "rtlink ethercat scan --interface \"\\Device\\NPF_{...}\"",
            "rtlink status --transport ethercat --interface \"\\Device\\NPF_{...}\" --slave 1"
        ]
    })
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
    find_option(args, name).ok_or_else(|| format!("缺少参数 {name}，请补充后重试。"))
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
        u32::from_str_radix(hex, 16).map_err(|_| format!("{label}“{raw}”不是有效的十六进制整数。"))
    } else {
        trimmed
            .parse::<u32>()
            .map_err(|_| format!("{label}“{raw}”不是有效的无符号整数。"))
    }
}

pub(crate) fn parse_u16(raw: &str, label: &str) -> Result<u16, String> {
    let value = parse_u32(raw, label)?;
    u16::try_from(value).map_err(|_| format!("{label}“{raw}”超出 16 位范围。"))
}

pub(crate) fn parse_u8(raw: &str, label: &str) -> Result<u8, String> {
    let value = parse_u32(raw, label)?;
    u8::try_from(value).map_err(|_| format!("{label}“{raw}”超出 8 位范围。"))
}

pub(crate) fn parse_f64(raw: &str, label: &str) -> Result<f64, String> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("{label}“{raw}”不是有效的有限浮点数。"))
}

pub(crate) fn parse_control_mode(raw: &str) -> Result<ControlMode, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "cst" | "current" | "torque" => Ok(ControlMode::Current),
        "csv" | "speed" | "velocity" => Ok(ControlMode::Speed),
        "pd" => Ok(ControlMode::Pd),
        "pp" => Ok(ControlMode::Pp),
        "pv" => Ok(ControlMode::Pv),
        "pt" => Ok(ControlMode::Pt),
        "hm" | "homing" => Ok(ControlMode::Hm),
        "csp" | "position" => Ok(ControlMode::Csp),
        "if" => Ok(ControlMode::If),
        "vf" => Ok(ControlMode::Vf),
        "asc" | "brake" => Ok(ControlMode::Asc),
        _ => Err(format!(
            "未知控制模式“{raw}”。可选：cst、csv、pd、pp、pv、pt、hm、csp、if、vf、asc。"
        )),
    }
}

pub(crate) fn parse_commissioning_action(raw: &str) -> Result<CommissioningAction, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "electrical_zero" | "electrical-zero" => Ok(CommissioningAction::ElectricalZero),
        "output_zero" | "output-zero" => Ok(CommissioningAction::OutputZero),
        "torque_zero" | "torque-zero" | "load_torque_zero" => {
            Ok(CommissioningAction::LoadTorqueZero)
        }
        "friction" => Ok(CommissioningAction::Friction),
        "torque_ripple" | "torque-ripple" | "harmonic" => Ok(CommissioningAction::TorqueRipple),
        "gongwang" => Ok(CommissioningAction::Gongwang),
        "encoder_motor" | "encoder-motor" => Ok(CommissioningAction::EncoderMotor),
        "encoder_output" | "encoder-output" => Ok(CommissioningAction::EncoderOutput),
        "jingang" => Ok(CommissioningAction::Jingang),
        "original_encoder" | "original-encoder" => Ok(CommissioningAction::OriginalEncoder),
        _ => Err(format!(
            "未知校准/标零动作“{raw}”。可选：electrical_zero、output_zero、torque_zero、friction、torque_ripple、encoder_motor、encoder_output、gongwang、original_encoder。"
        )),
    }
}

pub(crate) fn resolve_jlink_target(args: &[String]) -> Result<Target, String> {
    let Some(mcu) = find_option(args, "--mcu") else {
        return Ok(Target::default());
    };
    let normalized = mcu.trim();
    for candidate in Target::all() {
        if let Some(definition) = candidate.definition()
            && (definition.id.eq_ignore_ascii_case(normalized)
                || definition.debug.device.eq_ignore_ascii_case(normalized))
        {
            return Ok(candidate);
        }
    }
    let matched = Target::for_mcu(normalized);
    if matched.definition().is_some() {
        return Ok(matched);
    }
    Err(format!(
        "无法识别 MCU 平台“{normalized}”。可用平台：{}。",
        crate::platforms::registry()
            .platforms
            .iter()
            .map(|platform| format!("{} ({})", platform.id, platform.debug.device))
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

pub(crate) fn explicit_jlink_probe(args: &[String]) -> Result<Option<u32>, String> {
    if let Some(raw) = find_option(args, "--probe").or_else(|| find_option(args, "--serial")) {
        let serial = parse_u32(&raw, "J-Link 序列号")?;
        if serial == 0 {
            return Err("J-Link 序列号不能为 0。".into());
        }
        return Ok(Some(serial));
    }
    Ok(None)
}

pub(crate) fn resolve_jlink_probe(args: &[String]) -> Result<u32, String> {
    if let Some(serial) = explicit_jlink_probe(args)? {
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
        [] => Err("未检测到已连接的 USB J-Link 探针，请检查连接或通过 --probe 指定序列号。".into()),
        _ => Err(format!(
            "检测到多个 J-Link 探针（{:?}），请通过 --probe <序列号> 明确指定。",
            probes
        )),
    }
}

pub(crate) fn load_esi_catalog(args: &[String]) -> Result<Esi, String> {
    let mut catalog = Esi::parse(ethercat::esi::FSANEO_XML)?;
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

pub(crate) fn describe_slave(catalog: &Esi, slave: &ethercat::Slave) -> Result<DeviceDescription, String> {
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
    Err(format!(
        "未找到与从站 {}（vendor=0x{:08X}, product=0x{:08X}, rev=0x{:08X}）匹配的 ESI 定义，请通过 --esi <file.xml> 提供。",
        slave.position, slave.vendor, slave.product, slave.revision
    ))
}

pub(crate) struct ConnectedSession {
    pub source_label: String,
    pub port: Box<dyn DevicePort>,
    pub ethercat_controller: Option<Arc<EthercatController>>,
}

impl ConnectedSession {
    pub fn close(&mut self) {
        self.port.disconnect();
        if let Some(controller) = self.ethercat_controller.take() {
            let _ = controller.send(EthercatCommand::Stop);
            let deadline = Instant::now() + Duration::from_millis(500);
            while controller.snapshot().busy && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
            let _ = controller.send(EthercatCommand::Disconnect);
        }
    }
}

impl Drop for ConnectedSession {
    fn drop(&mut self) {
        self.close();
    }
}

fn wait_ethercat_idle(
    controller: &EthercatController,
    timeout: Duration,
) -> Result<ethercat::session::Snapshot, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let snapshot = controller.snapshot();
        if !snapshot.busy {
            return if snapshot.error {
                Err(snapshot.message)
            } else {
                Ok(snapshot)
            };
        }
        if Instant::now() >= deadline {
            return Err("等待 EtherCAT 主站操作完成超时。".into());
        }
        thread::sleep(Duration::from_millis(5));
    }
}

pub(crate) fn parse_transport(args: &[String]) -> Result<TransportKind, String> {
    match find_option(args, "--transport")
        .unwrap_or_else(|| "jlink".into())
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "jlink" | "j-link" | "swd" => Ok(TransportKind::Jlink),
        "ethercat" | "coe" => Ok(TransportKind::Ethercat),
        "canfd" | "can-fd" | "can" => Ok(TransportKind::CanFd),
        other => Err(format!(
            "未知通信方式“{other}”。可选：jlink、ethercat、canfd。"
        )),
    }
}

pub(crate) fn open_read_session(args: &[String]) -> Result<ConnectedSession, String> {
    let transport = parse_transport(args)?;
    match transport {
        TransportKind::Jlink => {
            let explicit_probe = explicit_jlink_probe(args)?;
            if let Some(active) = crate::session_share::find_jlink_session(explicit_probe)? {
                let source_label = format!("{} [共享只读]", active.identity.source_label);
                let shared = crate::session_share::SharedReadPort::connect(active)?;
                return Ok(ConnectedSession {
                    source_label,
                    port: Box::new(shared),
                    ethercat_controller: None,
                });
            }
        }
        TransportKind::Ethercat => {
            let interface = required_option(args, "--interface")?;
            let slave_position = match find_option(args, "--slave") {
                Some(raw) => parse_u16(&raw, "--slave")?,
                None => 1,
            };
            if let Some(active) =
                crate::session_share::find_ethercat_session(&interface, slave_position)
            {
                let source_label = format!("{} [共享只读]", active.identity.source_label);
                let shared = crate::session_share::SharedReadPort::connect(active)?;
                return Ok(ConnectedSession {
                    source_label,
                    port: Box::new(shared),
                    ethercat_controller: None,
                });
            }
        }
        TransportKind::CanFd => {}
    }
    open_hardware_session(args, ControlMode::Current, "rtlink CLI (只读)")
}

pub(crate) fn open_write_session(
    args: &[String],
    initial_mode: ControlMode,
    owner: &str,
) -> Result<ConnectedSession, String> {
    let transport = parse_transport(args)?;
    match transport {
        TransportKind::Jlink => {
            let explicit_probe = explicit_jlink_probe(args)?;
            if let Some(active) = crate::session_share::find_jlink_session(explicit_probe)? {
                return open_shared_write(active, owner);
            }
        }
        TransportKind::Ethercat => {
            let interface = required_option(args, "--interface")?;
            let slave_position = match find_option(args, "--slave") {
                Some(raw) => parse_u16(&raw, "--slave")?,
                None => 1,
            };
            if let Some(active) =
                crate::session_share::find_ethercat_session(&interface, slave_position)
            {
                return open_shared_write(active, owner);
            }
        }
        TransportKind::CanFd => {}
    }
    open_hardware_session(args, initial_mode, owner)
}

fn open_shared_write(
    active: crate::session_share::ActiveSessionInfo,
    owner: &str,
) -> Result<ConnectedSession, String> {
    eprintln!(
        "\x1b[33m[警告] 多调用者写入: 设备 ({}) 已被 {} (PID {}) 连接, 本次写入将通过共享会话转发, 对方界面也会收到警告, 请确认双方不会同时控制设备\x1b[0m",
        active.identity.source_label, active.owner, active.pid
    );
    let source_label = format!("{} [共享写入]", active.identity.source_label);
    let shared = crate::session_share::SharedReadPort::connect(active)?.with_writer(owner);
    Ok(ConnectedSession {
        source_label,
        port: Box::new(shared),
        ethercat_controller: None,
    })
}

fn open_hardware_session(
    args: &[String],
    initial_mode: ControlMode,
    owner: &str,
) -> Result<ConnectedSession, String> {
    let transport = parse_transport(args)?;
    match transport {
        TransportKind::CanFd => {
            let capability = crate::canfd::capability();
            let channel = find_option(args, "--channel").unwrap_or_else(|| "0".into());
            Err(format!(
                "CAN-FD（通道 {channel}）当前不可用：{}",
                capability.reason
            ))
        }
        TransportKind::Jlink => {
            let target = resolve_jlink_target(args)?;
            let probe = resolve_jlink_probe(args)?;
            let speed_khz = match find_option(args, "--speed-khz") {
                Some(raw) => parse_u32(&raw, "--speed-khz")?,
                None => 20_000,
            };
            let identity = crate::session_share::SessionIdentity::jlink(
                Some(probe),
                speed_khz,
                target.device(),
            );
            crate::session_share::ensure_exclusive_access(&identity)?;
            let mut device = JlinkDevice::with_target(target);
            device.set_connection(Some(probe), speed_khz);
            let mut hosted = crate::session_share::HostedDevicePort::new(
                Box::new(device),
                None,
                owner,
            );
            hosted.connect(&RuntimeSettings { mode: initial_mode })?;
            Ok(ConnectedSession {
                source_label: format!("jlink:{probe}@{}kHz({})", speed_khz, target.device()),
                port: Box::new(hosted),
                ethercat_controller: None,
            })
        }
        TransportKind::Ethercat => {
            let interface = required_option(args, "--interface")?;
            let slave_position = match find_option(args, "--slave") {
                Some(raw) => parse_u16(&raw, "--slave")?,
                None => 1,
            };
            let cycle_us = match find_option(args, "--cycle-us") {
                Some(raw) => parse_u32(&raw, "--cycle-us")?,
                None => 1000,
            };
            let identity = crate::session_share::SessionIdentity::ethercat(
                &interface,
                slave_position,
                cycle_us,
            );
            crate::session_share::ensure_exclusive_access(&identity)?;
            let catalog = load_esi_catalog(args)?;
            let controller = Arc::new(EthercatController::new());
            controller.send(EthercatCommand::Scan(interface.clone()))?;
            let scanned = wait_ethercat_idle(&controller, Duration::from_secs(6))?;
            let slave = scanned
                .slaves
                .iter()
                .find(|candidate| candidate.position == slave_position)
                .ok_or_else(|| {
                    format!(
                        "总线上未找到位置为 {slave_position} 的从站（共扫描到 {} 个从站）。",
                        scanned.slaves.len()
                    )
                })?
                .clone();
            let description = describe_slave(&catalog, &slave)?;
            let dc = if has_flag(args, "--no-dc") {
                false
            } else if has_flag(args, "--dc") {
                true
            } else {
                description.dc
            };
            controller.send(EthercatCommand::Start {
                slave: slave_position,
                description,
                cycle_us,
                dc,
            })?;
            wait_ethercat_idle(&controller, Duration::from_secs(8))?;
            let device = EthercatDevice::new(controller.clone());
            let mut hosted = crate::session_share::HostedDevicePort::new(
                Box::new(device),
                None,
                owner,
            );
            if let Err(error) = hosted.connect(&RuntimeSettings { mode: initial_mode }) {
                let _ = controller.send(EthercatCommand::Stop);
                let _ = controller.send(EthercatCommand::Disconnect);
                return Err(error);
            }
            Ok(ConnectedSession {
                source_label: format!("ethercat:{interface}#slave{slave_position}@{cycle_us}us"),
                port: Box::new(hosted),
                ethercat_controller: Some(controller),
            })
        }
    }
}

fn run_capabilities() -> Value {
    let adapters = capabilities();
    let targets: Vec<Value> = crate::platforms::registry()
        .platforms
        .iter()
        .map(|platform| {
            json!({
                "id": platform.id,
                "name": platform.name,
                "backend": platform.backend,
                "device": platform.debug.device,
                "interface": platform.debug.interface.name(),
                "mailboxAddress": format!("0x{:08X}", platform.debug.mailbox),
                "parametersAddress": format!("0x{:08X}", platform.debug.parameters),
                "imageAddress": format!("0x{:08X}", platform.debug.image_address)
            })
        })
        .collect();
    json!({
        "transports": adapters.iter().map(|item| json!({
            "kind": match item.kind {
                TransportKind::Jlink => "jlink",
                TransportKind::Ethercat => "ethercat",
                TransportKind::CanFd => "canfd",
            },
            "name": item.name,
            "available": item.available,
            "reason": if item.available { "" } else { item.reason }
        })).collect::<Vec<_>>(),
        "jlinkExecutable": jlink_executable().map(|path| path.display().to_string()),
        "debugTargets": targets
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
                "owner": s.owner,
                "pid": s.pid,
                "sharedRead": s.allow_shared_reads
            })).collect::<Vec<_>>()
        });
    }

    if matches!(filter.as_str(), "all" | "ethercat") {
        let capability = crate::ethercat::capability();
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
            })).collect::<Vec<_>>()
        });
        if let Some(interface) = find_option(args, "--interface") {
            let scanned = ethercat_cmd::scan_bus(&interface, args)?;
            ethercat_info["scan"] = scanned;
        }
        output["ethercat"] = ethercat_info;
    }

    if matches!(filter.as_str(), "all" | "canfd" | "can-fd") {
        let capability = crate::canfd::capability();
        output["canfd"] = json!({
            "available": capability.available,
            "reason": capability.reason,
            "adapters": []
        });
    }

    if output.as_object().is_some_and(|map| map.is_empty()) {
        return Err(format!(
            "未知 --transport“{filter}”。可选：all、jlink、ethercat、canfd。"
        ));
    }
    Ok(output)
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
        "discover" | "probes" | "adapters" => run_discover(args),
        "status" | "info" => device::run_status(args),
        "params" => device::run_params(&args[1..], progress),
        "control" => device::run_control(&args[1..], progress),
        "commission" => device::run_commission(&args[1..], progress),
        "sample" => device::run_sample(&args[1..], progress),
        "flash" => flash_cmd::run(&args[1..], progress),
        "jlink" => jlink_cmd::run(&args[1..], progress),
        "ethercat" => ethercat_cmd::run(&args[1..], progress),
        "canfd" => {
            let capability = crate::canfd::capability();
            Ok(json!({
                "transport": "canfd",
                "name": capability.name,
                "available": capability.available,
                "reason": capability.reason,
                "plannedOptions": ["--channel <index>", "--arb-bps <bps>", "--data-bps <bps>"]
            }))
        }
        _ => Err(format!(
            "无法识别命令“{command}”。运行 `rtlink schema` 查看完整命令与参数说明。"
        )),
    }
}
