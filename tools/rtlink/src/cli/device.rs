use super::{
    collect_options, find_option, has_flag, open_read_session, open_write_session,
    parse_commissioning_action, parse_control_mode, parse_f64, parse_transport, parse_u32,
    required_option, resolve_jlink_probe, resolve_jlink_target,
};
use crate::{
    TransportKind,
    jlink::{JlinkDevice, symbols},
};
use crate::{
    CalibrationBackup, CommissioningAction, ControlMode, DevicePort, DeviceReport, MemoryVariable,
    MotionFeedforward, Parameter, ParameterAction, ParameterKey, ParameterSnapshot, ParameterValue,
    RuntimeSettings, Sample,
};
use serde_json::{Value, json};
use std::{
    f64::consts::TAU,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const RPM_TO_RAD_S: f64 = 0.104_719_755_119_659_78;

fn poll_until_sample(
    port: &mut dyn DevicePort,
    timeout: Duration,
) -> Result<(Sample, Option<DeviceReport>), String> {
    let started = Instant::now();
    let mut last_at = started;
    while started.elapsed() < timeout {
        let now = Instant::now();
        let dt = (now - last_at).as_secs_f64().max(0.001);
        last_at = now;
        if let Some(mut sample) = port.poll(dt) {
            sample.time = started.elapsed().as_secs_f64();
            return Ok((sample, port.observe()));
        }
        thread::sleep(Duration::from_millis(2));
    }
    let detail = port
        .take_error()
        .unwrap_or_else(|| "等待设备实时反馈超时。".into());
    Err(detail)
}

fn wait_parameters_ready(
    port: &mut dyn DevicePort,
    timeout: Duration,
) -> Result<ParameterSnapshot, String> {
    let started = Instant::now();
    let mut last_at = started;
    let mut saw_busy = false;
    while started.elapsed() < timeout {
        let now = Instant::now();
        let dt = (now - last_at).as_secs_f64().max(0.001);
        last_at = now;
        let _ = port.poll(dt);
        let snapshot = port.parameter_snapshot();
        if snapshot.busy {
            saw_busy = true;
        } else if snapshot.available && (saw_busy || !snapshot.entries.is_empty()) {
            if let Some(error) = &snapshot.error {
                return Err(error.clone());
            }
            return Ok(snapshot);
        }
        thread::sleep(Duration::from_millis(3));
    }
    let snapshot = port.parameter_snapshot();
    if let Some(error) = snapshot.error {
        return Err(error);
    }
    Err("等待设备在线参数服务响应超时。".into())
}

fn refresh_parameters(port: &mut dyn DevicePort) -> Result<ParameterSnapshot, String> {
    let _ = poll_until_sample(port, Duration::from_secs(2))?;
    port.parameters(ParameterAction::Refresh)?;
    wait_parameters_ready(port, Duration::from_secs(5))
}

fn serialize_report(report: Option<DeviceReport>) -> Value {
    let Some(report) = report else {
        return Value::Null;
    };
    let supported_modes: Vec<&str> = ControlMode::ALL
        .iter()
        .copied()
        .filter(|mode| report.control_modes.supports(*mode))
        .map(ControlMode::label)
        .collect();
    let supported_commissioning: Vec<Value> = CommissioningAction::ALL
        .iter()
        .copied()
        .filter(|action| report.commissioning.supports(*action))
        .map(|action| json!({"id": action_slug(action), "label": action.label()}))
        .collect();
    json!({
        "statusword": format!("0x{:04X}", report.statusword),
        "statuswordRaw": report.statusword,
        "operationEnabled": report.statusword & 0x6F == 0x27,
        "faults": format!("0x{:08X}", report.faults),
        "faultsRaw": report.faults,
        "modeCode": report.mode,
        "validMask": report.valid,
        "calibrated": report.calibrated,
        "calibrating": report.calibrating,
        "calibrationProgress": report.calibration_progress,
        "calibrationError": report.calibration_error,
        "supportedModes": supported_modes,
        "supportedCommissioning": supported_commissioning
    })
}

fn serialize_sample(sample: &Sample) -> Value {
    let mut watches = serde_json::Map::new();
    for reading in sample.variables.iter() {
        watches.insert(reading.variable.name.clone(), json!(reading.value));
    }
    json!({
        "timeS": sample.time,
        "deviceTimeUs": sample.device_time_us,
        "deviceSequence": sample.device_sequence,
        "busV": sample.bus_v,
        "iqA": sample.iq_a,
        "speedRpm": sample.speed_rpm,
        "speedRadS": sample.speed_rpm * RPM_TO_RAD_S,
        "motorPositionRad": sample.motor_position_rad,
        "outputPositionRad": sample.output_position_rad,
        "positionRad": sample.position_rad,
        "loadTorqueNm": sample.load_torque_nm,
        "electromagneticTorqueNm": sample.electromagnetic_torque_nm,
        "inverterTemperatureC": sample.inverter_temperature_c,
        "motorTemperatureC": sample.motor_temperature_c,
        "commandTorqueNm": sample.command_torque_nm,
        "commandSpeedRpm": sample.command_speed_rpm,
        "commandPositionRad": sample.command_position_rad,
        "commandIqA": sample.command_iq_a,
        "commandMode": sample.command_mode,
        "watches": watches
    })
}

fn serialize_parameter(entry: &Parameter) -> Value {
    let value_json = |val: ParameterValue| match val {
        ParameterValue::Float(number) => json!(number),
        ParameterValue::Bool(flag) => json!(flag),
    };
    json!({
        "id": format!("0x{:04X}", entry.key.id),
        "idRaw": entry.key.id,
        "instance": entry.key.instance,
        "group": entry.group,
        "name": entry.name,
        "unit": entry.unit,
        "type": match entry.value {
            ParameterValue::Float(_) => "float32",
            ParameterValue::Bool(_) => "bool",
        },
        "value": value_json(entry.value),
        "saved": value_json(entry.saved),
        "default": value_json(entry.default),
        "modifiedFromSaved": entry.value != entry.saved,
        "minimum": entry.minimum,
        "maximum": entry.maximum,
        "readOnly": entry.read_only,
        "disabledOnly": entry.disabled_only,
        "calibrationResult": entry.calibration_result
    })
}

fn action_slug(action: CommissioningAction) -> &'static str {
    match action {
        CommissioningAction::ElectricalZero => "electrical_zero",
        CommissioningAction::Gongwang => "gongwang",
        CommissioningAction::Jingang => "jingang",
        CommissioningAction::OutputZero => "output_zero",
        CommissioningAction::LoadTorqueZero => "torque_zero",
        CommissioningAction::EncoderMotor => "encoder_motor",
        CommissioningAction::EncoderOutput => "encoder_output",
        CommissioningAction::OriginalEncoder => "original_encoder",
        CommissioningAction::Friction => "friction",
        CommissioningAction::TorqueRipple => "torque_ripple",
    }
}

pub(crate) fn run_status(args: &[String]) -> Result<Value, String> {
    let mut session = open_read_session(args)?;
    let (sample, report) = poll_until_sample(session.port.as_mut(), Duration::from_secs(2))?;
    let _ = session.port.parameters(ParameterAction::Diagnostics);
    thread::sleep(Duration::from_millis(30));
    let _ = session.port.poll(0.03);
    let diagnostics = session.port.driver_diagnostics();
    let build_id = session.port.firmware_build();
    let foc_timing = diagnostics.foc_timing.map(|timing| {
        json!({
            "latestUs": timing.latest_us,
            "windowMaxUs": timing.window_max_us,
            "maximumUs": timing.maximum_us,
            "averageNs": timing.average_ns,
            "periodUs": timing.period_us,
            "budgetUs": timing.budget_us,
            "samples": timing.samples,
            "overruns": timing.overruns
        })
    });
    let result = json!({
        "source": session.source_label,
        "firmwareBuildId": build_id,
        "sensorlessSupported": session.port.sensorless_supported(),
        "soundSupported": session.port.sound_supported(),
        "report": serialize_report(report),
        "telemetry": serialize_sample(&sample),
        "diagnostics": {
            "bootCount": diagnostics.boot,
            "faultMask": format!("0x{:08X}", diagnostics.faults),
            "warningMask": format!("0x{:08X}", diagnostics.warnings),
            "focTiming": foc_timing,
            "error": diagnostics.error
        }
    });
    session.close();
    Ok(result)
}

fn parse_parameter_key(spec: &str) -> Result<ParameterKey, String> {
    if let Some((id_part, inst_part)) = spec.split_once(':') {
        Ok(ParameterKey {
            id: parse_u32(id_part, "参数 ID")?,
            instance: parse_u32(inst_part, "参数实例号")?,
        })
    } else {
        Ok(ParameterKey {
            id: parse_u32(spec, "参数 ID")?,
            instance: 0,
        })
    }
}

fn coerce_parameter_value(entry: &Parameter, raw: &Value) -> Result<ParameterValue, String> {
    match entry.value {
        ParameterValue::Bool(_) => {
            let flag = if let Some(boolean) = raw.as_bool() {
                boolean
            } else if let Some(num) = raw.as_f64() {
                num != 0.0
            } else if let Some(text) = raw.as_str() {
                match text.trim().to_ascii_lowercase().as_str() {
                    "true" | "1" | "on" | "yes" => true,
                    "false" | "0" | "off" | "no" => false,
                    _ => return Err(format!("参数 0x{:04X} 需要布尔值，收到“{text}”。", entry.key.id)),
                }
            } else {
                return Err(format!("参数 0x{:04X} 需要布尔值。", entry.key.id));
            };
            Ok(ParameterValue::Bool(flag))
        }
        ParameterValue::Float(_) => {
            let number = if let Some(num) = raw.as_f64() {
                num
            } else if let Some(text) = raw.as_str() {
                parse_f64(text, &format!("参数 0x{:04X}", entry.key.id))?
            } else {
                return Err(format!("参数 0x{:04X} 需要数值。", entry.key.id));
            };
            if number < entry.minimum - 1e-6 || number > entry.maximum + 1e-6 {
                return Err(format!(
                    "参数 0x{:04X}（{}·{}）取值 {number} 超出允许范围 [{}, {}]。",
                    entry.key.id, entry.group, entry.name, entry.minimum, entry.maximum
                ));
            }
            Ok(ParameterValue::Float(number as f32))
        }
    }
}

fn collect_parameter_changes(
    args: &[String],
    catalog: &[Parameter],
) -> Result<Vec<(ParameterKey, ParameterValue)>, String> {
    let mut raw_pairs: Vec<(String, Value)> = Vec::new();
    if let Some(file_path) = find_option(args, "--apply-file") {
        let bytes = std::fs::read(&file_path)
            .map_err(|error| format!("无法读取参数预设文件 {file_path}：{error}"))?;
        let document: Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("参数预设 JSON 格式无效：{error}"))?;
        let map_target = document
            .get("parameters")
            .filter(|item| item.is_object() || item.is_array())
            .unwrap_or(&document);
        if let Some(obj) = map_target.as_object() {
            for (key, val) in obj {
                if key.starts_with('_') || key == "description" || key == "name" {
                    continue;
                }
                raw_pairs.push((key.clone(), val.clone()));
            }
        } else if let Some(arr) = map_target.as_array() {
            for item in arr {
                let id = item["id"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| item["id"].as_u64().map(|n| format!("0x{n:04X}")))
                    .ok_or("参数数组项缺少 id 字段。")?;
                raw_pairs.push((id, item["value"].clone()));
            }
        } else {
            return Err("参数预设文件须为 JSON 对象（如 {\"0x6001\": 2.4}）或数组。".into());
        }
    }
    for expr in collect_options(args, "--set") {
        let (key, val_str) = expr
            .split_once('=')
            .ok_or_else(|| format!("无效的 --set 表达式“{expr}”，应为 0x6001=2.4。"))?;
        let parsed_val = serde_json::from_str::<Value>(val_str.trim())
            .unwrap_or_else(|_| Value::String(val_str.trim().to_owned()));
        raw_pairs.push((key.trim().to_owned(), parsed_val));
    }
    if raw_pairs.is_empty() {
        return Err("请通过 --set <0xHEX=val> 或 --apply-file <preset.json> 提供要写入的参数。".into());
    }
    let mut changes = Vec::with_capacity(raw_pairs.len());
    for (spec, raw_val) in raw_pairs {
        let key = parse_parameter_key(&spec)?;
        let entry = catalog
            .iter()
            .find(|item| item.key == key)
            .ok_or_else(|| format!("当前固件参数目录中不存在参数 0x{:04X}:{}。", key.id, key.instance))?;
        if entry.read_only {
            return Err(format!("参数 0x{:04X}（{}）为只读参数。", key.id, entry.name));
        }
        let coerced = coerce_parameter_value(entry, &raw_val)?;
        if let Some(existing) = changes.iter_mut().find(|(k, _)| *k == key) {
            existing.1 = coerced;
        } else {
            changes.push((key, coerced));
        }
    }
    Ok(changes)
}

pub(crate) fn run_params(
    args: &[String],
    _progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let subcommand = args.first().map(String::as_str).unwrap_or("list");
    let rest = if args.is_empty() { args } else { &args[1..] };
    let is_write = matches!(
        subcommand,
        "set" | "apply" | "save" | "restore-saved" | "restore-defaults"
    );
    if !is_write && !matches!(subcommand, "list" | "get" | "export" | "backups") {
        return Err(format!(
            "未知 params 子命令“{subcommand}”。可选：list、get、set、save、restore-saved、restore-defaults、export、backups。"
        ));
    }
    let mut session = if is_write {
        open_write_session(rest, ControlMode::Current, "rtlink params")?
    } else {
        open_read_session(rest)?
    };
    let snapshot = refresh_parameters(session.port.as_mut())?;

    let result = match subcommand {
        "list" => {
            let group_filter = find_option(rest, "--group").map(|s| s.to_lowercase());
            let text_filter = find_option(rest, "--filter").map(|s| s.to_lowercase());
            let dirty_only = has_flag(rest, "--dirty-only");
            let entries: Vec<Value> = snapshot
                .entries
                .iter()
                .filter(|entry| {
                    if dirty_only && entry.value == entry.saved {
                        return false;
                    }
                    if let Some(group) = &group_filter
                        && !entry.group.to_lowercase().contains(group)
                    {
                        return false;
                    }
                    if let Some(needle) = &text_filter {
                        let hex_id = format!("0x{:04x}", entry.key.id);
                        if !hex_id.contains(needle)
                            && !entry.name.to_lowercase().contains(needle)
                            && !entry.group.to_lowercase().contains(needle)
                        {
                            return false;
                        }
                    }
                    true
                })
                .map(serialize_parameter)
                .collect();
            Ok(json!({
                "source": session.source_label,
                "revision": snapshot.revision,
                "savedRevision": snapshot.saved_revision,
                "dirty": snapshot.dirty,
                "storageAvailable": snapshot.storage_available,
                "storageReadonly": snapshot.storage_readonly,
                "flashUsage": snapshot.flash_usage,
                "count": entries.len(),
                "parameters": entries
            }))
        }
        "get" => {
            let queries = collect_options(rest, "--id");
            if queries.is_empty() {
                return Err("请通过 --id <0xHEX|名称> 指定要查询的参数。".into());
            }
            let instance_filter = match find_option(rest, "--instance") {
                Some(raw) => Some(parse_u32(&raw, "--instance")?),
                None => None,
            };
            let mut matched = Vec::new();
            for query in &queries {
                if let Ok(parsed_id) = parse_u32(query, "id") {
                    for entry in snapshot.entries.iter().filter(|entry| {
                        entry.key.id == parsed_id
                            && instance_filter.is_none_or(|inst| entry.key.instance == inst)
                    }) {
                        matched.push(serialize_parameter(entry));
                    }
                } else {
                    let needle = query.to_lowercase();
                    for entry in snapshot.entries.iter().filter(|entry| {
                        (entry.name.to_lowercase().contains(&needle)
                            || entry.group.to_lowercase().contains(&needle))
                            && instance_filter.is_none_or(|inst| entry.key.instance == inst)
                    }) {
                        matched.push(serialize_parameter(entry));
                    }
                }
            }
            Ok(json!({
                "source": session.source_label,
                "count": matched.len(),
                "parameters": matched
            }))
        }
        "set" | "apply" => {
            let changes = collect_parameter_changes(rest, &snapshot.entries)?;
            let count = changes.len();
            session.port.parameters(ParameterAction::Apply {
                changes: changes.clone(),
                revision: snapshot.revision,
            })?;
            let mut updated = wait_parameters_ready(session.port.as_mut(), Duration::from_secs(5))?;
            let saved = if has_flag(rest, "--save") {
                session.port.parameters(ParameterAction::Save {
                    revision: updated.revision,
                })?;
                updated = wait_parameters_ready(session.port.as_mut(), Duration::from_secs(8))?;
                true
            } else {
                false
            };
            let applied: Vec<Value> = changes
                .iter()
                .filter_map(|(key, _)| updated.entries.iter().find(|entry| entry.key == *key))
                .map(serialize_parameter)
                .collect();
            Ok(json!({
                "status": if saved { "applied_and_saved" } else { "applied" },
                "appliedCount": count,
                "savedToFlash": saved,
                "revision": updated.revision,
                "dirty": updated.dirty,
                "parameters": applied
            }))
        }
        "save" => {
            session.port.parameters(ParameterAction::Save {
                revision: snapshot.revision,
            })?;
            let updated = wait_parameters_ready(session.port.as_mut(), Duration::from_secs(8))?;
            Ok(json!({
                "status": "saved",
                "revision": updated.revision,
                "savedRevision": updated.saved_revision,
                "dirty": updated.dirty,
                "flashUsage": updated.flash_usage
            }))
        }
        "restore-saved" => {
            session.port.parameters(ParameterAction::RestoreSaved {
                revision: snapshot.revision,
            })?;
            let updated = wait_parameters_ready(session.port.as_mut(), Duration::from_secs(5))?;
            Ok(json!({
                "status": "restored_saved",
                "revision": updated.revision,
                "dirty": updated.dirty
            }))
        }
        "restore-defaults" => {
            session.port.parameters(ParameterAction::RestoreDefaults {
                revision: snapshot.revision,
            })?;
            let mut updated = wait_parameters_ready(session.port.as_mut(), Duration::from_secs(5))?;
            let saved = if has_flag(rest, "--save") {
                session.port.parameters(ParameterAction::Save {
                    revision: updated.revision,
                })?;
                updated = wait_parameters_ready(session.port.as_mut(), Duration::from_secs(8))?;
                true
            } else {
                false
            };
            Ok(json!({
                "status": "restored_defaults",
                "savedToFlash": saved,
                "revision": updated.revision,
                "dirty": updated.dirty
            }))
        }
        "export" => {
            let output_path = required_option(rest, "--output")?;
            let changed_only = has_flag(rest, "--changed-only");
            let mut map = serde_json::Map::new();
            for entry in &snapshot.entries {
                if entry.read_only || (changed_only && entry.value == entry.default) {
                    continue;
                }
                let key = if entry.key.instance == 0 {
                    format!("0x{:04X}", entry.key.id)
                } else {
                    format!("0x{:04X}:{}", entry.key.id, entry.key.instance)
                };
                let val = match entry.value {
                    ParameterValue::Float(num) => json!(num),
                    ParameterValue::Bool(flag) => json!(flag),
                };
                map.insert(key, val);
            }
            let payload = json!({
                "firmwareBuildId": session.port.firmware_build(),
                "revision": snapshot.revision,
                "parameters": map
            });
            if let Some(parent) = Path::new(&output_path).parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            std::fs::write(
                &output_path,
                serde_json::to_vec_pretty(&payload).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            Ok(json!({
                "status": "exported",
                "output": output_path,
                "count": payload["parameters"].as_object().map_or(0, serde_json::Map::len)
            }))
        }
        "backups" => {
            if let (Some(region_raw), Some(slot_raw)) = (
                find_option(rest, "--read-region"),
                find_option(rest, "--read-slot"),
            ) {
                let region = parse_u32(&region_raw, "--read-region")?;
                let slot = parse_u32(&slot_raw, "--read-slot")?;
                let sequence = snapshot
                    .backup_history
                    .as_ref()
                    .and_then(|hist| hist.regions.get(region as usize))
                    .and_then(|slots| slots.iter().find(|item| item.slot == slot))
                    .map_or(0, |item| item.sequence);
                session
                    .port
                    .parameters(ParameterAction::BackupRead { region, slot, sequence })?;
                let updated = wait_parameters_ready(session.port.as_mut(), Duration::from_secs(5))?;
                return Ok(json!({
                    "backupFlash": updated.backup_flash,
                    "backupRecord": updated.backup_record,
                    "backupError": updated.backup_error
                }));
            }
            Ok(json!({
                "backupFlash": snapshot.backup_flash,
                "backupHistory": snapshot.backup_history,
                "backupError": snapshot.backup_error
            }))
        }
        _ => Err(format!(
            "未知 params 子命令“{subcommand}”。可选：list、get、set、save、restore-saved、restore-defaults、export、backups。"
        )),
    };
    session.close();
    result
}

fn load_watch_variables(
    args: &[String],
    expected_build: Option<&str>,
) -> Result<Vec<Arc<MemoryVariable>>, String> {
    let watch_names = collect_options(args, "--watch");
    if watch_names.is_empty() {
        return Ok(Vec::new());
    }
    let elf_path = required_option(args, "--elf")?;
    let loaded = symbols::load(Path::new(&elf_path))?;
    let mut selected = Vec::new();
    for query in &watch_names {
        let found = loaded
            .variables
            .iter()
            .find(|var| var.name == *query)
            .or_else(|| {
                loaded
                    .variables
                    .iter()
                    .find(|var| var.name.ends_with(query))
            })
            .ok_or_else(|| format!("在 ELF {elf_path} 中未找到变量符号“{query}”。"))?;
        if let (Some(build), Some(image)) = (expected_build, &found.image) {
            let symbol_build: String = image.build.iter().map(|b| format!("{b:02x}")).collect();
            if !build.is_empty() && symbol_build != build {
                return Err(format!(
                    "ELF 符号 build_id ({symbol_build}) 与运行固件 ({build}) 不一致。"
                ));
            }
        }
        selected.push(found.clone());
    }
    Ok(selected)
}

fn write_samples_csv(
    path: &Path,
    samples: &[Sample],
    watches: &[Arc<MemoryVariable>],
) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut out = String::from(
        "seconds,device_time_us,device_sequence,command_torque_nm,command_speed_rpm,command_position_rad,command_iq_a,load_torque_nm,electromagnetic_torque_nm,output_rpm,speed_rad_s,iq_a,bus_v,motor_position_rad,output_position_rad,inverter_temperature_c,motor_temperature_c",
    );
    for watch in watches {
        out.push(',');
        out.push_str(&watch.name);
    }
    out.push('\n');
    let fmt_opt = |opt: Option<f64>| match opt {
        Some(v) if v.is_finite() => format!("{v:.6}"),
        _ => String::new(),
    };
    for sample in samples {
        use std::fmt::Write;
        let _ = write!(
            out,
            "{:.6},{},{},{},{},{},{},{},{},{:.6},{:.6},{:.6},{:.6},{:.6},{:.6},{},{}",
            sample.time,
            sample.device_time_us,
            sample.device_sequence,
            fmt_opt(sample.command_torque_nm),
            fmt_opt(sample.command_speed_rpm),
            fmt_opt(sample.command_position_rad),
            fmt_opt(sample.command_iq_a),
            fmt_opt(sample.load_torque_nm),
            fmt_opt(sample.electromagnetic_torque_nm),
            sample.speed_rpm,
            sample.speed_rpm * RPM_TO_RAD_S,
            sample.iq_a,
            sample.bus_v,
            sample.motor_position_rad,
            sample.output_position_rad,
            fmt_opt(sample.inverter_temperature_c),
            fmt_opt(sample.motor_temperature_c),
        );
        for watch in watches {
            out.push(',');
            if let Some(reading) = sample
                .variables
                .iter()
                .find(|item| item.variable.id == watch.id)
                && reading.value.is_finite()
            {
                let _ = write!(out, "{:.6}", reading.value);
            }
        }
        out.push('\n');
    }
    std::fs::write(path, out.as_bytes()).map_err(|error| error.to_string())
}

pub(crate) fn append_samples_csv(
    path: &Path,
    samples: &[Sample],
    watches: &[Arc<MemoryVariable>],
) -> Result<(), String> {
    if samples.is_empty() {
        return Ok(());
    }
    let tmp = path.with_extension("part.csv");
    write_samples_csv(&tmp, samples, watches)?;
    let text = std::fs::read_to_string(&tmp).map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(&tmp);
    let rows = text.split_once('\n').map_or("", |(_, rest)| rest);
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    file.write_all(rows.as_bytes()).map_err(|error| error.to_string())
}
fn channel_summary(values: impl Iterator<Item = f64>) -> Value {
    let mut count = 0usize;
    let mut sum = 0.0;
    let mut sq_sum = 0.0;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for value in values.filter(|v| v.is_finite()) {
        count += 1;
        sum += value;
        sq_sum += value * value;
        min = min.min(value);
        max = max.max(value);
    }
    if count == 0 {
        return Value::Null;
    }
    let mean = sum / count as f64;
    let rms = (sq_sum / count as f64).sqrt();
    json!({
        "count": count,
        "mean": mean,
        "rms": rms,
        "min": min,
        "max": max,
        "peakToPeak": max - min
    })
}

fn summarize_samples(samples: &[Sample]) -> Value {
    json!({
        "sampleCount": samples.len(),
        "durationS": samples.last().zip(samples.first()).map_or(0.0, |(b, a)| (b.time - a.time).max(0.0)),
        "loadTorqueNm": channel_summary(samples.iter().filter_map(|s| s.load_torque_nm)),
        "commandTorqueNm": channel_summary(samples.iter().filter_map(|s| s.command_torque_nm)),
        "electromagneticTorqueNm": channel_summary(samples.iter().filter_map(|s| s.electromagnetic_torque_nm)),
        "speedRadS": channel_summary(samples.iter().map(|s| s.speed_rpm * RPM_TO_RAD_S)),
        "iqA": channel_summary(samples.iter().map(|s| s.iq_a)),
        "busV": channel_summary(samples.iter().map(|s| s.bus_v))
    })
}

struct SafetyLimits {
    speed_rad_s: Option<f64>,
    torque_nm: Option<f64>,
    iq_a: Option<f64>,
}

impl SafetyLimits {
    fn from_args(args: &[String]) -> Result<Self, String> {
        Ok(Self {
            speed_rad_s: match find_option(args, "--guard-speed-rad-s") {
                Some(raw) => Some(parse_f64(&raw, "--guard-speed-rad-s")?.abs()),
                None => None,
            },
            torque_nm: match find_option(args, "--guard-torque-nm") {
                Some(raw) => Some(parse_f64(&raw, "--guard-torque-nm")?.abs()),
                None => None,
            },
            iq_a: match find_option(args, "--guard-iq-a") {
                Some(raw) => Some(parse_f64(&raw, "--guard-iq-a")?.abs()),
                None => None,
            },
        })
    }

    fn check(&self, sample: &Sample, report: Option<DeviceReport>) -> Option<String> {
        if let Some(rep) = report
            && rep.faults != 0
        {
            return Some(format!("设备触发故障字 0x{:08X}", rep.faults));
        }
        let speed_rad_s = (sample.speed_rpm * RPM_TO_RAD_S).abs();
        if let Some(limit) = self.speed_rad_s
            && speed_rad_s > limit
        {
            return Some(format!("速度 {:.3} rad/s 超过护栏上限 {:.3} rad/s", speed_rad_s, limit));
        }
        if let (Some(limit), Some(torque)) = (self.torque_nm, sample.load_torque_nm)
            && torque.abs() > limit
        {
            return Some(format!("负载力矩 {:.3} Nm 超过护栏上限 {:.3} Nm", torque, limit));
        }
        if let Some(limit) = self.iq_a
            && sample.iq_a.abs() > limit
        {
            return Some(format!("Iq {:.3} A 超过护栏上限 {:.3} A", sample.iq_a, limit));
        }
        None
    }
}

fn safe_disable(port: &mut dyn DevicePort, mode: ControlMode) {
    port.set_output(false, mode, 0.0);
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(250) {
        let _ = port.poll(0.005);
        if port
            .observe()
            .is_some_and(|rep| rep.statusword & 0x6F != 0x27)
        {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn run_fast_jlink_waveform(
    args: &[String],
    duration_ms: u64,
    mut target_fn: impl FnMut(f64) -> f64,
) -> Result<Value, String> {
    let target = resolve_jlink_target(args)?;
    let probe = resolve_jlink_probe(args)?;
    let speed_khz = match find_option(args, "--speed-khz") {
        Some(raw) => parse_u32(&raw, "--speed-khz")?,
        None => 20_000,
    };
    let hss_hz = match find_option(args, "--sample-hz").or_else(|| find_option(args, "--hz")) {
        Some(raw) => parse_u32(&raw, "--sample-hz")?,
        None => 2000,
    };
    let elf_path = required_option(args, "--elf")?;
    let symbols_loaded = symbols::load(Path::new(&elf_path))?;
    let guards = SafetyLimits::from_args(args)?;
    let identity = crate::session_share::SessionIdentity::jlink(
        Some(probe),
        speed_khz,
        target.device(),
    );
    crate::session_share::ensure_exclusive_access(&identity)?;

    let mut device = JlinkDevice::with_target(target);
    device.set_connection(Some(probe), speed_khz);
    device.connect(&RuntimeSettings {
        mode: ControlMode::Current,
    })?;
    let _share_guard =
        crate::session_share::SessionShareHost::start(identity, "rtlink control (HSS)", false)
            .ok();
    let _ = poll_until_sample(&mut device, Duration::from_secs(2))?;
    let build_id = device.firmware_build();
    let watches = load_watch_variables(args, build_id.as_deref())?;
    if !watches.is_empty() {
        device.set_watches(watches.clone());
    }
    let fast_addr = device.bench_fast_configure(&symbols_loaded.variables)?;
    let mut stream = if watches.is_empty() {
        device.bench_stream_start(hss_hz)?
    } else {
        device.bench_stream_start_diagnostics(hss_hz)?
    };

    device.set_output(true, ControlMode::Current, 0.0);
    let enable_start = Instant::now();
    let mut enabled_ok = false;
    while enable_start.elapsed() < Duration::from_secs(2) {
        let _ = device.bench_write_target(0.0);
        if let Ok(frames) = device.bench_stream_read(&mut stream)
            && frames.iter().any(|frame| frame.statusword & 0x6F == 0x27)
        {
            enabled_ok = true;
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    if !enabled_ok {
        let _ = device.bench_stream_stop();
        safe_disable(&mut device, ControlMode::Current);
        device.disconnect();
        return Err("设备在 2 秒内未确认进入 CST 使能态（0x27）。".into());
    }

    let started = Instant::now();
    let total_duration = Duration::from_millis(duration_ms);
    let mut samples = Vec::new();
    let mut guard_tripped: Option<String> = None;
    let mut origin_us: Option<u32> = None;

    while started.elapsed() < total_duration {
        let elapsed_s = started.elapsed().as_secs_f64();
        let command_nm = target_fn(elapsed_s);
        if let Err(error) = device.bench_write_target(command_nm) {
            guard_tripped = Some(error);
            break;
        }
        if let Ok(frames) = device.bench_stream_read(&mut stream) {
            for frame in frames {
                let first_us = *origin_us.get_or_insert(frame.sample.device_time_us);
                let mut sample = frame.sample;
                sample.time = sample.device_time_us.wrapping_sub(first_us) as f64 * 1e-6;
                if sample.command_torque_nm.is_none() {
                    sample.command_torque_nm = Some(command_nm);
                }
                let report = device.observe();
                if let Some(reason) = guards.check(&sample, report) {
                    samples.push(sample);
                    guard_tripped = Some(reason);
                    break;
                }
                samples.push(sample);
            }
        }
        if guard_tripped.is_some() {
            break;
        }
        thread::sleep(Duration::from_micros(400));
    }

    let _ = device.bench_write_target(0.0);
    let fast_stats = device.bench_fast_stats().ok().flatten();
    let _ = device.bench_stream_stop();
    safe_disable(&mut device, ControlMode::Current);
    device.disconnect();

    if let Some(csv_path) = find_option(args, "--csv") {
        write_samples_csv(Path::new(&csv_path), &samples, &watches)?;
    }

    Ok(json!({
        "status": if guard_tripped.is_some() { "guard_stopped" } else { "completed" },
        "fastTorqueMailbox": format!("0x{:08X}", fast_addr),
        "fastTorqueStats": fast_stats,
        "hssHz": hss_hz,
        "invalidFrames": stream.invalid_frames,
        "duplicateFrames": stream.duplicate_frames,
        "guardTripped": guard_tripped,
        "csv": find_option(args, "--csv"),
        "summary": summarize_samples(&samples)
    }))
}

fn run_portable_waveform(
    args: &[String],
    mode: ControlMode,
    feedforward: MotionFeedforward,
    duration_ms: u64,
    mut target_fn: impl FnMut(f64) -> f64,
) -> Result<Value, String> {
    let guards = SafetyLimits::from_args(args)?;
    let sample_hz = match find_option(args, "--sample-hz").or_else(|| find_option(args, "--hz")) {
        Some(raw) => parse_u32(&raw, "--sample-hz")?,
        None => 500,
    };
    let mut session = open_write_session(args, mode, "rtlink control")?;
    let _ = poll_until_sample(session.port.as_mut(), Duration::from_secs(2))?;
    let build_id = session.port.firmware_build();
    let watches = load_watch_variables(args, build_id.as_deref())?;
    if !watches.is_empty() {
        session.port.set_watches(watches.clone());
    }
    session.port.set_sample_rate(sample_hz);
    if sample_hz > 1000 {
        session.port.set_high_speed_sampling(true);
    }
    session.port.set_feedforward(mode, feedforward)?;

    let initial_target = target_fn(0.0);
    session.port.set_output(true, mode, initial_target);

    let started = Instant::now();
    let mut last_poll = started;
    let total = Duration::from_millis(duration_ms);
    let sleep_step = Duration::from_micros((1_000_000 / sample_hz.clamp(20, 2000)).into());
    let mut samples = Vec::new();
    let mut guard_tripped: Option<String> = None;

    while started.elapsed() < total {
        let now = Instant::now();
        let elapsed_s = (now - started).as_secs_f64();
        let dt = (now - last_poll).as_secs_f64().max(0.0005);
        last_poll = now;
        let current_target = target_fn(elapsed_s);
        session.port.set_output(true, mode, current_target);
        if let Some(batch) = session.port.take_sample_batch() {
            for mut item in batch {
                if item.time == 0.0 {
                    item.time = elapsed_s;
                }
                if let Some(reason) = guards.check(&item, session.port.observe()) {
                    samples.push(item);
                    guard_tripped = Some(reason);
                    break;
                }
                samples.push(item);
            }
        } else if let Some(mut sample) = session.port.poll(dt) {
            sample.time = elapsed_s;
            if let Some(reason) = guards.check(&sample, session.port.observe()) {
                samples.push(sample);
                guard_tripped = Some(reason);
                break;
            }
            samples.push(sample);
        }
        if guard_tripped.is_some() {
            break;
        }
        thread::sleep(sleep_step);
    }

    safe_disable(session.port.as_mut(), mode);
    let source = session.source_label.clone();
    session.close();

    if let Some(csv_path) = find_option(args, "--csv") {
        write_samples_csv(Path::new(&csv_path), &samples, &watches)?;
    }

    Ok(json!({
        "status": if guard_tripped.is_some() { "guard_stopped" } else { "completed" },
        "source": source,
        "mode": mode.label(),
        "guardTripped": guard_tripped,
        "csv": find_option(args, "--csv"),
        "summary": summarize_samples(&samples)
    }))
}

pub(crate) fn run_control(
    args: &[String],
    _progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let subcommand = args.first().map(String::as_str).unwrap_or("");
    let rest = if args.is_empty() { args } else { &args[1..] };
    match subcommand {
        "disable" | "stop" => {
            let mut session = open_write_session(rest, ControlMode::Current, "rtlink control")?;
            let _ = poll_until_sample(session.port.as_mut(), Duration::from_secs(2))?;
            safe_disable(session.port.as_mut(), ControlMode::Current);
            let report = session.port.observe();
            let source = session.source_label.clone();
            session.close();
            Ok(json!({
                "status": "disabled",
                "source": source,
                "report": serialize_report(report)
            }))
        }
        "reset-fault" => {
            let mut session = open_write_session(rest, ControlMode::Current, "rtlink control")?;
            let (_, before) = poll_until_sample(session.port.as_mut(), Duration::from_secs(2))?;
            session.port.reset_fault();
            let deadline = Instant::now() + Duration::from_millis(600);
            let mut after = before;
            while Instant::now() < deadline {
                let _ = session.port.poll(0.01);
                after = session.port.observe();
                if after.is_some_and(|rep| rep.faults == 0) {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            let source = session.source_label.clone();
            session.close();
            Ok(json!({
                "status": if after.is_some_and(|rep| rep.faults == 0) { "cleared" } else { "fault_persists" },
                "source": source,
                "before": serialize_report(before),
                "after": serialize_report(after)
            }))
        }
        "reset-target" => {
            let mut session = open_write_session(rest, ControlMode::Current, "rtlink control")?;
            let _ = poll_until_sample(session.port.as_mut(), Duration::from_secs(2))?;
            session.port.reset_target()?;
            let source = session.source_label.clone();
            session.close();
            Ok(json!({
                "status": "reset",
                "source": source
            }))
        }
        "run" => {
            let mode = parse_control_mode(&required_option(rest, "--mode")?)?;
            let target = if mode == ControlMode::Asc {
                0.0
            } else {
                parse_f64(&required_option(rest, "--target")?, "--target")?
            };
            let duration_ms = u64::from(parse_u32(
                &required_option(rest, "--duration-ms")?,
                "--duration-ms",
            )?);
            if duration_ms == 0 || duration_ms > 600_000 {
                return Err("--duration-ms 须在 1～600000 ms 之间。".into());
            }
            let feedforward = MotionFeedforward {
                velocity_rpm: match find_option(rest, "--vel-ff") {
                    Some(raw) => parse_f64(&raw, "--vel-ff")?,
                    None => 0.0,
                },
                effort: match find_option(rest, "--effort-ff") {
                    Some(raw) => parse_f64(&raw, "--effort-ff")?,
                    None => 0.0,
                },
            };
            run_portable_waveform(rest, mode, feedforward, duration_ms, move |_| target)
        }
        "step" => {
            let mode = match find_option(rest, "--mode") {
                Some(raw) => parse_control_mode(&raw)?,
                None => ControlMode::Current,
            };
            let from_val = match find_option(rest, "--from") {
                Some(raw) => parse_f64(&raw, "--from")?,
                None => 0.0,
            };
            let to_val = parse_f64(&required_option(rest, "--to")?, "--to")?;
            let pre_ms = match find_option(rest, "--pre-ms") {
                Some(raw) => u64::from(parse_u32(&raw, "--pre-ms")?),
                None => 200,
            };
            let step_ms = u64::from(parse_u32(&required_option(rest, "--step-ms")?, "--step-ms")?);
            let post_ms = match find_option(rest, "--post-ms") {
                Some(raw) => u64::from(parse_u32(&raw, "--post-ms")?),
                None => 200,
            };
            let total_ms = pre_ms + step_ms + post_ms;
            let t_step_start = pre_ms as f64 * 1e-3;
            let t_step_end = (pre_ms + step_ms) as f64 * 1e-3;
            let generator = move |t: f64| {
                if t < t_step_start || t >= t_step_end {
                    from_val
                } else {
                    to_val
                }
            };
            if has_flag(rest, "--fast-torque")
                && mode == ControlMode::Current
                && parse_transport(rest)? == TransportKind::Jlink
            {
                run_fast_jlink_waveform(rest, total_ms, generator)
            } else {
                run_portable_waveform(rest, mode, MotionFeedforward::default(), total_ms, generator)
            }
        }
        "sine" => {
            let mode = match find_option(rest, "--mode") {
                Some(raw) => parse_control_mode(&raw)?,
                None => ControlMode::Current,
            };
            let bias = match find_option(rest, "--bias") {
                Some(raw) => parse_f64(&raw, "--bias")?,
                None => 0.0,
            };
            let amplitude = parse_f64(&required_option(rest, "--amplitude")?, "--amplitude")?;
            let freq_hz = parse_f64(&required_option(rest, "--freq-hz")?, "--freq-hz")?;
            if freq_hz <= 0.0 || freq_hz > 500.0 {
                return Err("--freq-hz 须在 (0, 500] Hz 范围内。".into());
            }
            let duration_ms = u64::from(parse_u32(
                &required_option(rest, "--duration-ms")?,
                "--duration-ms",
            )?);
            let ramp_ms = match find_option(rest, "--ramp-ms") {
                Some(raw) => u64::from(parse_u32(&raw, "--ramp-ms")?),
                None => {
                    if bias.abs() > 0.0 {
                        300
                    } else {
                        0
                    }
                }
            };
            let total_ms = ramp_ms + duration_ms + ramp_ms;
            let ramp_s = ramp_ms as f64 * 1e-3;
            let active_s = duration_ms as f64 * 1e-3;
            let generator = move |t: f64| {
                if ramp_s > 0.0 && t < ramp_s {
                    bias * (t / ramp_s)
                } else if t < ramp_s + active_s {
                    let wave_t = t - ramp_s;
                    bias + amplitude * (TAU * freq_hz * wave_t).sin()
                } else if ramp_s > 0.0 {
                    let down_t = (t - ramp_s - active_s).min(ramp_s);
                    bias * (1.0 - down_t / ramp_s)
                } else {
                    0.0
                }
            };
            if has_flag(rest, "--fast-torque")
                && mode == ControlMode::Current
                && parse_transport(rest)? == TransportKind::Jlink
            {
                run_fast_jlink_waveform(rest, total_ms, generator)
            } else {
                run_portable_waveform(rest, mode, MotionFeedforward::default(), total_ms, generator)
            }
        }
        _ => Err(format!(
            "未知 control 子命令“{subcommand}”。可选：disable、reset-fault、reset-target、run、step、sine。"
        )),
    }
}

pub(crate) fn run_commission(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let subcommand = args.first().map(String::as_str).unwrap_or("list");
    let rest = if args.is_empty() { args } else { &args[1..] };
    let is_write = matches!(subcommand, "run" | "restore");
    if !is_write && !matches!(subcommand, "list" | "backup") {
        return Err(format!(
            "未知 commission 子命令“{subcommand}”。可选：list、run、backup、restore。"
        ));
    }
    let mut session = if is_write {
        open_write_session(rest, ControlMode::Current, "rtlink commission")?
    } else {
        open_read_session(rest)?
    };
    let (_, report_opt) = poll_until_sample(session.port.as_mut(), Duration::from_secs(2))?;

    let result = match subcommand {
        "list" => {
            let report = report_opt.ok_or("设备未返回能力状态报告。")?;
            let items: Vec<Value> = CommissioningAction::ALL
                .iter()
                .copied()
                .map(|action| {
                    json!({
                        "id": action_slug(action),
                        "label": action.label(),
                        "supported": report.commissioning.supports(action),
                        "defaultTimeoutS": action.timeout().as_secs()
                    })
                })
                .collect();
            Ok(json!({
                "source": session.source_label,
                "calibrated": report.calibrated,
                "procedures": items
            }))
        }
        "run" => {
            let action = parse_commissioning_action(&required_option(rest, "--action")?)?;
            let timeout_s = match find_option(rest, "--timeout-s") {
                Some(raw) => u64::from(parse_u32(&raw, "--timeout-s")?),
                None => action.timeout().as_secs(),
            };
            session.port.commission(action)?;
            let started = Instant::now();
            let mut saw_active = !action.requires_completion();
            let mut last_percent = -1i32;
            while started.elapsed() < Duration::from_secs(timeout_s) {
                let _ = session.port.poll(0.02);
                if let Some(rep) = session.port.observe() {
                    if rep.faults != 0 {
                        return Err(format!("校准过程中触发设备故障 0x{:08X}。", rep.faults));
                    }
                    if rep.calibration_error != 0 {
                        return Err(format!("校准失败，错误码 {}。", rep.calibration_error));
                    }
                    if rep.calibrating {
                        saw_active = true;
                        let pct = (rep.calibration_progress * 100.0).round() as i32;
                        if pct >= last_percent + 10
                            && let Some(cb) = progress
                        {
                            last_percent = pct;
                            cb(&format!("[{}] 进度 {}%", action.label(), pct));
                        }
                    } else if saw_active && started.elapsed() > Duration::from_millis(300) {
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(20));
            }
            if started.elapsed() >= Duration::from_secs(timeout_s) {
                return Err(format!("{}执行超时（>{timeout_s} s）。", action.label()));
            }
            let saved = if has_flag(rest, "--save") {
                let snap = refresh_parameters(session.port.as_mut())?;
                session.port.parameters(ParameterAction::Save {
                    revision: snap.revision,
                })?;
                let _ = wait_parameters_ready(session.port.as_mut(), Duration::from_secs(8))?;
                true
            } else {
                false
            };
            let after = session.port.observe();
            Ok(json!({
                "status": "completed",
                "action": action_slug(action),
                "label": action.label(),
                "elapsedS": started.elapsed().as_secs_f64(),
                "savedToFlash": saved,
                "report": serialize_report(after)
            }))
        }
        "backup" => {
            let output_path = required_option(rest, "--output")?;
            let key = session.port.calibration_key()?;
            let backup = session
                .port
                .read_calibration()?
                .ok_or("当前设备没有可读取的校准备份记录。")?;
            if let Some(parent) = Path::new(&output_path).parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            std::fs::write(
                &output_path,
                serde_json::to_vec_pretty(&backup).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
            Ok(json!({
                "status": "backed_up",
                "key": key,
                "output": output_path,
                "backup": backup
            }))
        }
        "restore" => {
            let input_path = required_option(rest, "--input")?;
            let bytes = std::fs::read(&input_path).map_err(|error| error.to_string())?;
            let backup: CalibrationBackup =
                serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
            backup.validate()?;
            session.port.restore_calibration(&backup)?;
            Ok(json!({
                "status": "restored",
                "key": backup.key()
            }))
        }
        _ => Err(format!(
            "未知 commission 子命令“{subcommand}”。可选：list、run、backup、restore。"
        )),
    };
    session.close();
    result
}

pub(crate) fn run_sample(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let duration_ms = match find_option(args, "--duration-ms") {
        Some(raw) => u64::from(parse_u32(&raw, "--duration-ms")?),
        None => 1000,
    };
    if duration_ms == 0 || duration_ms > 600_000 {
        return Err("--duration-ms 须在 1～600000 ms 之间。".into());
    }
    let hz = match find_option(args, "--hz") {
        Some(raw) => parse_u32(&raw, "--hz")?,
        None => 1000,
    };
    let hss = has_flag(args, "--hss") || hz > 1000;
    let mut session = open_read_session(args)?;
    let _ = poll_until_sample(session.port.as_mut(), Duration::from_secs(2))?;
    let build_id = session.port.firmware_build();
    let watches = load_watch_variables(args, build_id.as_deref())?;
    if !watches.is_empty() {
        session.port.set_watches(watches.clone());
    }
    session.port.set_high_speed_sampling(hss);
    session.port.set_sample_rate(hz);

    let started = Instant::now();
    let mut last_poll = started;
    let total = Duration::from_millis(duration_ms);
    let stop_after_cal = has_flag(args, "--stop-after-calibration");
    let poll_sleep = session
        .port
        .sampling_poll_interval()
        .unwrap_or_else(|| Duration::from_micros((1_000_000 / hz.clamp(10, 1000)).into()));
    let mut samples = Vec::new();
    let mut origin_us: Option<u32> = None;
    let mut saw_calibrating = false;
    let mut post_cal_deadline: Option<Instant> = None;
    let csv_opt = find_option(args, "--csv");
    let mut flushed_len = 0usize;
    let mut last_flush = started;
    if let Some(csv_path) = &csv_opt {
        write_samples_csv(Path::new(csv_path), &[], &watches)?;
    }

    if let Some(cb) = progress {
        cb(&format!("[采样] 开始采集 {duration_ms} ms @ {hz} Hz (HSS={hss})"));
    }

    while started.elapsed() < total {
        let now = Instant::now();
        let dt = (now - last_poll).as_secs_f64().max(0.0005);
        last_poll = now;
        let single = session.port.poll(dt);
        if let Some(batch) = session.port.take_sample_batch() {
            for mut sample in batch {
                if sample.device_time_us != 0 {
                    let first = *origin_us.get_or_insert(sample.device_time_us);
                    sample.time = sample.device_time_us.wrapping_sub(first) as f64 * 1e-6;
                } else if sample.time == 0.0 {
                    sample.time = started.elapsed().as_secs_f64();
                }
                samples.push(sample);
            }
        } else if let Some(mut sample) = single {
            if sample.device_time_us != 0 {
                let first = *origin_us.get_or_insert(sample.device_time_us);
                sample.time = sample.device_time_us.wrapping_sub(first) as f64 * 1e-6;
            } else {
                sample.time = started.elapsed().as_secs_f64();
            }
            samples.push(sample);
        }
        if stop_after_cal {
            let active_now = session.port.observe().is_some_and(|rep| rep.calibrating)
                || samples.last().is_some_and(|s| {
                    s.variables
                        .iter()
                        .any(|v| v.variable.name.ends_with(".active") && v.value > 0.5)
                });
            if active_now {
                if !saw_calibrating {
                    saw_calibrating = true;
                    if let Some(cb) = progress {
                        cb("[采样] 检测到校准/辨识已启动, 正在全程同步录波");
                    }
                }
                post_cal_deadline = None;
            } else if saw_calibrating {
                let deadline = *post_cal_deadline.get_or_insert_with(|| {
                    if let Some(cb) = progress {
                        cb("[采样] 检测到校准/辨识已结束, 继续采集 2 秒收尾数据");
                    }
                    Instant::now() + Duration::from_secs(2)
                });
                if Instant::now() >= deadline {
                    break;
                }
            }
        }
        if let Some(csv_path) = &csv_opt
            && samples.len() > flushed_len
            && last_flush.elapsed() >= Duration::from_secs(1)
        {
            append_samples_csv(Path::new(csv_path), &samples[flushed_len..], &watches)?;
            flushed_len = samples.len();
            last_flush = Instant::now();
        }
        thread::sleep(poll_sleep);
    }

    let sampling_status = session.port.sampling_status();
    let source = session.source_label.clone();
    session.close();

    if let Some(csv_path) = &csv_opt
        && samples.len() > flushed_len
    {
        append_samples_csv(Path::new(csv_path), &samples[flushed_len..], &watches)?;
    }

    let mut watch_summaries = serde_json::Map::new();
    for watch in &watches {
        watch_summaries.insert(
            watch.name.clone(),
            channel_summary(samples.iter().filter_map(|sample| {
                sample
                    .variables
                    .iter()
                    .find(|item| item.variable.id == watch.id)
                    .map(|item| item.value)
            })),
        );
    }

    Ok(json!({
        "status": "captured",
        "source": source,
        "requestedHz": hz,
        "highSpeed": sampling_status.hss,
        "actualHz": sampling_status.actual_hz,
        "frames": sampling_status.frames,
        "longIntervals": sampling_status.long_intervals,
        "csv": find_option(args, "--csv"),
        "summary": summarize_samples(&samples),
        "watchSummary": watch_summaries
    }))
}
