use super::{
    spec::{MemTargetSpec, RttSelector, RxSpec, TxSpec},
    waveform::SignalSource,
};
use crate::{
    DebugInterface, MemoryVariable, ScalarType, TransportKind,
    duration::DeadlineWaiter,
    ethercat::{DataType, DeviceDescription, DeviceIdentity, Entry as PdoEntry, Esi, Master},
    jlink::{
        communication::{self, WatchTarget},
        ffi::HssBlock,
        hss::Stream as HssStream,
        symbols,
    },
    profile::{DeviceProfile, ObjectEntry, ResolvedBinding},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::OpenOptions,
    io::{BufWriter, Write},
    net::UdpSocket,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub struct StreamConfig {
    pub transport: Option<TransportKind>,
    pub duration_ms: u64,
    pub default_hz: f64,
    pub rx: Vec<RxSpec>,
    pub tx: Vec<TxSpec>,
    pub probe: Option<u32>,
    pub device: Option<String>,
    pub debug_interface: DebugInterface,
    pub speed_khz: u32,
    pub elf_path: Option<PathBuf>,
    pub rtt_address: Option<u32>,
    pub rtt_search_ranges: Option<String>,
    pub timestamp_hz: u64,
    pub reset_target: bool,
    pub ethercat_interface: Option<String>,
    pub ethercat_slave: u16,
    pub esi_files: Vec<PathBuf>,
    pub csv_path: Option<PathBuf>,
    pub hold_values: bool,
    pub udp_target: Option<String>,
    pub listen_udp_port: Option<u16>,
    pub profile: Option<DeviceProfile>,
    pub gui: Option<crate::gui_bridge::GuiStreamConfig>,
    pub force_dmr: bool,
    pub shared_jlink: Option<crate::session_share::ActiveSessionInfo>,
}

struct TimelineSink {
    headers: Vec<String>,
    csv: Option<BufWriter<std::fs::File>>,
    udp: Option<(UdpSocket, String)>,
    gui: Option<crate::gui_bridge::GuiStreamClient>,
    hold_values: bool,
    held: Vec<f64>,
    row_scratch: Vec<f64>,
    pending_rows: usize,
    last_flush: Instant,
    emitted_rows: u64,
}

impl TimelineSink {
    fn create(
        headers: Vec<String>,
        csv_path: Option<&Path>,
        hold_values: bool,
        udp_target: Option<&str>,
        gui_cfg: Option<&crate::gui_bridge::GuiStreamConfig>,
        profile: Option<&DeviceProfile>,
    ) -> Result<Self, String> {
        let csv = if let Some(p) = csv_path {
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
            for h in &headers {
                let safe = h.replace([',', '\r', '\n'], "_");
                write!(bw, ",{safe}").map_err(|e| e.to_string())?;
            }
            writeln!(bw).map_err(|e| e.to_string())?;
            bw.flush().map_err(|e| e.to_string())?;
            Some(bw)
        } else {
            None
        };
        let udp = if let Some(dest) = udp_target {
            let sock = UdpSocket::bind("0.0.0.0:0")
                .map_err(|e| format!("无法绑定本地 UDP 发送套接字: {e}"))?;
            let _ = sock.set_nonblocking(true);
            Some((sock, dest.to_owned()))
        } else {
            None
        };
        let gui = match gui_cfg {
            Some(g) => Some(crate::gui_bridge::GuiStreamClient::open(
                g, &headers, profile,
            )?),
            None => None,
        };
        let n = headers.len();
        Ok(Self {
            headers,
            csv,
            udp,
            gui,
            hold_values,
            held: vec![f64::NAN; n],
            row_scratch: vec![f64::NAN; n],
            pending_rows: 0,
            last_flush: Instant::now(),
            emitted_rows: 0,
        })
    }

    fn emit(&mut self, t_s: f64, updates: &[(usize, f64)]) -> Result<(), String> {
        if updates.is_empty() {
            return Ok(());
        }
        self.emitted_rows += 1;
        if self.hold_values {
            for &(col, val) in updates {
                if col < self.held.len() && val.is_finite() {
                    self.held[col] = val;
                }
            }
        }
        if let Some(bw) = &mut self.csv {
            if self.hold_values {
                self.row_scratch.copy_from_slice(&self.held);
            } else {
                self.row_scratch.fill(f64::NAN);
                for &(col, val) in updates {
                    if col < self.row_scratch.len() {
                        self.row_scratch[col] = val;
                    }
                }
            }
            write!(bw, "{t_s:.6}").map_err(|e| e.to_string())?;
            for &v in &self.row_scratch {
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
        }
        if let Some((sock, dest)) = &self.udp {
            let mut obj = serde_json::Map::with_capacity(updates.len() + 1);
            obj.insert("t".into(), json!((t_s * 1e6).round() * 1e-6));
            if self.hold_values {
                for (col, &v) in self.held.iter().enumerate() {
                    if v.is_finite() {
                        obj.insert(self.headers[col].clone(), json!(v));
                    }
                }
            } else {
                for &(col, v) in updates {
                    if col < self.headers.len() && v.is_finite() {
                        obj.insert(self.headers[col].clone(), json!(v));
                    }
                }
            }
            if let Ok(line) = serde_json::to_string(&Value::Object(obj)) {
                let _ = sock.send_to(format!("{line}\n").as_bytes(), dest.as_str());
            }
        }
        if let Some(gui) = &mut self.gui {
            if self.hold_values {
                gui.push_row(t_s, &self.held);
            } else {
                self.row_scratch.fill(f64::NAN);
                for &(col, val) in updates {
                    if col < self.row_scratch.len() {
                        self.row_scratch[col] = val;
                    }
                }
                gui.push_row(t_s, &self.row_scratch);
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        if let Some(bw) = &mut self.csv {
            bw.flush().map_err(|e| e.to_string())?;
        }
        if let Some(gui) = &mut self.gui {
            gui.close();
        }
        Ok(())
    }
}

struct ChannelStats {
    mode: String,
    direction: &'static str,
    requested_hz: Option<f64>,
    count: u64,
    first_s: Option<f64>,
    last_s: f64,
    latest: f64,
    sum: f64,
    sum_sq: f64,
    min: f64,
    max: f64,
}

impl ChannelStats {
    fn new(mode: impl Into<String>, direction: &'static str, requested_hz: Option<f64>) -> Self {
        Self {
            mode: mode.into(),
            direction,
            requested_hz,
            count: 0,
            first_s: None,
            last_s: 0.0,
            latest: f64::NAN,
            sum: 0.0,
            sum_sq: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }

    fn push(&mut self, t_s: f64, v: f64) {
        if !v.is_finite() {
            return;
        }
        if self.first_s.is_none() {
            self.first_s = Some(t_s);
        }
        self.last_s = t_s;
        self.count += 1;
        self.latest = v;
        self.sum += v;
        self.sum_sq += v * v;
        self.min = self.min.min(v);
        self.max = self.max.max(v);
    }

    fn to_json(&self, total_s: f64) -> Value {
        let actual_hz = if self.count > 1 {
            let span = (self.last_s - self.first_s.unwrap_or(0.0)).max(1e-6);
            (self.count - 1) as f64 / span
        } else if self.count == 1 && total_s > 0.0 {
            1.0 / total_s
        } else {
            0.0
        };
        if self.count == 0 {
            return json!({
                "direction": self.direction,
                "mode": self.mode,
                "requestedHz": self.requested_hz,
                "actualHz": 0.0,
                "count": 0
            });
        }
        let n = self.count as f64;
        json!({
            "direction": self.direction,
            "mode": self.mode,
            "requestedHz": self.requested_hz,
            "actualHz": (actual_hz * 100.0).round() / 100.0,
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

fn resolve_mem_target(
    target: &MemTargetSpec,
    loaded_symbols: Option<&[std::sync::Arc<MemoryVariable>]>,
) -> Result<(u32, ScalarType, bool), String> {
    match target {
        MemTargetSpec::Address {
            address,
            scalar,
            little_endian,
        } => Ok((*address, *scalar, *little_endian)),
        MemTargetSpec::Symbol(sym) => {
            let vars = loaded_symbols.ok_or_else(|| {
                format!(
                    "解析变量符号\"{sym}\"需要提供 --elf <fw.elf> (或改用 0xADDR:type 物理地址)"
                )
            })?;
            let found = vars
                .iter()
                .find(|v| v.name == *sym)
                .or_else(|| {
                    vars.iter()
                        .find(|v| v.name.ends_with(&format!(".{sym}")))
                })
                .ok_or_else(|| format!("在 ELF 符号表中未找到变量\"{sym}\""))?;
            Ok((found.address, found.scalar, found.little_endian))
        }
    }
}

struct HssChannelRuntime {
    col: usize,
    address: u32,
    scalar: ScalarType,
    little_endian: bool,
    scale: f64,
    offset_val: f64,
    offset: usize,
    period_s: f64,
    next_emit_s: f64,
}

struct RttUpStreamRuntime {
    up_index: u32,
    has_timestamp: bool,
    packet_size: usize,
    fields: Vec<(usize, ScalarType, bool)>,
    carry: Vec<u8>,
    prev_ts: Option<u32>,
    accum_ticks: u64,
    ts_scale: f64,
    min_period_s: Option<f64>,
    next_emit_s: f64,
}

struct SdoRxRuntime {
    col: usize,
    index: u16,
    subindex: u8,
    scalar: ScalarType,
    scale: f64,
    offset_val: f64,
    period: Duration,
    next_due: Instant,
}

struct MemTxRuntime {
    col: usize,
    name: String,
    address: u32,
    scalar: ScalarType,
    little_endian: bool,
    scale: f64,
    offset_val: f64,
    signal: SignalSource,
    period: Duration,
    next_due: Instant,
}

struct RttDownGroupRuntime {
    down_index: u32,
    period: Duration,
    next_due: Instant,
    fields: Vec<(usize, String, ScalarType, SignalSource)>,
}

struct SdoTxRuntime {
    col: usize,
    name: String,
    index: u16,
    subindex: u8,
    scalar: ScalarType,
    scale: f64,
    offset_val: f64,
    signal: SignalSource,
    period: Duration,
    next_due: Instant,
}

struct BusPdoRxCandidate {
    col: usize,
    index: u16,
    subindex: u8,
    scalar: ScalarType,
    scale: f64,
    offset_val: f64,
    hz: f64,
}

struct BusPdoTxCandidate {
    col: usize,
    name: String,
    index: u16,
    subindex: u8,
    scalar: ScalarType,
    scale: f64,
    offset_val: f64,
    signal: SignalSource,
    hz: f64,
}

struct EcatPdoRxField {
    col: usize,
    entry: PdoEntry,
    scalar: ScalarType,
    scale: f64,
    offset_val: f64,
    period_s: f64,
    next_emit_s: f64,
}

struct EcatPdoTxField {
    col: usize,
    name: String,
    entry: PdoEntry,
    scalar: ScalarType,
    scale: f64,
    offset_val: f64,
    signal: SignalSource,
    period: Duration,
    next_due: Instant,
}

fn read_pdo_field_f64(entry: &PdoEntry, scalar: ScalarType, data: &[u8]) -> Option<f64> {
    if entry.data_type != DataType::Bytes {
        return entry.read_f64(data).ok();
    }
    let byte_len = entry.bit_length.div_ceil(8);
    if byte_len < scalar.size()
        || entry
            .bit_offset
            .checked_add(entry.bit_length)
            .is_none_or(|end| end > data.len() * 8)
    {
        return None;
    }
    let mut raw = [0u8; 8];
    for i in 0..entry.bit_length.min(64) {
        let bit = entry.bit_offset + i;
        raw[i / 8] |= ((data[bit / 8] >> (bit % 8)) & 1) << (i % 8);
    }
    scalar.decode(&raw[..scalar.size()], true)
}

fn write_pdo_field_f64(
    entry: &PdoEntry,
    scalar: ScalarType,
    data: &mut [u8],
    raw_val: f64,
) -> Result<(), String> {
    if entry.data_type != DataType::Bytes {
        return entry.write_f64(data, raw_val);
    }
    let encoded = scalar.encode_f64(raw_val, true)?;
    let bits = entry.bit_length.min(encoded.len() * 8);
    if entry
        .bit_offset
        .checked_add(bits)
        .is_none_or(|end| end > data.len() * 8)
    {
        return Err("PDO 输出越界".into());
    }
    for i in 0..bits {
        let bit = entry.bit_offset + i;
        let mask = 1 << (bit % 8);
        data[bit / 8] = (data[bit / 8] & !mask) | (((encoded[i / 8] >> (i % 8)) & 1) << (bit % 8));
    }
    Ok(())
}

fn lookup_live_override(live_overrides: &HashMap<String, f64>, name: &str) -> Option<f64> {
    live_overrides
        .get(name)
        .or_else(|| name.strip_prefix("tx_").and_then(|short| live_overrides.get(short)))
        .copied()
}

fn select_rtt_buffer(
    buffers: &[(u32, String, u32, u32)],
    selector: &RttSelector,
) -> Option<(u32, String)> {
    match selector {
        RttSelector::Index(idx) => buffers
            .iter()
            .find(|(i, _, _, _)| i == idx)
            .map(|(i, name, _, _)| (*i, name.clone())),
        RttSelector::Name(needle) => buffers
            .iter()
            .find(|(_, name, _, _)| name.eq_ignore_ascii_case(needle))
            .or_else(|| {
                buffers.iter().find(|(_, name, _, _)| {
                    name.to_ascii_lowercase()
                        .starts_with(&needle.to_ascii_lowercase())
                })
            })
            .map(|(i, name, _, _)| (*i, name.clone())),
    }
}

pub fn execute_stream(
    cfg: StreamConfig,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    if cfg.rx.is_empty() && cfg.tx.is_empty() {
        return Err("至少需要配置 1 个采样通道(--rx)或发送通道(--tx)".into());
    }
    crate::duration::validate(cfg.duration_ms, crate::duration::MAX_CAPTURE_MS)?;

    let loaded_elf = match &cfg.elf_path {
        Some(p) => Some(symbols::load(p)?),
        None => None,
    };
    let symbol_slice = loaded_elf.as_ref().map(|l| l.variables.as_slice());

    let mut headers: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut stats: Vec<ChannelStats> = Vec::new();
    let origin = Instant::now();

    let mut hss_channels: Vec<HssChannelRuntime> = Vec::new();
    let mut dmr_channels: Vec<HssChannelRuntime> = Vec::new();
    let mut rtt_specs_raw: Vec<(RttSelector, Option<String>, Vec<String>, Option<f64>)> =
        Vec::new();
    let mut rtt_plus_specs: Vec<(String, u32, ScalarType, bool, Option<f64>)> = Vec::new();
    let mut sdo_rxs: Vec<SdoRxRuntime> = Vec::new();
    let mut bus_pdo_rxs: Vec<BusPdoRxCandidate> = Vec::new();
    let eff_transport = cfg
        .transport
        .or_else(|| cfg.profile.as_ref().and_then(DeviceProfile::default_transport));

    for spec in &cfg.rx {
        match spec {
            RxSpec::Auto {
                name,
                raw_target,
                hz,
            } => {
                let entry_owned;
                let entry = if let Some(found) = cfg
                    .profile
                    .as_ref()
                    .and_then(|p| p.find_any(raw_target))
                {
                    found
                } else {
                    entry_owned = ObjectEntry::parse_adhoc(raw_target, eff_transport, symbol_slice)?;
                    &entry_owned
                };
                let col = headers.len();
                let ch_name = if let Some((alias, _)) = raw_target.split_once('=') {
                    alias.trim().to_owned()
                } else if cfg.profile.as_ref().and_then(|p| p.find_any(raw_target)).is_some() {
                    entry.key().to_owned()
                } else {
                    name.clone()
                };
                headers.push(ch_name);
                let sc = if entry.scale == 0.0 { 1.0 } else { entry.scale };
                let eff_hz = entry.hz.unwrap_or(*hz).max(0.1);
                let pref_mode = if cfg.force_dmr {
                    "dmr".into()
                } else {
                    entry
                        .mode
                        .as_deref()
                        .or_else(|| cfg.profile.as_ref().and_then(|p| p.pdo.mode.as_deref()))
                        .unwrap_or("hss")
                        .to_ascii_lowercase()
                };
                match entry.resolve_for_transport(eff_transport, symbol_slice)? {
                    ResolvedBinding::Memory {
                        address,
                        scalar,
                        little_endian,
                    } => {
                        if pref_mode == "dmr" {
                            stats.push(ChannelStats::new("dmr", "rx", Some(eff_hz)));
                            dmr_channels.push(HssChannelRuntime {
                                col,
                                address,
                                scalar,
                                little_endian,
                                scale: sc,
                                offset_val: entry.offset,
                                offset: 0,
                                period_s: 1.0 / eff_hz,
                                next_emit_s: 0.0,
                            });
                        } else if pref_mode == "rtt-plus" || pref_mode == "rtt_plus" {
                            headers.pop();
                            rtt_plus_specs.push((
                                entry.key().to_owned(),
                                address,
                                scalar,
                                little_endian,
                                Some(eff_hz),
                            ));
                        } else {
                            stats.push(ChannelStats::new("hss", "rx", Some(eff_hz)));
                            hss_channels.push(HssChannelRuntime {
                                col,
                                address,
                                scalar,
                                little_endian,
                                scale: sc,
                                offset_val: entry.offset,
                                offset: 0,
                                period_s: 1.0 / eff_hz,
                                next_emit_s: 0.0,
                            });
                        }
                    }
                    ResolvedBinding::BusObject {
                        index,
                        subindex,
                        scalar,
                    } => {
                        stats.push(ChannelStats::new("pdo", "rx", Some(eff_hz)));
                        bus_pdo_rxs.push(BusPdoRxCandidate {
                            col,
                            index,
                            subindex,
                            scalar,
                            scale: sc,
                            offset_val: entry.offset,
                            hz: eff_hz,
                        });
                    }
                }
            }
            RxSpec::Dmr { name, target, hz } => {
                let (address, scalar, little_endian) = resolve_mem_target(target, symbol_slice)?;
                let col = headers.len();
                headers.push(name.clone());
                stats.push(ChannelStats::new("dmr", "rx", Some(*hz)));
                dmr_channels.push(HssChannelRuntime {
                    col,
                    address,
                    scalar,
                    little_endian,
                    scale: 1.0,
                    offset_val: 0.0,
                    offset: 0,
                    period_s: 1.0 / hz.max(0.1),
                    next_emit_s: 0.0,
                });
            }
            RxSpec::Hss { name, target, hz } => {
                let (address, scalar, little_endian) = resolve_mem_target(target, symbol_slice)?;
                let col = headers.len();
                headers.push(name.clone());
                if cfg.force_dmr {
                    stats.push(ChannelStats::new("dmr", "rx", Some(*hz)));
                    dmr_channels.push(HssChannelRuntime {
                        col,
                        address,
                        scalar,
                        little_endian,
                        scale: 1.0,
                        offset_val: 0.0,
                        offset: 0,
                        period_s: 1.0 / hz.max(0.1),
                        next_emit_s: 0.0,
                    });
                } else {
                    stats.push(ChannelStats::new("hss", "rx", Some(*hz)));
                    hss_channels.push(HssChannelRuntime {
                        col,
                        address,
                        scalar,
                        little_endian,
                        scale: 1.0,
                        offset_val: 0.0,
                        offset: 0,
                        period_s: 1.0 / hz.max(0.1),
                        next_emit_s: 0.0,
                    });
                }
            }
            RxSpec::Rtt {
                channel,
                format,
                names,
                max_hz,
            } => {
                rtt_specs_raw.push((channel.clone(), format.clone(), names.clone(), *max_hz));
            }
            RxSpec::RttPlus { name, target, hz } => {
                let (address, scalar, little_endian) = resolve_mem_target(target, symbol_slice)?;
                rtt_plus_specs.push((name.clone(), address, scalar, little_endian, *hz));
            }
            RxSpec::BusPdo {
                name,
                index,
                subindex,
                scalar,
                hz,
            } => {
                let col = headers.len();
                headers.push(name.clone());
                stats.push(ChannelStats::new("pdo", "rx", Some(*hz)));
                bus_pdo_rxs.push(BusPdoRxCandidate {
                    col,
                    index: *index,
                    subindex: *subindex,
                    scalar: *scalar,
                    scale: 1.0,
                    offset_val: 0.0,
                    hz: *hz,
                });
            }
            RxSpec::Sdo {
                name,
                index,
                subindex,
                scalar,
                hz,
            } => {
                let col = headers.len();
                headers.push(name.clone());
                stats.push(ChannelStats::new("sdo", "rx", Some(*hz)));
                sdo_rxs.push(SdoRxRuntime {
                    col,
                    index: *index,
                    subindex: *subindex,
                    scalar: *scalar,
                    scale: 1.0,
                    offset_val: 0.0,
                    period: Duration::from_secs_f64(1.0 / hz.max(0.1)),
                    next_due: origin,
                });
            }
        }
    }

    let mut mem_txs: Vec<MemTxRuntime> = Vec::new();
    let mut rtt_tx_specs: Vec<(String, RttSelector, ScalarType, f64, SignalSource)> = Vec::new();
    let mut sdo_txs: Vec<SdoTxRuntime> = Vec::new();
    let mut bus_pdo_txs: Vec<BusPdoTxCandidate> = Vec::new();

    for spec in &cfg.tx {
        match spec {
            TxSpec::Auto {
                name,
                raw_target,
                hz,
                signal,
            } => {
                let entry_owned;
                let entry = if let Some(found) = cfg
                    .profile
                    .as_ref()
                    .and_then(|p| p.find_any(raw_target))
                {
                    found
                } else {
                    entry_owned = ObjectEntry::parse_adhoc(raw_target, eff_transport, symbol_slice)?;
                    &entry_owned
                };
                if !entry.writable {
                    return Err(format!("对象\"{}\"为只读属性, 不能作为 RxPDO 下行通道", entry.key()));
                }
                let col = headers.len();
                headers.push(name.clone());
                let sc = if entry.scale == 0.0 { 1.0 } else { entry.scale };
                let eff_hz = entry.hz.unwrap_or(*hz).max(0.1);
                match entry.resolve_for_transport(eff_transport, symbol_slice)? {
                    ResolvedBinding::Memory {
                        address,
                        scalar,
                        little_endian,
                    } => {
                        stats.push(ChannelStats::new("mem", "tx", Some(eff_hz)));
                        mem_txs.push(MemTxRuntime {
                            col,
                            name: name.clone(),
                            address,
                            scalar,
                            little_endian,
                            scale: sc,
                            offset_val: entry.offset,
                            signal: signal.clone(),
                            period: Duration::from_secs_f64(1.0 / eff_hz),
                            next_due: origin,
                        });
                    }
                    ResolvedBinding::BusObject {
                        index,
                        subindex,
                        scalar,
                    } => {
                        stats.push(ChannelStats::new("pdo", "tx", Some(eff_hz)));
                        bus_pdo_txs.push(BusPdoTxCandidate {
                            col,
                            name: name.clone(),
                            index,
                            subindex,
                            scalar,
                            scale: sc,
                            offset_val: entry.offset,
                            signal: signal.clone(),
                            hz: eff_hz,
                        });
                    }
                }
            }
            TxSpec::Mem {
                name,
                target,
                hz,
                signal,
            } => {
                let (address, scalar, little_endian) = resolve_mem_target(target, symbol_slice)?;
                let col = headers.len();
                headers.push(name.clone());
                stats.push(ChannelStats::new("mem", "tx", Some(*hz)));
                mem_txs.push(MemTxRuntime {
                    col,
                    name: name.clone(),
                    address,
                    scalar,
                    little_endian,
                    scale: 1.0,
                    offset_val: 0.0,
                    signal: signal.clone(),
                    period: Duration::from_secs_f64(1.0 / hz.max(0.1)),
                    next_due: origin,
                });
            }
            TxSpec::Rtt {
                name,
                channel,
                scalar,
                hz,
                signal,
            } => {
                rtt_tx_specs.push((name.clone(), channel.clone(), *scalar, *hz, signal.clone()));
            }
            TxSpec::BusPdo {
                name,
                index,
                subindex,
                scalar,
                hz,
                signal,
            } => {
                let col = headers.len();
                headers.push(name.clone());
                stats.push(ChannelStats::new("pdo", "tx", Some(*hz)));
                bus_pdo_txs.push(BusPdoTxCandidate {
                    col,
                    name: name.clone(),
                    index: *index,
                    subindex: *subindex,
                    scalar: *scalar,
                    scale: 1.0,
                    offset_val: 0.0,
                    signal: signal.clone(),
                    hz: *hz,
                });
            }
            TxSpec::Sdo {
                name,
                index,
                subindex,
                scalar,
                hz,
                signal,
            } => {
                let col = headers.len();
                headers.push(name.clone());
                stats.push(ChannelStats::new("sdo", "tx", Some(*hz)));
                sdo_txs.push(SdoTxRuntime {
                    col,
                    name: name.clone(),
                    index: *index,
                    subindex: *subindex,
                    scalar: *scalar,
                    scale: 1.0,
                    offset_val: 0.0,
                    signal: signal.clone(),
                    period: Duration::from_secs_f64(1.0 / hz.max(0.1)),
                    next_due: origin,
                });
            }
        }
    }

    let needs_rtt =
        !rtt_specs_raw.is_empty() || !rtt_plus_specs.is_empty() || !rtt_tx_specs.is_empty();
    let needs_exclusive_jlink = !hss_channels.is_empty() || needs_rtt;
    let needs_any_jlink =
        needs_exclusive_jlink || !dmr_channels.is_empty() || !mem_txs.is_empty();
    let use_shared_jlink = !needs_exclusive_jlink && cfg.shared_jlink.is_some();
    let needs_ethercat =
        !sdo_rxs.is_empty() || !sdo_txs.is_empty() || !bus_pdo_rxs.is_empty() || !bus_pdo_txs.is_empty();

    let mut share_host = None;
    let mut jlink_opt = if needs_any_jlink && !use_shared_jlink {
        let probe = cfg.probe.ok_or("J-Link 通道需要连接可用探针")?;
        let device = cfg
            .device
            .clone()
            .or_else(|| cfg.profile.as_ref().and_then(|p| p.connection.device.clone()))
            .ok_or("J-Link 通道需要指定 --device <芯片型号> (或在 --profile 中声明 device)")?;
        let identity =
            crate::session_share::SessionIdentity::jlink(Some(probe), cfg.speed_khz, &device);
        crate::session_share::ensure_exclusive_access(&identity)?;
        let attach = cfg
            .profile
            .as_ref()
            .and_then(|p| p.connection.live_attach.clone());
        let (jlink, used_khz) = crate::jlink::tuning::open_device_with_attach_tuned(
            Some(probe),
            cfg.speed_khz,
            &device,
            cfg.debug_interface,
            attach,
        )?;
        if used_khz != cfg.speed_khz
            && let Some(cb) = progress
        {
            cb(&format!(
                "[多通道流] SWD 速率 {} kHz 无法连接, 已自动降至 {used_khz} kHz",
                cfg.speed_khz
            ));
        }
        share_host =
            crate::session_share::SessionShareHost::start(identity, "rtlink pdo", true).ok();
        Some(jlink)
    } else {
        None
    };

    let mut ecat_share_host: Option<crate::session_share::SessionShareHost> = None;
    let mut master_opt = if needs_ethercat {
        let nic = cfg
            .ethercat_interface
            .as_deref()
            .or_else(|| {
                cfg.profile
                    .as_ref()
                    .and_then(|p| p.connection.ethercat_interface.as_deref())
            })
            .ok_or("EtherCAT PDO/SDO 通道需要指定 --interface <网卡名> (或先执行 rtlink connect --transport ethercat)")?;
        let identity =
            crate::session_share::SessionIdentity::ethercat(nic, cfg.ethercat_slave, 1000);
        crate::session_share::ensure_exclusive_access(&identity)?;
        let opened = Master::open(nic)?;
        ecat_share_host = crate::session_share::SessionShareHost::start_with_extras(
            identity,
            "rtlink pdo",
            true,
            crate::session_share::SessionExtras {
                interface: Some(nic.to_owned()),
                slave: Some(cfg.ethercat_slave),
                speed_khz: None,
                elf: None,
                profile: None,
            },
        )
        .ok();
        Some(opened)
    } else {
        None
    };

    let mut ecat_pdo_rxs: Vec<EcatPdoRxField> = Vec::new();
    let mut ecat_pdo_txs: Vec<EcatPdoTxField> = Vec::new();
    let mut ecat_outputs: Vec<u8> = Vec::new();
    let mut ecat_cycle_us: u32 = 1000;
    let mut ecat_cycle_period = Duration::from_millis(1);
    let mut ecat_next_cycle = origin;
    let mut ecat_cyclic_active = false;

    if (!bus_pdo_rxs.is_empty() || !bus_pdo_txs.is_empty())
        && let Some(master) = master_opt.as_mut()
    {
        let mut esi = Esi::default();
        for p in &cfg.esi_files {
            if let Ok(loaded) = Esi::read(p) {
                esi.devices.extend(loaded.devices);
            }
        }
        if let Some(prof) = &cfg.profile {
            for p in prof.resolved_esi_files() {
                if let Ok(loaded) = Esi::read(&p) {
                    esi.devices.extend(loaded.devices);
                }
            }
        }
        let slave_info = master
            .slaves
            .iter()
            .find(|s| s.position == cfg.ethercat_slave)
            .cloned()
            .ok_or_else(|| format!("未找到从站位置 {}", cfg.ethercat_slave))?;
        let desc = esi
            .matching(slave_info.vendor, slave_info.product, slave_info.revision)
            .cloned()
            .unwrap_or_else(|| DeviceDescription {
                identity: DeviceIdentity {
                    vendor: slave_info.vendor,
                    product: slave_info.product,
                    revision: Some(slave_info.revision),
                },
                name: slave_info.name.clone(),
                coe: slave_info.coe(),
                foe: slave_info.foe(),
                dc: true,
                rx: Vec::new(),
                tx: Vec::new(),
                objects: Vec::new(),
                init_commands: Vec::new(),
                startup_error: None,
            });
        let rx_layout = master.layout(cfg.ethercat_slave, true, &desc).unwrap_or_default();
        let tx_layout = master.layout(cfg.ethercat_slave, false, &desc).unwrap_or_default();
        let mut max_hz = 100.0f64;

        let mut unmapped_rxs = Vec::new();
        for cand in bus_pdo_rxs {
            if let Some(entry) = tx_layout
                .entries
                .iter()
                .find(|e| e.index == cand.index && e.subindex == cand.subindex)
                .cloned()
            {
                max_hz = max_hz.max(cand.hz);
                ecat_pdo_rxs.push(EcatPdoRxField {
                    col: cand.col,
                    entry,
                    scalar: cand.scalar,
                    scale: cand.scale,
                    offset_val: cand.offset_val,
                    period_s: 1.0 / cand.hz.max(0.1),
                    next_emit_s: 0.0,
                });
            } else {
                unmapped_rxs.push(cand);
            }
        }

        let mut unmapped_txs = Vec::new();
        for cand in bus_pdo_txs {
            if let Some(entry) = rx_layout
                .entries
                .iter()
                .find(|e| e.index == cand.index && e.subindex == cand.subindex)
                .cloned()
            {
                max_hz = max_hz.max(cand.hz);
                ecat_pdo_txs.push(EcatPdoTxField {
                    col: cand.col,
                    name: cand.name,
                    entry,
                    scalar: cand.scalar,
                    scale: cand.scale,
                    offset_val: cand.offset_val,
                    signal: cand.signal,
                    period: Duration::from_secs_f64(1.0 / cand.hz.max(0.1)),
                    next_due: origin,
                });
            } else {
                unmapped_txs.push(cand);
            }
        }

        if !ecat_pdo_rxs.is_empty() || !ecat_pdo_txs.is_empty() {
            for u in unmapped_rxs {
                warnings.push(format!(
                    "对象 0x{:04X}:0x{:02X} 未在从站 TxPDO 映射表中, 周期 OP 期间已跳过",
                    u.index, u.subindex
                ));
            }
            for u in unmapped_txs {
                warnings.push(format!(
                    "对象 0x{:04X}:0x{:02X} 未在从站 RxPDO 映射表中, 周期 OP 期间已跳过",
                    u.index, u.subindex
                ));
            }
            if !sdo_rxs.is_empty() || !sdo_txs.is_empty() {
                warnings.push("EtherCAT 周期 PDO 已激活, 同总线的 SDO 轮询通道已自动暂停".into());
                sdo_rxs.clear();
                sdo_txs.clear();
            }
            ecat_cycle_us = (1_000_000.0 / max_hz.clamp(50.0, 4_000.0)).round() as u32;
            ecat_cycle_period = Duration::from_micros(u64::from(ecat_cycle_us));
            master.map()?;
            master.safe_op()?;
            master.start()?;
            let out_len = master
                .slaves
                .iter()
                .find(|s| s.position == cfg.ethercat_slave)
                .map(|s| s.output_bits.div_ceil(8))
                .unwrap_or(rx_layout.bytes());
            ecat_outputs = vec![0u8; out_len];
            ecat_cyclic_active = true;
        } else {
            for cand in unmapped_rxs {
                stats[cand.col].mode = "sdo".into();
                sdo_rxs.push(SdoRxRuntime {
                    col: cand.col,
                    index: cand.index,
                    subindex: cand.subindex,
                    scalar: cand.scalar,
                    scale: cand.scale,
                    offset_val: cand.offset_val,
                    period: Duration::from_secs_f64(1.0 / cand.hz.clamp(0.1, 1000.0)),
                    next_due: origin,
                });
            }
            for cand in unmapped_txs {
                stats[cand.col].mode = "sdo".into();
                sdo_txs.push(SdoTxRuntime {
                    col: cand.col,
                    name: cand.name,
                    index: cand.index,
                    subindex: cand.subindex,
                    scalar: cand.scalar,
                    scale: cand.scale,
                    offset_val: cand.offset_val,
                    signal: cand.signal,
                    period: Duration::from_secs_f64(1.0 / cand.hz.clamp(0.1, 1000.0)),
                    next_due: origin,
                });
            }
        }
    }

    let (rtt_ups, rtt_downs) = if needs_rtt {
        let jlink = jlink_opt.as_mut().unwrap();
        if !rtt_plus_specs.is_empty() && cfg.reset_target {
            let _ = jlink.reset_and_run();
        }
        let block_addr = cfg.rtt_address.or_else(|| {
            cfg.elf_path
                .as_deref()
                .and_then(|p| symbols::find_raw_symbol_address(p, &["_SEGGER_RTT", "SEGGER_RTT"]))
        });
        jlink.rtt_start(block_addr, cfg.rtt_search_ranges.as_deref())?;
        let deadline = Instant::now() + Duration::from_millis(2500);
        loop {
            if let (Ok(nu), Ok(nd)) = (jlink.rtt_num_buffers(true), jlink.rtt_num_buffers(false))
                && (nu > 0 || nd > 0)
            {
                let mut ups = Vec::new();
                for idx in 0..nu as u32 {
                    if let Ok((name, sz, fl)) = jlink.rtt_buffer_desc(idx, true)
                        && (!name.is_empty() || sz > 0)
                    {
                        ups.push((idx, name, sz, fl));
                    }
                }
                let mut downs = Vec::new();
                for idx in 0..nd as u32 {
                    if let Ok((name, sz, fl)) = jlink.rtt_buffer_desc(idx, false)
                        && (!name.is_empty() || sz > 0)
                    {
                        downs.push((idx, name, sz, fl));
                    }
                }
                if !ups.is_empty() || !downs.is_empty() {
                    break (ups, downs);
                }
            }
            if Instant::now() >= deadline {
                let _ = jlink.rtt_stop();
                return Err("未检测到目标芯片上的 SEGGER RTT 控制块".into());
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    } else {
        (Vec::new(), Vec::new())
    };

    let mut rtt_streams: Vec<RttUpStreamRuntime> = Vec::new();
    for (channel, format, names, max_hz) in rtt_specs_raw {
        let (up_index, buf_name) = select_rtt_buffer(&rtt_ups, &channel)
            .ok_or_else(|| format!("未找到匹配的 RTT Up 通道\"{}\"", channel.label()))?;
        let fmt_source = format.as_deref().unwrap_or(&buf_name);
        let (has_timestamp, parsed_fields) = communication::parse_rtt_format(fmt_source, &names)?;
        let packet_size = (if has_timestamp { 4 } else { 0 })
            + parsed_fields.iter().map(|(_, sc)| sc.size()).sum::<usize>();
        let mut stream_fields = Vec::with_capacity(parsed_fields.len());
        for (fname, sc) in parsed_fields {
            let col = headers.len();
            headers.push(fname);
            stats.push(ChannelStats::new(format!("rtt#{up_index}"), "rx", max_hz));
            stream_fields.push((col, sc, true));
        }
        rtt_streams.push(RttUpStreamRuntime {
            up_index,
            has_timestamp,
            packet_size,
            fields: stream_fields,
            carry: Vec::with_capacity(32_768),
            prev_ts: None,
            accum_ticks: 0,
            ts_scale: 1.0 / (cfg.timestamp_hz.max(1) as f64),
            min_period_s: max_hz.filter(|h| *h > 0.0).map(|h| 1.0 / h),
            next_emit_s: 0.0,
        });
    }

    let mut rtt_plus_decimators: Vec<(usize, Option<f64>, f64)> = Vec::new();
    let mut rtt_plus_stream: Option<RttUpStreamRuntime> = None;
    if !rtt_plus_specs.is_empty() {
        let jlink = jlink_opt.as_ref().unwrap();
        let (cfg_down_idx, _, _, _) = rtt_downs
            .iter()
            .find(|(_, n, _, _)| n.eq_ignore_ascii_case("JScope_Config"))
            .ok_or("目标固件未提供 JScope_Config RTT Down 通道")?;
        let (data_up_idx, data_up_name, _, _) = rtt_ups
            .iter()
            .find(|(_, n, _, _)| {
                n.eq_ignore_ascii_case("JScope_Data_t") || n.eq_ignore_ascii_case("JScope_Data")
            })
            .ok_or("目标固件未提供 JScope_Data_t / JScope_Data RTT Up 通道")?;
        let has_ts = data_up_name.eq_ignore_ascii_case("JScope_Data_t");

        let watches: Vec<WatchTarget> = rtt_plus_specs
            .iter()
            .map(|(n, addr, sc, le, _)| WatchTarget {
                name: n.clone(),
                address: *addr,
                scalar: *sc,
                little_endian: *le,
            })
            .collect();
        let payload = communication::encode_rtt_plus_config(&watches)?;
        let mut scratch = [0u8; 4096];
        while jlink.rtt_read(*data_up_idx, &mut scratch).unwrap_or(0) > 0 {}
        jlink.rtt_write_all(*cfg_down_idx, &payload, Duration::from_millis(2000))?;

        let mut ack = Vec::with_capacity(512);
        let ack_deadline = Instant::now() + Duration::from_millis(2000);
        while ack.len() < 256 {
            let got = jlink.rtt_read(*data_up_idx, &mut scratch)?;
            if got > 0 {
                ack.extend_from_slice(&scratch[..got]);
            } else if Instant::now() >= ack_deadline {
                return Err("等待 RTT-Plus 256 字节握手确认超时".into());
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        communication::decode_rtt_plus_ack(&ack[..256])?;

        let mut stream_fields = Vec::with_capacity(rtt_plus_specs.len());
        let packet_size = (if has_ts { 4 } else { 0 })
            + rtt_plus_specs
                .iter()
                .map(|(_, _, sc, _, _)| sc.size())
                .sum::<usize>();
        for (name, _, sc, le, hz_opt) in rtt_plus_specs {
            let col = headers.len();
            headers.push(name);
            stats.push(ChannelStats::new("rtt-plus", "rx", hz_opt));
            stream_fields.push((col, sc, le));
            rtt_plus_decimators.push((col, hz_opt.filter(|h| *h > 0.0).map(|h| 1.0 / h), 0.0));
        }
        let mut carry = Vec::with_capacity(32_768);
        if ack.len() > 256 {
            carry.extend_from_slice(&ack[256..]);
        }
        rtt_plus_stream = Some(RttUpStreamRuntime {
            up_index: *data_up_idx,
            has_timestamp: has_ts,
            packet_size,
            fields: stream_fields,
            carry,
            prev_ts: None,
            accum_ticks: 0,
            ts_scale: 1.0 / (cfg.timestamp_hz.max(1) as f64),
            min_period_s: None,
            next_emit_s: 0.0,
        });
    }

    let mut rtt_down_groups: Vec<RttDownGroupRuntime> = Vec::new();
    for (name, channel, scalar, hz, signal) in rtt_tx_specs {
        let col = headers.len();
        headers.push(name.clone());
        stats.push(ChannelStats::new("rtt", "tx", Some(hz)));
        let (down_idx, _) = select_rtt_buffer(&rtt_downs, &channel)
            .ok_or_else(|| format!("未找到匹配的 RTT Down 发送通道\"{}\"", channel.label()))?;
        let period = Duration::from_secs_f64(1.0 / hz.max(0.1));
        if let Some(existing) = rtt_down_groups
            .iter_mut()
            .find(|g| g.down_index == down_idx && g.period == period)
        {
            existing.fields.push((col, name, scalar, signal));
        } else {
            rtt_down_groups.push(RttDownGroupRuntime {
                down_index: down_idx,
                period,
                next_due: origin,
                fields: vec![(col, name, scalar, signal)],
            });
        }
    }

    let mut hss_hw_stream: Option<(HssStream, usize)> = None;
    let mut dmr_due: Vec<Instant> = vec![origin; dmr_channels.len()];
    if !hss_channels.is_empty() {
        let max_hz = hss_channels
            .iter()
            .map(|c| (1.0 / c.period_s).round() as u32)
            .max()
            .unwrap_or(1000)
            .clamp(10, 50_000);
        let mut sorted: Vec<(usize, u32, usize)> = hss_channels
            .iter()
            .enumerate()
            .map(|(i, c)| (i, c.address, c.scalar.size()))
            .collect();
        sorted.sort_by_key(|(_, addr, _)| *addr);
        let mut blocks = Vec::new();
        let mut payload_size = 0usize;
        let mut first = 0usize;
        while first < sorted.len() {
            let start = sorted[first].1 & !3;
            let mut end = (sorted[first].1 + sorted[first].2 as u32 + 3) & !3;
            let mut last = first + 1;
            while last < sorted.len() && (sorted[last].1 & !3) <= end {
                let lim = (sorted[last].1 + sorted[last].2 as u32 + 3) & !3;
                if lim - start > 256 {
                    break;
                }
                end = end.max(lim);
                last += 1;
            }
            blocks.push(HssBlock::new(start, end - start)?);
            for &(idx, addr, _) in &sorted[first..last] {
                hss_channels[idx].offset = payload_size + (addr - start) as usize;
            }
            payload_size += (end - start) as usize;
            first = last;
        }
        let jlink = jlink_opt.as_mut().unwrap();
        match crate::jlink::tuning::descend(
            &crate::jlink::tuning::rate_ladder(max_hz),
            |hz| jlink.hss_start(&blocks, hz),
        ) {
            Ok((active_hz, period_us)) => {
                if active_hz != max_hz
                    && let Some(cb) = progress
                {
                    cb(&format!(
                        "[多通道流] HSS {max_hz} Hz 无法启动, 已自动降至 {active_hz} Hz"
                    ));
                }
                hss_hw_stream = Some((
                    HssStream::new(payload_size, period_us, origin)?,
                    payload_size,
                ));
            }
            Err(error) => {
                let message = format!("HSS 无法启动 ({error}), 已自动切换为 DMR(内存直读)");
                if let Some(cb) = progress {
                    cb(&format!("[多通道流] {message}"));
                }
                warnings.push(message);
                dmr_channels.extend(hss_channels.drain(..));
                for ch in &dmr_channels {
                    stats[ch.col].mode = "dmr".into();
                }
                dmr_due = vec![origin; dmr_channels.len()];
            }
        }
    }

    let listen_sock = match cfg.listen_udp_port {
        Some(port) => {
            let sock = UdpSocket::bind(("127.0.0.1", port))
                .map_err(|e| format!("无法监听实时控制 UDP 端口 {port}: {e}"))?;
            let _ = sock.set_nonblocking(true);
            Some(sock)
        }
        None => None,
    };
    let mut live_overrides: HashMap<String, f64> = HashMap::new();

    let mut sink = TimelineSink::create(
        headers.clone(),
        cfg.csv_path.as_deref(),
        cfg.hold_values,
        cfg.udp_target.as_deref(),
        cfg.gui.as_ref(),
        cfg.profile.as_ref(),
    )?;
    if let Some(gui) = &sink.gui {
        for w in &warnings {
            gui.push_log("warning", w);
        }
    }

    if let Some(cb) = progress {
        cb(&format!(
            "[多通道流] 已启动 {} 个采样列 + {} 个发送通道 (时长 {})",
            headers.len().saturating_sub(cfg.tx.len()),
            cfg.tx.len(),
            crate::duration::text(cfg.duration_ms)
        ));
    }

    let waiter = DeadlineWaiter::new();
    let started = Instant::now();
    let total = crate::duration::from_ms(cfg.duration_ms);
    let mut rtt_scratch = vec![0u8; 32_768];
    let mut updates_buf: Vec<(usize, f64)> = Vec::with_capacity(headers.len());

    while total.is_none_or(|total| started.elapsed() < total) {
        let now = Instant::now();
        let t_now = now.saturating_duration_since(started).as_secs_f64();

        if let (Some(host), Some(jlink)) = (&share_host, jlink_opt.as_ref()) {
            host.service_memory(
                |addr, len| {
                    let mut buf = vec![0u8; len];
                    jlink.read(addr, &mut buf)?;
                    Ok(buf)
                },
                |addr, bytes| jlink.write(addr, bytes),
            );
            let should_release = host
                .take_external_writes()
                .iter()
                .any(|(_, op)| matches!(op, crate::session_share::WriteOp::ReleaseForFlash));
            if should_release {
                warnings.push("收到外部烧录释放请求, 已提前结束采样会话".into());
                break;
            }
        }

        if let (Some(host), Some(master)) = (&ecat_share_host, master_opt.as_mut()) {
            host.service_ethercat_master(master);
        }

        if let Some(sock) = &listen_sock {
            let mut pkt = [0u8; 4096];
            while let Ok((len, _)) = sock.recv_from(&mut pkt) {
                if let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&pkt[..len]) {
                    for (k, v) in map {
                        let parsed = v
                            .as_f64()
                            .or_else(|| v.as_bool().map(|b| if b { 1.0 } else { 0.0 }))
                            .filter(|x| x.is_finite());
                        if let Some(num) = parsed {
                            live_overrides.insert(k.clone(), num);
                            if !k.starts_with("tx_") {
                                live_overrides.insert(format!("tx_{k}"), num);
                            }
                        }
                    }
                }
            }
        }

        if let Some(gui) = sink.gui.as_mut() {
            let pending = gui.poll_and_flush(false);
            for cmd in pending {
                let res = apply_gui_write(
                    &cmd,
                    &cfg.tx,
                    &mut live_overrides,
                    cfg.profile.as_ref(),
                    eff_transport,
                    symbol_slice,
                    jlink_opt.as_ref(),
                    cfg.shared_jlink.as_ref(),
                    master_opt.as_mut(),
                    cfg.ethercat_slave,
                );
                gui.ack_write(cmd.seq, &cmd.key, res);
            }
            let due_keys = gui.take_due_readback_keys();
            if !due_keys.is_empty() {
                let vals = read_gui_controls_live(
                    &due_keys,
                    &cfg.tx,
                    &live_overrides,
                    cfg.profile.as_ref(),
                    eff_transport,
                    symbol_slice,
                    jlink_opt.as_ref(),
                    cfg.shared_jlink.as_ref(),
                    master_opt.as_mut(),
                    cfg.ethercat_slave,
                );
                if !vals.is_empty() {
                    gui.push_control_values(vals);
                }
            }
            if !gui.is_connected() {
                break;
            }
        }

        let hss_failure = match (jlink_opt.as_mut(), hss_hw_stream.as_mut()) {
            (Some(jlink), Some((stream, _))) => stream
                .read(
                    |buf| jlink.hss_read(buf),
                    |at, frame_bytes| {
                        let ft_s = at.saturating_duration_since(started).as_secs_f64();
                        updates_buf.clear();
                        for ch in &mut hss_channels {
                            if ft_s + 1e-7 >= ch.next_emit_s {
                                let raw_v = ch
                                    .scalar
                                    .decode(&frame_bytes[ch.offset..], ch.little_endian)
                                    .unwrap_or(f64::NAN);
                                let v = raw_v * ch.scale + ch.offset_val;
                                updates_buf.push((ch.col, v));
                                stats[ch.col].push(ft_s, v);
                                while ch.next_emit_s <= ft_s + 1e-7 {
                                    ch.next_emit_s += ch.period_s;
                                }
                            }
                        }
                        sink.emit(ft_s, &updates_buf)
                    },
                )
                .err(),
            _ => None,
        };
        if let Some(error) = hss_failure {
            if let Some(jlink) = jlink_opt.as_mut() {
                let _ = jlink.hss_stop();
            }
            hss_hw_stream = None;
            let message = format!("HSS 采样中断 ({error}), 已自动切换为 DMR(内存直读)");
            if let Some(cb) = progress {
                cb(&format!("[多通道流] {message}"));
            }
            warnings.push(message);
            dmr_channels.extend(hss_channels.drain(..));
            for ch in &dmr_channels {
                stats[ch.col].mode = "dmr".into();
            }
            dmr_due = vec![now; dmr_channels.len()];
        }

        if (jlink_opt.is_some() || cfg.shared_jlink.is_some()) && !dmr_channels.is_empty() {
            updates_buf.clear();
            let mut due_indices: Vec<usize> = Vec::with_capacity(dmr_channels.len());
            for (idx, ch) in dmr_channels.iter().enumerate() {
                if now >= dmr_due[idx] {
                    due_indices.push(idx);
                    let step = Duration::from_secs_f64(ch.period_s);
                    while dmr_due[idx] <= now {
                        dmr_due[idx] += step;
                    }
                }
            }
            if !due_indices.is_empty() {
                due_indices.sort_by_key(|&i| dmr_channels[i].address);
                let mut cursor = 0usize;
                while cursor < due_indices.len() {
                    let first_idx = due_indices[cursor];
                    let start_addr = dmr_channels[first_idx].address;
                    let mut end_addr = start_addr
                        .saturating_add(dmr_channels[first_idx].scalar.size() as u32);
                    let mut group_end = cursor + 1;
                    while group_end < due_indices.len() {
                        let next_ch = &dmr_channels[due_indices[group_end]];
                        let next_end = next_ch
                            .address
                            .saturating_add(next_ch.scalar.size() as u32);
                        if next_end >= start_addr && (next_end - start_addr) <= 256 {
                            end_addr = end_addr.max(next_end);
                            group_end += 1;
                        } else {
                            break;
                        }
                    }
                    let span = (end_addr - start_addr) as usize;
                    let mut block_opt: Option<Vec<u8>> = None;
                    if let Some(jlink) = jlink_opt.as_ref() {
                        let mut buf = vec![0u8; span];
                        if jlink.read(start_addr, &mut buf).is_ok() {
                            block_opt = Some(buf);
                        }
                    } else if let Some(shared) = cfg.shared_jlink.as_ref()
                        && let Ok(buf) = crate::session_share::read_memory_shared(
                            shared,
                            start_addr,
                            span as u32,
                            None,
                        )
                    {
                        block_opt = Some(buf);
                    }
                    if let Some(block) = block_opt {
                        for &ch_idx in &due_indices[cursor..group_end] {
                            let ch = &dmr_channels[ch_idx];
                            let rel = (ch.address - start_addr) as usize;
                            let sz = ch.scalar.size();
                            if rel + sz <= block.len() {
                                let raw_v = ch
                                    .scalar
                                    .decode(&block[rel..rel + sz], ch.little_endian)
                                    .unwrap_or(f64::NAN);
                                let v = raw_v * ch.scale + ch.offset_val;
                                updates_buf.push((ch.col, v));
                                stats[ch.col].push(t_now, v);
                            }
                        }
                    }
                    cursor = group_end;
                }
                sink.emit(t_now, &updates_buf)?;
            }
        }

        if let Some(jlink) = jlink_opt.as_ref() {
            for rtt_s in &mut rtt_streams {
                let got = jlink.rtt_read(rtt_s.up_index, &mut rtt_scratch)?;
                if got > 0 {
                    rtt_s.carry.extend_from_slice(&rtt_scratch[..got]);
                }
                let usable = (rtt_s.carry.len() / rtt_s.packet_size) * rtt_s.packet_size;
                if usable > 0 {
                    let ts_bytes = if rtt_s.has_timestamp { 4 } else { 0 };
                    for pkt in rtt_s.carry[..usable].chunks_exact(rtt_s.packet_size) {
                        let pt_s = if rtt_s.has_timestamp {
                            let raw_ts = u32::from_le_bytes([pkt[0], pkt[1], pkt[2], pkt[3]]);
                            if let Some(prev) = rtt_s.prev_ts {
                                rtt_s.accum_ticks += u64::from(raw_ts.wrapping_sub(prev));
                            }
                            rtt_s.prev_ts = Some(raw_ts);
                            rtt_s.accum_ticks as f64 * rtt_s.ts_scale
                        } else {
                            t_now
                        };
                        if let Some(min_p) = rtt_s.min_period_s {
                            if pt_s + 1e-7 < rtt_s.next_emit_s {
                                continue;
                            }
                            while rtt_s.next_emit_s <= pt_s + 1e-7 {
                                rtt_s.next_emit_s += min_p;
                            }
                        }
                        updates_buf.clear();
                        let mut off = ts_bytes;
                        for &(col, sc, le) in &rtt_s.fields {
                            let sz = sc.size();
                            let v = sc.decode(&pkt[off..off + sz], le).unwrap_or(f64::NAN);
                            updates_buf.push((col, v));
                            stats[col].push(pt_s, v);
                            off += sz;
                        }
                        sink.emit(pt_s, &updates_buf)?;
                    }
                    rtt_s.carry.drain(..usable);
                }
            }

            if let Some(rp) = rtt_plus_stream.as_mut() {
                let got = jlink.rtt_read(rp.up_index, &mut rtt_scratch)?;
                if got > 0 {
                    rp.carry.extend_from_slice(&rtt_scratch[..got]);
                }
                let usable = (rp.carry.len() / rp.packet_size) * rp.packet_size;
                if usable > 0 {
                    let ts_bytes = if rp.has_timestamp { 4 } else { 0 };
                    for pkt in rp.carry[..usable].chunks_exact(rp.packet_size) {
                        let pt_s = if rp.has_timestamp {
                            let raw_ts = u32::from_le_bytes([pkt[0], pkt[1], pkt[2], pkt[3]]);
                            if let Some(prev) = rp.prev_ts {
                                rp.accum_ticks += u64::from(raw_ts.wrapping_sub(prev));
                            }
                            rp.prev_ts = Some(raw_ts);
                            rp.accum_ticks as f64 * rp.ts_scale
                        } else {
                            t_now
                        };
                        updates_buf.clear();
                        let mut off = ts_bytes;
                        for (f_idx, &(col, sc, le)) in rp.fields.iter().enumerate() {
                            let sz = sc.size();
                            let v = sc.decode(&pkt[off..off + sz], le).unwrap_or(f64::NAN);
                            off += sz;
                            let (_, period_opt, ref mut next_s) = rtt_plus_decimators[f_idx];
                            if let Some(p) = period_opt {
                                if pt_s + 1e-7 < *next_s {
                                    continue;
                                }
                                while *next_s <= pt_s + 1e-7 {
                                    *next_s += p;
                                }
                            }
                            updates_buf.push((col, v));
                            stats[col].push(pt_s, v);
                        }
                        sink.emit(pt_s, &updates_buf)?;
                    }
                    rp.carry.drain(..usable);
                }
            }
        }

        updates_buf.clear();

        if jlink_opt.is_some() || cfg.shared_jlink.is_some() {
            for tx in &mut mem_txs {
                if now >= tx.next_due {
                    let ov = lookup_live_override(&live_overrides, &tx.name);
                    let val = tx.signal.eval(t_now, ov);
                    let raw_val = (val - tx.offset_val) / tx.scale;
                    if let Ok(bytes) = tx.scalar.encode_f64(raw_val, tx.little_endian) {
                        let wrote = if let Some(jlink) = jlink_opt.as_ref() {
                            jlink.write(tx.address, &bytes).is_ok()
                        } else if let Some(shared) = cfg.shared_jlink.as_ref() {
                            crate::session_share::write_memory_shared(
                                shared,
                                "rtlink pdo",
                                tx.address,
                                &bytes,
                            )
                            .is_ok()
                        } else {
                            false
                        };
                        if wrote {
                            updates_buf.push((tx.col, val));
                            stats[tx.col].push(t_now, val);
                        }
                    }
                    while tx.next_due <= now {
                        tx.next_due += tx.period;
                    }
                }
            }
        }
        if let Some(jlink) = jlink_opt.as_ref() {
            for grp in &mut rtt_down_groups {
                if now >= grp.next_due {
                    let mut frame = Vec::with_capacity(grp.fields.len() * 8);
                    let mut emitted = Vec::with_capacity(grp.fields.len());
                    for (col, name, sc, sig) in &grp.fields {
                        let ov = lookup_live_override(&live_overrides, name);
                        let val = sig.eval(t_now, ov);
                        if let Ok(bytes) = sc.encode_f64(val, true) {
                            frame.extend_from_slice(&bytes);
                            emitted.push((*col, val));
                        }
                    }
                    if !frame.is_empty()
                        && jlink
                            .rtt_write_all(grp.down_index, &frame, Duration::from_millis(20))
                            .is_ok()
                    {
                        for (col, val) in emitted {
                            updates_buf.push((col, val));
                            stats[col].push(t_now, val);
                        }
                    }
                    while grp.next_due <= now {
                        grp.next_due += grp.period;
                    }
                }
            }
        }

        if let Some(master) = master_opt.as_mut() {
            if ecat_cyclic_active && now >= ecat_next_cycle {
                let mut out_dirty = false;
                for tx in &mut ecat_pdo_txs {
                    if now >= tx.next_due {
                        let ov = lookup_live_override(&live_overrides, &tx.name);
                        let val = tx.signal.eval(t_now, ov);
                        let raw_val = (val - tx.offset_val) / tx.scale;
                        if write_pdo_field_f64(&tx.entry, tx.scalar, &mut ecat_outputs, raw_val).is_ok() {
                            out_dirty = true;
                            updates_buf.push((tx.col, val));
                            stats[tx.col].push(t_now, val);
                        }
                        while tx.next_due <= now {
                            tx.next_due += tx.period;
                        }
                    }
                }
                if out_dirty {
                    let _ = master.write_outputs(cfg.ethercat_slave, &ecat_outputs);
                }
                if master.exchange_cycle(ecat_cycle_us).is_ok()
                    && let Ok(inputs) = master.inputs(cfg.ethercat_slave)
                {
                    for rx in &mut ecat_pdo_rxs {
                        if t_now + 1e-7 >= rx.next_emit_s {
                            if let Some(raw_v) = read_pdo_field_f64(&rx.entry, rx.scalar, &inputs) {
                                let val = raw_v * rx.scale + rx.offset_val;
                                updates_buf.push((rx.col, val));
                                stats[rx.col].push(t_now, val);
                            }
                            while rx.next_emit_s <= t_now + 1e-7 {
                                rx.next_emit_s += rx.period_s;
                            }
                        }
                    }
                }
                while ecat_next_cycle <= now {
                    ecat_next_cycle += ecat_cycle_period;
                }
            }
            for tx in &mut sdo_txs {
                if now >= tx.next_due {
                    let ov = lookup_live_override(&live_overrides, &tx.name);
                    let val = tx.signal.eval(t_now, ov);
                    let raw_val = (val - tx.offset_val) / tx.scale;
                    if let Ok(bytes) = tx.scalar.encode_f64(raw_val, true)
                        && master
                            .sdo_write(cfg.ethercat_slave, tx.index, tx.subindex, &bytes)
                            .is_ok()
                    {
                        updates_buf.push((tx.col, val));
                        stats[tx.col].push(t_now, val);
                    }
                    while tx.next_due <= now {
                        tx.next_due += tx.period;
                    }
                }
            }
            for rx in &mut sdo_rxs {
                if now >= rx.next_due {
                    if let Ok(bytes) = master.sdo_read(cfg.ethercat_slave, rx.index, rx.subindex)
                        && let Some(raw_v) = rx.scalar.decode(&bytes, true)
                    {
                        let val = raw_v * rx.scale + rx.offset_val;
                        updates_buf.push((rx.col, val));
                        stats[rx.col].push(t_now, val);
                    }
                    while rx.next_due <= now {
                        rx.next_due += rx.period;
                    }
                }
            }
        }

        if !updates_buf.is_empty() {
            sink.emit(t_now, &updates_buf)?;
        }

        let after = Instant::now();
        let max_quantum = if needs_any_jlink {
            Duration::from_micros(500)
        } else {
            Duration::from_millis(1)
        };
        let mut next_wake = after + max_quantum;
        for due in &dmr_due {
            next_wake = next_wake.min(*due);
        }
        for x in &mem_txs {
            next_wake = next_wake.min(x.next_due);
        }
        for x in &rtt_down_groups {
            next_wake = next_wake.min(x.next_due);
        }
        for x in &sdo_txs {
            next_wake = next_wake.min(x.next_due);
        }
        for x in &sdo_rxs {
            next_wake = next_wake.min(x.next_due);
        }
        if ecat_cyclic_active {
            next_wake = next_wake.min(ecat_next_cycle);
        }
        if next_wake > after {
            waiter.wait(next_wake - after);
        }
    }

    let elapsed_s = started.elapsed().as_secs_f64();
    if ecat_cyclic_active
        && let Some(master) = master_opt.as_mut()
    {
        let _ = master.stop();
    }
    if let Some(jlink) = jlink_opt.as_mut() {
        if hss_hw_stream.is_some() {
            let _ = jlink.hss_stop();
        }
        if needs_rtt {
            let _ = jlink.rtt_stop();
        }
    }
    drop(ecat_share_host);
    drop(share_host);
    sink.finish()?;

    let mut ch_map = serde_json::Map::new();
    for (name, st) in headers.iter().zip(&stats) {
        ch_map.insert(name.clone(), st.to_json(elapsed_s));
    }

    Ok(json!({
        "status": "stream_completed",
        "elapsedS": (elapsed_s * 1000.0).round() / 1000.0,
        "timelineRows": sink.emitted_rows,
        "holdValues": cfg.hold_values,
        "csv": cfg.csv_path.map(|p| p.display().to_string()),
        "udp": cfg.udp_target,
        "guiPort": cfg.gui.as_ref().map(|g| g.port),
        "listenUdpPort": cfg.listen_udp_port,
        "rxChannels": cfg.rx.len(),
        "txChannels": cfg.tx.len(),
        "warnings": warnings,
        "channels": ch_map
    }))
}

#[allow(clippy::too_many_arguments)]
fn apply_gui_write(
    cmd: &crate::gui_bridge::GuiWriteCommand,
    tx_specs: &[TxSpec],
    live_overrides: &mut HashMap<String, f64>,
    profile: Option<&DeviceProfile>,
    transport: Option<TransportKind>,
    loaded_symbols: Option<&[ std::sync::Arc<MemoryVariable> ]>,
    jlink: Option<&crate::jlink::ffi::Jlink>,
    shared_jlink: Option<&crate::session_share::ActiveSessionInfo>,
    master: Option<&mut Master>,
    slave: u16,
) -> Result<Value, String> {
    let raw_str = match &cmd.value {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    };
    let tx_matched = tx_specs.iter().any(|spec| {
        let n = spec.name();
        n == cmd.key || n == format!("tx_{}", cmd.key)
    });
    if tx_matched
        && let Ok(num) = raw_str
            .parse::<f64>()
            .or_else(|_| match raw_str.to_ascii_lowercase().as_str() {
                "true" | "on" => Ok(1.0),
                "false" | "off" => Ok(0.0),
                _ => Err(()),
            })
        && num.is_finite()
    {
        live_overrides.insert(cmd.key.clone(), num);
        if !cmd.key.starts_with("tx_") {
            live_overrides.insert(format!("tx_{}", cmd.key), num);
        }
        return Ok(json!(num));
    }

    let entry_owned;
    let entry = if let Some(found) = profile.and_then(|p| p.find_any(&cmd.key)) {
        found
    } else {
        entry_owned = ObjectEntry::parse_adhoc(&cmd.key, transport, loaded_symbols)?;
        &entry_owned
    };
    if !entry.writable {
        return Err(format!("对象\"{}\"为只读, 不可写入", entry.key()));
    }
    let physical = entry.parse_input_value(&raw_str)?;
    let raw_val = entry.physical_to_raw(physical);
    match entry.resolve_for_transport(transport, loaded_symbols)? {
        ResolvedBinding::Memory {
            address,
            scalar,
            little_endian,
        } => {
            let bytes = scalar.encode_f64(raw_val, little_endian)?;
            if let Some(jl) = jlink {
                jl.write(address, &bytes)?;
            } else if let Some(shared) = shared_jlink {
                crate::session_share::write_memory_shared(shared, "rtlink gui", address, &bytes)?;
            } else {
                return Err("当前采样会话未打开 J-Link 连接".into());
            }
        }
        ResolvedBinding::BusObject {
            index,
            subindex,
            scalar,
        } => {
            let bytes = scalar.encode_f64(raw_val, true)?;
            let m = master.ok_or("当前采样会话未打开 EtherCAT 主站连接")?;
            m.sdo_write(slave, index, subindex, &bytes)?;
        }
    }
    Ok(entry.format_value(physical))
}

#[allow(clippy::too_many_arguments)]
fn read_gui_controls_live(
    keys: &[String],
    tx_specs: &[TxSpec],
    live_overrides: &HashMap<String, f64>,
    profile: Option<&DeviceProfile>,
    transport: Option<TransportKind>,
    loaded_symbols: Option<&[std::sync::Arc<MemoryVariable>]>,
    jlink: Option<&crate::jlink::ffi::Jlink>,
    shared_jlink: Option<&crate::session_share::ActiveSessionInfo>,
    mut master: Option<&mut Master>,
    slave: u16,
) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    for raw_key in keys {
        let k = raw_key.trim();
        if k.is_empty() || k.starts_with("udp:") {
            continue;
        }
        let tx_matched = tx_specs.iter().any(|spec| {
            let n = spec.name();
            n == k || n == format!("tx_{k}")
        });
        if tx_matched {
            if let Some(&ov) = live_overrides
                .get(k)
                .or_else(|| live_overrides.get(&format!("tx_{k}")))
            {
                out.insert(raw_key.clone(), json!(ov));
            }
            continue;
        }
        let entry_owned;
        let entry = if let Some(found) = profile.and_then(|p| p.find_any(k)) {
            found
        } else {
            let Ok(parsed) = ObjectEntry::parse_adhoc(k, transport, loaded_symbols) else {
                continue;
            };
            entry_owned = parsed;
            &entry_owned
        };
        let Ok(binding) = entry.resolve_for_transport(transport, loaded_symbols) else {
            continue;
        };
        let raw_opt = match binding {
            ResolvedBinding::Memory {
                address,
                scalar,
                little_endian,
            } => {
                let sz = scalar.size();
                if let Some(jl) = jlink {
                    let mut buf = [0u8; 8];
                    if jl.read(address, &mut buf[..sz]).is_ok() {
                        scalar.decode(&buf[..sz], little_endian)
                    } else {
                        None
                    }
                } else if let Some(shared) = shared_jlink {
                    crate::session_share::read_memory_shared(shared, address, sz as u32, None)
                        .ok()
                        .and_then(|buf| scalar.decode(&buf, little_endian))
                } else {
                    None
                }
            }
            ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            } => {
                if let Some(m) = master.as_deref_mut() {
                    if let Ok(bytes) = m.sdo_read(slave, index, subindex)
                        && bytes.len() >= scalar.size()
                    {
                        scalar.decode(&bytes[..scalar.size()], true)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
        };
        if let Some(raw_val) = raw_opt
            && raw_val.is_finite()
        {
            let phys = entry.raw_to_physical(raw_val);
            out.insert(raw_key.clone(), entry.format_value(phys));
        }
    }
    out
}
