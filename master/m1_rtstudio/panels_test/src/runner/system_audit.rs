use super::*;
use crate::spec::SuiteDefaults;
use rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS;

pub(super) fn run_sched_foc_isr_timing(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    let _ = orch.call("rtlink", "diagnostics.reset_profiling", json!({}));
    let ev_before = orch
        .call("rtlink", "diagnostics.events", json!({"domain": "isr"}))
        .unwrap_or(Value::Null);
    let baseline_isr_seq = ev_before["eventLog"]["isrLatestSeq"]
        .as_u64()
        .unwrap_or_else(|| {
            ev_before["eventLog"]["events"]
                .as_array()
                .and_then(|arr| arr.iter().filter_map(|e| e["sequence"].as_u64()).max())
                .unwrap_or(0)
        });
    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, d.max_low_velocity_current_a)?;
    drive.target(0.0)?;
    sleep_cancellable(
        Duration::from_secs_f64(d.duration_for("sched_foc_isr_timing", 0.6).max(0.35)),
        cancel,
    )?;
    let full = call_ok(orch, "rtlink", "device.query", json!({"view": "full"}))?;
    let prof_doc = orch
        .call("rtlink", "diagnostics.profiling", json!({}))
        .unwrap_or(Value::Null);
    let ev_doc = orch
        .call("rtlink", "diagnostics.events", json!({"domain": "isr"}))
        .unwrap_or(Value::Null);
    drive.disable()?;

    let mut max_pct = 0.0_f64;
    let mut isr_calls = 0u64;
    let mut checked_source = "timing";

    if let Some(timing) = full["diagnostics"]["sample"]["timing"].as_object() {
        let overruns = timing.get("overruns").and_then(Value::as_u64).unwrap_or(0);
        if overruns > 0 {
            return Err(format!("FOC 中断时序检测到周期超限 (overruns={overruns})"));
        }
        let peak_us = timing
            .get("windowMaxUs")
            .or_else(|| timing.get("maximumUs"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let budget_us = timing
            .get("budgetUs")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        isr_calls = timing.get("samples").and_then(Value::as_u64).unwrap_or(0);
        if budget_us > 0.0 && peak_us > 0.0 {
            max_pct = (peak_us / budget_us) * 100.0;
            if max_pct > d.max_isr_budget_pct {
                return Err(format!(
                    "FOC 中断峰值耗时占比超限: {max_pct:.1}% ({peak_us:.2}/{budget_us:.1} us) > {:.0}%",
                    d.max_isr_budget_pct
                ));
            }
        }
    }

    if prof_doc["profiling"]["enabled"] == true
        && let Some(mods) = prof_doc["profiling"]["modules"].as_array()
    {
        checked_source = "profiler";
        for m in mods.iter().filter(|m| m["domain"] == "isr") {
            let key = m["key"].as_str().unwrap_or("isr");
            let overruns = m["overruns"].as_u64().unwrap_or(0);
            if overruns > 0 {
                return Err(format!("FOC 中断模块 {key} 发生超时: overruns={overruns}"));
            }
            if key == "isr.total" {
                isr_calls = m["calls"].as_u64().unwrap_or(isr_calls);
                let max_us = m["maxUs"].as_f64().unwrap_or(0.0);
                let budget_us = m["budgetUs"].as_f64().unwrap_or(0.0);
                if budget_us > 0.0 {
                    let pct = (max_us / budget_us) * 100.0;
                    max_pct = max_pct.max(pct);
                    if pct > d.max_isr_budget_pct {
                        return Err(format!(
                            "FOC isr.total 峰值占比超限: {pct:.1}% ({max_us:.2}/{budget_us:.1} us) > {:.0}%",
                            d.max_isr_budget_pct
                        ));
                    }
                }
            }
        }
    }

    if ev_doc["eventLog"]["enabled"] == true
        && let Some(events) = ev_doc["eventLog"]["events"].as_array()
    {
        for ev in events {
            let seq = ev["sequence"].as_u64().unwrap_or(0);
            if seq <= baseline_isr_seq {
                continue;
            }
            let kind = ev["kind"].as_str().unwrap_or("");
            if matches!(kind, "timing_overrun" | "isr_fault") {
                return Err(format!(
                    "ISR 事件日志记录到时序/中断异常: {} ({})",
                    ev["label"].as_str().unwrap_or(kind),
                    ev["summary"].as_str().unwrap_or("")
                ));
            }
        }
    }

    let detail = if max_pct > 0.0 {
        format!("FOC 中断峰值预算占比={max_pct:.1}%, overruns=0, 采样计数={isr_calls}")
    } else {
        format!("FOC 闭环运行零周期超时, 零中断异常 ({checked_source})")
    };
    let metrics = json!({
        "source": checked_source,
        "peakBudgetPct": (max_pct * 100.0).round() / 100.0,
        "calls": isr_calls,
        "overruns": 0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_sched_periodic_tasks(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    let _drive = Drive::idle(orch, cancel)?;
    let full1 = call_ok(orch, "rtlink", "device.query", json!({"view": "full"}))?;
    let dur = d.duration_for("sched_periodic_tasks", 0.5).max(0.3);
    sleep_cancellable(Duration::from_secs_f64(dur), cancel)?;
    let full2 = call_ok(orch, "rtlink", "device.query", json!({"view": "full"}))?;
    let prof_doc = orch
        .call("rtlink", "diagnostics.profiling", json!({}))
        .unwrap_or(Value::Null);

    let bg_skip1 = full1["diagnostics"]["sample"]["cpu"]["backgroundSkipped"]
        .as_u64()
        .unwrap_or(0);
    let bg_skip2 = full2["diagnostics"]["sample"]["cpu"]["backgroundSkipped"]
        .as_u64()
        .unwrap_or(0);
    let comm_skip1 = full1["diagnostics"]["sample"]["cpu"]["communicationSkipped"]
        .as_u64()
        .unwrap_or(0);
    let comm_skip2 = full2["diagnostics"]["sample"]["cpu"]["communicationSkipped"]
        .as_u64()
        .unwrap_or(0);
    if bg_skip2 > bg_skip1 {
        return Err(format!(
            "后台周期调度发生跳帧: backgroundSkipped +{}",
            bg_skip2 - bg_skip1
        ));
    }
    if comm_skip2 > comm_skip1 {
        return Err(format!(
            "通信服务调度发生跳帧: communicationSkipped +{}",
            comm_skip2 - comm_skip1
        ));
    }

    let mut active_tasks = 0usize;
    if prof_doc["profiling"]["enabled"] == true
        && let Some(mods) = prof_doc["profiling"]["modules"].as_array()
    {
        for m in mods.iter().filter(|m| m["domain"] == "background") {
            let key = m["key"].as_str().unwrap_or("task");
            let overruns = m["overruns"].as_u64().unwrap_or(0);
            if overruns > 0 {
                return Err(format!("后台周期任务 {key} 发生超时: overruns={overruns}"));
            }
            if m["calls"].as_u64().unwrap_or(0) > 0 {
                active_tasks += 1;
            }
        }
    }

    let busy_bp = full2["diagnostics"]["sample"]["cpu"]["backgroundBusyBp"]
        .as_u64()
        .unwrap_or(0);
    let busy_pct = busy_bp as f64 / 100.0;
    let detail = if active_tasks > 0 {
        format!("活跃后台周期任务 {active_tasks} 项零超时, 后台负载 {busy_pct:.1}%, 零跳帧")
    } else {
        format!("后台负载 {busy_pct:.1}%, backgroundSkipped=0, communicationSkipped=0")
    };
    let metrics = json!({
        "activeBackgroundTasks": active_tasks,
        "backgroundBusyPct": busy_pct,
        "backgroundSkippedDelta": 0,
        "communicationSkippedDelta": 0,
    });
    Ok((detail, metrics))
}

fn check_pdo_switches_tuning(
    orch: &SharedOrchestrator,
    cancel: &AtomicBool,
) -> Result<Vec<String>, String> {
    struct TuningGuard<'a> {
        orch: &'a SharedOrchestrator,
        velocity_kp: Option<f64>,
    }
    impl Drop for TuningGuard<'_> {
        fn drop(&mut self) {
            if let Some(orig) = self.velocity_kp.take() {
                let _ = self.orch.call(
                    "rtlink",
                    "pdo.tune",
                    json!({"values": {"velocity_kp": orig}}),
                );
            }
        }
    }

    call_ok(
        orch,
        "rtlink",
        "pdo.write",
        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
    )?;
    let fast = call_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
    let mut notes = Vec::new();
    let mut guard = TuningGuard {
        orch,
        velocity_kp: None,
    };

    if fast["pdoTuningSupported"] == true {
        let orig = fast["rxpdoValues"]["velocity_kp"]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.8);
        let probe = if orig + 0.25 <= 50.0 {
            orig + 0.25
        } else {
            (orig - 0.25).max(0.1)
        };
        guard.velocity_kp = Some(orig);
        call_ok(
            orch,
            "rtlink",
            "pdo.tune",
            json!({"values": {"velocity_kp": probe}}),
        )?;
        sleep_cancellable(Duration::from_millis(80), cancel)?;
        call_ok(
            orch,
            "rtlink",
            "pdo.tune",
            json!({"values": {"velocity_kp": orig}}),
        )?;
        guard.velocity_kp = None;
        notes.push("PDO在线调参".into());
    }
    if notes.is_empty() {
        notes.push("RxPDO指令回显".into());
    }
    Ok(notes)
}

pub(super) fn run_comm_pdo_link(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    ensure_connected(orch)?;
    ensure_disabled(orch, cancel)?;
    let dur = d.duration_for("comm_pdo_link", 0.5);
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut fast = Value::Null;
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        fast = call_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
        let hz = fast["actualSampleHz"].as_f64().unwrap_or(0.0);
        if hz >= d.min_sample_hz && fast["txpdoValues"].is_object() {
            break;
        }
        sleep_cancellable(Duration::from_millis(50), cancel)?;
    }

    let hold_deadline = Instant::now() + Duration::from_secs_f64(dur);
    let mut min_hz = fast["actualSampleHz"].as_f64().unwrap_or(0.0);
    let mut sum_hz = min_hz;
    let mut hz_count = 1usize;
    let mut min_ch = fast["txpdoValues"].as_object().map_or(0, |m| m.len());
    while Instant::now() < hold_deadline {
        check_cancelled(cancel)?;
        sleep_cancellable(Duration::from_millis(50), cancel)?;
        fast = call_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
        if fast["connected"] != true {
            return Err("PDO 持续校验期间设备已断开连接".into());
        }
        let cur_hz = fast["actualSampleHz"].as_f64().unwrap_or(0.0);
        let cur_ch = fast["txpdoValues"].as_object().map_or(0, |m| m.len());
        min_hz = min_hz.min(cur_hz);
        sum_hz += cur_hz;
        hz_count += 1;
        min_ch = min_ch.min(cur_ch);
    }

    let hz = sum_hz / hz_count as f64;
    let transport = fast["transport"].as_str().unwrap_or("unknown");
    let ch_count = min_ch;
    if min_hz < d.min_sample_hz {
        return Err(format!(
            "实时采样率偏低: 最低 {min_hz:.1} Hz (均值 {hz:.1} Hz) < {:.0} Hz",
            d.min_sample_hz
        ));
    }
    if ch_count < 3 {
        return Err(format!("TxPDO 遥测通道数不足: {ch_count}"));
    }

    let checked = check_pdo_switches_tuning(orch, cancel)?;
    let tr_disp = transport_label(transport);
    let detail = format!(
        "{tr_disp}, {hz:.0} Hz (持续 {dur:.1} s), TxPDO {ch_count} 通道, {}",
        checked.join(" / ")
    );
    let metrics = json!({
        "transport": transport,
        "durationS": dur,
        "sampleHz": (hz * 10.0).round() / 10.0,
        "txpdoChannels": ch_count,
        "checked": checked,
    });
    Ok((detail, metrics))
}

pub(super) fn run_comm_sdo_fast(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let fast = ensure_connected(orch)?;
    let transport = fast["transport"].as_str().unwrap_or("unknown").to_owned();
    ensure_disabled(orch, cancel)?;
    let session = fast["deviceSessionId"].as_i64().ok_or("缺少设备会话")?;
    let full = call_sdo_retry(
        orch,
        "sdo.read",
        json!({"silent": true, "expectedSessionId": session}),
        cancel,
    )?;
    let context = mutation_context(&full, session)?;
    let entries = full["sdoEntries"]
        .as_array()
        .filter(|arr| !arr.is_empty())
        .ok_or("未获取到设备 SDO 参数列表")?;
    for entry in entries {
        if entry["value"].is_null() {
            let id = entry["id"].as_str().unwrap_or("unknown");
            return Err(format!("SDO 参数 {id} 缺少有效值"));
        }
    }

    let (key, orig, min_v, max_v, is_int) = pick_sdo_test_entry(entries, &d.sdo_test_key)?;
    let probe = compute_sdo_probe_value(orig, min_v, max_v, is_int, false)?;
    let after_write = call_sdo_retry(
        orch,
        "sdo.write",
        probe_write_params(&context, &key, orig, probe),
        cancel,
    )?;
    let ctx_after = mutation_context(&after_write, session)?;
    let cleanup = AtomicBool::new(false);
    let readback = find_sdo_value(&after_write, &key).unwrap_or(f64::NAN);
    let after_restore = call_sdo_retry(
        orch,
        "sdo.write",
        probe_write_params(&ctx_after, &key, readback, orig),
        &cleanup,
    )?;
    if !sdo_readback_matches(readback, probe, orig, false, is_int, true) {
        return Err(format!(
            "SDO 快速抽检 {key} 回读不一致: 写入 {probe}, 读回 {readback}"
        ));
    }
    let restored = find_sdo_value(&after_restore, &key).unwrap_or(f64::NAN);
    if !sdo_readback_matches(restored, orig, orig, false, is_int, false) {
        return Err(format!(
            "SDO 快速抽检 {key} 还原不一致: 原值 {orig}, 读回 {restored}"
        ));
    }

    let detail = format!(
        "{}, SDO 全表 {} 项合法, 抽检 {key} ({} → {} → {}) 通过",
        transport_label(&transport),
        entries.len(),
        format_sdo_value(orig, is_int),
        format_sdo_value(probe, is_int),
        format_sdo_value(restored, is_int),
    );
    let metrics = json!({
        "transport": transport,
        "entryCount": entries.len(),
        "probedKey": key,
        "original": orig,
        "probed": probe,
    });
    Ok((detail, metrics))
}

pub(super) fn run_comm_sdo_defense(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let (base_detail, mut metrics) = run_comm_sdo_exhaustive(orch, cancel)?;
    let fast = ensure_connected(orch)?;
    let session = fast["deviceSessionId"].as_i64().ok_or("缺少设备会话")?;
    let full = call_sdo_retry(
        orch,
        "sdo.read",
        json!({"silent": true, "expectedSessionId": session}),
        cancel,
    )?;
    let entries = full["sdoEntries"]
        .as_array()
        .ok_or("未获取到设备 SDO 参数列表")?;

    let (oob_key, oob_orig, min_v, max_v, _) = pick_sdo_test_entry(entries, &d.sdo_test_key)?;
    let span_v = (max_v - min_v).abs().max(10.0);
    let over_max = max_v + span_v + 100.0;
    let under_min = min_v - span_v - 100.0;
    let ctx = mutation_context(&full, session)?;
    if call_ok(
        orch,
        "rtlink",
        "sdo.write",
        probe_write_params(&ctx, &oob_key, oob_orig, over_max),
    )
    .is_ok()
    {
        return Err(format!(
            "SDO 越界防御失败: {oob_key} 接受了超上限非法写入 ({over_max} > max {max_v})"
        ));
    }
    if call_ok(
        orch,
        "rtlink",
        "sdo.write",
        probe_write_params(&ctx, &oob_key, oob_orig, under_min),
    )
    .is_ok()
    {
        return Err(format!(
            "SDO 越界防御失败: {oob_key} 接受了低于下限非法写入 ({under_min} < min {min_v})"
        ));
    }

    let mut enabled_guard_checked = false;
    if let Some(protected) = entries.iter().find(|e| {
        e["writable"] == true
            && e["requiresDisabled"] == true
            && e["requiresReboot"] != true
            && sdo_entry_numeric(e).is_some()
    }) && let Some(pkey) = protected["id"].as_str()
        && let Some(porig) = sdo_entry_numeric(protected)
    {
        let is_bool = protected["type"] == "bool";
        let is_int = is_bool || protected["integer"] == true;
        let pmin = protected["min"].as_f64().unwrap_or(0.0);
        let pmax = protected["max"].as_f64().unwrap_or(1.0);
        if let Some(&cand) = sdo_probe_candidates(porig, pmin, pmax, is_bool, is_int).first() {
            let mut drive = Drive::idle(orch, cancel)?;
            drive.enable(9, d.max_low_velocity_current_a)?;
            let attempt = call_ok(
                orch,
                "rtlink",
                "sdo.write",
                json!({
                    "expectedSessionId": session,
                    "key": pkey,
                    "value": cand,
                    "silent": true
                }),
            );
            drive.disable()?;
            if attempt.is_ok() {
                return Err(format!(
                    "SDO 使能写保护失效: 驱动使能运行态成功改写了需停机参数 {pkey}"
                ));
            }
            enabled_guard_checked = true;
        }
    }

    metrics["outOfBoundsRejected"] = json!(true);
    metrics["enabledWriteProtected"] = json!(enabled_guard_checked);
    let guard_note = if enabled_guard_checked {
        ", 越界与使能态写保护 100% 拦截"
    } else {
        ", 越界非法写入 100% 拦截"
    };
    Ok((format!("{base_detail}{guard_note}"), metrics))
}

fn run_comm_sdo_exhaustive(
    orch: &SharedOrchestrator,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let fast = ensure_connected(orch)?;
    let transport = fast["transport"].as_str().unwrap_or("unknown").to_owned();
    ensure_disabled(orch, cancel)?;
    let session = fast["deviceSessionId"].as_i64().ok_or("缺少设备会话")?;
    let refresh = json!({"silent": true, "expectedSessionId": session});
    let full = call_sdo_retry(orch, "sdo.read", refresh.clone(), cancel)?;
    let mut context = mutation_context(&full, session)?;
    let entries = full["sdoEntries"]
        .as_array()
        .ok_or("未获取到设备 SDO 参数列表")?;
    let entry_count = entries.len();
    if entry_count == 0 {
        return Err("设备 SDO 参数字典为空".into());
    }

    struct WritableTarget {
        key: String,
        original: f64,
        min_v: f64,
        max_v: f64,
        is_bool: bool,
        is_integer: bool,
    }

    let mut readonly_count = 0usize;
    let mut reboot_skipped_count = 0usize;
    let mut targets = Vec::new();
    for entry in entries {
        if entry["writable"] != true {
            if entry["value"].is_null() {
                let id = entry["id"].as_str().unwrap_or("unknown");
                return Err(format!("只读 SDO 参数 {id} 缺少有效值"));
            }
            readonly_count += 1;
            continue;
        }
        if entry["requiresReboot"] == true {
            reboot_skipped_count += 1;
            continue;
        }
        let key = entry["id"].as_str().ok_or("可写 SDO 参数缺少编号")?;
        let Some(original) = sdo_entry_numeric(entry) else {
            return Err(format!("可写 SDO 参数 {key} 当前值无效"));
        };
        let is_bool = entry["type"].as_str() == Some("bool");
        let is_integer = is_bool || entry["integer"] == true;
        let min_v = entry["min"]
            .as_f64()
            .or(is_bool.then_some(0.0))
            .ok_or("缺少 SDO 参数下限")?;
        let max_v = entry["max"]
            .as_f64()
            .or(is_bool.then_some(1.0))
            .ok_or("缺少 SDO 参数上限")?;
        if !valid_sdo_range(original, min_v, max_v) || (is_integer && original.fract() != 0.0) {
            return Err(format!("SDO {key} 参数范围或原值无效"));
        }
        targets.push(WritableTarget {
            key: key.to_owned(),
            original,
            min_v,
            max_v,
            is_bool,
            is_integer,
        });
    }

    let writable_count = targets.len();
    if writable_count == 0 {
        return Err("设备 SDO 表中无可用可写参数".into());
    }

    let mut tested_count = 0usize;
    let mut constrained_count = 0usize;
    for target in &targets {
        check_cancelled(cancel)?;
        let candidates = sdo_probe_candidates(
            target.original,
            target.min_v,
            target.max_v,
            target.is_bool,
            target.is_integer,
        );
        let mut probed = false;
        for cand in candidates {
            check_cancelled(cancel)?;
            let write_res = call_sdo_retry(
                orch,
                "sdo.write",
                probe_write_params(&context, &target.key, target.original, cand),
                cancel,
            );
            let after_write = match write_res {
                Ok(resp) => resp,
                Err(err) if is_sdo_constraint_rejection(&err) => continue,
                Err(err) => return Err(format!("写入 SDO {} 失败: {err}", target.key)),
            };

            let context_after = mutation_context(&after_write, session)?;
            let cleanup = AtomicBool::new(false);
            let Some(readback) = find_sdo_value(&after_write, &target.key) else {
                let _ = call_sdo_retry(
                    orch,
                    "sdo.write",
                    probe_write_params(&context_after, &target.key, cand, target.original),
                    &cleanup,
                );
                return Err(format!(
                    "无法核验 SDO {} 的回读, 已尝试还原原值 {}",
                    target.key, target.original
                ));
            };
            let matched = sdo_readback_matches(
                readback,
                cand,
                target.original,
                target.is_bool,
                target.is_integer,
                true,
            );
            let after_restore = call_sdo_retry(
                orch,
                "sdo.write",
                probe_write_params(&context_after, &target.key, readback, target.original),
                &cleanup,
            )
            .map_err(|err| format!("还原 SDO {} 为 {} 失败: {err}", target.key, target.original))?;
            context = mutation_context(&after_restore, session)?;
            if !matched {
                return Err(format!(
                    "SDO {} 回读不一致: 原值 {}, 写入 {}, 读回 {}",
                    target.key, target.original, cand, readback
                ));
            }
            let restored = find_sdo_value(&after_restore, &target.key)
                .ok_or_else(|| format!("还原后找不到参数 {}", target.key))?;
            if !sdo_readback_matches(
                restored,
                target.original,
                target.original,
                target.is_bool,
                target.is_integer,
                false,
            ) {
                return Err(format!(
                    "SDO {} 还原不一致: 期望 {}, 读回 {}",
                    target.key,
                    format_sdo_value(target.original, target.is_integer),
                    format_sdo_value(restored, target.is_integer),
                ));
            }
            tested_count += 1;
            probed = true;
            break;
        }
        if !probed {
            constrained_count += 1;
        }
    }

    if tested_count == 0 {
        return Err("设备 SDO 表中没有可完成读写校验的参数".into());
    }

    let final_full = call_sdo_retry(orch, "sdo.read", refresh, cancel)?;
    mutation_context(&final_full, session)?;
    let final_entries = final_full["sdoEntries"]
        .as_array()
        .filter(|arr| arr.len() == entry_count)
        .ok_or("还原后 SDO 参数表缺失或数量变化")?;
    let restored_map: BTreeMap<_, _> = final_entries
        .iter()
        .filter_map(|e| Some((e["id"].as_str()?, sdo_entry_numeric(e)?)))
        .collect();
    for target in &targets {
        if !restored_map
            .get(target.key.as_str())
            .is_some_and(|current| {
                sdo_readback_matches(
                    *current,
                    target.original,
                    target.original,
                    target.is_bool,
                    target.is_integer,
                    false,
                )
            })
        {
            return Err(format!(
                "最终回读未能确认 SDO {} 已还原为 {}",
                target.key, target.original
            ));
        }
    }

    let tr_disp = transport_label(&transport);
    let detail = if constrained_count == 0 {
        format!(
            "{tr_disp}, SDO 全量 {entry_count} 项零串扰 ({tested_count}/{writable_count} 项读写还原, 只读 {readonly_count} 项)"
        )
    } else {
        format!(
            "{tr_disp}, SDO 全量 {entry_count} 项零串扰 ({tested_count}/{writable_count} 项读写还原, {constrained_count} 项组合约束跳过)"
        )
    };
    let metrics = json!({
        "transport": transport,
        "entryCount": entry_count,
        "writableCount": writable_count,
        "testedCount": tested_count,
        "constrainedCount": constrained_count,
        "rebootSkippedCount": reboot_skipped_count,
        "readonlyCount": readonly_count,
    });
    Ok((detail, metrics))
}

pub(super) fn run_comm_watchdog_timeout(
    orch: &SharedOrchestrator,
    d: &SuiteDefaults,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let mut drive = Drive::idle(orch, cancel)?;
    drive.enable(9, d.max_low_velocity_current_a)?;
    drive.target(0.0)?;
    sleep_cancellable(Duration::from_millis(80), cancel)?;

    let pause_ms = 380u64;
    let started = Instant::now();
    call_ok(
        orch,
        "rtlink",
        "device.pause_keepalive",
        json!({"pauseMs": pause_ms}),
    )?;

    let deadline = Instant::now() + Duration::from_millis(1200);
    let mut tripped_ms = None;
    while Instant::now() < deadline {
        check_cancelled(cancel)?;
        let fast = call_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
        if fast["enabled"] == false {
            tripped_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    let remain = Duration::from_millis(pause_ms + 60).saturating_sub(started.elapsed());
    if !remain.is_zero() {
        sleep_cancellable(remain, cancel)?;
    }
    let _ = orch.call("rtlink", "device.disable", json!({}));
    let post = call_ok(orch, "rtlink", "device.query", json!({"view": "fast"}))?;
    let sw = post["txpdoValues"]["statusword"].as_f64().unwrap_or(0.0) as u16;
    if (sw & 0x0008) != 0 || post["statusSummary"]["state"] == "fault" {
        let _ = orch.call("rtlink", "device.clear_fault", json!({}));
        sleep_cancellable(Duration::from_millis(180), cancel)?;
    }
    drive.disable()?;

    let Some(ms) = tripped_ms else {
        return Err("中断指令续租后固件未在超时窗口内自动撤销使能关断 PWM".into());
    };
    let detail = format!("停发心跳 {ms:.0} ms 后固件自动撤销使能关断 PWM, 重握手恢复就绪");
    let metrics = json!({
        "pauseMs": pause_ms,
        "autoDisableLatencyMs": (ms * 10.0).round() / 10.0,
    });
    Ok((detail, metrics))
}

pub(super) fn run_fault_words_thresholds(
    orch: &SharedOrchestrator,
    cancel: &AtomicBool,
) -> Result<(String, Value), String> {
    let fast = ensure_connected(orch)?;
    let _drive = Drive::idle(orch, cancel)?;
    let session = fast["deviceSessionId"].as_i64().ok_or("缺少设备会话")?;
    let full = call_sdo_retry(
        orch,
        "sdo.read",
        json!({"expectedSessionId": session, "silent": true}),
        cancel,
    )?;

    let fault_words = fast["statusSummary"]["faultWords"]
        .as_array()
        .filter(|w| w.len() == FAULT_WORD_SIGNAL_IDS.len())
        .ok_or("缺少完整的 6 组故障字")?;
    for (idx, w) in fault_words.iter().enumerate() {
        let bits = w.as_u64().ok_or("故障字数值无效")?;
        if bits != 0 {
            return Err(format!("故障字 W{idx} 非零: 0x{bits:08X}"));
        }
    }
    if let Some(warn_words) = full["diagnostics"]["sample"]["warnings"].as_array()
        && warn_words.len() == FAULT_WORD_SIGNAL_IDS.len()
    {
        for (idx, w) in warn_words.iter().enumerate() {
            let bits = w.as_u64().unwrap_or(0);
            if bits != 0 {
                return Err(format!("预警字 W{idx} 非零: 0x{bits:08X}"));
            }
        }
    }

    let ev_doc = orch
        .call("rtlink", "diagnostics.events", json!({}))
        .unwrap_or(Value::Null);
    if ev_doc["eventLog"]["enabled"] == true {
        let dropped = ev_doc["eventLog"]["isrDropped"].as_u64().unwrap_or(0);
        if dropped > 0 {
            return Err(format!("ISR 事件队列存在丢弃记录: isrDropped={dropped}"));
        }
    }

    let entries = full["sdoEntries"]
        .as_array()
        .filter(|arr| !arr.is_empty())
        .ok_or("未获取到在线 SDO 表")?;
    let mut checked_thresholds = 0usize;
    let mut over_v = None;
    let mut under_v = None;
    for item in entries {
        let group = item["group"].as_str().unwrap_or("");
        let name = item["name"].as_str().unwrap_or("");
        let is_prot = group.contains("故障")
            || group.contains("保护")
            || name.contains("过压")
            || name.contains("欠压")
            || name.contains("过温")
            || name.contains("超速")
            || name.contains("最大电流");
        if !is_prot || item["type"] == "bool" || item["type"] == "curve" {
            continue;
        }
        let id = item["id"].as_str().unwrap_or("unknown");
        let val =
            sdo_entry_numeric(item).ok_or_else(|| format!("保护阈值 {id} ({name}) 读数无效"))?;
        if !val.is_finite() || val <= 0.0 {
            return Err(format!("保护阈值 {id} ({name}) 配置非法或为零: {val}"));
        }
        if let (Some(lo), Some(hi)) = (item["min"].as_f64(), item["max"].as_f64())
            && (lo >= hi || val < lo || val > hi)
        {
            return Err(format!(
                "保护阈值 {id} ({name}) 超出合法界限: {val} not in [{lo}, {hi}]"
            ));
        }
        if name.contains("母线过压") {
            over_v = Some(val);
        } else if name.contains("母线欠压") {
            under_v = Some(val);
        }
        checked_thresholds += 1;
    }
    if let (Some(uv), Some(ov)) = (under_v, over_v)
        && uv >= ov
    {
        return Err(format!(
            "母线欠压与过压保护阈值倒挂: 欠压 {uv:.1} V >= 过压 {ov:.1} V"
        ));
    }
    if checked_thresholds == 0 {
        return Err("在线 SDO 中未扫描到任何有效的保护阈值项".into());
    }

    let detail = format!(
        "6 组故障/预警字全 0, 扫描 {checked_thresholds} 项保护阈值全部非零合法, 事件队列零丢弃"
    );
    let metrics = json!({
        "faultWordsChecked": FAULT_WORD_SIGNAL_IDS.len(),
        "protectionThresholdsChecked": checked_thresholds,
        "undervoltageV": under_v,
        "overvoltageV": over_v,
    });
    Ok((detail, metrics))
}
