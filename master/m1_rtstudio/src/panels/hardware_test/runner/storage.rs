use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct PowerCycleStage {
    pub key: String,
    pub original_val: f64,
    pub target_val: f64,
    pub device_sn: Option<String>,
    transport: String,
    boot: u64,
    session: i64,
}

pub(super) fn mutation_context(state: &Value, session: i64) -> Result<Value, String> {
    if state["deviceSessionId"].as_i64() != Some(session)
        || state["sdoVersion"]
            .as_array()
            .is_none_or(|v| v.len() != 2 || !v.iter().all(Value::is_u64))
        || state["enabled"] == true
    {
        return Err("设备会话, 使能状态或 SDO 版本已变化, 未写入".into());
    }
    Ok(json!({
        "expectedSessionId":session, "expectedSdoVersion":state["sdoVersion"],
        "expectedEnabled":false, "requireDisabled":true
    }))
}

fn table(state: &Value, allowed: Option<&str>) -> Result<(), String> {
    let entries = state["sdoEntries"]
        .as_array()
        .filter(|items| !items.is_empty())
        .ok_or("缺少 SDO 参数表")?;
    for item in entries.iter().filter(|item| item["writable"] == true) {
        let key = item["id"].as_str().ok_or("SDO 缺少参数编号")?;
        if Some(key) != allowed
            && (item["modified"] == true
                || item["savedValue"].is_null()
                || item["value"] != item["savedValue"])
        {
            return Err(format!("SDO {key} 有未保存或未确认的值, 已阻止覆盖 Flash"));
        }
    }
    Ok(())
}

fn read_flash_values(state: &Value, key: &str) -> Result<(f64, f64), String> {
    table(state, Some(key))?;
    let entry = state["sdoEntries"]
        .as_array()
        .and_then(|items| items.iter().find(|e| e["id"] == key))
        .filter(|e| e["writable"] == true && e["requiresReboot"] != true && e["type"] == "f32")
        .ok_or_else(|| format!("缺少可用的测试参数 {key}"))?;
    let value = entry["value"].as_f64().ok_or("SDO 当前值无效")?;
    let saved = entry["savedValue"].as_f64().ok_or("SDO 保存值无效")?;
    Ok((value, saved))
}

fn same(a: f64, b: f64) -> bool {
    (a as f32).is_finite() && a as f32 == b as f32
}

impl PowerCycleStage {
    fn prepare(
        orch: &SharedOrchestrator,
        d: &SuiteDefaults,
        cancel: &AtomicBool,
        manual: bool,
    ) -> Result<(Self, Value), String> {
        ensure_disabled(orch, cancel)?;
        let full = call_sdo_retry(orch, "sdo.read", json!({}), cancel)?;
        table(&full, None)?;
        let session = full["deviceSessionId"].as_i64().ok_or("缺少设备会话")?;
        let transport = full["transport"].as_str().ok_or("缺少通信方式")?.to_owned();
        let boot = full["sdoVersion"][0]
            .as_u64()
            .filter(|v| *v != 0)
            .ok_or("设备未提供可核验的启动编号")?;
        let entries = full["sdoEntries"]
            .as_array()
            .ok_or("未获取到设备 SDO 参数列表")?;
        let (key, original_val, min_v, max_v, integer) =
            pick_sdo_test_entry(entries, &d.sdo_test_key)?;
        if key != d.sdo_test_key {
            return Err(format!(
                "未找到指定的可写测试参数 {}, 未修改其他参数",
                d.sdo_test_key
            ));
        }
        let target_val = compute_sdo_probe_value(original_val, min_v, max_v, integer, manual)?;
        let device_sn = full["deviceSn"].as_str().map(str::to_owned);
        let stage = Self {
            key,
            original_val,
            target_val,
            device_sn,
            session,
            transport,
            boot,
        };
        Ok((stage, full))
    }

    fn confirm(&self, full: &Value, session: i64, expected: f64) -> Result<(), String> {
        mutation_context(full, session)?;
        let (value, saved) = read_flash_values(full, &self.key)?;
        if !same(value, expected) || !same(saved, expected) {
            return Err(format!(
                "{} 回读不一致: 期望 {expected}, 当前值 {value}, Flash 值 {saved}",
                self.key
            ));
        }
        Ok(())
    }

    fn write_save(
        &self,
        orch: &SharedOrchestrator,
        session: i64,
        full: &Value,
        target: f64,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        let (current, saved) = read_flash_values(full, &self.key)?;
        let mut write = mutation_context(full, session)?;
        let changed;
        let state = if same(current, target) {
            full
        } else {
            write["key"] = json!(self.key);
            write["expectedValue"] = json!(current);
            write["value"] = json!(target);
            changed = call_sdo_retry(orch, "sdo.write", write, cancel)?;
            if !same(read_flash_values(&changed, &self.key)?.0, target) {
                return Err(format!("SDO {} 写入回读不一致, 未保存 Flash", self.key));
            }
            &changed
        };
        if !same(saved, target) {
            call_sdo_retry(orch, "sdo.save", mutation_context(state, session)?, cancel)?;
        }
        let after = refresh(orch, session, cancel)?;
        self.confirm(&after, session, target)
    }

    fn restore(&self, orch: &SharedOrchestrator, session: i64) -> Result<(), String> {
        let cleanup = AtomicBool::new(false);
        let full = refresh(orch, session, &cleanup)?;
        let (value, saved) = read_flash_values(&full, &self.key)?;
        if [value, saved]
            .iter()
            .any(|v| !same(*v, self.original_val) && !same(*v, self.target_val))
        {
            return Err(format!("{} 已被其他操作修改, 未覆盖设备参数", self.key));
        }
        self.write_save(orch, session, &full, self.original_val, &cleanup)
    }

    fn finish<T>(
        &self,
        orch: &SharedOrchestrator,
        session: i64,
        result: Result<T, String>,
    ) -> Result<T, String> {
        match self.restore(orch, session) {
            Ok(()) => result,
            Err(err) => {
                let cause = result.err().map(|e| format!("{e}. ")).unwrap_or_default();
                Err(format!(
                    "{cause}未能核验 {} 已还原为 {}: {err}. 请保持失能并核对 Flash",
                    self.key, self.original_val
                ))
            }
        }
    }

    fn check_reboot(&self, full: &Value, session: i64) -> Result<(), String> {
        if full["sdoVersion"][0].as_u64() == Some(self.boot) {
            return Err("未检测到设备重启, 启动编号未变化".into());
        }
        self.confirm(full, session, self.target_val)
    }
}

fn refresh(orch: &SharedOrchestrator, session: i64, cancel: &AtomicBool) -> Result<Value, String> {
    call_sdo_retry(
        orch,
        "sdo.read",
        json!({"expectedSessionId":session}),
        cancel,
    )
}

pub(super) fn run_sdo_flash_reboot(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let (stage, full) = PowerCycleStage::prepare(orch, d, cancel, false)?;
    let session = stage.session;
    let result = (|| {
        stage.write_save(orch, session, &full, stage.target_val, cancel)?;
        check_cancelled(cancel)?;
        rpc_ok(
            orch,
            "rtlink",
            "device.reboot",
            json!({"expectedSessionId":session}),
        )?;
        sleep_cancellable(
            Duration::from_millis(if stage.transport == "virtual" {
                200
            } else {
                800
            }),
            cancel,
        )?;
        let poll_deadline =
            Instant::now() + Duration::from_secs(if stage.transport == "virtual" { 3 } else { 8 });
        let after = loop {
            check_cancelled(cancel)?;
            match refresh(orch, session, cancel) {
                Ok(doc) if doc["sdoVersion"][0].as_u64() != Some(stage.boot) => break doc,
                Ok(doc) if Instant::now() >= poll_deadline => break doc,
                Err(err) if Instant::now() >= poll_deadline => return Err(err),
                _ => sleep_cancellable(Duration::from_millis(150), cancel)?,
            }
        };
        stage.check_reboot(&after, session)?;
        let readback = read_flash_values(&after, &stage.key)?.0;
        Ok((
            format!(
                "Flash {}: {} → {} → 重启回读 {readback} → 已还原并核验",
                stage.key, stage.original_val, stage.target_val
            ),
            json!({"key":stage.key,"original":stage.original_val,"written":stage.target_val,"readback":readback}),
        ))
    })();
    stage.finish(orch, session, result)
}

pub fn stage_power_cycle_sdo(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(PowerCycleStage, String), String> {
    let (stage, full) = PowerCycleStage::prepare(orch, d, cancel, true)?;
    let session = stage.session;
    let result = stage
        .write_save(orch, session, &full, stage.target_val, cancel)
        .and_then(|_| {
            check_cancelled(cancel)?;
            rpc_ok(
                orch,
                "rtlink",
                "device.disconnect",
                json!({"expectedSessionId":session}),
            )
        });
    if let Err(err) = result {
        return stage.finish(orch, session, Err(err));
    }
    let msg = format!(
        "已保存 {} = {} 并断开连接. 请断电再上电后点击\"重连并核验回读\". 原值为 {}.",
        stage.key, stage.target_val, stage.original_val
    );
    Ok((stage, msg))
}

pub fn verify_power_cycle_sdo(
    orch: &SharedOrchestrator,
    stage: &PowerCycleStage,
    cancel: &AtomicBool,
) -> Result<String, String> {
    check_cancelled(cancel)?;
    let mut fast = rpc_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
    if fast["transport"] != stage.transport {
        return Err("通信方式已改变, 请重新连接原设备".into());
    }
    if fast["connected"] != true {
        rpc_ok(
            orch,
            "rtlink",
            "device.connect",
            json!({"deviceSn":stage.device_sn}),
        )?;
        sleep_cancellable(Duration::from_millis(300), cancel)?;
        fast = ensure_connected(orch)?;
    }
    if fast["transport"] != stage.transport
        || fast["deviceSn"].as_str() != stage.device_sn.as_deref()
        || fast["enabled"] != false
    {
        return Err("设备标识, 通信方式或使能状态不符, 未写入参数".into());
    }
    let session = fast["deviceSessionId"].as_i64().ok_or("缺少设备会话")?;
    let full = refresh(orch, session, cancel)?;
    stage.check_reboot(&full, session)?;
    stage.finish(
        orch,
        session,
        Ok(format!(
            "掉电重连回读一致 ({} = {}), 已还原原值 {} 并核验, 请点击\"通过\"确认.",
            stage.key, stage.target_val, stage.original_val
        )),
    )
}
