use super::*;

impl RtlinkDaemonState {
    fn sdo_source(&self) -> &'static str {
        if !self.connected {
            "offline"
        } else if self.external_device.is_some() {
            "device"
        } else if let Some(fsa) = &self.fsa_active {
            if fsa.sdo.failed && fsa.sdo.entries.is_empty() {
                "failed"
            } else {
                "fsa"
            }
        } else if let Some(co) = &self.canopen_active {
            if co.sdo.failed && co.sdo.entries.is_empty() {
                "failed"
            } else {
                "coe"
            }
        } else if let Some(tchl) = &self.tchl_active {
            if tchl.sdo.failed && tchl.sdo.entries.is_empty() {
                "failed"
            } else {
                "coe"
            }
        } else if let Some(huayan) = &self.huayan_active {
            if huayan.sdo.failed && huayan.sdo.entries.is_empty() {
                "failed"
            } else {
                "coe"
            }
        } else if let Some(yita) = &self.yita_active {
            if yita.sdo.failed && yita.sdo.entries.is_empty() {
                "failed"
            } else {
                "coe"
            }
        } else if self.has_canfd_pdo() || self.has_ethercat_pdo() {
            "unsupported"
        } else if !self.has_seqlock_mailbox() {
            "profile"
        } else if sdo::address(&self.profile).is_none() {
            "unsupported"
        } else if self.sdo.failed {
            "failed"
        } else if self.sdo.entries.is_none() {
            "pending"
        } else {
            "firmware"
        }
    }

    fn profile_sdo(&self, entry: &ObjectEntry, source: &str) -> Value {
        let key = entry.key();
        let (min_val, excl_min) = match entry.min {
            Some(lo) if lo > 0.0 && lo < 1e-9 => (json!(0.0), true),
            Some(lo) => (json!(lo), entry.exclusive_min),
            None => (Value::Null, false),
        };
        let max_val = entry
            .max
            .map(|hi| {
                if hi.abs() < 1e-9 {
                    json!(0.0)
                } else {
                    json!(hi)
                }
            })
            .unwrap_or(Value::Null);
        let val = if source == "offline" {
            entry.default_value.as_ref()
        } else {
            self.sdo_values.get(key).or(entry.default_value.as_ref())
        }
        .unwrap_or(&Value::Null);
        let confirmed = source == "profile" && self.sdo.confirmed_objects.contains(key);
        let grp = entry.group.as_deref().unwrap_or("通用");
        let layer = entry.layer.as_deref().unwrap_or("应用");
        let section = entry.section.as_deref().unwrap_or("");
        json!({
            "id": key,
            "name": entry.name,
            "label": entry.display_name(),
            "group": grp,
            "layer": layer,
            "section": section,
            "type": entry.data_type,
            "unit": entry.unit.as_deref().unwrap_or(""),
            "min": min_val,
            "exclusiveMin": excl_min,
            "max": max_val,
            "preview": !confirmed,
            "hidden": entry.hidden,
            "writable": confirmed && entry.writable,
            "options": entry.enum_labels,
            "binding": entry.binding_summary(),
            "index": entry.effective_index().or_else(|| entry.effective_symbol()).unwrap_or("-"),
            "value": val
        })
    }

    pub(super) fn add_objects(&self, snapshot: &mut Value) {
        let source = self.sdo_source();
        let preview = (!self.connected && self.transport == "serial")
            .then(|| external_device::preview_for(&self.serial_settings));
        let mut sdo_entries = if let Some(dev) = &self.external_device {
            dev.sdo_entries()
        } else if let Some(prev) = &preview {
            prev.sdo_entries.clone()
        } else if let Some(fsa) = &self.fsa_active {
            fsa.sdo.entries.clone()
        } else if let Some(co) = &self.canopen_active {
            co.sdo.entries.clone()
        } else if let Some(tchl) = &self.tchl_active {
            tchl.sdo.entries.clone()
        } else if let Some(huayan) = &self.huayan_active {
            huayan.sdo.entries.clone()
        } else if let Some(yita) = &self.yita_active {
            yita.sdo.entries.clone()
        } else if source == "firmware" {
            self.sdo.entries.clone().unwrap_or_default()
        } else {
            self.profile
                .sdo
                .iter()
                .map(|entry| self.profile_sdo(entry, source))
                .collect()
        };
        if self.ethercat_pdo_active && self.ethercat_fsaneo_tuning {
            ethercat_pdo::ensure_fsaneo_tuning_entries(
                &mut sdo_entries,
                self.ethercat_fsaneo_torque_bank,
                &self.sdo_values,
            );
        }
        if source == "firmware"
            && !self.sdo.thermal_models.is_empty()
            && let Some(session) = &self.device_session
        {
            let view = session.thermal_report(&self.sdo.thermal_models, &self.sdo.friction);
            if self.sdo.friction.is_null() {
                snapshot["savedFrictionResult"] = view;
            } else if self.sdo.friction["temperatures"].is_array() {
                snapshot["frictionResult"] = view;
            }
        } else if source == "firmware"
            && self.sdo.friction.is_null()
            && let Some(session) = &self.device_session
            && let Some(report) = session.saved_friction(&sdo_entries)
        {
            snapshot["savedFrictionResult"] = report.clone();
        }
        let pdo = &self.profile.pdo;
        let (txpdo_entries, rxpdo_entries, host_command_entries) =
            if let Some(dev) = &self.external_device {
                (
                    dev.txpdo_entries(),
                    dev.rxpdo_entries(),
                    dev.host_command_entries(),
                )
            } else if let Some(prev) = preview {
                (
                    prev.txpdo_entries,
                    prev.rxpdo_entries,
                    prev.host_command_entries,
                )
            } else if let Some(fsa) = &self.fsa_active {
                (
                    fsa.txpdo_entries.clone(),
                    fsa.rxpdo_entries.clone(),
                    fsa.host_command_entries.clone(),
                )
            } else if let Some(co) = &self.canopen_active {
                (
                    co.txpdo_entries.clone(),
                    co.rxpdo_entries.clone(),
                    co.host_command_entries.clone(),
                )
            } else if let Some(tchl) = &self.tchl_active {
                (
                    tchl.txpdo_entries.clone(),
                    tchl.rxpdo_entries.clone(),
                    tchl.host_command_entries.clone(),
                )
            } else if let Some(huayan) = &self.huayan_active {
                (
                    huayan.txpdo_entries.clone(),
                    huayan.rxpdo_entries.clone(),
                    huayan.host_command_entries.clone(),
                )
            } else if let Some(yita) = &self.yita_active {
                (
                    yita.txpdo_entries.clone(),
                    yita.rxpdo_entries.clone(),
                    yita.host_command_entries.clone(),
                )
            } else {
                (
                    visible_pdos(&pdo.txpdo, "反馈"),
                    visible_pdos(&pdo.rxpdo, "指令"),
                    visible_pdos(&pdo.host_commands, "指令"),
                )
            };

        let elf_symbols: Vec<Value> = self
            .elf_symbols
            .iter()
            .take(300)
            .map(|(name, addr, ty)| {
                json!({
                    "name": name,
                    "address": format!("0x{addr:08X}"),
                    "type": ty
                })
            })
            .collect();

        let watch_variables: Vec<Value> = if !elf_symbols.is_empty() {
            elf_symbols.clone()
        } else {
            txpdo_entries
                .iter()
                .chain(rxpdo_entries.iter())
                .map(|e| {
                    json!({
                        "name": e["label"].as_str().unwrap_or(""),
                        "type": e["type"].as_str().unwrap_or("f32"),
                        "address": e["binding"].as_str().unwrap_or("-")
                    })
                })
                .collect()
        };

        snapshot["sdoSource"] = source.into();
        snapshot["sdoVersion"] = if let Some(dev) = &self.external_device {
            json!([0, dev.sdo_generation()])
        } else if let Some(fsa) = &self.fsa_active {
            json!([0, fsa.sdo.generation])
        } else if let Some(co) = &self.canopen_active {
            json!([0, co.sdo.generation])
        } else if let Some(tchl) = &self.tchl_active {
            json!([0, tchl.sdo.generation])
        } else if let Some(huayan) = &self.huayan_active {
            json!([0, huayan.sdo.generation])
        } else if let Some(yita) = &self.yita_active {
            json!([0, yita.sdo.generation])
        } else {
            json!([self.sdo.boot, self.sdo.revision])
        };
        snapshot["sdoEntries"] = Value::Array(sdo_entries);
        snapshot["txpdoEntries"] = Value::Array(txpdo_entries);
        snapshot["rxpdoEntries"] = Value::Array(rxpdo_entries);
        snapshot["hostCommandEntries"] = Value::Array(host_command_entries);
        snapshot["elfSymbols"] = Value::Array(elf_symbols);
        snapshot["watchVariables"] = Value::Array(watch_variables);
    }
}

fn visible_pdos(entries: &[ObjectEntry], fallback_group: &str) -> Vec<Value> {
    entries
        .iter()
        .filter(|entry| !entry.hidden)
        .map(|entry| {
            json!({
                "id": entry.key(),
                "label": entry.display_name(),
                "group": entry.group.as_deref().unwrap_or(fallback_group),
                "type": entry.data_type,
                "unit": entry.unit.as_deref().unwrap_or(""),
                "format": entry.format,
                "options": entry.enum_labels,
                "binding": entry.binding_summary()
            })
        })
        .collect()
}
