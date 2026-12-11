use abd_core as rtlink;
use abd_core::{ControlMode, DevicePort, ParameterAction, RuntimeSettings};
use serde_json::json;
use std::{fs, io::Write, path::PathBuf, thread, time::{Duration, Instant}};

type CommandLog = Vec<(f64, f64, u32, f64, &'static str)>;

fn save(path: PathBuf, value: &impl serde::Serialize) -> Result<(), String> {
    fs::write(path, serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn poll(device: &mut rtlink::jlink::JlinkDevice) -> Result<Option<rtlink::Sample>, String> {
    let sample = device.poll(0.002);
    if let Some(error) = device.take_error() { return Err(error); }
    Ok(sample)
}

fn advance_deadline(next: &mut Instant, period: Duration) {
    *next += period;
    let now = Instant::now();
    if now.saturating_duration_since(*next) >= period {
        *next = now;
    }
}

fn transport_benchmark(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path, hss_hz: Option<u32>, command_hz: u32, hss_watches: bool) -> Result<(), String> {
    for _ in 0..10 { poll(device)?; thread::sleep(Duration::from_millis(5)); }
    let report = device.observe().ok_or("No disabled feedback")?;
    if report.statusword & 4 != 0 || report.calibrating || report.faults != 0 {
        return Err("Transport benchmark requires disabled, fault-free output".into());
    }
    let mut stream = if let Some(hz) = hss_hz {
        Some(if hss_watches { device.bench_stream_start_diagnostics(hz)? } else { device.bench_stream_start(hz)? })
    } else { None };
    let start = Instant::now();
    let mut next = start;
    let command_period = Duration::from_nanos(1_000_000_000 / u64::from(command_hz));
    let mut last_poll = start;
    let mut last_drain = start;
    let mut last_fresh = start;
    let mut writes = Vec::new();
    let mut frames = Vec::new();
    while start.elapsed() < Duration::from_secs(3) {
        if Instant::now() < next { std::hint::spin_loop(); continue; }
        let before = start.elapsed().as_secs_f64();
        let commit = device.bench_write_target(0.0)?;
        let after = start.elapsed().as_secs_f64();
        writes.push((before, after, commit));
        advance_deadline(&mut next, command_period);
        if let Some(stream) = &mut stream {
            if last_drain.elapsed() < Duration::from_millis(2) { continue; }
            last_drain = Instant::now();
            for frame in device.bench_stream_read(stream)? {
                if frame.statusword & 4 != 0 || frame.faults != 0 || frame.valid & 16 != 0 {
                    return Err("Transport benchmark observed unexpected active state/fault".into());
                }
                last_fresh = Instant::now();
                frames.push((start.elapsed().as_secs_f64(), frame.sample.device_time_us,
                    frame.sample.device_sequence, frame.accepted_commit));
            }
        } else if last_poll.elapsed() >= Duration::from_millis(10) {
            if let Some(sample) = poll(device)? {
                let report = device.observe().ok_or("Missing benchmark report")?;
                if report.statusword & 4 != 0 || report.faults != 0 || report.calibrating {
                    return Err("Transport benchmark changed output state".into());
                }
                last_fresh = Instant::now();
                frames.push((start.elapsed().as_secs_f64(), sample.device_time_us,
                    sample.device_sequence, sample.command_sequence.unwrap_or(0)));
            }
            last_poll = Instant::now();
        }
        if last_fresh.elapsed() > Duration::from_millis(100) {
            return Err("Benchmark feedback stale for 100 ms".into());
        }
    }
    let duration_s = start.elapsed().as_secs_f64();
    device.bench_stream_stop()?;
    let mut write_csv = String::from("before_s,after_s,commit\n");
    for (before, after, commit) in &writes { write_csv.push_str(&format!("{before},{after},{commit}\n")); }
    fs::write(output.join("writes.csv"), write_csv).map_err(|error| error.to_string())?;
    let mut frame_csv = String::from("host_s,device_us,sequence,accepted_commit\n");
    for (host_s, device_us, sequence, commit) in &frames { frame_csv.push_str(&format!("{host_s},{device_us},{sequence},{commit}\n")); }
    fs::write(output.join("frames.csv"), frame_csv).map_err(|error| error.to_string())?;
    let result = json!({"requested_hss_hz":hss_hz,"duration_s":duration_s,"writes":writes.len(),
        "write_hz":writes.len() as f64/duration_s,"valid_feedback_frames":frames.len(),
        "hss_hz":stream.as_ref().map(|stream| stream.stream.clock.actual_hz()),
        "hss_max_interval_us":stream.as_ref().map(|stream| stream.stream.clock.max_interval_us),
        "hss_invalid_frames":stream.as_ref().map(|stream| stream.invalid_frames),
        "hss_duplicate_frames":stream.as_ref().map(|stream| stream.duplicate_frames)});
    save(output.join("transport_result.json"), &result)?;
    println!("{result}");
    Ok(())
}

fn output_zero_cmd(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path) -> Result<(), String> {
    let mut before = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(sample) = poll(device)? { before = Some(sample); }
        thread::sleep(Duration::from_millis(2));
    }
    let before = before.ok_or("No preflight sample for output-zero")?;
    let report = device.observe().ok_or("No preflight report for output-zero")?;
    if report.faults != 0 || report.valid & 3 != 3 {
        return Err(format!("OutputZero preflight failed: {report:?}"));
    }
    device.commission(rtlink::CommissioningAction::OutputZero)?;
    let mut after = before.clone();
    let wait_until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < wait_until {
        if let Some(sample) = poll(device)? {
            after = sample;
            if after.position_rad.is_some_and(|p| p.abs() < 0.01) {
                break;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    save(output.join("output_zero_result.json"), &json!({
        "before_position_rad": before.position_rad,
        "after_position_rad": after.position_rad,
        "before_output_rad": before.output_position_rad,
        "after_output_rad": after.output_position_rad
    }))?;
    println!("OutputZero done: position_rad {:?} -> {:?}", before.position_rad, after.position_rad);
    Ok(())
}

fn gravity_id_test(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path, max_rad: f64, csv: &mut Vec<u8>) -> Result<(), String> {
    let mut first = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(sample) = poll(device)? { first = Some(sample); }
        thread::sleep(Duration::from_millis(2));
    }
    let first = first.ok_or("No gravity-id preflight sample")?;
    let report = device.observe().ok_or("No gravity-id preflight report")?;
    if report.faults != 0 || !report.calibrated || report.valid & 7 != 7 {
        return Err(format!("Gravity ID preflight failed: {report:?}"));
    }
    let start_pos = first.position_rad.unwrap_or(first.output_position_rad);
    let step = (max_rad / 3.0).max(0.2);
    let waypoints = [
        0.0, step, 2.0 * step, 3.0 * step, 2.0 * step, step, 0.0,
        -step, -2.0 * step, -3.0 * step, -2.0 * step, -step, 0.0,
    ];
    let ramp_speed = 0.25_f64;
    let hold_s = 1.5_f64;
    writeln!(csv,"host_s,phase,device_us,sequence,statusword,faults,valid,target_rad,load_nm,electromagnetic_nm,iq_a,speed_rad_s,motor_position_rad,output_position_rad,position_rad,bus_v").map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut last_sample = Instant::now();
    let mut last_cmd = Instant::now() - Duration::from_secs(1);
    let mut cmd_pos = start_pos;
    let mut wp_idx = 0usize;
    let mut wp_hold_since: Option<Instant> = None;
    let mut prev_t = 0.0_f64;
    device.set_output(true, ControlMode::Csp, cmd_pos);
    println!("Gravity ID started from pos={start_pos:.4} rad, max_rad={max_rad:.2}");
    loop {
        let t = start.elapsed().as_secs_f64();
        let dt = (t - prev_t).clamp(0.0, 0.05);
        prev_t = t;
        let goal = start_pos + waypoints[wp_idx];
        let diff = goal - cmd_pos;
        let phase = if diff.abs() > 1e-4 {
            let max_step = ramp_speed * dt;
            cmd_pos += diff.clamp(-max_step, max_step);
            wp_hold_since = None;
            "move"
        } else {
            cmd_pos = goal;
            let since = wp_hold_since.get_or_insert_with(Instant::now);
            if since.elapsed().as_secs_f64() >= hold_s {
                wp_idx += 1;
                wp_hold_since = None;
                if wp_idx >= waypoints.len() {
                    device.set_output(false, ControlMode::Current, 0.0);
                    for _ in 0..20 { let _ = poll(device); thread::sleep(Duration::from_millis(5)); }
                    save(output.join("gravity_id_result.json"), &json!({"start_pos": start_pos, "max_rad": max_rad, "duration_s": t}))?;
                    println!("Gravity ID completed in {t:.2} s");
                    return Ok(());
                }
            }
            "hold"
        };
        if last_cmd.elapsed() >= Duration::from_millis(5) {
            device.set_output(true, ControlMode::Csp, cmd_pos);
            last_cmd = Instant::now();
        }
        if let Some(sample) = poll(device)? {
            last_sample = Instant::now();
            let report = device.observe().ok_or("No gravity-id report")?;
            let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
            let pos = sample.position_rad.unwrap_or(sample.output_position_rad);
            writeln!(csv,"{:.6},{},{},{},{},{},{},{:.6},{},{},{},{},{},{},{},{}",
                t, phase, sample.device_time_us, sample.device_sequence, report.statusword, report.faults, report.valid,
                cmd_pos, sample.load_torque_nm.unwrap_or(f64::NAN), sample.electromagnetic_torque_nm.unwrap_or(f64::NAN),
                sample.iq_a, speed, sample.motor_position_rad, sample.output_position_rad, pos, sample.bus_v
            ).map_err(|e| e.to_string())?;
            if report.faults != 0 || !speed.is_finite() || speed.abs() > 2.0 ||
                !sample.iq_a.is_finite() || sample.iq_a.abs() > 10.0 ||
                sample.load_torque_nm.is_none_or(|v| !v.is_finite() || v.abs() > 25.0) ||
                !(10.0..=60.0).contains(&sample.bus_v) {
                let reason = format!("Gravity ID guard at {t:.3}s: speed={speed:.3}, iq={:.3}, load={:?}, faults=0x{:x}",
                    sample.iq_a, sample.load_torque_nm, report.faults);
                engage_asc_brake(device, output, start, &reason, 5.0, csv, false);
                return Err(reason);
            }
        }
        if last_sample.elapsed() > Duration::from_millis(100) {
            engage_asc_brake(device, output, start, "Gravity ID feedback stale", 5.0, csv, false);
            return Err("Gravity ID feedback stale".into());
        }
        thread::sleep(Duration::from_millis(1));
    }
}

struct AscSafetyGuard {
    speed_limit: f64,
    iq_limit: f64,
    torque_limit: f64,
    hf_torque_rms_limit: f64,
    hf_iq_rms_limit: f64,
    hf_confirm_s: f64,
    lpf_torque: f64,
    lpf_iq: f64,
    hf_torque_msq: f64,
    hf_iq_msq: f64,
    hf_exceed_s: f64,
    prev_t: Option<f64>,
    initialized: bool,
}

impl AscSafetyGuard {
    fn new(speed_limit: f64, iq_limit: f64, torque_limit: f64, hf_torque_rms_limit: f64, hf_iq_rms_limit: f64) -> Self {
        Self {
            speed_limit,
            iq_limit,
            torque_limit,
            hf_torque_rms_limit,
            hf_iq_rms_limit,
            hf_confirm_s: 0.05,
            lpf_torque: 0.0,
            lpf_iq: 0.0,
            hf_torque_msq: 0.0,
            hf_iq_msq: 0.0,
            hf_exceed_s: 0.0,
            prev_t: None,
            initialized: false,
        }
    }

    fn check(&mut self, t: f64, speed: f64, iq: f64, load_nm: Option<f64>, bus_v: f64, faults: u32) -> Option<String> {
        if faults != 0 {
            return Some(format!("device fault 0x{faults:08x}"));
        }
        if !speed.is_finite() || speed.abs() > self.speed_limit {
            return Some(format!("overspeed {speed:.3} rad/s (limit {:.2})", self.speed_limit));
        }
        if !iq.is_finite() || iq.abs() > self.iq_limit {
            return Some(format!("overcurrent iq={iq:.3} A (limit {:.2})", self.iq_limit));
        }
        let load = match load_nm {
            Some(v) if v.is_finite() => {
                if v.abs() > self.torque_limit {
                    return Some(format!("overtorque load={v:.3} Nm (limit {:.2})", self.torque_limit));
                }
                v
            }
            _ => return Some("invalid load torque".into()),
        };
        if !(10.0..=60.0).contains(&bus_v) {
            return Some(format!("bus voltage out of range {bus_v:.2} V"));
        }
        if !self.initialized {
            self.lpf_torque = load;
            self.lpf_iq = iq;
            self.prev_t = Some(t);
            self.initialized = true;
            return None;
        }
        let dt = (t - self.prev_t.unwrap_or(t)).clamp(0.0002, 0.05);
        self.prev_t = Some(t);
        let alpha_lp = (std::f64::consts::TAU * 15.0 * dt) / (1.0 + std::f64::consts::TAU * 15.0 * dt);
        self.lpf_torque += alpha_lp * (load - self.lpf_torque);
        self.lpf_iq += alpha_lp * (iq - self.lpf_iq);
        let hp_t = load - self.lpf_torque;
        let hp_i = iq - self.lpf_iq;
        let alpha_rms = (dt / 0.08).min(1.0);
        self.hf_torque_msq += alpha_rms * (hp_t * hp_t - self.hf_torque_msq);
        self.hf_iq_msq += alpha_rms * (hp_i * hp_i - self.hf_iq_msq);
        let hf_t_rms = self.hf_torque_msq.sqrt();
        let hf_i_rms = self.hf_iq_msq.sqrt();
        let hf_trip = (self.hf_torque_rms_limit > 0.0 && hf_t_rms > self.hf_torque_rms_limit)
            || (self.hf_iq_rms_limit > 0.0 && hf_i_rms > self.hf_iq_rms_limit);
        if hf_trip {
            self.hf_exceed_s += dt;
            if self.hf_exceed_s >= self.hf_confirm_s {
                return Some(format!(
                    "HF oscillation detected (tau_hf_rms={hf_t_rms:.2} Nm, iq_hf_rms={hf_i_rms:.2} A)"
                ));
            }
        } else {
            self.hf_exceed_s = (self.hf_exceed_s - dt * 2.0).max(0.0);
        }
        None
    }
}

fn engage_asc_brake(
    device: &mut rtlink::jlink::JlinkDevice,
    output: &std::path::Path,
    start: Instant,
    reason: &str,
    max_hold_s: f64,
    csv: &mut Vec<u8>,
    csv_has_target_and_cmd: bool,
) {
    eprintln!("!!! ASC EMERGENCY BRAKE ENGAGED at {:.3}s: {reason} !!!", start.elapsed().as_secs_f64());
    let brake_start = Instant::now();
    device.set_output(true, ControlMode::Asc, 0.0);
    let mut last_cmd = Instant::now();
    let mut settled_since: Option<Instant> = None;
    let mut asc_confirmed_ms: Option<f64> = None;
    let mut peak_iq = 0.0_f64;
    let mut peak_speed = 0.0_f64;
    let mut bus_min = f64::INFINITY;
    let mut bus_max = f64::NEG_INFINITY;
    let min_hold_s = 1.5_f64.min(max_hold_s);
    while brake_start.elapsed().as_secs_f64() < max_hold_s {
        if last_cmd.elapsed() >= Duration::from_millis(5) {
            device.set_output(true, ControlMode::Asc, 0.0);
            last_cmd = Instant::now();
        }
        if let Ok(Some(sample)) = poll(device) {
            let t = start.elapsed().as_secs_f64();
            let bt = brake_start.elapsed().as_secs_f64();
            let report = device.observe();
            let (sw, flt, val, mode) = report
                .as_ref()
                .map_or((0, 0, 0, 0), |r| (r.statusword, r.faults, r.valid, r.mode));
            if mode == -124 && (sw & 0x6f) == 0x27 && asc_confirmed_ms.is_none() {
                asc_confirmed_ms = Some(bt * 1000.0);
            }
            let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
            let pos = sample.position_rad.unwrap_or(sample.output_position_rad);
            peak_iq = peak_iq.max(sample.iq_a.abs());
            peak_speed = peak_speed.max(speed.abs());
            bus_min = bus_min.min(sample.bus_v);
            bus_max = bus_max.max(sample.bus_v);
            if csv_has_target_and_cmd {
                let _ = writeln!(csv,"{:.6},asc_brake,{},{},{},{},{},0.0,{},{},{},{},{},{},{},{},{}",
                    t, sample.device_time_us, sample.device_sequence, sw, flt, val,
                    sample.command_torque_nm.unwrap_or(f64::NAN), sample.load_torque_nm.unwrap_or(f64::NAN),
                    sample.electromagnetic_torque_nm.unwrap_or(f64::NAN), sample.iq_a, speed,
                    sample.motor_position_rad, sample.output_position_rad, pos, sample.bus_v);
            }
            if speed.abs() < 0.05 {
                let since = settled_since.get_or_insert_with(Instant::now);
                if bt >= min_hold_s && since.elapsed().as_secs_f64() >= 0.8 {
                    break;
                }
            } else {
                settled_since = None;
            }
            if flt != 0 {
                break;
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
    let brake_dur = brake_start.elapsed().as_secs_f64();
    device.set_output(false, ControlMode::Current, 0.0);
    for _ in 0..20 { let _ = poll(device); thread::sleep(Duration::from_millis(5)); }
    let _ = save(output.join("asc_brake_result.json"), &json!({
        "reason": reason,
        "brake_duration_s": brake_dur,
        "asc_confirmed_ms": asc_confirmed_ms,
        "peak_iq_a": peak_iq,
        "peak_speed_rad_s": peak_speed,
        "bus_min_v": bus_min,
        "bus_max_v": bus_max,
    }));
    eprintln!("ASC brake completed in {brake_dur:.2}s (confirmed={asc_confirmed_ms:?} ms, peak_iq={peak_iq:.2} A, bus=[{bus_min:.2}, {bus_max:.2}] V)");
}

fn asc_test(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path, mode: &str, hold_s: f64, csv: &mut Vec<u8>) -> Result<(), String> {
    let mut first = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(sample) = poll(device)? { first = Some(sample); }
        thread::sleep(Duration::from_millis(2));
    }
    let first = first.ok_or("No ASC test preflight sample")?;
    let report = device.observe().ok_or("No ASC test preflight report")?;
    if report.faults != 0 || !report.calibrated || report.valid & 7 != 7 {
        return Err(format!("ASC test preflight failed: {report:?}"));
    }
    let start_pos = first.position_rad.unwrap_or(first.output_position_rad);
    let center = (start_pos / std::f64::consts::TAU).round() * std::f64::consts::TAU;
    writeln!(csv,"host_s,phase,device_us,sequence,mode_code,statusword,faults,valid,target_rad,load_nm,electromagnetic_nm,iq_a,speed_rad_s,motor_position_rad,output_position_rad,position_rad,bus_v").map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut last_sample = Instant::now();
    let mut last_cmd = Instant::now() - Duration::from_secs(1);

    if mode == "hold" {
        device.set_output(true, ControlMode::Asc, 0.0);
        println!("ASC HOLD ACTIVE for {hold_s:.1}s (gently push arm to feel passive short-circuit braking)");
        let mut asc_confirmed_ms: Option<f64> = None;
        let mut peak_iq = 0.0_f64;
        let mut bus_min = f64::INFINITY;
        let mut bus_max = f64::NEG_INFINITY;
        loop {
            let t = start.elapsed().as_secs_f64();
            if t >= hold_s {
                device.set_output(false, ControlMode::Current, 0.0);
                for _ in 0..20 { let _ = poll(device); thread::sleep(Duration::from_millis(5)); }
                save(output.join("asc_test_result.json"), &json!({
                    "mode": mode, "duration_s": t, "asc_confirmed_ms": asc_confirmed_ms,
                    "peak_iq_a": peak_iq, "bus_min_v": bus_min, "bus_max_v": bus_max
                }))?;
                println!("ASC hold completed in {t:.2}s (confirmed={asc_confirmed_ms:?} ms, peak_iq={peak_iq:.2} A)");
                return Ok(());
            }
            if last_cmd.elapsed() >= Duration::from_millis(5) {
                device.set_output(true, ControlMode::Asc, 0.0);
                last_cmd = Instant::now();
            }
            if let Some(sample) = poll(device)? {
                last_sample = Instant::now();
                let rep = device.observe().ok_or("No ASC hold report")?;
                if rep.mode == -124 && (rep.statusword & 0x6f) == 0x27 && asc_confirmed_ms.is_none() {
                    asc_confirmed_ms = Some(t * 1000.0);
                }
                let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
                let pos = sample.position_rad.unwrap_or(sample.output_position_rad);
                peak_iq = peak_iq.max(sample.iq_a.abs());
                bus_min = bus_min.min(sample.bus_v);
                bus_max = bus_max.max(sample.bus_v);
                writeln!(csv,"{:.6},asc_hold,{},{},{},{},{},{},0.0,{},{},{},{},{},{},{},{}",
                    t, sample.device_time_us, sample.device_sequence, rep.mode, rep.statusword, rep.faults, rep.valid,
                    sample.load_torque_nm.unwrap_or(f64::NAN), sample.electromagnetic_torque_nm.unwrap_or(f64::NAN),
                    sample.iq_a, speed, sample.motor_position_rad, sample.output_position_rad, pos, sample.bus_v
                ).map_err(|e| e.to_string())?;
                if rep.faults != 0 {
                    return Err(format!("ASC hold fault 0x{:08x} at {t:.3}s", rep.faults));
                }
            }
            if last_sample.elapsed() > Duration::from_millis(100) { return Err("ASC hold feedback stale".into()); }
            thread::sleep(Duration::from_millis(1));
        }
    }

    let is_drop = mode == "drop-asc" || mode == "drop-freewheel";
    let is_swing = mode == "swing-asc" || mode == "swing-freewheel";
    if !is_drop && !is_swing {
        return Err("Unknown --asc-test mode (use hold|drop-asc|drop-freewheel|swing-asc|swing-freewheel)".into());
    }
    let use_asc = mode.ends_with("-asc");
    let mut cmd_pos = start_pos;
    let mut prev_t = 0.0_f64;
    let mut stage_start: Option<f64> = None;
    let mut cutover_t: Option<f64> = None;
    let mut cutover_speed = 0.0_f64;
    let mut cutover_pos = 0.0_f64;
    let mut asc_confirmed_ms: Option<f64> = None;
    let mut peak_iq_post = 0.0_f64;
    let mut peak_speed_post = 0.0_f64;
    let mut bus_min_post = f64::INFINITY;
    let mut bus_max_post = f64::NEG_INFINITY;
    let goal_pos = if is_drop { center + 1.15 } else { center };
    let post_s = hold_s.max(3.5);
    device.set_output(true, ControlMode::Csp, cmd_pos);
    println!("ASC TEST ({mode}) started: start={start_pos:.3} -> goal={goal_pos:.3}, use_asc={use_asc}");
    loop {
        let t = start.elapsed().as_secs_f64();
        let dt = (t - prev_t).clamp(0.0, 0.05);
        prev_t = t;
        let phase;
        if let Some(tc) = cutover_t {
            let elapsed_post = t - tc;
            phase = if use_asc { "cutover_asc" } else { "cutover_freewheel" };
            if elapsed_post >= post_s {
                device.set_output(false, ControlMode::Current, 0.0);
                for _ in 0..20 { let _ = poll(device); thread::sleep(Duration::from_millis(5)); }
                save(output.join("asc_test_result.json"), &json!({
                    "mode": mode, "use_asc": use_asc, "cutover_s": tc,
                    "cutover_pos_rad": cutover_pos, "cutover_speed_rad_s": cutover_speed,
                    "asc_confirmed_latency_ms": asc_confirmed_ms,
                    "post_duration_s": elapsed_post, "peak_iq_post_a": peak_iq_post,
                    "peak_speed_post_rad_s": peak_speed_post,
                    "bus_min_post_v": bus_min_post, "bus_max_post_v": bus_max_post
                }))?;
                println!("ASC TEST ({mode}) done: cutover_spd={cutover_speed:.3} rad/s, confirmed={asc_confirmed_ms:?} ms, peak_iq={peak_iq_post:.2} A, bus=[{bus_min_post:.2}, {bus_max_post:.2}] V");
                return Ok(());
            }
            if last_cmd.elapsed() >= Duration::from_millis(5) {
                if use_asc {
                    device.set_output(true, ControlMode::Asc, 0.0);
                } else {
                    device.set_output(false, ControlMode::Current, 0.0);
                }
                last_cmd = Instant::now();
            }
        } else {
            if let Some(ts0) = stage_start {
                let ts = t - ts0;
                if is_drop {
                    cmd_pos = goal_pos;
                    phase = "hold_top";
                    if ts >= 1.0 {
                        cutover_t = Some(t);
                        if use_asc {
                            device.set_output(true, ControlMode::Asc, 0.0);
                        } else {
                            device.set_output(false, ControlMode::Current, 0.0);
                        }
                        last_cmd = Instant::now();
                    }
                } else {
                    let fade_s = 1.0_f64;
                    let env = if ts < fade_s { 0.5 * (1.0 - (std::f64::consts::PI * ts / fade_s).cos()) } else { 1.0 };
                    cmd_pos = center + env * 0.7 * (std::f64::consts::TAU * 1.0 * ts).sin();
                    phase = if ts < fade_s { "fade" } else { "swing" };
                }
            } else {
                let diff = goal_pos - cmd_pos;
                if diff.abs() > 2e-3 {
                    let step = 0.5 * dt;
                    cmd_pos += diff.clamp(-step, step);
                    phase = "homing";
                } else {
                    cmd_pos = goal_pos;
                    stage_start = Some(t);
                    phase = if is_drop { "hold_top" } else { "fade" };
                }
            }
            if cutover_t.is_none() && last_cmd.elapsed() >= Duration::from_millis(2) {
                device.set_output(true, ControlMode::Csp, cmd_pos);
                last_cmd = Instant::now();
            }
        }

        if let Some(sample) = poll(device)? {
            last_sample = Instant::now();
            let rep = device.observe().ok_or("No ASC test report")?;
            let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
            let pos = sample.position_rad.unwrap_or(sample.output_position_rad);
            if is_swing && cutover_t.is_none() {
                if let Some(ts0) = stage_start
                    && t - ts0 >= 2.2 && speed > 2.2 && (pos - center).abs() < 0.25 {
                        cutover_t = Some(t);
                        cutover_speed = speed;
                        cutover_pos = pos;
                        if use_asc {
                            device.set_output(true, ControlMode::Asc, 0.0);
                        } else {
                            device.set_output(false, ControlMode::Current, 0.0);
                        }
                        last_cmd = Instant::now();
                        println!("CUTOVER TRIGGERED at t={t:.3}s: pos={pos:.3} rad, speed={speed:.3} rad/s -> {}", if use_asc { "ASC" } else { "FREEWHEEL" });
                    }
            } else if is_drop && cutover_t.is_some() && cutover_pos == 0.0 {
                cutover_pos = pos;
                cutover_speed = speed;
            }
            if let Some(tc) = cutover_t {
                if use_asc && rep.mode == -124 && (rep.statusword & 0x6f) == 0x27 && asc_confirmed_ms.is_none() {
                    asc_confirmed_ms = Some((t - tc) * 1000.0);
                }
                peak_iq_post = peak_iq_post.max(sample.iq_a.abs());
                peak_speed_post = peak_speed_post.max(speed.abs());
                bus_min_post = bus_min_post.min(sample.bus_v);
                bus_max_post = bus_max_post.max(sample.bus_v);
            }
            writeln!(csv,"{:.6},{},{},{},{},{},{},{},{:.6},{},{},{},{},{},{},{},{}",
                t, phase, sample.device_time_us, sample.device_sequence, rep.mode, rep.statusword, rep.faults, rep.valid,
                cmd_pos, sample.load_torque_nm.unwrap_or(f64::NAN), sample.electromagnetic_torque_nm.unwrap_or(f64::NAN),
                sample.iq_a, speed, sample.motor_position_rad, sample.output_position_rad, pos, sample.bus_v
            ).map_err(|e| e.to_string())?;
            if rep.faults != 0 || !speed.is_finite() || speed.abs() > 10.0 ||
                !sample.iq_a.is_finite() || sample.iq_a.abs() > 15.0 ||
                !(10.0..=60.0).contains(&sample.bus_v) {
                return Err(format!("ASC test guard at {t:.3}s: speed={speed:.3}, iq={:.3}, faults=0x{:x}, bus={:.2}",
                    sample.iq_a, rep.faults, sample.bus_v));
            }
        }
        if last_sample.elapsed() > Duration::from_millis(100) { return Err("ASC test feedback stale".into()); }
        thread::sleep(Duration::from_millis(1));
    }
}

#[allow(clippy::too_many_arguments)]
fn active_swing_test(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path, amp_rad: f64, freq_hz: f64, duration_s: f64, guard_speed: f64, guard_iq: f64, guard_torque: f64, hf_torque_limit: f64, hf_iq_limit: f64, asc_hold_s: f64, csv: &mut Vec<u8>) -> Result<(), String> {
    let mut first = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(sample) = poll(device)? { first = Some(sample); }
        thread::sleep(Duration::from_millis(2));
    }
    let first = first.ok_or("No active-swing preflight sample")?;
    let report = device.observe().ok_or("No active-swing preflight report")?;
    if report.faults != 0 || !report.calibrated || report.valid & 7 != 7 {
        return Err(format!("Active swing preflight failed: {report:?}"));
    }
    let start_pos = first.position_rad.unwrap_or(first.output_position_rad);
    let center = (start_pos / std::f64::consts::TAU).round() * std::f64::consts::TAU;
    let ramp_speed = 0.6_f64;
    let fade_s = 1.0_f64;
    writeln!(csv,"host_s,phase,device_us,sequence,statusword,faults,valid,target_rad,command_nm,load_nm,electromagnetic_nm,iq_a,speed_rad_s,motor_position_rad,output_position_rad,position_rad,bus_v").map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut last_sample = Instant::now();
    let mut last_cmd = Instant::now() - Duration::from_secs(1);
    let mut cmd_pos = start_pos;
    let mut prev_t = 0.0_f64;
    let mut swing_start: Option<f64> = None;
    let mut guard = AscSafetyGuard::new(guard_speed, guard_iq, guard_torque, hf_torque_limit, hf_iq_limit);
    device.set_output(true, ControlMode::Csp, cmd_pos);
    println!("ACTIVE SWING started (start={start_pos:.3} -> center={center:.3}, amp={amp_rad:.2} rad, f={freq_hz:.2} Hz, dur={duration_s:.1}s)");
    loop {
        let t = start.elapsed().as_secs_f64();
        let dt = (t - prev_t).clamp(0.0, 0.05);
        prev_t = t;
        let phase;
        if let Some(t0) = swing_start {
            let ts = t - t0;
            if ts >= duration_s {
                device.set_output(false, ControlMode::Current, 0.0);
                for _ in 0..20 { let _ = poll(device); thread::sleep(Duration::from_millis(5)); }
                save(output.join("active_swing_result.json"), &json!({
                    "center_rad": center, "amp_rad": amp_rad, "freq_hz": freq_hz, "duration_s": ts
                }))?;
                println!("Active swing completed in {t:.2} s");
                return Ok(());
            }
            let env = if ts < fade_s {
                0.5 * (1.0 - (std::f64::consts::PI * ts / fade_s).cos())
            } else if ts > duration_s - fade_s {
                0.5 * (1.0 - (std::f64::consts::PI * (duration_s - ts) / fade_s).cos())
            } else {
                1.0
            };
            cmd_pos = center + env * amp_rad * (std::f64::consts::TAU * freq_hz * ts).sin();
            phase = if ts >= fade_s && ts <= duration_s - fade_s { "swing" } else { "fade" };
        } else {
            let diff = center - cmd_pos;
            if diff.abs() > 2e-3 {
                let step = ramp_speed * dt;
                cmd_pos += diff.clamp(-step, step);
                phase = "homing";
            } else {
                cmd_pos = center;
                swing_start = Some(t);
                phase = "fade";
            }
        }
        if last_cmd.elapsed() >= Duration::from_millis(2) {
            device.set_output(true, ControlMode::Csp, cmd_pos);
            last_cmd = Instant::now();
        }
        if let Some(sample) = poll(device)? {
            last_sample = Instant::now();
            let report = device.observe().ok_or("No active-swing report")?;
            let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
            let pos = sample.position_rad.unwrap_or(sample.output_position_rad);
            writeln!(csv,"{:.6},{},{},{},{},{},{},{:.6},{},{},{},{},{},{},{},{},{}",
                t, phase, sample.device_time_us, sample.device_sequence, report.statusword, report.faults, report.valid,
                cmd_pos, sample.command_torque_nm.unwrap_or(f64::NAN), sample.load_torque_nm.unwrap_or(f64::NAN),
                sample.electromagnetic_torque_nm.unwrap_or(f64::NAN), sample.iq_a, speed,
                sample.motor_position_rad, sample.output_position_rad, pos, sample.bus_v
            ).map_err(|e| e.to_string())?;
            if let Some(reason) = guard.check(t, speed, sample.iq_a, sample.load_torque_nm, sample.bus_v, report.faults) {
                engage_asc_brake(device, output, start, &reason, asc_hold_s, csv, true);
                return Err(format!("Active swing ASC guard at {t:.3}s: {reason}"));
            }
        }
        if last_sample.elapsed() > Duration::from_millis(100) {
            engage_asc_brake(device, output, start, "feedback stale >100ms", asc_hold_s, csv, true);
            return Err("Active swing feedback stale".into());
        }
        thread::sleep(Duration::from_millis(1));
    }
}

#[allow(clippy::too_many_arguments)]
fn gravity_comp_test(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path, sin_nm: f64, cos_nm: f64, damp_nm_s: f64, pd_mode: bool, duration_s: f64, guard_speed: f64, guard_iq: f64, guard_torque: f64, hf_torque_limit: f64, hf_iq_limit: f64, asc_hold_s: f64, csv: &mut Vec<u8>) -> Result<(), String> {
    let mut first = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(sample) = poll(device)? { first = Some(sample); }
        thread::sleep(Duration::from_millis(2));
    }
    let first = first.ok_or("No gravity-comp preflight sample")?;
    let init_load_nm = first.load_torque_nm.unwrap_or(0.0);
    let report = device.observe().ok_or("No gravity-comp preflight report")?;
    if report.faults != 0 || !report.calibrated || report.valid & 7 != 7 {
        return Err(format!("Gravity comp preflight failed: {report:?}"));
    }
    writeln!(csv,"host_s,phase,device_us,sequence,statusword,faults,valid,target_nm,command_nm,load_nm,electromagnetic_nm,iq_a,speed_rad_s,motor_position_rad,output_position_rad,position_rad,bus_v").map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut last_sample = Instant::now();
    let mut last_cmd = Instant::now() - Duration::from_secs(1);
    let mut samples = 0usize;
    let mut guard = AscSafetyGuard::new(guard_speed, guard_iq, guard_torque, hf_torque_limit, hf_iq_limit);
    if pd_mode {
        device.set_feedforward(ControlMode::Pd, rtlink::MotionFeedforward { velocity_rpm: 0.0, effort: init_load_nm.clamp(-20.0, 20.0) })?;
        device.set_output(true, ControlMode::Pd, 0.0);
    } else {
        device.set_output(true, ControlMode::Current, 0.0);
    }
    println!("GRAVITY COMP ACTIVE (mode={}, sin={sin_nm:.4} Nm, cos={cos_nm:.4} Nm, host_damp={damp_nm_s:.4}, dur={duration_s:.1}s, ASC guard: |w|>{guard_speed:.1}, |iq|>{guard_iq:.1}, |tau|>{guard_torque:.1}, hf_tau>{hf_torque_limit:.1}, hf_iq>{hf_iq_limit:.1})", if pd_mode { "PD_ONBOARD_KD" } else { "CST_HOST_DAMP" });
    loop {
        let t = start.elapsed().as_secs_f64();
        if t >= duration_s {
            device.set_output(false, ControlMode::Current, 0.0);
            for _ in 0..20 { let _ = poll(device); thread::sleep(Duration::from_millis(5)); }
            save(output.join("gravity_comp_result.json"), &json!({
                "sin_nm": sin_nm, "cos_nm": cos_nm, "damp_nm_s": damp_nm_s, "duration_s": t, "samples": samples
            }))?;
            println!("Gravity comp completed: {samples} samples in {t:.2} s");
            return Ok(());
        }
        if let Some(sample) = poll(device)? {
            samples += 1;
            last_sample = Instant::now();
            let report = device.observe().ok_or("No gravity-comp report")?;
            let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
            let pos = sample.position_rad.unwrap_or(sample.output_position_rad);
            let ramp = (t / 0.25).min(1.0);
            let desired_nm = if pd_mode {
                sin_nm * pos.sin() + cos_nm * pos.cos()
            } else {
                sin_nm * pos.sin() + cos_nm * pos.cos() - damp_nm_s * speed
            };
            let target_nm = ((1.0 - ramp) * init_load_nm + ramp * desired_nm).clamp(-20.0, 20.0);
            if pd_mode {
                device.set_feedforward(ControlMode::Pd, rtlink::MotionFeedforward { velocity_rpm: 0.0, effort: target_nm })?;
                device.set_output(true, ControlMode::Pd, 0.0);
            } else {
                device.set_output(true, ControlMode::Current, target_nm);
            }
            let _ = &mut last_cmd;
            writeln!(csv,"{:.6},{},{},{},{},{},{},{:.6},{},{},{},{},{},{},{},{},{}",
                t, if t < 0.5 { "ramp" } else { "active" },
                sample.device_time_us, sample.device_sequence, report.statusword, report.faults, report.valid,
                target_nm, sample.command_torque_nm.unwrap_or(f64::NAN), sample.load_torque_nm.unwrap_or(f64::NAN),
                sample.electromagnetic_torque_nm.unwrap_or(f64::NAN), sample.iq_a, speed,
                sample.motor_position_rad, sample.output_position_rad, pos, sample.bus_v
            ).map_err(|e| e.to_string())?;
            if let Some(reason) = guard.check(t, speed, sample.iq_a, sample.load_torque_nm, sample.bus_v, report.faults) {
                engage_asc_brake(device, output, start, &reason, asc_hold_s, csv, true);
                return Err(format!("Gravity comp ASC guard at {t:.3}s: {reason}"));
            }
        }
        if last_sample.elapsed() > Duration::from_millis(100) {
            engage_asc_brake(device, output, start, "feedback stale >100ms", asc_hold_s, csv, true);
            return Err("Gravity comp feedback stale".into());
        }
        std::thread::yield_now();
    }
}

#[allow(clippy::too_many_arguments)]
fn tap_capture(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path, mode: &str, duration_s: f64, hf_torque_limit: f64, hf_iq_limit: f64, asc_hold_s: f64, csv: &mut Vec<u8>) -> Result<(), String> {
    let mut first = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(sample) = poll(device)? { first = Some(sample); }
        thread::sleep(Duration::from_millis(2));
    }
    let first = first.ok_or("No tap capture preflight sample")?;
    let report = device.observe().ok_or("No tap capture preflight report")?;
    let enable = mode != "disabled";
    if enable && (report.faults != 0 || !report.calibrated || report.valid & 7 != 7) {
        return Err(format!("Tap capture preflight failed: {report:?}"));
    }
    let ctrl_mode = match mode {
        "disabled" => ControlMode::Current,
        "csp" => ControlMode::Csp,
        "pd" => ControlMode::Pd,
        "speed" => ControlMode::Speed,
        _ => return Err("Unknown --tap-capture mode (use disabled|csp|pd|speed)".into()),
    };
    let hold_pos = first.position_rad.unwrap_or(first.output_position_rad);
    let initial_out = first.output_position_rad;
    let target = match mode {
        "csp" | "pd" => hold_pos,
        _ => 0.0,
    };
    writeln!(csv,"host_s,phase,device_us,sequence,statusword,faults,valid,command_nm,load_nm,electromagnetic_nm,iq_a,speed_rad_s,motor_position_rad,output_position_rad,bus_v,motor_c,inverter_c,watch_values").map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut last_sample = Instant::now();
    let mut last_cmd = Instant::now() - Duration::from_secs(1);
    let mut samples = 0usize;
    let mut guard = AscSafetyGuard::new(3.0, 12.0, 25.0, hf_torque_limit, hf_iq_limit);
    if enable {
        device.set_output(true, ctrl_mode, target);
    }
    println!("READY ({mode}, target={target:.4}, dur={duration_s:.1}s)");
    loop {
        let t = start.elapsed().as_secs_f64();
        if t >= duration_s {
            if enable {
                device.set_output(false, ControlMode::Current, 0.0);
                for _ in 0..20 { let _ = poll(device); thread::sleep(Duration::from_millis(5)); }
            }
            save(output.join("tap_result.json"), &json!({"mode": mode, "target": target, "duration_s": t, "samples": samples}))?;
            println!("Tap capture ({mode}) completed: {samples} samples in {t:.2} s");
            return Ok(());
        }
        if enable && last_cmd.elapsed() >= Duration::from_millis(10) {
            device.set_output(true, ctrl_mode, target);
            last_cmd = Instant::now();
        }
        if let Some(sample) = poll(device)? {
            samples += 1;
            last_sample = Instant::now();
            let report = device.observe().ok_or("No tap capture report")?;
            let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
            let watched = sample.variables.iter().map(|v| v.value.to_string()).collect::<Vec<_>>().join("|");
            writeln!(csv,"{:.6},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                t, mode, sample.device_time_us, sample.device_sequence, report.statusword, report.faults, report.valid,
                sample.command_torque_nm.unwrap_or(f64::NAN), sample.load_torque_nm.unwrap_or(f64::NAN),
                sample.electromagnetic_torque_nm.unwrap_or(f64::NAN), sample.iq_a, speed,
                sample.motor_position_rad, sample.output_position_rad, sample.bus_v,
                sample.motor_temperature_c.unwrap_or(f64::NAN), sample.inverter_temperature_c.unwrap_or(f64::NAN), watched
            ).map_err(|e| e.to_string())?;
            if enable {
                let travel = (sample.output_position_rad - initial_out).abs();
                let travel_reason = if !sample.output_position_rad.is_finite() || travel > 0.5 {
                    Some(format!("travel {travel:.3} rad > 0.5"))
                } else {
                    None
                };
                if let Some(reason) = travel_reason.or_else(|| guard.check(t, speed, sample.iq_a, sample.load_torque_nm, sample.bus_v, report.faults)) {
                    engage_asc_brake(device, output, start, &reason, asc_hold_s, csv, false);
                    return Err(format!("Tap capture ASC guard at {t:.3}s: {reason}"));
                }
            }
        }
        if last_sample.elapsed() > Duration::from_millis(100) { return Err("Tap capture feedback stale".into()); }
        thread::sleep(Duration::from_millis(1));
    }
}

fn speed_test(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path, mode: &str, rpm: f64, duration_s: f64, csv: &mut Vec<u8>) -> Result<(), String> {
    let mut first = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(sample) = poll(device)? { first = Some(sample); }
        thread::sleep(Duration::from_millis(2));
    }
    let first = first.ok_or("No speed test preflight sample")?;
    let report = device.observe().ok_or("No speed test preflight report")?;
    if report.faults != 0 || !report.calibrated || report.valid & 7 != 7 {
        return Err(format!("Speed test preflight failed: {report:?}"));
    }
    writeln!(csv,"host_s,phase,device_us,sequence,statusword,faults,valid,target_rpm,load_nm,electromagnetic_nm,iq_a,speed_rad_s,motor_position_rad,output_position_rad,bus_v,motor_c,inverter_c,watch_values").map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut last_sample = Instant::now();
    let mut last_cmd = Instant::now() - Duration::from_secs(1);
    let total_s = if mode == "reversal" { 20.0 } else if mode == "horiz" { duration_s + 30.0 } else { duration_s + 2.5 };
    let p_bottom = (first.output_position_rad / std::f64::consts::TAU).round() * std::f64::consts::TAU;
    let p_start = p_bottom + 82.0_f64.to_radians();
    let mut cur_pos = first.output_position_rad;
    let mut horiz_stage: u8 = 0; // 0=lift, 1=settle, 2=const_spin, 3=return_down, 4=rest
    let mut stage_t0 = 0.0_f64;
    let mut ramped_v_rad_s = 0.0_f64;
    let mut last_ramp_t = 0.0_f64;
    let mut guard = AscSafetyGuard::new(2.5, 10.0, 25.0, 4.0, 3.5);
    loop {
        let t = start.elapsed().as_secs_f64();
        let done = if mode == "horiz" { horiz_stage >= 5 || t >= total_s } else { t >= total_s };
        if done {
            device.set_output(false, ControlMode::Current, 0.0);
            for _ in 0..20 { let _ = poll(device); thread::sleep(Duration::from_millis(5)); }
            save(output.join("speed_test_result.json"), &json!({"mode": mode, "rpm": rpm, "duration_s": t}))?;
            println!("Speed test ({mode}, {rpm} rpm) completed in {t:.2} s");
            return Ok(());
        }
        let (enable, target_rpm, phase) = if mode == "horiz" {
            let rad_to_rpm = 60.0 / std::f64::consts::TAU;
            let dt_r = (t - last_ramp_t).clamp(0.0, 0.05);
            last_ramp_t = t;
            let max_dv = 0.25 * dt_r; // smooth 0.25 rad/s^2 accel/decel ramp (no step click!)
            match horiz_stage {
                0 => {
                    let err = p_start - cur_pos;
                    if err.abs() < 0.015 {
                        horiz_stage = 1;
                        stage_t0 = t;
                        ramped_v_rad_s = 0.0;
                        (true, 0.0, "settle")
                    } else {
                        let v_des = (err * 1.2).clamp(-0.30, 0.30);
                        let v_des = if v_des.abs() < 0.03 { 0.03 * v_des.signum() } else { v_des };
                        ramped_v_rad_s += (v_des - ramped_v_rad_s).clamp(-max_dv, max_dv);
                        (true, ramped_v_rad_s * rad_to_rpm, "lift")
                    }
                }
                1 => {
                    ramped_v_rad_s = 0.0;
                    if t - stage_t0 >= 1.5 {
                        horiz_stage = 2;
                        stage_t0 = t;
                        println!("HORIZONTAL CONST SPIN started at {:.2} deg for {:.1} s", cur_pos.to_degrees(), duration_s);
                        (true, rpm, "const_spin")
                    } else {
                        (true, 0.0, "settle")
                    }
                }
                2 => {
                    if t - stage_t0 >= duration_s {
                        horiz_stage = 3;
                        stage_t0 = t;
                        ramped_v_rad_s = rpm / rad_to_rpm;
                        println!("HORIZONTAL CONST SPIN finished at {:.2} deg, lowering to bottom...", cur_pos.to_degrees());
                        (true, ramped_v_rad_s * rad_to_rpm, "return_down")
                    } else {
                        (true, rpm, "const_spin")
                    }
                }
                3 => {
                    let err = p_bottom - cur_pos;
                    if err.abs() < 0.03 {
                        horiz_stage = 4;
                        stage_t0 = t;
                        ramped_v_rad_s = 0.0;
                        (true, 0.0, "rest")
                    } else {
                        let v_des = (err * 1.2).clamp(-0.30, 0.30);
                        let v_des = if v_des.abs() < 0.03 { 0.03 * v_des.signum() } else { v_des };
                        ramped_v_rad_s += (v_des - ramped_v_rad_s).clamp(-max_dv, max_dv);
                        (true, ramped_v_rad_s * rad_to_rpm, "return_down")
                    }
                }
                _ => {
                    if t - stage_t0 >= 1.0 {
                        horiz_stage = 5;
                    }
                    (false, 0.0, "rest")
                }
            }
        } else if mode == "reversal" {
            if t < 0.5 { (true, 0.0, "init") }
            else if t < 4.5 { (true, rpm, "pos_const") }
            else if t < 6.5 { (false, 0.0, "pos_rest") }
            else if t < 10.5 { (true, -rpm, "neg_const") }
            else if t < 12.5 { (false, 0.0, "neg_rest") }
            else if t < 19.5 {
                let s = rpm * (std::f64::consts::TAU * 0.25 * (t - 12.5)).sin();
                (true, s, "sine_rev")
            } else { (false, 0.0, "done") }
        } else {
            if t < 0.5 { (true, 0.0, "init") }
            else if t < 0.5 + duration_s { (true, rpm, "const_spin") }
            else { (false, 0.0, "rest") }
        };
        if last_cmd.elapsed() >= Duration::from_millis(5) {
            if enable { device.set_output(true, ControlMode::Speed, target_rpm); }
            else { device.set_output(false, ControlMode::Current, 0.0); }
            last_cmd = Instant::now();
        }
        if let Some(sample) = poll(device)? {
            last_sample = Instant::now();
            cur_pos = sample.output_position_rad;
            let report = device.observe().ok_or("No speed test report")?;
            let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
            let watched = sample.variables.iter().map(|v| v.value.to_string()).collect::<Vec<_>>().join("|");
            writeln!(csv,"{t},{phase},{},{},{},{},{},{target_rpm},{},{},{},{speed},{},{},{},{},{},{watched}",
                sample.device_time_us,sample.device_sequence,report.statusword,report.faults,report.valid,
                sample.load_torque_nm.unwrap_or(f64::NAN),sample.electromagnetic_torque_nm.unwrap_or(f64::NAN),
                sample.iq_a,sample.motor_position_rad,sample.output_position_rad,sample.bus_v,
                sample.motor_temperature_c.unwrap_or(f64::NAN),sample.inverter_temperature_c.unwrap_or(f64::NAN)
            ).map_err(|e| e.to_string())?;
            if mode == "horiz" {
                if let Some(reason) = guard.check(t, speed, sample.iq_a, sample.load_torque_nm, sample.bus_v, report.faults) {
                    engage_asc_brake(device, output, start, &reason, 5.0, csv, false);
                    return Err(format!("Horiz speed ASC guard at {t:.3}s: {reason}"));
                }
            } else if report.faults != 0 || !speed.is_finite() || speed.abs() > 2.5 ||
                !sample.iq_a.is_finite() || sample.iq_a.abs() > 4.0 || !(10.0..=60.0).contains(&sample.bus_v) {
                return Err(format!("Speed test guard at {t:.3}s: speed={speed:.3}, iq={:.3}, faults=0x{:x}, bus={:.2}",
                    sample.iq_a, report.faults, sample.bus_v));
            }
        }
        if last_sample.elapsed() > Duration::from_millis(100) {
            if mode == "horiz" {
                engage_asc_brake(device, output, start, "Speed test feedback stale", 5.0, csv, false);
            }
            return Err("Speed test feedback stale".into());
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn commission(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path, name: &str, csv: &mut Vec<u8>) -> Result<(), String> {
    let action = match name {
        "electrical" => rtlink::CommissioningAction::ElectricalZero,
        "torque-zero" => rtlink::CommissioningAction::LoadTorqueZero,
        "friction" => rtlink::CommissioningAction::Friction,
        "torque-ripple" => rtlink::CommissioningAction::TorqueRipple,
        _ => return Err("Unknown commissioning action".into()),
    };
    let friction = name == "friction";
    let ripple = name == "torque-ripple";
    let free_spin = friction || ripple;
    if free_spin {
        save(output.join("commission_guards.json"),&json!({"kind":name,"free_axis_confirmation_required":true,
            "current_limit_a":3.5,"speed_limit_rad_s":if friction {1.2} else {0.5},
            "travel_limit_rad":25.0,"load_limit_nm":10.0,"timeout_s":if ripple {900} else {610}}))?;
    }
    let mut first = None;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(sample) = poll(device)? { first = Some(sample); }
        thread::sleep(Duration::from_millis(2));
    }
    let first = first.ok_or("No preflight sample")?;
    let report = device.observe().ok_or("No preflight report")?;
    let permitted = if name == "electrical" { rtlink::FAULT_ELECTRICAL_OFFSET } else { 0 };
    let required_valid = if name == "electrical" { 3 } else { 7 };
    if report.faults & !permitted != 0 || first.speed_rpm.abs() > 0.5 || report.valid & required_valid != required_valid {
        return Err(format!("Commissioning preflight failed: {report:?}"));
    }
    if free_spin && (!report.calibrated || first.speed_rpm.abs()>0.2 ||
        first.load_torque_nm.is_none_or(|load| !load.is_finite() || load.abs()>2.0) || !(10.0..=60.0).contains(&first.bus_v)) {
        return Err(format!("{name} preflight failed"));
    }
    writeln!(csv,"host_s,device_us,faults,valid,progress,error,load_nm,iq_a,speed_rad_s,motor_position_rad,output_position_rad,bus_v,watch_values").map_err(|e| e.to_string())?;
    device.commission(action)?;
    let started = Instant::now();
    let mut last_sample = Instant::now();
    let mut last_report = Instant::now();
    let mut active_seen = false;
    loop {
        if let Some(sample) = poll(device)? {
            last_sample = Instant::now();
            let report = device.observe().ok_or("No commissioning report")?;
            active_seen |= report.calibrating;
            let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
            let watched = sample.variables.iter().map(|v| v.value.to_string()).collect::<Vec<_>>().join("|");
            writeln!(csv,"{},{},{},{},{},{},{},{},{},{},{},{},{}",started.elapsed().as_secs_f64(),sample.device_time_us,report.faults,report.valid,report.calibration_progress,report.calibration_error,sample.load_torque_nm.unwrap_or(f64::NAN),sample.iq_a,speed,sample.motor_position_rad,sample.output_position_rad,sample.bus_v,watched).map_err(|e| e.to_string())?;
            let max_speed = if friction { 1.2 } else { 0.5 };
            let max_iq = if free_spin { 3.5 } else { 1.5 };
            let max_travel = if free_spin { 25.0 } else { 0.35 };
            if !speed.is_finite() || speed.abs() > max_speed ||
                !sample.iq_a.is_finite() || sample.iq_a.abs() > max_iq ||
                !sample.output_position_rad.is_finite() ||
                (sample.output_position_rad-first.output_position_rad).abs() > max_travel ||
                (free_spin && (sample.load_torque_nm.is_none_or(|load| !load.is_finite() || load.abs()>10.0) ||
                    !(10.0..=60.0).contains(&sample.bus_v))) {
                return Err(format!("Commissioning motion/current guard triggered: speed={speed:.4}, iq={:.3}, travel={:.3}, load={:?}, bus_v={:.2}",
                    sample.iq_a, (sample.output_position_rad-first.output_position_rad).abs(), sample.load_torque_nm, sample.bus_v));
            }
            if report.faults & !permitted != 0 || (active_seen && report.calibration_error != 0) {
                save(output.join("commission_result.json"), &json!({"report":format!("{report:?}")}))?;
                return Err(format!("Commissioning failed: {report:?}"));
            }
            if last_report.elapsed() > Duration::from_secs(5) {
                println!("{}: {:.1} s, progress {:.1}%, load {:.4} Nm, speed {:.4} rad/s",name,started.elapsed().as_secs_f64(),report.calibration_progress*100.0,sample.load_torque_nm.unwrap_or(f64::NAN),speed);
                last_report = Instant::now();
            }
            if active_seen && !report.calibrating {
                save(output.join("commission_result.json"), &json!({"report":format!("{report:?}"),"seconds":started.elapsed().as_secs_f64()}))?;
                if report.calibration_progress < 0.999 { return Err("Commissioning stopped without completion".into()); }
                if free_spin || name == "torque-zero" {
                    device.set_output(false,ControlMode::Current,0.0);
                    device.parameters(ParameterAction::Refresh)?;
                    let until = Instant::now()+Duration::from_secs(20);
                    loop {
                        poll(device)?;
                        let snapshot = device.parameter_snapshot();
                        if let Some(error)=snapshot.error {return Err(error);}
                        if snapshot.available && !snapshot.busy {break;}
                        if Instant::now()>until {return Err("Commissioning result refresh timeout".into());}
                        thread::sleep(Duration::from_millis(2));
                    }
                    save(output.join("commission_parameters_after.json"),&device.parameter_snapshot())?;
                }
                println!("{name} completed in {:.2} s",started.elapsed().as_secs_f64());
                return Ok(());
            }
        }
        if last_sample.elapsed() > Duration::from_millis(100) { return Err("Commissioning feedback stale".into()); }
        if !active_seen && started.elapsed() > Duration::from_secs(3) { return Err("Commissioning did not start".into()); }
        if started.elapsed() > Duration::from_secs(if name == "electrical" { 120 } else if ripple { 900 } else { 610 }) { return Err("Commissioning timeout".into()); }
        thread::sleep(Duration::from_millis(2));
    }
}

fn verify_command_timeout(device: &mut rtlink::jlink::JlinkDevice, stream: &mut rtlink::jlink::bench::ControlStream,
                          output: &std::path::Path) -> Result<(), String> {
    let stats = device.bench_fast_stats()?.ok_or("Timeout check requires fast mailbox")?;
    let stats = serde_json::to_value(stats).map_err(|error| error.to_string())?;
    save(output.join("timeout_before.json"),&stats)?;
    let accepted_us = stats["last_accepted_us"].as_u64().ok_or("Missing acceptance timestamp")? as u32;
    let start = Instant::now();
    let mut fresh = start;
    let mut disabled_after_us = None;
    let mut quiet_after_timeout = false;
    let mut rows = Vec::new();
    while start.elapsed() < Duration::from_millis(220) {
        for frame in device.bench_stream_read(stream)? {
            fresh = Instant::now();
            let elapsed_us = frame.sample.device_time_us.wrapping_sub(accepted_us);
            if elapsed_us >= 0x8000_0000 { continue; }
            let speed = frame.sample.speed_rpm*std::f64::consts::TAU/60.0;
            rows.push(json!({"elapsed_us":elapsed_us,"status":frame.status,"statusword":frame.statusword,
                "faults":frame.faults,"iq_a":frame.sample.iq_a,"load_nm":frame.sample.load_torque_nm,"speed_rad_s":speed}));
            let expected_timeout = elapsed_us >= 95000 && frame.status == 4 && frame.statusword & 4 == 0;
            if frame.faults & !(if expected_timeout {16} else {0}) != 0 || frame.valid & 7 != 7 || !speed.is_finite() || speed.abs()>0.1 ||
                !frame.sample.iq_a.is_finite() || frame.sample.iq_a.abs()>3.8 ||
                frame.sample.load_torque_nm.is_none_or(|load| !load.is_finite() || load.abs()>1.0) {
                save(output.join("timeout_samples.json"),&rows)?;
                return Err("Command timeout test measurement guard".into());
            }
            if frame.status == 4 && frame.statusword & 4 == 0 {
                disabled_after_us.get_or_insert(elapsed_us);
                quiet_after_timeout |= elapsed_us >= 150000 && frame.sample.iq_a.abs()<0.1;
            } else if disabled_after_us.is_some() || elapsed_us > 115000 {
                save(output.join("timeout_samples.json"),&rows)?;
                return Err("Command timeout did not hold output disabled".into());
            }
        }
        if fresh.elapsed() > Duration::from_millis(30) { return Err("Timeout test feedback stale".into()); }
        thread::sleep(Duration::from_millis(1));
    }
    save(output.join("timeout_samples.json"),&rows)?;
    let passed = disabled_after_us.is_some_and(|elapsed| (95000..=115000).contains(&elapsed)) && quiet_after_timeout;
    save(output.join("timeout_result.json"),&json!({"passed":passed,"disabled_after_us":disabled_after_us,
        "quiet_after_timeout":quiet_after_timeout,"no_writes_duration_ms":start.elapsed().as_secs_f64()*1000.0}))?;
    if !passed { return Err("Command timeout verification failed".into()); }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn fast_sine(device: &mut rtlink::jlink::JlinkDevice, output: &std::path::Path, csv: &mut Vec<u8>, writes: &mut CommandLog,
             amplitude_nm: f64, bias_nm: f64, hz: f64, cycles: u32, hss_hz: u32, command_hz: u32, plant_probe: bool, verify_timeout: bool, hss_watches: bool, torque_limit_nm: f64, current_limit_a: f64, speed_limit_rad_s: f64, travel_limit_rad: f64) -> Result<(), String> {
    let mut initial = None;
    let preflight = Instant::now();
    while preflight.elapsed() < Duration::from_secs(2) {
        if let Some(sample) = poll(device)? { initial = Some(sample); }
        thread::sleep(Duration::from_millis(2));
    }
    let initial = initial.ok_or("No fast sine preflight sample")?;
    let report = device.observe().ok_or("No fast sine preflight report")?;
    if report.faults != 0 || !report.calibrated || report.valid & 7 != 7 || report.statusword & 4 != 0 ||
        initial.load_torque_nm.is_none_or(|value| !value.is_finite() || value.abs() > 1.0) ||
        !initial.speed_rpm.is_finite() || initial.speed_rpm.abs() > 0.5 {
        return Err("Fast sine preflight failed".into());
    }
    let mut stream = if hss_watches { device.bench_stream_start_diagnostics(hss_hz)? }
        else { device.bench_stream_start(hss_hz)? };
    device.set_output(true, ControlMode::Current, 0.0);
    writeln!(csv,"host_s,phase,device_us,sequence,statusword,faults,valid,command_nm,load_nm,electromagnetic_nm,iq_a,speed_rad_s,motor_position_rad,output_position_rad,bus_v,motor_c,inverter_c,watch_values,hss_s,command_sequence,accepted_commit").map_err(|error| error.to_string())?;
    let start = Instant::now();
    let mut next = start;
    let command_period = Duration::from_nanos(1_000_000_000/u64::from(command_hz));
    let mut last_drain = start;
    let mut last_fresh = start;
    let mut enabled_at = None;
    let mut last_watch = start;
    let mut watch_csv = Vec::new();
    writeln!(watch_csv,"host_s,phase,target_nm,watch_values").map_err(|error| error.to_string())?;
    let mut stable_at = None;
    let mut stationary_load_nm: Option<f64> = None;
    let mut bias_at = None;
    let mut wave_at = None;
    let mut recovery_at = None;
    let mut samples = 0u64;
    loop {
        if Instant::now() < next { std::hint::spin_loop(); continue; }
        let target = if let Some(wave_at) = wave_at {
            let elapsed = Instant::now().duration_since(wave_at).as_secs_f64();
            if elapsed >= f64::from(cycles)/hz {
                let recovering = recovery_at.get_or_insert_with(Instant::now);
                let remaining = (bias_nm.abs()-25.0*recovering.elapsed().as_secs_f64()).max(0.0);
                bias_nm.signum()*remaining
            } else { bias_nm + amplitude_nm * (std::f64::consts::TAU * hz * elapsed).sin() }
        } else if let Some(bias_at) = bias_at {
            bias_nm.signum()*(25.0*Instant::now().duration_since(bias_at).as_secs_f64()).min(bias_nm.abs())
        } else { 0.0 };
        let phase = if recovery_at.is_some() { "recovery" } else if wave_at.is_some() { "sine" } else if bias_at.is_some() { "sine_bias_prepare" } else { "sine_prepare" };
        let before = start.elapsed().as_secs_f64();
        let commit = device.bench_write_target(target)?;
        let after = start.elapsed().as_secs_f64();
        writes.push((before, after, commit, target, phase));
        advance_deadline(&mut next, command_period);
        if last_drain.elapsed() >= Duration::from_millis(2) {
            last_drain = Instant::now();
            for frame in device.bench_stream_read(&mut stream)? {
                samples += 1;
                last_fresh = Instant::now();
                let sample = frame.sample;
                let speed = sample.speed_rpm * std::f64::consts::TAU / 60.0;
                let load = sample.load_torque_nm.unwrap_or(f64::NAN);
                if sample.variables.iter().any(|reading| !reading.value.is_finite()) {
                    return Err("HSS diagnostic variable is not finite".into());
                }
                let watched = sample.variables.iter().map(|reading| reading.value.to_string()).collect::<Vec<_>>().join("|");
                writeln!(csv,"{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    start.elapsed().as_secs_f64(),phase,sample.device_time_us,sample.device_sequence,
                    frame.statusword,frame.faults,frame.valid,sample.command_torque_nm.unwrap_or(f64::NAN),load,
                    sample.electromagnetic_torque_nm.unwrap_or(f64::NAN),sample.iq_a,speed,sample.motor_position_rad,
                    sample.output_position_rad,sample.bus_v,sample.motor_temperature_c.unwrap_or(f64::NAN),
                    sample.inverter_temperature_c.unwrap_or(f64::NAN),watched,frame.at.saturating_duration_since(start).as_secs_f64(),
                    sample.command_sequence.unwrap_or(0),frame.accepted_commit).map_err(|error| error.to_string())?;
                if frame.faults != 0 || frame.valid & 7 != 7 || frame.status != 1 ||
                    !speed.is_finite() || speed.abs() > speed_limit_rad_s ||
                    !sample.output_position_rad.is_finite() || (sample.output_position_rad-initial.output_position_rad).abs() > travel_limit_rad ||
                    !sample.iq_a.is_finite() || sample.iq_a.abs() > current_limit_a ||
                    !load.is_finite() || load.abs() > torque_limit_nm || !(10.0..=60.0).contains(&sample.bus_v) {
                    return Err(format!("Fast sine guard at {:.6} s: load {load:.4} Nm, iq {:.4} A, speed {speed:.4} rad/s, faults0x{:08x}, valid0x{:02x}, status{}",
                        start.elapsed().as_secs_f64(),sample.iq_a,frame.faults,frame.valid,frame.status));
                }
                if !plant_probe && wave_at.is_some() && sample.command_torque_nm.is_none_or(|command|
                    !command.is_finite() || (load-command).abs() > (4.0*amplitude_nm).max(0.5)) {
                    return Err(format!("Fast sine tracking guard at {:.6} s: load {load:.4} Nm, accepted target {:?} Nm",
                        start.elapsed().as_secs_f64(),sample.command_torque_nm));
                }
                if frame.statusword & 0x6f == 0x27 { enabled_at.get_or_insert_with(Instant::now); }
                let prepare_target = if bias_at.is_some() && recovery_at.is_none() { bias_nm } else { 0.0 };
                let load_stable = if plant_probe {
                    let anchor = stationary_load_nm.get_or_insert(load);
                    if (load-*anchor).abs() > 0.05 {
                        *anchor = load;
                        false
                    } else { true }
                } else { (load-prepare_target).abs() < 0.1 };
                if sample.command_torque_nm.is_some_and(|value| (value-prepare_target).abs() < 0.001) && load_stable && speed.abs() < 0.01 {
                    stable_at.get_or_insert_with(Instant::now);
                } else { stable_at = None; }
                let stable = stable_at.is_some_and(|at| at.elapsed() >= Duration::from_millis(300));
                if wave_at.is_none() && enabled_at.is_some_and(|at: Instant| at.elapsed() >= Duration::from_secs(1)) && stable {
                    if bias_nm != 0.0 && bias_at.is_none() {
                        bias_at = Some(Instant::now());
                        stable_at = None;
                    } else if bias_at.is_none_or(|at: Instant| at.elapsed() >= Duration::from_secs(1)) {
                        wave_at = Some(Instant::now());
                        stable_at = None;
                    }
                }
                if recovery_at.is_some() && stable {
                    if verify_timeout { verify_command_timeout(device,&mut stream,output)?; }
                    device.set_output(false, ControlMode::Current, 0.0);
                    device.bench_write_target(0.0)?;
                    device.bench_stream_stop()?;
                    let duration_s = start.elapsed().as_secs_f64();
                    fs::write(output.join("watch_samples.csv"),&watch_csv).map_err(|error| error.to_string())?;
                    save(output.join("result.json"),&json!({"samples":samples,"duration_s":duration_s,
                        "writes":writes.len(),"write_hz":writes.len() as f64/duration_s,
                        "wave_start_host_s":wave_at.map(|at| at.duration_since(start).as_secs_f64()),
                        "hss_hz":stream.stream.clock.actual_hz(),"hss_frames":stream.stream.clock.frames,
                        "hss_max_interval_us":stream.stream.clock.max_interval_us,
                        "hss_invalid_frames":stream.invalid_frames,"hss_duplicate_frames":stream.duplicate_frames,
                        "hss_watches":hss_watches,"diagnostics_atomic_with_feedback":false}))?;
                    println!("Fast sine completed: {samples} valid frames, {:.2} writes/s",writes.len() as f64/duration_s);
                    return Ok(());
                }
            }
        }
        if last_fresh.elapsed() > Duration::from_millis(100) { return Err("Fast sine feedback stale for 100 ms".into()); }
        if !hss_watches && last_watch.elapsed() >= Duration::from_millis(20) {
            last_watch = Instant::now();
            let values = device.bench_read_watches();
            if !values.is_empty() {
                if values.iter().any(|reading| !reading.value.is_finite()) { return Err("Diagnostic watch read failed".into()); }
                let values = values.iter().map(|reading| reading.value.to_string()).collect::<Vec<_>>().join("|");
                writeln!(watch_csv,"{},{},{},{}",start.elapsed().as_secs_f64(),phase,target,values).map_err(|error| error.to_string())?;
            }
        }
        if enabled_at.is_none() && start.elapsed() > Duration::from_secs(2) { return Err("Fast sine enable timeout".into()); }
        if wave_at.is_none() && start.elapsed() > Duration::from_secs(10) { return Err("Fast sine zero preparation timeout".into()); }
        if recovery_at.is_some_and(|at| at.elapsed() > Duration::from_secs(8)) { return Err("Fast sine recovery timeout".into()); }
        if start.elapsed().as_secs_f64() > f64::from(cycles)/hz+20.0 { return Err("Fast sine session timeout".into()); }
    }
}

fn run(device: &mut rtlink::jlink::JlinkDevice, args: &[String], csv: &mut Vec<u8>, writes: &mut CommandLog) -> Result<(), String> {
    let argument = |key: &str| args.windows(2).find(|p| p[0] == key).map(|p| p[1].as_str());
    let output = PathBuf::from(argument("--output").ok_or("--output required")?);
    if output.exists() { return Err("Output directory already exists".into()); }
    fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    let serial = argument("--serial").ok_or("--serial required")?.parse().map_err(|_| "Invalid serial")?;
    let has_pulse = argument("--pulse-nm").is_some();
    let has_sine = argument("--sine-amplitude-nm").is_some();
    let fast = args.iter().any(|arg| arg == "--fast-sine");
    if (matches!(argument("--commission"), Some("friction") | Some("torque-ripple")) || argument("--speed-mode").is_some()) && !args.iter().any(|arg| arg == "--free-axis-confirmed") {
        return Err("Free-axis commissioning and speed tests require --free-axis-confirmed after physical unlocking".into());
    }
    let plant_probe = args.iter().any(|arg| arg == "--plant-probe");
    let verify_timeout = args.iter().any(|arg| arg == "--verify-command-timeout");
    let hss_watches = args.iter().any(|arg| arg == "--hss-watches");
    let command_hz: u32 = argument("--command-hz").unwrap_or("1000").parse().map_err(|_| "Invalid command rate")?;
    if !(500..=10000).contains(&command_hz) { return Err("Fast command rate must be 500..10000 Hz".into()); }
    let has_waveform = has_pulse || has_sine;
    if hss_watches && ((!fast && !args.iter().any(|arg| arg == "--transport-benchmark")) || argument("--elf").is_none() || argument("--watch").is_none()) {
        return Err("HSS watches require fast sine or transport benchmark, matching ELF and explicit watches".into());
    }
    let sine_amplitude_nm: f64 = argument("--sine-amplitude-nm").unwrap_or("0").parse().map_err(|_| "Invalid sine amplitude")?;
    let sine_bias_nm: f64 = argument("--sine-bias-nm").unwrap_or("0").parse().map_err(|_| "Invalid sine bias")?;
    let sine_hz: f64 = argument("--sine-hz").unwrap_or("0.1").parse().map_err(|_| "Invalid sine frequency")?;
    let sine_cycles: u32 = argument("--sine-cycles").unwrap_or("4").parse().map_err(|_| "Invalid sine cycles")?;
    let sine_command_period_ms: u64 = argument("--sine-command-period-ms").unwrap_or("10").parse().map_err(|_| "Invalid sine command period")?;
    let pulse_nm: f64 = argument("--pulse-nm").unwrap_or("0").parse().map_err(|_| "Invalid torque")?;
    let pulse_ms: u64 = argument("--pulse-ms").unwrap_or("100").parse().map_err(|_| "Invalid duration")?;
    let torque_limit_nm: f64 = argument("--max-torque-nm").unwrap_or("5").parse().map_err(|_| "Invalid torque limit")?;
    let current_limit_a: f64 = argument("--max-current-a").unwrap_or("1.5").parse().map_err(|_| "Invalid current limit")?;
    let speed_limit_rad_s: f64 = argument("--max-speed-rad-s").unwrap_or("0.5").parse().map_err(|_| "Invalid speed limit")?;
    let travel_limit_rad: f64 = argument("--max-travel-rad").unwrap_or("0.15").parse().map_err(|_| "Invalid travel limit")?;
    let preload_limit_nm: f64 = argument("--preload-limit-nm").unwrap_or("1").parse().map_err(|_| "Invalid preload limit")?;
    let waveform_s = if has_sine { 1.0 + f64::from(sine_cycles) / sine_hz } else { 1.0 + pulse_ms as f64 / 1000.0 };
    if !torque_limit_nm.is_finite() || !(0.0..=55.0).contains(&torque_limit_nm) ||
        !current_limit_a.is_finite() || !(0.0..=25.0).contains(&current_limit_a) ||
        !speed_limit_rad_s.is_finite() || !(0.05..=20.0).contains(&speed_limit_rad_s) ||
        !travel_limit_rad.is_finite() || !(0.05..=0.5).contains(&travel_limit_rad) ||
        !preload_limit_nm.is_finite() || !(0.0..=torque_limit_nm).contains(&preload_limit_nm) ||
        !pulse_nm.is_finite() || pulse_nm.abs() > torque_limit_nm || pulse_ms > 5000 {
        return Err("Pulse exceeds bench limits".into());
    }
    if has_sine && (has_pulse || argument("--commission").is_some() ||
        !sine_amplitude_nm.is_finite() || sine_amplitude_nm <= 0.0 || sine_amplitude_nm > torque_limit_nm ||
        !sine_hz.is_finite() || !(0.05..=if fast {80.0} else {2.0}).contains(&sine_hz) ||
        !(2..=if fast {1000} else {20}).contains(&sine_cycles) || !(2..=20).contains(&sine_command_period_ms) ||
        !waveform_s.is_finite() || waveform_s > 121.0) {
        return Err("Sine waveform exceeds bench limits".into());
    }
    if fast && (!has_sine || sine_amplitude_nm > 50.0) {
        return Err("Fast sine permits <=50.0 Nm".into());
    }
    if plant_probe && (!fast || sine_bias_nm != 0.0 || sine_amplitude_nm > 0.2 || torque_limit_nm > 2.0) {
        return Err("Plant probe requires unbiased fast sine <=0.2 Nm and measured torque guard <=2 Nm".into());
    }
    if verify_timeout && (!fast || plant_probe || sine_bias_nm != 0.0 || sine_amplitude_nm > 0.05 ||
        torque_limit_nm > 1.0 || !args.iter().any(|arg| arg == "--fast-mailbox")) {
        return Err("Timeout check requires unbiased closed-loop fast mailbox sine <=0.05 Nm and <=1 Nm guard".into());
    }
    if !sine_bias_nm.is_finite() || sine_bias_nm.abs() > 50.0 ||
        (sine_bias_nm != 0.0 && !fast) || sine_bias_nm.abs()+sine_amplitude_nm > torque_limit_nm {
        return Err("Sine bias requires fast mode and must remain within 50 Nm and torque guard".into());
    }
    save(output.join("test_config.json"), &json!({
        "waveform":if has_sine {"sine"} else if has_pulse {"pulse"} else {"disabled"},
        "sine_amplitude_nm":sine_amplitude_nm,"sine_bias_nm":sine_bias_nm,"sine_hz":sine_hz,"sine_cycles":sine_cycles,
        "sine_command_period_ms":sine_command_period_ms,
        "fast_sine":fast,"command_hz":command_hz,"plant_probe":plant_probe,"verify_command_timeout":verify_timeout,
        "hss_watches":hss_watches,"diagnostics_atomic_with_feedback":false,
        "plant_stationary_band_nm":if plant_probe {Some(0.05)} else {None},
        "tracking_guard_nm":if fast && !plant_probe {Some((4.0*sine_amplitude_nm).max(0.5))} else {None},
        "requested_command_period_ms":if fast {1000.0/f64::from(command_hz)} else {sine_command_period_ms as f64},
        "zero_prepare_minimum_s":1.0,"zero_prepare_stable_s":0.3,
        "zero_prepare_torque_band_nm":0.1,"zero_prepare_timeout_s":5.0,
        "waveform_s":waveform_s,"pulse_nm":pulse_nm,"pulse_ms":pulse_ms,
        "torque_limit_nm":torque_limit_nm,"current_limit_a":current_limit_a,
        "preload_limit_nm":preload_limit_nm,"speed_limit_rad_s":speed_limit_rad_s,"travel_limit_rad":travel_limit_rad
    }))?;
    let mut watches = Vec::new();
    let mut all_variables = Vec::new();
    if let Some(path) = argument("--elf") {
        let symbols = rtlink::jlink::symbols::load(std::path::Path::new(path))?;
        save(output.join("symbols.json"), &symbols.variables)?;
        let names: Vec<&str> = argument("--watch").unwrap_or("").split(';').filter(|s| !s.is_empty()).collect();
        let mut selected = Vec::new();
        for name in names {
            selected.push(symbols.variables.iter().find(|v| v.name == name).ok_or_else(|| format!("Unknown watch {name}"))?.clone());
        }
        selected.sort_by_key(|v| v.address);
        save(output.join("watches.json"), &selected)?;
        watches = selected;
        all_variables = symbols.variables;
    }
    let speed_khz: u32 = argument("--swd-khz").unwrap_or("4000").parse().map_err(|_| "Invalid SWD rate")?;
    if !(4000..=50000).contains(&speed_khz) {
        return Err("Bench SWD rate must be 4000..50000 kHz".into());
    }
    device.set_connection(Some(serial), speed_khz);
    device.set_sample_rate(500);
    device.set_high_speed_sampling(false);
    device.connect(&RuntimeSettings { mode: ControlMode::Current })?;
    device.set_output(false, ControlMode::Current, 0.0);
    let build = device.firmware_build();
    save(output.join("connected.json"), &json!({"build":build,"requested_swd_khz":speed_khz,"report":format!("{:?}",device.observe())}))?;
    if (has_waveform || argument("--commission").is_some()) && (argument("--expected-build").is_none() || argument("--expected-build") != build.as_deref()) {
        return Err("Pulse requires matching --expected-build from the verified torque-limited firmware".into());
    }
    device.parameters(ParameterAction::Refresh)?;
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        poll(device)?;
        let snapshot = device.parameter_snapshot();
        if let Some(error) = snapshot.error { return Err(error); }
        if snapshot.available && !snapshot.busy && !snapshot.entries.is_empty() { break; }
        if Instant::now() > until { return Err("Parameter refresh timeout".into()); }
        thread::sleep(Duration::from_millis(2));
    }
    save(output.join("parameters_before.json"), &device.parameter_snapshot())?;
    if args.iter().any(|arg| arg == "--reset-fault") { device.reset_fault(); }
    if let Some(path) = argument("--apply") {
        let values: Vec<serde_json::Value> = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let snapshot = device.parameter_snapshot();
        let changes = values.iter().map(|value| {
            let id = value["id"].as_u64().ok_or("Parameter id missing")? as u32;
            let instance = value["instance"].as_u64().unwrap_or(0) as u32;
            let parameter = snapshot.entries.iter().find(|p| p.key.id == id && p.key.instance == instance).ok_or("Unknown parameter")?;
            let number = value["value"].as_f64().ok_or("Parameter value missing")?;
            if !number.is_finite() || number < parameter.minimum || number > parameter.maximum { return Err("Parameter outside range"); }
            let new_value = match parameter.value {
                rtlink::ParameterValue::Float(_) => rtlink::ParameterValue::Float(number as f32),
                rtlink::ParameterValue::Bool(_) => rtlink::ParameterValue::Bool(number != 0.0),
            };
            Ok((parameter.key, new_value))
        }).collect::<Result<Vec<_>, &str>>()?;
        for batch in changes.chunks(11) {
            let revision = device.parameter_snapshot().revision;
            device.parameters(ParameterAction::Apply { changes: batch.to_vec(), revision })?;
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                poll(device)?;
                let snapshot = device.parameter_snapshot();
                if let Some(error) = snapshot.error { return Err(error); }
                if !snapshot.busy { break; }
                if Instant::now() > until { return Err("Parameter write timeout".into()); }
                thread::sleep(Duration::from_millis(2));
            }
        }
        save(output.join("parameters_after.json"), &device.parameter_snapshot())?;
    }
    if args.iter().any(|arg| arg == "--save-parameters") {
        device.parameters(ParameterAction::Save { revision: device.parameter_snapshot().revision })?;
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            poll(device)?;
            let snapshot = device.parameter_snapshot();
            if let Some(error) = snapshot.error { return Err(error); }
            if !snapshot.busy { break; }
            if Instant::now() > until { return Err("Parameter save timeout".into()); }
            thread::sleep(Duration::from_millis(2));
        }
        save(output.join("parameters_saved.json"), &device.parameter_snapshot())?;
    }
    device.set_watches(watches);
    if args.iter().any(|arg| arg == "--transport-benchmark") {
        if has_waveform || argument("--commission").is_some() { return Err("Transport benchmark must be disabled".into()); }
        let hss_hz = argument("--hss-hz").map(|value| value.parse::<u32>().map_err(|_| "Invalid HSS rate")).transpose()?;
        return transport_benchmark(device, &output, hss_hz, command_hz, hss_watches);
    }
    if args.iter().any(|argument| argument == "--fast-mailbox") {
        if !fast || argument("--expected-build") != build.as_deref() || argument("--elf").is_none() {
            return Err("Fast mailbox requires fast sine and the matching firmware ELF/build".into());
        }
        let address = device.bench_fast_configure(&all_variables)?;
        save(output.join("fast_mailbox.json"),&json!({"address":address,"build":build}))?;
    }
    if fast {
        let snapshot = device.parameter_snapshot();
        if plant_probe && [0x6001,0x6002,0x6003,0x6701].iter().any(|id|
            !snapshot.entries.iter().any(|entry| entry.key.id == *id &&
                matches!(entry.value,rtlink::ParameterValue::Float(value) if value == 0.0))) {
            return Err("Plant probe requires verified zero Kt, Ks, Kv and DOB gain".into());
        }
        let slew_nm_s = snapshot.entries.iter().find(|entry| entry.key.id == 0x6005)
            .and_then(|entry| if let rtlink::ParameterValue::Float(value) = entry.value { Some(f64::from(value)) } else { None })
            .unwrap_or(5.0);
        let requested_rate_nm_s = sine_amplitude_nm * std::f64::consts::TAU * sine_hz;
        if slew_nm_s > 0.0 && requested_rate_nm_s > 0.8*slew_nm_s {
            return Err("Sine slope exceeds 80% of the confirmed reference slew rate".into());
        }
        save(output.join("reference_rate_check.json"),&json!({"slew_nm_s":slew_nm_s,"requested_peak_rate_nm_s":requested_rate_nm_s}))?;
        let hss_hz = argument("--hss-hz").unwrap_or("750").parse().map_err(|_| "Invalid HSS rate")?;
        return fast_sine(device,&output,csv,writes,sine_amplitude_nm,sine_bias_nm,sine_hz,sine_cycles,hss_hz,command_hz,plant_probe,verify_timeout,hss_watches,torque_limit_nm,current_limit_a,speed_limit_rad_s,travel_limit_rad);
    }
    if let Some(name) = argument("--commission") { return commission(device, &output, name, csv); }
    if args.iter().any(|arg| arg == "--output-zero") { return output_zero_cmd(device, &output); }
    if args.iter().any(|arg| arg == "--gravity-id") {
        let max_rad: f64 = argument("--grav-max-rad").unwrap_or("1.2").parse().map_err(|_| "Invalid --grav-max-rad")?;
        if !max_rad.is_finite() || !(0.3..=1.6).contains(&max_rad) {
            return Err("--grav-max-rad must be in 0.3..1.6 rad".into());
        }
        return gravity_id_test(device, &output, max_rad, csv);
    }
    let guard_speed: f64 = argument("--guard-speed").unwrap_or("4.0").parse().map_err(|_| "Invalid --guard-speed")?;
    let guard_iq: f64 = argument("--guard-iq").unwrap_or("12.0").parse().map_err(|_| "Invalid --guard-iq")?;
    let guard_torque: f64 = argument("--guard-torque").unwrap_or("25.0").parse().map_err(|_| "Invalid --guard-torque")?;
    let guard_hf_torque: f64 = argument("--guard-hf-torque").unwrap_or("2.5").parse().map_err(|_| "Invalid --guard-hf-torque")?;
    let guard_hf_iq: f64 = argument("--guard-hf-iq").unwrap_or("3.0").parse().map_err(|_| "Invalid --guard-hf-iq")?;
    let asc_hold_s: f64 = argument("--asc-hold-s").unwrap_or("5.0").parse().map_err(|_| "Invalid --asc-hold-s")?;
    if let Some(mode) = argument("--asc-test") {
        let dur: f64 = argument("--capture-s").unwrap_or("4.0").parse().map_err(|_| "Invalid --capture-s")?;
        if !dur.is_finite() || !(1.0..=60.0).contains(&dur) {
            return Err("ASC test duration must be 1..60 s".into());
        }
        return asc_test(device, &output, mode, dur, csv);
    }
    if args.iter().any(|arg| arg == "--active-swing") {
        let amp: f64 = argument("--swing-amp").unwrap_or("0.7").parse().map_err(|_| "Invalid --swing-amp")?;
        let hz: f64 = argument("--swing-hz").unwrap_or("1.0").parse().map_err(|_| "Invalid --swing-hz")?;
        let dur: f64 = argument("--capture-s").unwrap_or("12.0").parse().map_err(|_| "Invalid --capture-s")?;
        if !amp.is_finite() || !(0.1..=1.2).contains(&amp) || !hz.is_finite() || !(0.2..=2.5).contains(&hz) ||
            !dur.is_finite() || !(3.0..=60.0).contains(&dur) {
            return Err("Active swing parameters out of safe bounds".into());
        }
        return active_swing_test(device, &output, amp, hz, dur, guard_speed, guard_iq, guard_torque, guard_hf_torque, guard_hf_iq, asc_hold_s, csv);
    }
    if args.iter().any(|arg| arg == "--gravity-comp") {
        let sin_nm: f64 = argument("--grav-sin").unwrap_or("0.0").parse().map_err(|_| "Invalid --grav-sin")?;
        let cos_nm: f64 = argument("--grav-cos").unwrap_or("0.0").parse().map_err(|_| "Invalid --grav-cos")?;
        let damp: f64 = argument("--grav-damp").unwrap_or("0.0").parse().map_err(|_| "Invalid --grav-damp")?;
        let dur: f64 = argument("--capture-s").unwrap_or("30.0").parse().map_err(|_| "Invalid --capture-s")?;
        if !sin_nm.is_finite() || sin_nm.abs() > 15.0 || !cos_nm.is_finite() || cos_nm.abs() > 15.0 ||
            !damp.is_finite() || !(0.0..=5.0).contains(&damp) || !dur.is_finite() || !(2.0..=300.0).contains(&dur) {
            return Err("Gravity comp parameters out of safe bounds".into());
        }
        let pd_mode = args.iter().any(|arg| arg == "--pd-mode");
        return gravity_comp_test(device, &output, sin_nm, cos_nm, damp, pd_mode, dur, guard_speed, guard_iq, guard_torque, guard_hf_torque, guard_hf_iq, asc_hold_s, csv);
    }
    if let Some(mode) = argument("--tap-capture") {
        let dur: f64 = argument("--capture-s").unwrap_or("10.0").parse().map_err(|_| "Invalid capture duration")?;
        if !dur.is_finite() || !(1.0..=60.0).contains(&dur) {
            return Err("Capture duration must be 1..60 s".into());
        }
        return tap_capture(device, &output, mode, dur, guard_hf_torque, guard_hf_iq, asc_hold_s, csv);
    }
    if let Some(mode) = argument("--speed-mode") {
        let rpm: f64 = argument("--speed-rpm").unwrap_or("2.0").parse().map_err(|_| "Invalid speed rpm")?;
        let dur: f64 = argument("--speed-s").unwrap_or("12.0").parse().map_err(|_| "Invalid speed duration")?;
        if !rpm.is_finite() || rpm.abs() > 15.0 || !dur.is_finite() || !(1.0..=60.0).contains(&dur) {
            return Err("Speed test parameters out of safe bounds".into());
        }
        return speed_test(device, &output, mode, rpm, dur, csv);
    }
    writeln!(csv,"host_s,phase,device_us,sequence,statusword,faults,valid,command_nm,load_nm,electromagnetic_nm,iq_a,speed_rad_s,motor_position_rad,output_position_rad,bus_v,motor_c,inverter_c,watch_values").map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut last_sample = Instant::now();
    let mut initial_position: Option<f64> = None;
    let mut enable_at: Option<Instant> = None;
    let mut pulse_at: Option<Instant> = None;
    let mut wave_started: Option<Instant> = None;
    let mut prepare_zero_since: Option<Instant> = None;
    let mut recovery_at: Option<Instant> = None;
    let mut sine_updated_at: Option<Instant> = None;
    let mut pulse_commanded = false;
    let mut zero_since: Option<Instant> = None;
    let mut stopped_at: Option<Instant> = None;
    let mut samples = 0;
    loop {
        let elapsed = start.elapsed();
        let mut phase = "disabled";
        if let Some(sample) = poll(device)? {
            samples += 1;
            last_sample = Instant::now();
            let report = device.observe().ok_or("No device report")?;
            if initial_position.is_none() { initial_position = Some(sample.output_position_rad); }
            if enable_at.is_some() && stopped_at.is_none() {
                if report.faults != 0 { return Err(format!("Device faults: 0x{:08x}", report.faults)); }
                if sample.load_torque_nm.is_none() || report.valid & 4 == 0 { return Err("Torque feedback unavailable".into()); }
                if !sample.speed_rpm.is_finite() || sample.speed_rpm.abs() * std::f64::consts::TAU / 60.0 > speed_limit_rad_s { return Err(format!("Speed guard: {speed_limit_rad_s} rad/s")); }
                if !sample.output_position_rad.is_finite() || (sample.output_position_rad - initial_position.unwrap()).abs() > travel_limit_rad { return Err(format!("Travel guard: {travel_limit_rad} rad")); }
                if !sample.iq_a.is_finite() || sample.iq_a.abs() > current_limit_a { return Err(format!("Current guard: {current_limit_a} A")); }
                if sample.load_torque_nm.is_some_and(|v| !v.is_finite() || v.abs() > torque_limit_nm) { return Err(format!("Torque guard: {torque_limit_nm} Nm")); }
                if !(10.0..=60.0).contains(&sample.bus_v) { return Err("Bus voltage outside test range".into()); }
                phase = "enable_zero";
                if report.statusword & 0x6f == 0x27 && pulse_at.is_none() {
                    pulse_at = Some(Instant::now());
                    device.set_output(true, ControlMode::Current, 0.0);
                }
                if let Some(at) = pulse_at {
                    phase = "pulse";
                    if wave_started.is_none() {
                        if sample.command_torque_nm.is_some_and(|value| value.abs() < 0.001) &&
                            sample.load_torque_nm.is_some_and(|value| value.abs() < 0.1) &&
                            sample.speed_rpm.abs() * std::f64::consts::TAU / 60.0 < 0.01 {
                            prepare_zero_since.get_or_insert_with(Instant::now);
                        } else {
                            prepare_zero_since = None;
                        }
                        if at.elapsed() >= Duration::from_secs(1) &&
                            prepare_zero_since.is_some_and(|since| since.elapsed() >= Duration::from_millis(300)) {
                            wave_started = Some(Instant::now());
                        } else if at.elapsed() > Duration::from_secs(5) {
                            return Err("Zero torque preparation timeout".into());
                        }
                    }
                    let wave_elapsed_s = wave_started.map_or(0.0, |started| 1.0 + started.elapsed().as_secs_f64());
                    if has_pulse && recovery_at.is_none() {
                        phase = if wave_elapsed_s < 1.0 { "pulse_prepare" } else { "pulse" };
                        if wave_elapsed_s >= 1.0 && !pulse_commanded {
                            device.set_output(true, ControlMode::Current, pulse_nm);
                            pulse_commanded = true;
                        }
                    }
                    if has_sine && recovery_at.is_none() {
                        let sine_time_s = (wave_elapsed_s - 1.0).max(0.0);
                        phase = if wave_elapsed_s < 1.0 { "sine_prepare" } else { "sine" };
                        let target = sine_amplitude_nm * (std::f64::consts::TAU * sine_hz * sine_time_s).sin();
                        if sine_updated_at.is_none_or(|updated| updated.elapsed() >= Duration::from_millis(sine_command_period_ms)) {
                            device.set_output(true, ControlMode::Current, target);
                            sine_updated_at = Some(Instant::now());
                        }
                    }
                    if wave_elapsed_s >= waveform_s && recovery_at.is_none() {
                        device.set_output(true, ControlMode::Current, 0.0);
                        recovery_at = Some(Instant::now());
                    }
                    if let Some(recovering) = recovery_at {
                        phase = "recovery";
                        if sample.command_torque_nm.is_some_and(|value| value.abs() < 0.001) &&
                            sample.load_torque_nm.is_some_and(|value| value.abs() < 0.1) &&
                            sample.speed_rpm.abs() * std::f64::consts::TAU / 60.0 < 0.01 {
                            zero_since.get_or_insert_with(Instant::now);
                        } else {
                            zero_since = None;
                        }
                        if zero_since.is_some_and(|since| since.elapsed() > Duration::from_millis(300)) {
                            device.set_output(false, ControlMode::Current, 0.0);
                            stopped_at = Some(Instant::now());
                        } else if recovering.elapsed() > Duration::from_secs(5) {
                            return Err("Zero torque recovery timeout".into());
                        }
                    }
                } else if enable_at.is_some_and(|at| at.elapsed() > Duration::from_secs(2)) { return Err("Enable timeout".into()); }
            }
            if elapsed > Duration::from_secs(2) && has_waveform && enable_at.is_none() {
                if report.faults != 0 || !report.calibrated || report.valid & 7 != 7 { return Err(format!("Preflight failed: {report:?}")); }
                if sample.load_torque_nm.is_none_or(|v| !v.is_finite() || v.abs() > preload_limit_nm) { return Err(format!("Preload exceeds {preload_limit_nm} Nm")); }
                if sample.speed_rpm.abs() > 0.5 { return Err("Device must be stationary before pulse".into()); }
                initial_position = Some(sample.output_position_rad);
                enable_at = Some(Instant::now());
                device.set_output(true, ControlMode::Current, 0.0);
            }
            let watched = sample.variables.iter().map(|v| v.value.to_string()).collect::<Vec<_>>().join("|");
            writeln!(csv,"{:.6},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",elapsed.as_secs_f64(),phase,sample.device_time_us,sample.device_sequence,report.statusword,report.faults,report.valid,sample.command_torque_nm.unwrap_or(f64::NAN),sample.load_torque_nm.unwrap_or(f64::NAN),sample.electromagnetic_torque_nm.unwrap_or(f64::NAN),sample.iq_a,sample.speed_rpm*std::f64::consts::TAU/60.0,sample.motor_position_rad,sample.output_position_rad,sample.bus_v,sample.motor_temperature_c.unwrap_or(f64::NAN),sample.inverter_temperature_c.unwrap_or(f64::NAN),watched).map_err(|e| e.to_string())?;
        }
        if last_sample.elapsed() > Duration::from_millis(100) { return Err("Feedback stale for 100 ms".into()); }
        if (!has_waveform && elapsed > Duration::from_secs(5)) || stopped_at.is_some_and(|at| at.elapsed() > Duration::from_secs(1)) { break; }
        if elapsed.as_secs_f64() > waveform_s + 12.0 { return Err("Session timeout".into()); }
        thread::sleep(Duration::from_millis(2));
    }
    save(output.join("result.json"), &json!({"samples":samples,"pulse_nm":pulse_nm,"pulse_ms":pulse_ms,"report":format!("{:?}",device.observe())}))?;
    save(output.join("diagnostics.json"), &json!({"diagnostics":format!("{:#?}",device.driver_diagnostics())}))?;
    println!("Recorded {samples} samples in {}",output.display());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    rtlink::jlink::gate::set_enabled(true);
    if args.iter().any(|arg| arg == "--confirm-core-halt") {
        rtlink::jlink::gate::acknowledge();
    }
    let mcu = args
        .windows(2)
        .find(|pair| pair[0] == "--mcu")
        .map(|pair| pair[1].clone())
        .unwrap_or_default();
    let target = rtlink::jlink::Target::for_mcu(&mcu);
    if target.definition().is_none() {
        eprintln!("请通过 --mcu <id> 指定目标平台");
        std::process::exit(2);
    }
    let mut device = rtlink::jlink::JlinkDevice::with_target(target);
    let mut csv = Vec::with_capacity(16 * 1024 * 1024);
    let mut writes = CommandLog::new();
    let result = run(&mut device, &args, &mut csv, &mut writes);
    let _ = device.bench_stream_stop();
    device.set_output(false, ControlMode::Current, 0.0);
    for _ in 0..5 { device.poll(0.01); thread::sleep(Duration::from_millis(10)); }
    if let Some(path) = args.windows(2).find(|p| p[0] == "--output") {
        let report = device.observe();
        let stopped = report.is_some_and(|r| r.statusword & 4 == 0 && !r.calibrating);
        let _ = save(PathBuf::from(&path[1]).join("shutdown.json"), &json!({"output_disabled_confirmed":stopped,"report":format!("{report:?}"),"error":result.as_ref().err()}));
        if let Ok(Some(stats)) = device.bench_fast_stats() {
            let _ = save(PathBuf::from(&path[1]).join("fast_mailbox_stats.json"),&stats);
        }
    }
    device.disconnect();
    if !writes.is_empty() && let Some(path) = args.windows(2).find(|pair| pair[0] == "--output") {
        let mut write_csv = String::from("before_s,after_s,commit,target_nm,phase\n");
        for (before, after, commit, target, phase) in &writes {
            write_csv.push_str(&format!("{before},{after},{commit},{target},{phase}\n"));
        }
        if let Err(error) = fs::write(PathBuf::from(&path[1]).join("writes.csv"),write_csv) {
            eprintln!("Cannot save command writes: {error}");
            std::process::exit(1);
        }
    }
    if !csv.is_empty() && let Some(path) = args.windows(2).find(|p| p[0] == "--output") {
        let filename = if args.iter().any(|arg| arg == "--commission") { "commission.csv" } else { "samples.csv" };
        if let Err(error) = fs::write(PathBuf::from(&path[1]).join(filename), csv) {
            eprintln!("Cannot save samples: {error}");
            std::process::exit(1);
        }
    }
    if let Err(error) = result { eprintln!("{error}"); std::process::exit(1); }
}
