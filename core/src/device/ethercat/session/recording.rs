use super::{Command, Snapshot};
use crate::{EventLevel, SessionEvent};
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn statistics(s: &Snapshot) -> Value {
    json!({"connected":s.connected,"running":s.running,"cycles":s.cycles,"cycle_us":s.cycle_us,
        "frames":s.exchange_stats.frames,"incomplete":s.exchange_stats.incomplete,"recovered":s.exchange_stats.recovered,
        "slave":s.selected,"actual_hz":s.cycle_stats.actual_hz,
        "feedback_updates":s.cycle_stats.feedback_updates,"feedback_hz":s.cycle_stats.feedback_hz,
        "missed_deadlines":s.cycle_stats.missed_deadlines,"max_exchange_us":s.cycle_stats.max_exchange_us,
        "max_interval_us":s.cycle_stats.max_interval_us,"max_lateness_us":s.cycle_stats.max_lateness_us,
        "max_transport_us":s.cycle_stats.max_transport_us,"max_recording_us":s.cycle_stats.max_recording_us,
        "max_publish_us":s.cycle_stats.max_publish_us,"max_command_us":s.cycle_stats.max_command_us})
}

pub(super) fn command(command: &Command, state: &Snapshot) -> Option<SessionEvent> {
    let (name, args) = match command {
        Command::Runtime(..) | Command::SharedRead { .. } | Command::SharedWrite { .. } => {
            return None;
        }
        Command::SetVariables(variables) => (
            "monitor_variables",
            json!({"variables":variables.iter().map(Arc::as_ref).collect::<Vec<_>>()}),
        ),
        Command::Scan(interface) => ("scan", json!({"interface":interface})),
        Command::Disconnect => ("disconnect", json!({})),
        Command::Start {
            slave,
            description,
            cycle_us,
            dc,
        } => (
            "start",
            json!({"slave":slave,"description":format!("{description:?}"),"cycle_us":cycle_us,"dc":dc}),
        ),
        Command::Stop => ("stop", json!({})),
        Command::Outputs(values) => ("pdo_outputs", json!({"values":values})),
        Command::Read { slave, index, sub } => {
            ("sdo_read", json!({"slave":slave,"index":index,"sub":sub}))
        }
        Command::Write {
            slave,
            index,
            sub,
            data,
        } => (
            "sdo_write",
            json!({"slave":slave,"index":index,"sub":sub,"data":data}),
        ),
        Command::Drive(action) => ("drive", json!({"action":format!("{action:?}")})),
        Command::StationAlias { expected, value } => (
            if value.is_some() {
                "station_alias_write"
            } else {
                "station_alias_read"
            },
            json!({"slave":expected,"value":value}),
        ),
        Command::EnableControl(mode) => ("enable_control", json!({"mode":format!("{mode:?}")})),
        Command::Target(target) => {
            let code = state
                .rx
                .entries
                .iter()
                .find(|entry| entry.index == 0x6060)
                .and_then(|entry| entry.read(&state.outputs).ok())
                .and_then(|value| value.parse::<i8>().ok());
            let mode =
                if code == Some(10) && state.profile != crate::ethercat::profile::Kind::AbdFoc {
                    Some(crate::ethercat::profile::ControlMode::Torque)
                } else {
                    code.and_then(crate::ControlMode::from_code)
                        .map(crate::ethercat::profile::ControlMode::from_runtime)
                };
            let unit = crate::ethercat::profile::controls(state.profile, &state.rx, &state.tx)
                .into_iter()
                .find(|control| Some(control.mode) == mode)
                .map(|control| {
                    if control
                        .mode
                        .runtime_mode()
                        .is_some_and(|mode| mode.effort_target())
                    {
                        crate::ethercat::device::report(state)
                            .control_modes
                            .effort_unit()
                    } else {
                        control.unit
                    }
                });
            (
                "target",
                json!({"value":target,"unit":unit,"mode_code":code}),
            )
        }
        Command::SetTelemetry(mappings) => (
            "telemetry_mapping",
            json!({"mappings":format!("{mappings:?}")}),
        ),
        Command::Update {
            interface,
            expected,
            path,
            expected_sha256,
            ..
        } => (
            "firmware_update",
            json!({"interface":interface,"device":format!("{expected:?}"),"path":path,"sha256":expected_sha256}),
        ),
        Command::CheckUpdate(receipt) => ("check_update", json!({"receipt":receipt})),
        Command::Shutdown => ("shutdown", json!({})),
    };
    Some(SessionEvent::new(
        "ethercat_operation",
        EventLevel::Info,
        name,
        json!({"phase":"requested","arguments":args}),
    ))
}
