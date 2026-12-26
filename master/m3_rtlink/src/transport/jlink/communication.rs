use super::{
    ffi::{HssBlock, Jlink},
    hss::Stream as HssStream,
    symbols, tuning,
};
use crate::transport::{DebugInterface, ScalarType};
use serde_json::{Value, json};
use std::{
    fs::OpenOptions,
    io::{BufWriter, Write},
    path::Path,
    thread,
    time::{Duration, Instant},
};

pub(crate) const HSS_START_FAILED: &str = "HSS 无法启动";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommunicationMode {
    Dmr,
    Hss,
    Rtt,
    RttPlus,
}

impl CommunicationMode {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dmr" | "direct" | "mem" => Ok(Self::Dmr),
            "hss" | "async" | "asynchronous" => Ok(Self::Hss),
            "rtt" | "rtt-normal" | "rtt_normal" => Ok(Self::Rtt),
            "rtt-plus" | "rtt_plus" | "rttplus" => Ok(Self::RttPlus),
            "poll" | "polling" => Err("POLL 已改名为 DMR, 请使用 --mode dmr".into()),
            other => Err(format!(
                "未知通信模式\"{other}\". 可选: dmr (内存直读), hss (异步), rtt (同步), rtt-plus (同步)"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dmr => "dmr",
            Self::Hss => "hss",
            Self::Rtt => "rtt",
            Self::RttPlus => "rtt-plus",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dmr => "DMR (direct memory read)",
            Self::Hss => "HSS (asynchronous)",
            Self::Rtt => "RTT (synchronous)",
            Self::RttPlus => "RTT-Plus (synchronous)",
        }
    }
}

#[derive(Clone, Debug)]
pub struct WatchTarget {
    pub name: String,
    pub address: u32,
    pub scalar: ScalarType,
    pub little_endian: bool,
}

pub struct CaptureConfig<'a> {
    pub mode: CommunicationMode,
    pub probe: u32,
    pub device: String,
    pub interface: DebugInterface,
    pub speed_khz: u32,
    pub duration_ms: u64,
    pub hz: u32,
    pub watches: Vec<WatchTarget>,
    pub elf_path: Option<&'a Path>,
    pub rtt_address: Option<u32>,
    pub rtt_search_ranges: Option<String>,
    pub rtt_channel: Option<u32>,
    pub rtt_format: Option<String>,
    pub custom_names: Vec<String>,
    pub timestamp_hz: u64,
    pub reset_target: bool,
    pub timeout_ms: u64,
    pub csv_path: Option<&'a Path>,
}

pub fn parse_rtt_format(
    raw_name: &str,
    custom_names: &[String],
) -> Result<(bool, Vec<(String, ScalarType)>), String> {
    let trimmed = raw_name.trim();
    let body = if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("jscope_") {
        &trimmed[7..]
    } else {
        trimmed
    };
    if body.is_empty() {
        return Err("RTT 通道名缺少格式描述 (例如 JScope_t4i4f4)".into());
    }
    let bytes = body.as_bytes();
    let mut pos = 0usize;
    let mut has_timestamp = false;
    let mut total_items = 0usize;
    if bytes.len() >= 2 && matches!(bytes[0], b't' | b'T') && bytes[1] == b'4' {
        has_timestamp = true;
        total_items += 1;
        pos = 2;
    }
    let mut fields = Vec::new();
    while pos < bytes.len() {
        if pos + 2 > bytes.len() {
            return Err(format!("JScope 格式串\"{raw_name}\"在位置 {pos} 处不完整"));
        }
        let kind = bytes[pos].to_ascii_lowercase();
        let size = bytes[pos + 1];
        if kind == b't' {
            return Err("JScope 格式串中时间戳 t4 必须位于首位".into());
        }
        let scalar = match (kind, size) {
            (b'b', b'1') => ScalarType::Bool,
            (b'u', b'1') => ScalarType::U8,
            (b'u', b'2') => ScalarType::U16,
            (b'u', b'4') => ScalarType::U32,
            (b'u', b'8') => ScalarType::U64,
            (b'i', b'1') => ScalarType::I8,
            (b'i', b'2') => ScalarType::I16,
            (b'i', b'4') => ScalarType::I32,
            (b'i', b'8') => ScalarType::I64,
            (b'f', b'4') => ScalarType::F32,
            (b'f', b'8') => ScalarType::F64,
            _ => {
                return Err(format!(
                    "JScope 格式串\"{raw_name}\"含不支持的字段\"{}\"(支持 t4, u1/u2/u4/u8, i1/i2/i4/i8, f4/f8, b1)",
                    &body[pos..pos + 2]
                ));
            }
        };
        total_items += 1;
        if total_items > 12 {
            return Err("RTT 单通道最多支持 12 个变量 (含时间戳)".into());
        }
        let idx = fields.len();
        let name = custom_names
            .get(idx)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("ch{}", idx + 1));
        fields.push((name, scalar));
        pos += 2;
    }
    if fields.is_empty() {
        return Err(format!("JScope 格式串\"{raw_name}\"未包含任何数据变量"));
    }
    Ok((has_timestamp, fields))
}

pub fn encode_rtt_plus_config(watches: &[WatchTarget]) -> Result<Vec<u8>, String> {
    if watches.is_empty() {
        return Err("RTT-Plus 模式需要至少选择 1 个监控变量 (--elf + --watch 或 --var)".into());
    }
    if watches.len() > 12 {
        return Err("RTT-Plus 模式单次最多监控 12 个变量".into());
    }
    let mut payload = Vec::with_capacity((watches.len() + 1) * 8);
    for item in watches {
        payload.extend_from_slice(&(item.scalar.size() as u32).to_le_bytes());
        payload.extend_from_slice(&item.address.to_le_bytes());
    }
    payload.extend_from_slice(&[0u8; 8]);
    Ok(payload)
}

pub fn decode_rtt_plus_ack(ack: &[u8]) -> Result<(), String> {
    if ack.len() < 256 {
        return Err(format!(
            "RTT-Plus 握手响应不足 256 字节 (仅收到 {} 字节)",
            ack.len()
        ));
    }
    if ack[..256].iter().all(|&b| b == 0) {
        return Ok(());
    }
    let end = ack[..256].iter().position(|&b| b == 0).unwrap_or(256);
    let msg = String::from_utf8_lossy(&ack[..end]).trim().to_owned();
    Err(format!(
        "目标固件拒绝了 RTT-Plus 配置: {}",
        if msg.is_empty() {
            "返回非零状态字节".into()
        } else {
            msg
        }
    ))
}

fn resolve_rtt_block_addr(explicit: Option<u32>, elf_path: Option<&Path>) -> Option<u32> {
    explicit.or_else(|| {
        elf_path.and_then(|p| symbols::find_raw_symbol_address(p, &["_SEGGER_RTT", "SEGGER_RTT"]))
    })
}

struct RttBuffer {
    index: u32,
    name: String,
    size: u32,
    flags: u32,
}

fn wait_for_rtt_buffers(
    jlink: &Jlink,
    timeout: Duration,
) -> Result<(Vec<RttBuffer>, Vec<RttBuffer>), String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let (Ok(n_up), Ok(n_down)) = (jlink.rtt_num_buffers(true), jlink.rtt_num_buffers(false))
            && (n_up > 0 || n_down > 0)
        {
            let mut ups = Vec::new();
            for idx in 0..n_up as u32 {
                if let Ok((name, size, flags)) = jlink.rtt_buffer_desc(idx, true)
                    && (!name.is_empty() || size > 0)
                {
                    ups.push(RttBuffer {
                        index: idx,
                        name,
                        size,
                        flags,
                    });
                }
            }
            let mut downs = Vec::new();
            for idx in 0..n_down as u32 {
                if let Ok((name, size, flags)) = jlink.rtt_buffer_desc(idx, false)
                    && (!name.is_empty() || size > 0)
                {
                    downs.push(RttBuffer {
                        index: idx,
                        name,
                        size,
                        flags,
                    });
                }
            }
            if !ups.is_empty() || !downs.is_empty() {
                return Ok((ups, downs));
            }
        }
        if Instant::now() >= deadline {
            return Err(
                "在超时时间内未检测到目标芯片上的 SEGGER RTT 控制块, 请确认固件已初始化 RTT 或通过 --rtt-addr / --elf 指定地址"
                    .into(),
            );
        }
        thread::sleep(Duration::from_millis(15));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn inspect_rtt_channels(
    probe: u32,
    device: &str,
    interface: DebugInterface,
    speed_khz: u32,
    rtt_address: Option<u32>,
    rtt_search_ranges: Option<&str>,
    elf_path: Option<&Path>,
    timeout_ms: u64,
) -> Result<Value, String> {
    let mut jlink = Jlink::open_device(Some(probe), speed_khz, device, interface)?;
    let block_addr = resolve_rtt_block_addr(rtt_address, elf_path);
    jlink.rtt_start(block_addr, rtt_search_ranges)?;
    let (ups, downs) = wait_for_rtt_buffers(&jlink, Duration::from_millis(timeout_ms))?;
    let _ = jlink.rtt_stop();
    Ok(json!({
        "probe": probe,
        "device": device,
        "interface": interface.name(),
        "rttControlBlock": block_addr.map(|a| format!("0x{a:08X}")),
        "upBuffers": ups.into_iter().map(|buffer| {
            let role = if buffer.name.eq_ignore_ascii_case("JScope_Data_t") {
                "rtt-plus (timestamped)"
            } else if buffer.name.eq_ignore_ascii_case("JScope_Data") {
                "rtt-plus"
            } else if buffer.name.len() > 7 && buffer.name[..7].eq_ignore_ascii_case("JScope_") {
                "rtt (JScope_<FORMAT>)"
            } else {
                "general"
            };
            json!({
                "index": buffer.index,
                "name": buffer.name,
                "sizeBytes": buffer.size,
                "flags": buffer.flags,
                "role": role
            })
        }).collect::<Vec<_>>(),
        "downBuffers": downs.into_iter().map(|buffer| {
            let role = if buffer.name.eq_ignore_ascii_case("JScope_Config") {
                "rtt-plus (config)"
            } else {
                "general"
            };
            json!({
                "index": buffer.index,
                "name": buffer.name,
                "sizeBytes": buffer.size,
                "flags": buffer.flags,
                "role": role
            })
        }).collect::<Vec<_>>()
    }))
}

struct CsvStreamWriter {
    writer: Option<BufWriter<std::fs::File>>,
    last_flush: Instant,
    pending_rows: usize,
}

impl CsvStreamWriter {
    fn create(path: Option<&Path>, headers: &[String]) -> Result<Self, String> {
        let Some(p) = path else {
            return Ok(Self {
                writer: None,
                last_flush: Instant::now(),
                pending_rows: 0,
            });
        };
        if let Some(parent) = p.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(p)
            .map_err(|e| format!("无法创建 CSV 文件 {}: {e}", p.display()))?;
        let mut bw = BufWriter::new(file);
        write!(bw, "time_s").map_err(|e| e.to_string())?;
        for h in headers {
            let safe = h.replace([',', '\r', '\n'], "_");
            write!(bw, ",{safe}").map_err(|e| e.to_string())?;
        }
        writeln!(bw).map_err(|e| e.to_string())?;
        bw.flush().map_err(|e| e.to_string())?;
        Ok(Self {
            writer: Some(bw),
            last_flush: Instant::now(),
            pending_rows: 0,
        })
    }

    fn push_row(&mut self, t_s: f64, vals: &[f64]) -> Result<(), String> {
        let Some(bw) = &mut self.writer else {
            return Ok(());
        };
        write!(bw, "{t_s:.6}").map_err(|e| e.to_string())?;
        for &v in vals {
            if v.is_finite() {
                write!(bw, ",{v:.6}").map_err(|e| e.to_string())?;
            } else {
                write!(bw, ",").map_err(|e| e.to_string())?;
            }
        }
        writeln!(bw).map_err(|e| e.to_string())?;
        self.pending_rows += 1;
        if self.pending_rows >= 64 || self.last_flush.elapsed() >= Duration::from_millis(40) {
            bw.flush().map_err(|e| e.to_string())?;
            self.pending_rows = 0;
            self.last_flush = Instant::now();
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        if let Some(bw) = &mut self.writer {
            bw.flush().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct RunningStats {
    count: u64,
    latest: f64,
    sum: f64,
    sum_sq: f64,
    min: f64,
    max: f64,
}

impl RunningStats {
    fn new() -> Self {
        Self {
            count: 0,
            latest: f64::NAN,
            sum: 0.0,
            sum_sq: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }

    fn push(&mut self, v: f64) {
        if !v.is_finite() {
            return;
        }
        self.count += 1;
        self.latest = v;
        self.sum += v;
        self.sum_sq += v * v;
        self.min = self.min.min(v);
        self.max = self.max.max(v);
    }

    fn to_json(&self) -> Value {
        if self.count == 0 {
            return json!({"count": 0});
        }
        let n = self.count as f64;
        json!({
            "count": self.count,
            "latest": self.latest,
            "mean": self.sum / n,
            "min": self.min,
            "max": self.max,
            "rms": (self.sum_sq / n).sqrt(),
            "peakToPeak": self.max - self.min
        })
    }
}

pub fn capture(
    cfg: CaptureConfig<'_>,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    crate::transport::duration::validate(
        cfg.duration_ms,
        crate::transport::duration::MAX_CAPTURE_MS,
    )?;
    if matches!(cfg.mode, CommunicationMode::Dmr)
        && let Ok(Some(active)) =
            crate::transport::session_share::find_jlink_session(Some(cfg.probe))
        && active.allow_shared_reads
    {
        return capture_dmr_shared(cfg, &active, progress);
    }
    let identity = crate::transport::session_share::SessionIdentity::jlink(
        Some(cfg.probe),
        cfg.speed_khz,
        &cfg.device,
    );
    crate::transport::session_share::ensure_exclusive_access(&identity)?;
    let _guard = crate::transport::session_share::SessionShareHost::start(
        identity,
        format!("rtlink sample ({})", cfg.mode.as_str()),
        false,
    )
    .ok();

    match cfg.mode {
        CommunicationMode::Dmr => {
            let (jlink, _) = tuning::open_device_tuned(
                Some(cfg.probe),
                cfg.speed_khz,
                &cfg.device,
                cfg.interface,
            )?;
            capture_dmr_with_jlink(cfg, &jlink, None, progress)
        }
        CommunicationMode::Hss => capture_hss(cfg, progress),
        CommunicationMode::Rtt => capture_rtt(cfg, progress),
        CommunicationMode::RttPlus => capture_rtt_plus(cfg, progress),
    }
}

fn capture_dmr_shared(
    cfg: CaptureConfig<'_>,
    active: &crate::transport::session_share::ActiveSessionInfo,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    if cfg.watches.is_empty() {
        return Err(
            "DMR 模式需要指定监控变量 (--elf <fw.elf> --watch <sym>... 或 --var <name=0xADDR:type>)"
                .into(),
        );
    }
    let headers: Vec<String> = cfg.watches.iter().map(|w| w.name.clone()).collect();
    let mut csv = CsvStreamWriter::create(cfg.csv_path, &headers)?;
    let mut stats: Vec<RunningStats> = (0..cfg.watches.len())
        .map(|_| RunningStats::new())
        .collect();
    let mut row_vals = vec![0.0f64; cfg.watches.len()];
    let waiter = crate::transport::duration::DeadlineWaiter::new();
    let period = Duration::from_secs_f64(1.0 / f64::from(cfg.hz.max(1)));
    let started = Instant::now();
    let mut next_due = started;
    let total = crate::transport::duration::from_ms(cfg.duration_ms);
    let mut frames = 0u64;
    if let Some(cb) = progress {
        cb(&format!(
            "[DMR 共享] 正在采样 {} 个变量 @ {} Hz ({})",
            cfg.watches.len(),
            cfg.hz,
            crate::transport::duration::text(cfg.duration_ms)
        ));
    }
    while total.is_none_or(|total| started.elapsed() < total) {
        let t_s = started.elapsed().as_secs_f64();
        let mut ok_row = true;
        for (i, w) in cfg.watches.iter().enumerate() {
            match crate::transport::session_share::read_memory_shared(
                active,
                w.address,
                w.scalar.size() as u32,
                None,
            ) {
                Ok(bytes) => {
                    let v = w.scalar.decode(&bytes, w.little_endian).unwrap_or(f64::NAN);
                    row_vals[i] = v;
                    stats[i].push(v);
                }
                Err(_) => {
                    ok_row = false;
                    break;
                }
            }
        }
        if ok_row {
            frames += 1;
            csv.push_row(t_s, &row_vals)?;
        }
        next_due += period;
        let now = Instant::now();
        if next_due > now {
            waiter.wait(next_due - now);
        } else {
            next_due = now;
        }
    }
    csv.finish()?;
    let elapsed_s = started.elapsed().as_secs_f64().max(1e-6);
    let mut watch_summary = serde_json::Map::new();
    for (w, st) in cfg.watches.iter().zip(&stats) {
        watch_summary.insert(w.name.clone(), st.to_json());
    }
    Ok(json!({
        "status": "captured",
        "communicationMode": CommunicationMode::Dmr.label(),
        "mode": "dmr",
        "sharedSession": active.owner,
        "probe": cfg.probe,
        "device": cfg.device,
        "interface": cfg.interface.name(),
        "requestedHz": cfg.hz,
        "actualHz": (frames as f64 / elapsed_s * 100.0).round() / 100.0,
        "frames": frames,
        "csv": cfg.csv_path.map(|p| p.display().to_string()),
        "channels": watch_summary
    }))
}

fn capture_dmr_with_jlink(
    cfg: CaptureConfig<'_>,
    jlink: &Jlink,
    fallback_warning: Option<String>,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    if cfg.watches.is_empty() {
        return Err(
            "DMR 模式需要指定监控变量 (--elf <fw.elf> --watch <sym>... 或 --var <name=0xADDR:type>)"
                .into(),
        );
    }
    let headers: Vec<String> = cfg.watches.iter().map(|w| w.name.clone()).collect();
    let mut csv = CsvStreamWriter::create(cfg.csv_path, &headers)?;
    let mut stats: Vec<RunningStats> = (0..cfg.watches.len())
        .map(|_| RunningStats::new())
        .collect();
    let mut row_vals = vec![0.0f64; cfg.watches.len()];
    let waiter = crate::transport::duration::DeadlineWaiter::new();
    let period = Duration::from_secs_f64(1.0 / f64::from(cfg.hz.max(1)));
    let started = Instant::now();
    let mut next_due = started;
    let total = crate::transport::duration::from_ms(cfg.duration_ms);
    let mut frames = 0u64;
    let mut buf = [0u8; 8];
    if let Some(cb) = progress {
        cb(&format!(
            "[DMR] 正在内存直读采样 {} 个变量 @ {} Hz ({})",
            cfg.watches.len(),
            cfg.hz,
            crate::transport::duration::text(cfg.duration_ms)
        ));
    }
    while total.is_none_or(|total| started.elapsed() < total) {
        let t_s = started.elapsed().as_secs_f64();
        for (i, w) in cfg.watches.iter().enumerate() {
            let sz = w.scalar.size();
            let v = if jlink.read(w.address, &mut buf[..sz]).is_ok() {
                w.scalar
                    .decode(&buf[..sz], w.little_endian)
                    .unwrap_or(f64::NAN)
            } else {
                f64::NAN
            };
            row_vals[i] = v;
            stats[i].push(v);
        }
        frames += 1;
        csv.push_row(t_s, &row_vals)?;
        next_due += period;
        let now = Instant::now();
        if next_due > now {
            waiter.wait(next_due - now);
        } else {
            next_due = now;
        }
    }
    csv.finish()?;
    let elapsed_s = started.elapsed().as_secs_f64().max(1e-6);
    let mut watch_summary = serde_json::Map::new();
    for (w, st) in cfg.watches.iter().zip(&stats) {
        watch_summary.insert(w.name.clone(), st.to_json());
    }
    Ok(json!({
        "status": "captured",
        "communicationMode": CommunicationMode::Dmr.label(),
        "mode": "dmr",
        "probe": cfg.probe,
        "device": cfg.device,
        "interface": cfg.interface.name(),
        "requestedHz": cfg.hz,
        "actualHz": (frames as f64 / elapsed_s * 100.0).round() / 100.0,
        "frames": frames,
        "warning": fallback_warning,
        "csv": cfg.csv_path.map(|p| p.display().to_string()),
        "channels": watch_summary
    }))
}

fn capture_hss(
    cfg: CaptureConfig<'_>,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    if cfg.watches.is_empty() {
        return Err(
            "HSS 模式需要指定监控变量 (--elf <fw.elf> --watch <sym>... 或 --var <name=0xADDR:type>)"
                .into(),
        );
    }
    let mut sorted: Vec<(usize, WatchTarget)> = cfg.watches.iter().cloned().enumerate().collect();
    sorted.sort_by_key(|(_, w)| w.address);

    let mut blocks = Vec::new();
    let mut offsets = vec![0usize; cfg.watches.len()];
    let mut payload_size = 0usize;
    let mut first = 0usize;
    while first < sorted.len() {
        let start = sorted[first].1.address & !3;
        let mut end = sorted[first]
            .1
            .address
            .checked_add(sorted[first].1.scalar.size() as u32 + 3)
            .ok_or("HSS 变量地址溢出")?
            & !3;
        let mut last = first + 1;
        while last < sorted.len() && (sorted[last].1.address & !3) <= end {
            let limit = sorted[last]
                .1
                .address
                .checked_add(sorted[last].1.scalar.size() as u32 + 3)
                .ok_or("HSS 变量地址溢出")?
                & !3;
            if limit - start > 256 {
                break;
            }
            end = end.max(limit);
            last += 1;
        }
        blocks.push(HssBlock::new(start, end - start)?);
        for (orig_idx, item) in &sorted[first..last] {
            offsets[*orig_idx] = payload_size + (item.address - start) as usize;
        }
        payload_size += (end - start) as usize;
        first = last;
    }

    let (mut jlink, _) =
        tuning::open_device_tuned(Some(cfg.probe), cfg.speed_khz, &cfg.device, cfg.interface)?;
    let (active_hz, period_us) = match tuning::descend(&tuning::rate_ladder(cfg.hz), |hz| {
        jlink.hss_start(&blocks, hz)
    }) {
        Ok(pair) => pair,
        Err(error) => {
            let warn = format!("{HSS_START_FAILED}: {error}, 已自动切换为 DMR(内存直读)");
            if let Some(cb) = progress {
                cb(&format!("[HSS] {warn}"));
            }
            return capture_dmr_with_jlink(cfg, &jlink, Some(warn), progress);
        }
    };
    if active_hz != cfg.hz
        && let Some(cb) = progress
    {
        cb(&format!(
            "[HSS] HSS {} Hz 无法启动, 已自动降至 {active_hz} Hz",
            cfg.hz
        ));
    }
    let started = Instant::now();
    let mut stream = HssStream::new(payload_size, period_us, started)?;

    let headers: Vec<String> = cfg.watches.iter().map(|w| w.name.clone()).collect();
    let mut csv = CsvStreamWriter::create(cfg.csv_path, &headers)?;
    let mut stats: Vec<RunningStats> = (0..cfg.watches.len())
        .map(|_| RunningStats::new())
        .collect();
    let mut row_vals = vec![0.0f64; cfg.watches.len()];

    if let Some(cb) = progress {
        cb(&format!(
            "[HSS] 正在硬件异步采样 {} 个变量 @ {} Hz ({})",
            cfg.watches.len(),
            cfg.hz,
            crate::transport::duration::text(cfg.duration_ms)
        ));
    }

    let total = crate::transport::duration::from_ms(cfg.duration_ms);
    while total.is_none_or(|total| started.elapsed() < total) {
        let full = stream.read(
            |buf| jlink.hss_read(buf),
            |at, frame_bytes| {
                let t_s = at.saturating_duration_since(started).as_secs_f64();
                for (i, w) in cfg.watches.iter().enumerate() {
                    let v = w
                        .scalar
                        .decode(&frame_bytes[offsets[i]..], w.little_endian)
                        .unwrap_or(f64::NAN);
                    row_vals[i] = v;
                    stats[i].push(v);
                }
                csv.push_row(t_s, &row_vals)
            },
        )?;
        if !full {
            thread::sleep(Duration::from_millis(2));
        }
    }

    let _ = jlink.hss_stop();
    csv.finish()?;

    let mut watch_summary = serde_json::Map::new();
    for (w, st) in cfg.watches.iter().zip(&stats) {
        watch_summary.insert(w.name.clone(), st.to_json());
    }

    Ok(json!({
        "status": "captured",
        "communicationMode": cfg.mode.label(),
        "mode": cfg.mode.as_str(),
        "probe": cfg.probe,
        "device": cfg.device,
        "interface": cfg.interface.name(),
        "requestedHz": cfg.hz,
        "negotiatedHz": active_hz,
        "actualHz": stream.clock.actual_hz(),
        "frames": stream.clock.frames,
        "longIntervals": stream.clock.long_intervals,
        "receivedBytes": stream.received_bytes,
        "csv": cfg.csv_path.map(|p| p.display().to_string()),
        "channels": watch_summary
    }))
}

#[allow(clippy::too_many_arguments)]
fn stream_rtt_packets(
    jlink: &Jlink,
    up_index: u32,
    initial_bytes: &[u8],
    has_timestamp: bool,
    fields: &[(String, ScalarType, bool)],
    timestamp_hz: u64,
    duration_ms: u64,
    csv_path: Option<&Path>,
) -> Result<(u64, u64, f64, serde_json::Map<String, Value>), String> {
    let ts_bytes = if has_timestamp { 4usize } else { 0usize };
    let payload_bytes: usize = fields.iter().map(|(_, sc, _)| sc.size()).sum();
    let packet_size = ts_bytes + payload_bytes;
    if packet_size == 0 {
        return Err("RTT 数据包长度为 0".into());
    }

    let headers: Vec<String> = fields.iter().map(|(n, _, _)| n.clone()).collect();
    let mut csv = CsvStreamWriter::create(csv_path, &headers)?;
    let mut stats: Vec<RunningStats> = (0..fields.len()).map(|_| RunningStats::new()).collect();
    let mut row_vals = vec![0.0f64; fields.len()];

    let ts_scale = 1.0 / (timestamp_hz.max(1) as f64);
    let mut prev_ts: Option<u32> = None;
    let mut accum_ticks: u64 = 0;
    let mut frames: u64 = 0;
    let mut received_bytes: u64 = initial_bytes.len() as u64;
    let mut carry = Vec::with_capacity(65_536 + packet_size);
    carry.extend_from_slice(initial_bytes);
    let mut read_buf = vec![0u8; 32_768];
    let started = Instant::now();
    let total = crate::transport::duration::from_ms(duration_ms);
    let mut first_wall: Option<Instant> = None;
    let mut last_wall = started;

    let mut drain_carry = |carry_buf: &mut Vec<u8>, now_wall: Instant| -> Result<(), String> {
        let usable = (carry_buf.len() / packet_size) * packet_size;
        if usable == 0 {
            return Ok(());
        }
        for pkt in carry_buf[..usable].chunks_exact(packet_size) {
            let origin_wall = *first_wall.get_or_insert(now_wall);
            last_wall = now_wall;
            let t_s = if has_timestamp {
                let raw_ts = u32::from_le_bytes([pkt[0], pkt[1], pkt[2], pkt[3]]);
                if let Some(prev) = prev_ts {
                    accum_ticks += u64::from(raw_ts.wrapping_sub(prev));
                }
                prev_ts = Some(raw_ts);
                accum_ticks as f64 * ts_scale
            } else {
                now_wall
                    .saturating_duration_since(origin_wall)
                    .as_secs_f64()
            };
            let mut off = ts_bytes;
            for (i, (_, scalar, le)) in fields.iter().enumerate() {
                let sz = scalar.size();
                let v = scalar.decode(&pkt[off..off + sz], *le).unwrap_or(f64::NAN);
                row_vals[i] = v;
                stats[i].push(v);
                off += sz;
            }
            frames += 1;
            csv.push_row(t_s, &row_vals)?;
        }
        carry_buf.drain(..usable);
        Ok(())
    };

    drain_carry(&mut carry, Instant::now())?;

    while total.is_none_or(|total| started.elapsed() < total) {
        let n = jlink.rtt_read(up_index, &mut read_buf)?;
        if n > 0 {
            received_bytes += n as u64;
            carry.extend_from_slice(&read_buf[..n]);
            drain_carry(&mut carry, Instant::now())?;
        } else {
            thread::sleep(Duration::from_micros(500));
        }
    }

    csv.finish()?;

    let elapsed_s = if has_timestamp && accum_ticks > 0 {
        accum_ticks as f64 * ts_scale
    } else if let Some(fw) = first_wall {
        last_wall.saturating_duration_since(fw).as_secs_f64()
    } else {
        0.0
    };
    let actual_hz = if elapsed_s > 1e-6 && frames > 1 {
        (frames - 1) as f64 / elapsed_s
    } else {
        0.0
    };

    let mut summary = serde_json::Map::new();
    for ((name, _, _), st) in fields.iter().zip(&stats) {
        summary.insert(name.clone(), st.to_json());
    }
    Ok((frames, received_bytes, actual_hz, summary))
}

fn capture_rtt(
    cfg: CaptureConfig<'_>,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let (mut jlink, _) =
        tuning::open_device_tuned(Some(cfg.probe), cfg.speed_khz, &cfg.device, cfg.interface)?;
    let block_addr = resolve_rtt_block_addr(cfg.rtt_address, cfg.elf_path);
    jlink.rtt_start(block_addr, cfg.rtt_search_ranges.as_deref())?;
    let (ups, _) = wait_for_rtt_buffers(&jlink, Duration::from_millis(cfg.timeout_ms))?;

    let (up_index, ch_name) = if let Some(explicit_ch) = cfg.rtt_channel {
        let found = ups
            .iter()
            .find(|buffer| buffer.index == explicit_ch)
            .map(|buffer| buffer.name.clone())
            .unwrap_or_default();
        (explicit_ch, found)
    } else {
        ups.into_iter()
            .find(|buffer| {
                buffer.name.len() > 7
                    && buffer.name[..7].eq_ignore_ascii_case("JScope_")
                    && !buffer.name.eq_ignore_ascii_case("JScope_Data")
                    && !buffer.name.eq_ignore_ascii_case("JScope_Data_t")
            })
            .map(|buffer| (buffer.index, buffer.name))
            .ok_or_else(|| {
                "目标 RTT Up 缓冲区中未找到 JScope_<FORMAT> 通道 (例如 JScope_t4i4f4); 若固件使用 JScope_Data / JScope_Config, 请改用 --mode rtt-plus"
                    .to_owned()
            })?
    };

    let format_src = cfg.rtt_format.as_deref().unwrap_or(&ch_name);
    let (has_ts, parsed_fields) = parse_rtt_format(format_src, &cfg.custom_names)?;
    let fields: Vec<(String, ScalarType, bool)> = parsed_fields
        .into_iter()
        .map(|(n, sc)| (n, sc, true))
        .collect();

    if let Some(cb) = progress {
        cb(&format!(
            "[RTT] 已连接通道 #{up_index} ({ch_name}), 正在同步接收 {} 个变量 ({})",
            fields.len(),
            crate::transport::duration::text(cfg.duration_ms)
        ));
    }

    let (frames, received_bytes, actual_hz, summary) = stream_rtt_packets(
        &jlink,
        up_index,
        &[],
        has_ts,
        &fields,
        cfg.timestamp_hz,
        cfg.duration_ms,
        cfg.csv_path,
    )?;
    let _ = jlink.rtt_stop();

    Ok(json!({
        "status": "captured",
        "communicationMode": cfg.mode.label(),
        "mode": cfg.mode.as_str(),
        "probe": cfg.probe,
        "device": cfg.device,
        "interface": cfg.interface.name(),
        "rttControlBlock": block_addr.map(|a| format!("0x{a:08X}")),
        "rttUpChannel": up_index,
        "rttChannelName": ch_name,
        "timestamped": has_ts,
        "actualHz": actual_hz,
        "frames": frames,
        "receivedBytes": received_bytes,
        "csv": cfg.csv_path.map(|p| p.display().to_string()),
        "channels": summary
    }))
}

fn capture_rtt_plus(
    cfg: CaptureConfig<'_>,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let config_payload = encode_rtt_plus_config(&cfg.watches)?;
    let (mut jlink, _) =
        tuning::open_device_tuned(Some(cfg.probe), cfg.speed_khz, &cfg.device, cfg.interface)?;
    if cfg.reset_target {
        if let Some(cb) = progress {
            cb("[RTT-Plus] 正在复位目标芯片以进入 JS_RTT_WaitForConfig 握手");
        }
        jlink.reset_and_run()?;
    }

    let block_addr = resolve_rtt_block_addr(cfg.rtt_address, cfg.elf_path);
    jlink.rtt_start(block_addr, cfg.rtt_search_ranges.as_deref())?;
    let timeout = Duration::from_millis(cfg.timeout_ms);
    let deadline = Instant::now() + timeout;

    let (down_idx, up_idx, up_name, has_ts) = loop {
        if let Ok((ups, downs)) = wait_for_rtt_buffers(&jlink, Duration::from_millis(120)) {
            let down = downs
                .iter()
                .find(|buffer| buffer.name.eq_ignore_ascii_case("JScope_Config"))
                .map(|buffer| buffer.index);
            let up = ups.iter().find_map(|buffer| {
                if buffer.name.eq_ignore_ascii_case("JScope_Data_t") {
                    Some((buffer.index, buffer.name.clone(), true))
                } else if buffer.name.eq_ignore_ascii_case("JScope_Data") {
                    Some((buffer.index, buffer.name.clone(), false))
                } else {
                    None
                }
            });
            if let (Some(d), Some((u, u_name, ts))) = (down, up) {
                break (d, u, u_name, ts);
            }
        }
        if Instant::now() >= deadline {
            let _ = jlink.rtt_stop();
            return Err(
                "未在目标 RTT 中找到 RTT-Plus 所需的 JScope_Config (Down) 与 JScope_Data / JScope_Data_t (Up) 通道"
                    .into(),
            );
        }
        thread::sleep(Duration::from_millis(15));
    };

    let mut flush_buf = [0u8; 4096];
    while jlink.rtt_read(up_idx, &mut flush_buf).unwrap_or(0) > 0 {}

    if let Some(cb) = progress {
        cb(&format!(
            "[RTT-Plus] 正在通过 JScope_Config (#{down_idx}) 下发 {} 个变量地址配置",
            cfg.watches.len()
        ));
    }
    jlink.rtt_write_all(down_idx, &config_payload, timeout)?;

    let mut ack_buf = Vec::with_capacity(512);
    let ack_deadline = Instant::now() + timeout;
    while ack_buf.len() < 256 {
        let n = jlink.rtt_read(up_idx, &mut flush_buf)?;
        if n > 0 {
            ack_buf.extend_from_slice(&flush_buf[..n]);
        } else if Instant::now() >= ack_deadline {
            let _ = jlink.rtt_stop();
            return Err(format!(
                "等待目标固件 RTT-Plus 256 字节握手应答超时 (已收到 {} 字节)",
                ack_buf.len()
            ));
        } else {
            thread::sleep(Duration::from_millis(2));
        }
    }
    if let Err(err) = decode_rtt_plus_ack(&ack_buf) {
        let _ = jlink.rtt_stop();
        return Err(err);
    }

    let trailing = &ack_buf[256..];
    let fields: Vec<(String, ScalarType, bool)> = cfg
        .watches
        .iter()
        .map(|w| (w.name.clone(), w.scalar, w.little_endian))
        .collect();

    if let Some(cb) = progress {
        cb(&format!(
            "[RTT-Plus] 握手成功 ({up_name} #{up_idx}), 正在同步采集 {}",
            crate::transport::duration::text(cfg.duration_ms)
        ));
    }

    let (frames, received_bytes, actual_hz, summary) = stream_rtt_packets(
        &jlink,
        up_idx,
        trailing,
        has_ts,
        &fields,
        cfg.timestamp_hz,
        cfg.duration_ms,
        cfg.csv_path,
    )?;
    let _ = jlink.rtt_stop();

    Ok(json!({
        "status": "captured",
        "communicationMode": cfg.mode.label(),
        "mode": cfg.mode.as_str(),
        "probe": cfg.probe,
        "device": cfg.device,
        "interface": cfg.interface.name(),
        "rttControlBlock": block_addr.map(|a| format!("0x{a:08X}")),
        "rttConfigDownChannel": down_idx,
        "rttDataUpChannel": up_idx,
        "rttChannelName": up_name,
        "timestamped": has_ts,
        "actualHz": actual_hz,
        "frames": frames,
        "receivedBytes": received_bytes,
        "csv": cfg.csv_path.map(|p| p.display().to_string()),
        "channels": summary
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rtt_format_strings() {
        let (ts, fields) =
            parse_rtt_format("JScope_t4i4f4u2", &["err".into(), "iq".into()]).unwrap();
        assert!(ts);
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0], ("err".to_owned(), ScalarType::I32));
        assert_eq!(fields[1], ("iq".to_owned(), ScalarType::F32));
        assert_eq!(fields[2], ("ch3".to_owned(), ScalarType::U16));

        let (ts2, fields2) = parse_rtt_format("JScope_U4I4", &[]).unwrap();
        assert!(!ts2);
        assert_eq!(
            fields2,
            vec![
                ("ch1".to_owned(), ScalarType::U32),
                ("ch2".to_owned(), ScalarType::I32)
            ]
        );

        assert!(CommunicationMode::parse("poll").is_err());
        assert_eq!(
            CommunicationMode::parse("rtt-plus").unwrap(),
            CommunicationMode::RttPlus
        );
    }

    #[test]
    fn encodes_rtt_plus_config_and_validates_ack() {
        let watches = vec![
            WatchTarget {
                name: "a".into(),
                address: 0x2000_0100,
                scalar: ScalarType::F32,
                little_endian: true,
            },
            WatchTarget {
                name: "b".into(),
                address: 0x2000_0104,
                scalar: ScalarType::I16,
                little_endian: true,
            },
        ];
        let cfg = encode_rtt_plus_config(&watches).unwrap();
        assert_eq!(cfg.len(), 24);
        assert_eq!(&cfg[0..4], &4u32.to_le_bytes());
        assert_eq!(&cfg[4..8], &0x2000_0100u32.to_le_bytes());
        assert_eq!(&cfg[8..12], &2u32.to_le_bytes());
        assert_eq!(&cfg[12..16], &0x2000_0104u32.to_le_bytes());
        assert_eq!(&cfg[16..24], &[0u8; 8]);

        let ok_ack = vec![0u8; 260];
        assert!(decode_rtt_plus_ack(&ok_ack).is_ok());

        let mut err_ack = vec![0u8; 256];
        err_ack[..12].copy_from_slice(b"Too many var");
        assert!(
            decode_rtt_plus_ack(&err_ack)
                .unwrap_err()
                .contains("Too many var")
        );
    }
}
