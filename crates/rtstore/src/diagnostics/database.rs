use super::{Item, Payload, unix_us};
use rusqlite::{Connection, params};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::{Duration, SystemTime},
};

pub(super) struct Database {
    connection: Connection,
    run_id: String,
    streams: HashMap<(String, u64), i64>,
    variables: HashSet<(i64, u64)>,
}

impl Database {
    pub fn open(
        path: &Path,
        run_id: &str,
        started_us: i64,
        metadata: serde_json::Value,
    ) -> Result<Self, String> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let connection = Connection::open(path).map_err(|e| e.to_string())?;
        connection
            .busy_timeout(Duration::from_secs(5))
            .map_err(|e| e.to_string())?;
        let version: u32 = connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if version > 2 {
            return Err(format!("数据库版本 {version} 高于当前程序支持的版本。"));
        }
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;",
            )
            .map_err(|e| e.to_string())?;
        connection
            .execute_batch(include_str!("schema.sql"))
            .map_err(|e| e.to_string())?;
        let columns: std::collections::HashSet<String> = connection.prepare("PRAGMA table_info(samples)")
            .map_err(|e| e.to_string())?.query_map([], |row| row.get(1))
            .map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        for column in ["command_position_rad", "command_torque_nm"] {
            if !columns.contains(column) {
                connection.execute_batch(&format!("ALTER TABLE samples ADD COLUMN {column} REAL;"))
                    .map_err(|e| e.to_string())?;
            }
        }
        connection.execute_batch("PRAGMA user_version=2;").map_err(|e| e.to_string())?;
        connection
            .execute(
                "INSERT INTO runs(id, started_us, metadata_json) VALUES (?1, ?2, ?3)",
                params![run_id, started_us, metadata.to_string()],
            )
            .map_err(|e| e.to_string())?;
        Ok(Self {
            connection,
            run_id: run_id.into(),
            streams: HashMap::new(),
            variables: HashSet::new(),
        })
    }

    pub fn append(&mut self, items: &[Item], dropped: u64) -> Result<(), String> {
        self.append_transaction(items, dropped)
            .map_err(|e| e.to_string())
    }

    fn append_transaction(&mut self, items: &[Item], dropped: u64) -> rusqlite::Result<()> {
        let tx = self.connection.transaction()?;
        for item in items {
            match &item.payload {
                Payload::Event(event) => {
                    let (message, details) = rtcore::diagnostics::split(&event.message);
                    let level = match event.level {
                        rtcore::EventLevel::Info => "info",
                        rtcore::EventLevel::Success => "success",
                        rtcore::EventLevel::Warning => "warning",
                        rtcore::EventLevel::Error => "error",
                    };
                    tx.prepare_cached("INSERT INTO events(run_id,source,wall_us,monotonic_us,kind,level,message,details,data_json) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)")?
                        .execute(params![self.run_id, item.source, item.wall_us, item.monotonic_us, event.kind, level, message, details.unwrap_or(""), event.data.to_string()])?;
                }
                Payload::Sample(sample) => {
                    let key = (item.source.clone(), sample.session);
                    let stream = if let Some(id) = self.streams.get(&key) {
                        *id
                    } else {
                        tx.execute("INSERT INTO streams(run_id,source,source_session,started_us,started_monotonic_us) VALUES (?1,?2,?3,?4,?5)",
                            params![self.run_id,item.source,sample.session.to_string(),item.wall_us,item.monotonic_us])?;
                        let id = tx.last_insert_rowid();
                        self.streams.insert(key, id);
                        id
                    };
                    let mut variables = Vec::with_capacity(sample.variables.len() * 16);
                    for reading in sample.variables.iter() {
                        if self.variables.insert((stream, reading.variable.id)) {
                            tx.prepare_cached("INSERT INTO variables(stream_id,variable_id,definition_json) VALUES (?1,?2,?3)")?.execute(params![
                                stream, reading.variable.id.to_string(), serde_json::to_string(reading.variable.as_ref()).expect("variable metadata serializes")
                            ])?;
                        }
                        variables.extend_from_slice(&reading.variable.id.to_le_bytes());
                        variables.extend_from_slice(&reading.value.to_le_bytes());
                    }
                    let channels: Vec<u8> = sample
                        .channels
                        .iter()
                        .flat_map(|v| v.to_le_bytes())
                        .collect();
                    tx.prepare_cached("INSERT INTO samples(stream_id,time_s,wall_us,monotonic_us,device_sequence,device_time_us,iq_a,speed_rpm,target_rpm,bus_v,motor_position_rad,output_position_rad,position_rad,electromagnetic_torque_nm,load_torque_nm,inverter_temperature_c,motor_temperature_c,temperature_protection,temperature_warnings,command_speed_rpm,command_iq_a,command_mode,command_controlword,command_sequence,command_live,variables_le,channels_le,command_position_rad,command_torque_nm) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29)")?
                        .execute(params![stream,sample.time,item.wall_us,item.monotonic_us,sample.device_sequence,sample.device_time_us,
                            finite(sample.iq_a),finite(sample.speed_rpm),finite(sample.target_rpm),finite(sample.bus_v),finite(sample.motor_position_rad),finite(sample.output_position_rad),
                            sample.position_rad.and_then(finite),sample.electromagnetic_torque_nm.and_then(finite),sample.load_torque_nm.and_then(finite),sample.inverter_temperature_c.and_then(finite),sample.motor_temperature_c.and_then(finite),
                            sample.temperature_protection,sample.temperature_warnings,sample.command_speed_rpm.and_then(finite),sample.command_iq_a.and_then(finite),sample.command_mode,sample.command_controlword,sample.command_sequence,sample.command_live,variables,channels,sample.command_position_rad.and_then(finite),sample.command_torque_nm.and_then(finite)])?;
                }
            }
        }
        tx.execute(
            "UPDATE runs SET dropped_items=?1 WHERE id=?2",
            params![dropped.min(i64::MAX as u64) as i64, self.run_id],
        )?;
        tx.commit()
    }

    pub fn finish(&self, dropped: u64) -> Result<(), String> {
        self.connection
            .execute(
                "UPDATE runs SET ended_us=?1,dropped_items=?2 WHERE id=?3",
                params![
                    unix_us(SystemTime::now()),
                    dropped.min(i64::MAX as u64) as i64,
                    self.run_id
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}
