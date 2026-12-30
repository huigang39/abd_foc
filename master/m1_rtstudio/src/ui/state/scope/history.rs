use super::*;
use flate2::read::ZlibDecoder;
use rusqlite::{Connection, OpenFlags, params};
use std::io::Read;

pub(crate) const HISTORY_SCOPE_PREFIX: &str = "hist-";
const SCOPE_CODEC: &str = "f64-xor-le-zlib-v1";
const BLOCK_MAX_ROWS: usize = 512;
const BLOCK_MAX_WIDTH: usize = 4096;
const STREAM_RING_THRESHOLD_ROWS: usize = 65_536;
pub(crate) const MAX_HISTORY_ROWS: usize = 1_073_741_824;

#[derive(Clone)]
pub(crate) struct HistoryScopeData {
    pub title: String,
    pub subtitle: String,
    pub buffer: Rc<RefCell<ScopeSampleBuffer>>,
    pub initial_channels: Vec<String>,
    pub initial_cursors: [Option<f64>; 2],
    pub records_db: Option<PathBuf>,
    pub session_id: Option<i64>,
    pub calibration_id: Option<i64>,
}

pub(crate) struct DecodedHistoryScope {
    pub title: String,
    pub subtitle: String,
    pub channels: Vec<String>,
    pub channel_labels: BTreeMap<String, String>,
    pub preferred_channels: Vec<String>,
    pub flat_rows: Vec<f64>,
    pub ring: Option<rt_shared::sample_pyramid::PyramidRing>,
    pub records_db: Option<PathBuf>,
    pub session_id: Option<i64>,
    pub calibration_id: Option<i64>,
}

pub(crate) fn is_history_scope_suffix(suffix: &str) -> bool {
    suffix.starts_with(HISTORY_SCOPE_PREFIX)
}

pub(crate) fn is_history_scope_id(panel_id: &str) -> bool {
    let base = panel_id
        .split_once("::sub")
        .map_or(panel_id, |(root, _)| root);
    let tail = base.rsplit_once("::").map_or(base, |(_, after)| after);
    tail.split_once(':')
        .is_some_and(|(_, suffix)| is_history_scope_suffix(suffix))
}

pub(crate) fn sanitize_key_part(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "u".to_owned()
    } else {
        cleaned
    }
}

pub(crate) fn decode_scope_block(
    payload: &[u8],
    rows: usize,
    width: usize,
) -> Result<Vec<f64>, String> {
    if !(1..=BLOCK_MAX_ROWS).contains(&rows) || !(1..=BLOCK_MAX_WIDTH).contains(&width) {
        return Err("采样块维度异常".to_owned());
    }
    let size = rows
        .checked_mul(width)
        .and_then(|n| n.checked_mul(8))
        .ok_or_else(|| "采样块尺寸溢出".to_owned())?;
    let mut bytes = Vec::with_capacity(size);
    ZlibDecoder::new(payload)
        .take(size as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("采样块解压失败: {e}"))?;
    if bytes.len() != size {
        return Err("采样块长度异常".to_owned());
    }
    let mut result = vec![0.0_f64; rows * width];
    for col in 0..width {
        let mut prev = 0_u64;
        for row in 0..rows {
            let b = std::array::from_fn(|i| bytes[(col * 8 + i) * rows + row]);
            prev ^= u64::from_le_bytes(b);
            result[row * width + col] = f64::from_bits(prev);
        }
    }
    Ok(result)
}

fn open_ro(path: &Path) -> Result<Connection, String> {
    if !path.is_file() {
        return Err(format!("找不到数据文件 {}", path.display()));
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("无法打开 {}: {e}", path.display()))?;
    let _ = db.busy_timeout(Duration::from_millis(5000));
    let _ = db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;");
    Ok(db)
}

fn session_meta(db: &Connection, session_id: i64) -> (String, String) {
    db.query_row(
        "SELECT started_at, model FROM sessions WHERE id = ?",
        [session_id],
        |r| {
            Ok((
                r.get::<_, String>(0).unwrap_or_default(),
                r.get::<_, String>(1).unwrap_or_default(),
            ))
        },
    )
    .unwrap_or_default()
}

fn apply_legacy_external_channel_labels(
    model: &str,
    all_channels: &[String],
    labels: &mut BTreeMap<String, String>,
) {
    if !all_channels.iter().any(|c| c == "iq_a") || labels.contains_key("iq_a") {
        return;
    }
    match model {
        "TCHL" => {
            labels.insert("iq_a".into(), "Tx 相电流有效值".into());
        }
        "Huayan" | "YITA" | "YT" => {
            labels.insert("iq_a".into(), "Tx 电机电流".into());
        }
        _ => {}
    }
}

fn format_sn_label(sn: &str) -> String {
    if sn.is_empty() || sn == rt_shared::device_sn::UNASSIGNED {
        "未填 SN".to_owned()
    } else {
        format!("SN {sn}")
    }
}

fn format_timestamp_short(raw: &str) -> String {
    raw.replace('T', " ").chars().take(19).collect()
}

fn format_time_hms(raw: &str) -> Option<String> {
    let cleaned = raw.replace('T', " ");
    let time_part = cleaned.split_whitespace().nth(1)?;
    let trimmed = time_part
        .split(['.', '+', '-', 'Z'])
        .next()
        .filter(|s| !s.is_empty())?;
    Some(trimmed.to_owned())
}

fn format_count(n: usize) -> String {
    if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn collect_session_channels(db: &Connection, session_id: i64) -> Result<Vec<String>, String> {
    let mut stmt = db
        .prepare(
            "SELECT channels_json FROM layouts \
             WHERE id IN (SELECT DISTINCT layout_id FROM blocks WHERE session_id = ?) \
             ORDER BY id",
        )
        .map_err(|e| format!("读取通道布局失败: {e}"))?;
    let mut names = Vec::new();
    let rows = stmt
        .query_map([session_id], |r| r.get::<_, String>(0))
        .map_err(|e| format!("查询通道布局失败: {e}"))?;
    for entry in rows {
        let raw = entry.map_err(|e| format!("读取布局记录失败: {e}"))?;
        let parsed = serde_json::from_str::<Vec<String>>(&raw)
            .map_err(|e| format!("解析通道布局失败: {e}"))?;
        for key in parsed {
            if !names.contains(&key) {
                names.push(key);
            }
        }
    }
    if names.is_empty() {
        return Err("该录波没有已落盘的采样通道".to_owned());
    }
    Ok(names)
}

#[allow(clippy::type_complexity)]
fn load_blocks_range(
    db: &Connection,
    session_id: i64,
    all_channels: &[String],
    first_row: i64,
    end_row: i64,
    total_rows: usize,
) -> Result<
    (
        Vec<f64>,
        Option<rt_shared::sample_pyramid::PyramidRing>,
        usize,
        usize,
        f64,
    ),
    String,
> {
    let stride = total_rows.div_ceil(MAX_HISTORY_ROWS).max(1);
    let width = all_channels.len() + 1;
    let est_rows = total_rows.div_ceil(stride).saturating_add(2);
    let stream_to_ring = est_rows > STREAM_RING_THRESHOLD_ROWS;
    let mut flat = if stream_to_ring {
        Vec::with_capacity(BLOCK_MAX_ROWS.saturating_mul(width))
    } else {
        Vec::with_capacity(est_rows.saturating_mul(width))
    };
    let cols_1based: Vec<usize> = (1..=all_channels.len()).collect();
    let mut stream_ring = stream_to_ring.then(|| {
        let mut r = rt_shared::sample_pyramid::PyramidRing::new(est_rows.max(1), false);
        let mask: Vec<bool> = all_channels
            .iter()
            .map(|id| PositionView::axis(id).is_some())
            .collect();
        if !all_channels.is_empty() {
            r.configure_channels(all_channels.len(), &mask);
        }
        r
    });

    let mut stmt = db
        .prepare(
            "SELECT b.first_row, b.nrows, l.channels_json, b.codec, b.payload, b.layout_id \
             FROM blocks b JOIN layouts l ON b.layout_id = l.id \
             WHERE b.session_id = ?1 AND b.first_row >= ?2 AND b.first_row < ?3 \
             ORDER BY b.first_row",
        )
        .map_err(|e| format!("查询采样块失败: {e}"))?;
    let mut query_rows = stmt
        .query(params![
            session_id,
            first_row.saturating_sub(BLOCK_MAX_ROWS as i64),
            end_row
        ])
        .map_err(|e| format!("读取采样块失败: {e}"))?;

    let mut cached_layout_id = None::<i64>;
    let mut cached_block_width = 0usize;
    let mut col_map: Vec<Option<usize>> = Vec::new();
    let mut seen = 0usize;
    let mut loaded = 0usize;
    let mut origin = None::<f64>;
    let mut last_t = 0.0_f64;

    while let Some(row) = query_rows
        .next()
        .map_err(|e| format!("迭代采样块失败: {e}"))?
    {
        let offset: i64 = row.get(0).map_err(|e| format!("读取块偏移失败: {e}"))?;
        let nrows: usize = row
            .get::<_, u32>(1)
            .map_err(|e| format!("读取块行数失败: {e}"))? as usize;
        let start = first_row.max(offset);
        let stop = end_row.min(offset.saturating_add(nrows as i64));
        if start >= stop {
            continue;
        }
        let layout_id: i64 = row.get(5).map_err(|e| format!("读取布局 ID 失败: {e}"))?;
        if cached_layout_id != Some(layout_id) {
            let raw_ch = row
                .get_ref(2)
                .map_err(|e| format!("读取布局文本失败: {e}"))?
                .as_str()
                .map_err(|e| format!("读取布局文本失败: {e}"))?;
            let block_channels: Vec<String> =
                serde_json::from_str(raw_ch).map_err(|e| format!("解析块通道失败: {e}"))?;
            col_map = all_channels
                .iter()
                .map(|target| block_channels.iter().position(|c| c == target))
                .collect();
            cached_block_width = block_channels.len() + 1;
            cached_layout_id = Some(layout_id);
        }
        let codec_name = row
            .get_ref(3)
            .map_err(|e| format!("读取编码格式失败: {e}"))?
            .as_str()
            .map_err(|e| format!("读取编码格式失败: {e}"))?;
        if codec_name != SCOPE_CODEC {
            return Err(format!("不支持的采样格式 {codec_name}"));
        }
        let payload = row
            .get_ref(4)
            .map_err(|e| format!("读取压缩块失败: {e}"))?
            .as_blob()
            .map_err(|e| format!("读取压缩块失败: {e}"))?;
        let values = decode_scope_block(payload, nrows, cached_block_width)?;
        let slice_start = (start - offset) as usize * cached_block_width;
        let slice_stop = (stop - offset) as usize * cached_block_width;
        for raw_row in values[slice_start..slice_stop].chunks_exact(cached_block_width) {
            let idx = seen;
            seen += 1;
            if stride > 1 && !idx.is_multiple_of(stride) && idx + 1 != total_rows {
                continue;
            }
            let t = raw_row[0];
            if !t.is_finite() {
                continue;
            }
            let base = *origin.get_or_insert(t);
            let elapsed = (t - base).max(0.0);
            last_t = last_t.max(elapsed);
            flat.push(elapsed);
            for slot in &col_map {
                flat.push(slot.map_or(f64::NAN, |src| raw_row[1 + src]));
            }
            loaded += 1;
        }
        if let Some(ref mut r) = stream_ring
            && !flat.is_empty()
        {
            r.push_flat_mapped(&flat, width, all_channels.len(), &cols_1based, true);
            flat.clear();
        }
    }

    if loaded < 2 {
        return Err("有效采样点不足 (少于 2 点)".to_owned());
    }
    Ok((flat, stream_ring, loaded, stride, last_t))
}

pub(crate) fn load_session_history_scope(
    db_path: &Path,
    sn: &str,
    session_id: i64,
) -> Result<DecodedHistoryScope, String> {
    let db = open_ro(db_path)?;
    let all_channels = collect_session_channels(&db, session_id)?;
    let (total_rows, min_row, max_end): (i64, Option<i64>, Option<i64>) = db
        .query_row(
            "SELECT COALESCE(SUM(nrows), 0), MIN(first_row), MAX(first_row + nrows) \
             FROM blocks WHERE session_id = ?",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|e| format!("统计采样块失败: {e}"))?;
    let (Some(first_row), Some(end_row)) = (min_row, max_end) else {
        return Err("该录波没有采样块".to_owned());
    };
    if total_rows < 2 {
        return Err("该录波采样点不足 (少于 2 点)".to_owned());
    }
    let (flat_rows, ring, loaded, stride, duration_s) = load_blocks_range(
        &db,
        session_id,
        &all_channels,
        first_row,
        end_row,
        total_rows as usize,
    )?;

    let (started, model) = session_meta(&db, session_id);
    let mut channel_labels = BTreeMap::new();
    apply_legacy_external_channel_labels(&model, &all_channels, &mut channel_labels);
    let sn_label = format_sn_label(sn);
    let title = match format_time_hms(&started) {
        Some(hms) => format!("历史 · {sn_label} · {hms}"),
        None => format!("历史 · {sn_label} · #{session_id}"),
    };
    let ts_part = if started.is_empty() {
        format!("会话 {session_id}")
    } else {
        format_timestamp_short(&started)
    };
    let sample_part = if stride > 1 {
        format!(
            "已载入 {} / {} 点 (1:{stride})",
            format_count(loaded),
            format_count(total_rows as usize)
        )
    } else {
        format!("{} 点", format_count(loaded))
    };
    let subtitle = format!(
        "{sn_label} · {ts_part} · {sample_part} · {duration_s:.2} s · {} 通道",
        all_channels.len()
    );

    Ok(DecodedHistoryScope {
        title,
        subtitle,
        channels: all_channels,
        channel_labels,
        preferred_channels: Vec::new(),
        flat_rows,
        ring,
        records_db: Some(db_path.to_path_buf()),
        session_id: Some(session_id),
        calibration_id: None,
    })
}

pub(crate) fn load_calibration_history_scope(
    db_path: &Path,
    sn: &str,
    calibration_id: i64,
) -> Result<DecodedHistoryScope, String> {
    let db = open_ro(db_path)?;
    let (session_id, recorded_at, workflow, first_row, end_row, curve_raw): (
        i64,
        String,
        String,
        i64,
        i64,
        Option<String>,
    ) = db
        .query_row(
            "SELECT session_id, recorded_at, workflow, first_row, end_row, curve_json \
             FROM runs WHERE id = ?",
            [calibration_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .map_err(|e| format!("找不到校准记录 #{calibration_id}: {e}"))?;
    if first_row < 0 || end_row <= first_row {
        return Err("该校准记录缺少有效采样区间".to_owned());
    }

    let all_channels = collect_session_channels(&db, session_id)?;
    let total_rows = (end_row - first_row) as usize;
    let (flat_rows, ring, loaded, stride, duration_s) = load_blocks_range(
        &db,
        session_id,
        &all_channels,
        first_row,
        end_row,
        total_rows,
    )?;

    let curve_doc = curve_raw
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok());
    let cal_title = curve_doc
        .as_ref()
        .and_then(|d| d["title"].as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(workflow.as_str())
        .to_owned();

    let mut preferred_channels = Vec::new();
    let mut channel_labels = BTreeMap::new();
    if let Some(cols) = curve_doc.as_ref().and_then(|d| d["columns"].as_array()) {
        for col in cols {
            let Some(id) = col["id"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            if all_channels.iter().any(|n| n == id) {
                if !preferred_channels.iter().any(|s| s == id) {
                    preferred_channels.push(id.to_owned());
                }
                if let Some(lbl) = col["label"].as_str().filter(|s| !s.is_empty()) {
                    channel_labels.insert(id.to_owned(), lbl.to_owned());
                }
            }
        }
    }
    let (_, model) = session_meta(&db, session_id);
    apply_legacy_external_channel_labels(&model, &all_channels, &mut channel_labels);
    if preferred_channels.is_empty() {
        for key in [
            "electrical_angle_rad",
            "motor_position_rad",
            "output_position_rad",
            "output_velocity_rad_s",
            "phase_current_rms_a",
            "iq_a",
            "load_torque_nm",
        ] {
            if all_channels.iter().any(|n| n == key) && !preferred_channels.iter().any(|s| s == key)
            {
                preferred_channels.push(key.to_owned());
                if preferred_channels.len() == 4 {
                    break;
                }
            }
        }
    }

    let sn_label = format_sn_label(sn);
    let title = format!("校准 · {cal_title}");
    let sample_part = if stride > 1 {
        format!(
            "已载入 {} / {} 点 (1:{stride})",
            format_count(loaded),
            format_count(total_rows)
        )
    } else {
        format!("{} 点", format_count(loaded))
    };
    let subtitle = format!(
        "{sn_label} · {cal_title} · {} · {sample_part} · {duration_s:.2} s · {} 通道",
        format_timestamp_short(&recorded_at),
        all_channels.len()
    );

    Ok(DecodedHistoryScope {
        title,
        subtitle,
        channels: all_channels,
        channel_labels,
        preferred_channels,
        flat_rows,
        ring,
        records_db: Some(db_path.to_path_buf()),
        session_id: None,
        calibration_id: Some(calibration_id),
    })
}

fn builtin_channel_meta(
    id: &str,
) -> Option<(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    bool,
)> {
    Some(match id {
        "output_position_rad" => (
            "Tx 输出轴位置",
            "TxPDO · 输出轴",
            "rad",
            "angle",
            "#8B5CF6",
            false,
        ),
        "output_velocity_rad_s" => (
            "Tx 输出轴速度",
            "TxPDO · 输出轴",
            "rad/s",
            "velocity",
            "#10B981",
            false,
        ),
        "load_torque_nm" => (
            "Tx 负载力矩",
            "TxPDO · 输出轴",
            "N·m",
            "torque",
            "#EF4444",
            false,
        ),
        "em_torque_nm" => (
            "Tx 电磁力矩",
            "TxPDO · 输出轴",
            "N·m",
            "torque",
            "#D946EF",
            false,
        ),
        "motor_position_rad" => (
            "Tx 电机轴位置",
            "TxPDO · 电机轴",
            "rad",
            "angle",
            "#EC4899",
            false,
        ),
        "motor_velocity_rpm" => (
            "Tx 电机轴速度",
            "TxPDO · 电机轴",
            "rpm",
            "rpm",
            "#14B8A6",
            false,
        ),
        "motor_velocity_rad_s" => (
            "Tx 电机轴速度",
            "TxPDO · 电机轴",
            "rad/s",
            "velocity",
            "#14B8A6",
            false,
        ),
        "electrical_angle_rad" => (
            "Tx 电角度",
            "TxPDO · 电机轴",
            "rad",
            "angle",
            "#F97316",
            false,
        ),
        "id_a" => (
            "Tx d 轴电流",
            "TxPDO · 电流电压",
            "A",
            "current",
            "#6366F1",
            false,
        ),
        "iq_a" => (
            "Tx q 轴电流",
            "TxPDO · 电流电压",
            "A",
            "current",
            "#0EA5E9",
            false,
        ),
        "phase_current_rms_a" => (
            "Tx 相电流有效值",
            "TxPDO · 电流电压",
            "A",
            "current",
            "#0EA5E9",
            false,
        ),
        "id_ref_a" => (
            "Rx d 轴电流",
            "RxPDO · 实际接收",
            "A",
            "current",
            "#818CF8",
            true,
        ),
        "iq_ref_a" => (
            "Rx q 轴电流",
            "RxPDO · 实际接收",
            "A",
            "current",
            "#38BDF8",
            true,
        ),
        "bus_voltage_v" => (
            "Tx 母线电压",
            "TxPDO · 电流电压",
            "V",
            "voltage",
            "#EAB308",
            false,
        ),
        "input_power_w" => (
            "Tx 输入功率",
            "TxPDO · 功率",
            "W",
            "power",
            "#F59E0B",
            false,
        ),
        "output_power_w" => (
            "Tx 输出功率",
            "TxPDO · 功率",
            "W",
            "power",
            "#22C55E",
            false,
        ),
        "loss_power_w" => (
            "Tx 损耗功率",
            "TxPDO · 功率",
            "W",
            "power",
            "#EF4444",
            false,
        ),
        "inverter_temp_c" => (
            "Tx 驱动板温度",
            "TxPDO · 温度",
            "°C",
            "temp",
            "#94A3B8",
            false,
        ),
        "motor_temp_c" => (
            "Tx 电机温度",
            "TxPDO · 温度",
            "°C",
            "temp",
            "#FB7185",
            false,
        ),
        "rx_output_position_rad" => (
            "Rx 输出轴位置",
            "RxPDO · 实际接收",
            "rad",
            "angle",
            "#A78BFA",
            true,
        ),
        "rx_output_velocity_rad_s" => (
            "Rx 输出轴速度",
            "RxPDO · 实际接收",
            "rad/s",
            "velocity",
            "#34D399",
            true,
        ),
        "rx_motor_position_rad" => (
            "Rx 电机轴位置",
            "RxPDO · 实际接收",
            "rad",
            "angle",
            "#F472B6",
            true,
        ),
        "rx_motor_velocity_rpm" => (
            "Rx 电机轴速度",
            "RxPDO · 实际接收",
            "rpm",
            "rpm",
            "#2DD4BF",
            true,
        ),
        "rx_iq_a" => (
            "Rx q 轴电流",
            "RxPDO · 实际接收",
            "A",
            "current",
            "#F59E0B",
            true,
        ),
        "rx_id_a" => (
            "Rx d 轴电流",
            "RxPDO · 实际接收",
            "A",
            "current",
            "#818CF8",
            true,
        ),
        "rx_torque_nm" => (
            "Rx 输出轴力矩",
            "RxPDO · 实际接收",
            "N·m",
            "torque",
            "#F97316",
            true,
        ),
        "cmd_output_position_rad" => (
            "下发 输出轴位置",
            "工作台 · 下发指令",
            "rad",
            "angle",
            "#C084FC",
            true,
        ),
        "cmd_output_velocity_rad_s" => (
            "下发 输出轴速度",
            "工作台 · 下发指令",
            "rad/s",
            "velocity",
            "#6EE7B7",
            true,
        ),
        "cmd_motor_position_rad" => (
            "下发 电机轴位置",
            "工作台 · 下发指令",
            "rad",
            "angle",
            "#F9A8D4",
            true,
        ),
        "cmd_motor_velocity_rpm" => (
            "下发 电机轴速度",
            "工作台 · 下发指令",
            "rpm",
            "rpm",
            "#5EEAD4",
            true,
        ),
        "cmd_iq_a" => (
            "下发 q 轴电流",
            "工作台 · 下发指令",
            "A",
            "current",
            "#38BDF8",
            true,
        ),
        "cmd_id_a" => (
            "下发 d 轴电流",
            "工作台 · 下发指令",
            "A",
            "current",
            "#A5B4FC",
            true,
        ),
        "cmd_torque_nm" => (
            "下发 输出轴力矩",
            "工作台 · 下发指令",
            "N·m",
            "torque",
            "#FB923C",
            true,
        ),
        "statusword" => ("状态字", "状态与故障", "", "status", "#64748B", false),
        "error_code" => ("故障码", "状态与故障", "", "fault", "#EF4444", false),
        "warning_bits" => ("警告字", "状态与故障", "", "fault", "#F59E0B", false),
        "feedback_mode" => ("反馈控制模式", "状态与故障", "", "status", "#64748B", false),
        "valid_flags" => ("有效标志", "状态与故障", "", "status", "#64748B", false),
        "calibration_progress" => ("校准进度", "状态与故障", "%", "percent", "#22C55E", false),
        "pending_calibration_confirm" => (
            "待确认校准结果",
            "状态与故障",
            "",
            "status",
            "#64748B",
            false,
        ),
        "completed_calibrations" => ("已校准掩码", "状态与故障", "", "status", "#64748B", false),
        "controlword" => ("控制字", "控制与参数", "", "control", "#64748B", true),
        "mode" => ("控制模式", "控制与参数", "", "control", "#64748B", true),
        "target" => ("目标给定", "控制与参数", "", "control", "#3B82F6", true),
        "velocity_ff" => (
            "前馈速度",
            "控制与参数",
            "rad/s",
            "velocity",
            "#10B981",
            true,
        ),
        "torque_ff" => ("前馈电流", "控制与参数", "A", "current", "#F59E0B", true),
        "torque_limit" => ("力矩限幅", "控制与参数", "N·m", "torque", "#F97316", true),
        "cal_command" => ("校准指令", "控制与参数", "", "control", "#64748B", true),
        "cal_confirm" => ("校准确认字", "控制与参数", "", "control", "#64748B", true),
        "rx_mode" => (
            "Rx 控制模式",
            "RxPDO · 实际接收",
            "",
            "control",
            "#64748B",
            true,
        ),
        "rx_controlword" => (
            "Rx 控制字",
            "RxPDO · 实际接收",
            "",
            "control",
            "#64748B",
            true,
        ),
        "cmd_mode" => (
            "下发控制模式",
            "工作台 · 下发指令",
            "",
            "control",
            "#64748B",
            true,
        ),
        "cmd_controlword" => (
            "下发控制字",
            "工作台 · 下发指令",
            "",
            "control",
            "#64748B",
            true,
        ),
        _ => return None,
    })
}

fn infer_group_for_unknown(id: &str) -> &'static str {
    if id.starts_with("fault_") || id.contains("error") || id.contains("warn") {
        "状态与故障"
    } else if id.starts_with("rx_") {
        "RxPDO · 实际接收"
    } else if id.starts_with("cmd_") {
        "工作台 · 下发指令"
    } else if id.contains("kp")
        || id.contains("ki")
        || id.contains("kd")
        || id.contains("torque_k")
        || id.contains("limit")
    {
        "控制与参数"
    } else {
        "其他通道"
    }
}

pub(crate) fn build_history_channel_defs(
    channels: &[String],
    live_buf: &ScopeSampleBuffer,
    scope_frame: &Value,
    custom_labels: &BTreeMap<String, String>,
) -> Vec<Value> {
    let fallback_chips = scope_frame["channelChips"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    channels
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let mut def = if let Some(existing) = live_buf
                .channels
                .iter()
                .position(|name| name == id)
                .and_then(|i| live_buf.channel_defs.get(i))
                .filter(|d| d.is_object())
            {
                existing.clone()
            } else if let Some(chip) = fallback_chips
                .iter()
                .find(|d| d["id"].as_str() == Some(id.as_str()))
            {
                chip.clone()
            } else if let Some(word) = rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS
                .iter()
                .position(|&s| s == id)
            {
                let title = rt_shared::drive_error::FAULT_WORD_TITLES[word];
                json!({
                    "id": id,
                    "label": format!("故障字 · {title}"),
                    "group": "状态与故障",
                    "unit": "",
                    "axisGroup": "fault",
                    "color": "#ED4040"
                })
            } else if let Some((label, group, unit, axis_group, color, dashed)) =
                builtin_channel_meta(id)
            {
                json!({
                    "id": id,
                    "label": label,
                    "group": group,
                    "unit": unit,
                    "axisGroup": axis_group,
                    "color": color,
                    "dashed": dashed
                })
            } else {
                let group = infer_group_for_unknown(id);
                json!({
                    "id": id,
                    "label": id,
                    "group": group,
                    "unit": "",
                    "dashed": rt_shared::contracts::is_default_dashed_channel(id, Some(group), None)
                })
            };

            if let Some(obj) = def.as_object_mut() {
                obj.insert("id".into(), json!(id));
                obj.remove("hidden");
                if !obj
                    .get("group")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty())
                {
                    let grp = builtin_channel_meta(id)
                        .map(|(_, g, _, _, _, _)| g)
                        .unwrap_or_else(|| infer_group_for_unknown(id));
                    obj.insert("group".into(), json!(grp));
                }
                if obj.get("dashed").is_none() {
                    let dashed = builtin_channel_meta(id)
                        .map(|(_, _, _, _, _, d)| d)
                        .unwrap_or_else(|| {
                            rt_shared::contracts::is_default_dashed_channel(
                                id,
                                obj.get("group").and_then(Value::as_str),
                                obj.get("label").and_then(Value::as_str),
                            )
                        });
                    obj.insert("dashed".into(), json!(dashed));
                }
                if obj.get("colorIndex").is_none() {
                    obj.insert("colorIndex".into(), json!(index));
                }
                if let Some(raw) = custom_labels
                    .get(id)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                {
                    if let Some(pos) = raw.rfind('(')
                        && raw.ends_with(')')
                    {
                        let lbl = raw[..pos].trim();
                        let unit = raw[pos + 1..raw.len() - 1].trim();
                        if !lbl.is_empty() {
                            obj.insert("label".into(), json!(lbl));
                            obj.insert("unit".into(), json!(unit));
                        }
                    } else {
                        obj.insert("label".into(), json!(raw));
                    }
                }
            }
            def
        })
        .collect()
}

pub(crate) fn default_history_axis_groups(live_buf: &ScopeSampleBuffer) -> Value {
    if live_buf.axis_groups.is_object()
        && live_buf
            .axis_groups
            .as_object()
            .is_some_and(|m| !m.is_empty())
    {
        return live_buf.axis_groups.clone();
    }
    json!({
        "current": { "title": "电流 (A)" },
        "velocity": { "title": "速度 (rad/s)" },
        "rpm": { "title": "速度 (rpm)" },
        "angle": { "title": "角度 (rad)" },
        "torque": { "title": "力矩 (N·m)" },
        "voltage": { "title": "母线电压 (V)" },
        "temp": { "title": "温度 (°C)" },
        "percent": { "title": "进度 (%)" }
    })
}

pub(crate) fn pick_initial_channels(
    available: &[String],
    preferred: &[String],
    live_selected: &[String],
) -> Vec<String> {
    let mut picked = Vec::new();
    for ch in preferred {
        if available.iter().any(|a| a == ch) && !picked.contains(ch) {
            picked.push(ch.clone());
        }
    }
    if !picked.is_empty() {
        return picked;
    }
    for ch in live_selected {
        if available.iter().any(|a| a == ch) && !picked.contains(ch) {
            picked.push(ch.clone());
            if picked.len() >= 4 {
                break;
            }
        }
    }
    if !picked.is_empty() {
        return picked;
    }
    for candidate in [
        "phase_current_rms_a",
        "iq_a",
        "output_velocity_rad_s",
        "bus_voltage_v",
        "load_torque_nm",
        "motor_velocity_rpm",
        "output_position_rad",
        "motor_position_rad",
    ] {
        if available.iter().any(|a| a == candidate) {
            picked.push(candidate.to_owned());
            if picked.len() >= 2 {
                break;
            }
        }
    }
    if picked.is_empty() {
        picked.extend(available.iter().take(2).cloned());
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;

    fn encode_block(values: &[f64], width: usize) -> Vec<u8> {
        let rows = values.len() / width;
        let mut bytes = vec![0_u8; values.len() * 8];
        for col in 0..width {
            let mut prev = 0_u64;
            for row in 0..rows {
                let current = values[row * width + col].to_bits();
                for (i, byte) in (current ^ prev).to_le_bytes().into_iter().enumerate() {
                    bytes[(col * 8 + i) * rows + row] = byte;
                }
                prev = current;
            }
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&bytes).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn session_loader_merges_multiple_layouts_and_populates_full_buffer() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join(rt_shared::device_sn::DB_FILE);

        let db = Connection::open(&db_path).unwrap();
        db.execute_batch(
            "CREATE TABLE sessions (id INTEGER PRIMARY KEY, model TEXT, unit_sn TEXT, sn TEXT, project TEXT, transport TEXT, started_at TEXT);\
             INSERT INTO sessions VALUES (101, 'NEO', '2', '2', 'NEO', 'ethercat', '2026-12-20T20:16:24.500+08:00');\
             CREATE TABLE layouts (id INTEGER PRIMARY KEY, channels_json TEXT NOT NULL UNIQUE);\
             CREATE TABLE blocks (session_id INTEGER, first_row INTEGER, nrows INTEGER, start_s REAL, end_s REAL, layout_id INTEGER, codec TEXT, payload BLOB);\
             INSERT INTO layouts VALUES (1, '[\"bus_voltage_v\",\"iq_a\"]');\
             INSERT INTO layouts VALUES (2, '[\"bus_voltage_v\",\"iq_a\",\"fault_bits\",\"output_velocity_rad_s\"]');",
        )
        .unwrap();

        let b1_vals: Vec<f64> = (0..10)
            .flat_map(|i| [100.0 + i as f64 * 0.01, 48.0, i as f64 * 0.1])
            .collect();
        let b2_vals: Vec<f64> = (10..20)
            .flat_map(|i| [100.0 + i as f64 * 0.01, 47.5, i as f64 * 0.1, 2048.0, 3.5])
            .collect();
        db.execute(
            "INSERT INTO blocks VALUES (101, 0, 10, 100.0, 100.09, 1, ?1, ?2)",
            params![SCOPE_CODEC, encode_block(&b1_vals, 3)],
        )
        .unwrap();
        db.execute(
            "INSERT INTO blocks VALUES (101, 10, 10, 100.10, 100.19, 2, ?1, ?2)",
            params![SCOPE_CODEC, encode_block(&b2_vals, 5)],
        )
        .unwrap();

        let decoded = load_session_history_scope(&db_path, "2", 101).unwrap();
        assert_eq!(
            decoded.channels,
            vec![
                "bus_voltage_v",
                "iq_a",
                "fault_bits",
                "output_velocity_rad_s"
            ]
        );
        assert_eq!(decoded.title, "历史 · SN 2 · 20:16:24");
        assert!(decoded.subtitle.contains("4 通道"));

        let mut live_with_hidden = ScopeSampleBuffer::default();
        live_with_hidden.channels = vec!["fault_bits".into()];
        live_with_hidden.channel_defs =
            vec![json!({"id":"fault_bits","label":"故障字 · 执行器","hidden":true})];
        let defs = build_history_channel_defs(
            &decoded.channels,
            &live_with_hidden,
            &Value::Null,
            &decoded.channel_labels,
        );
        assert!(defs.iter().all(|d| d.get("hidden").is_none()));
        assert_eq!(defs[0]["label"], "Tx 母线电压");
        assert_eq!(defs[2]["label"], "故障字 · 执行器");
        assert_eq!(defs[2]["group"], "状态与故障");

        let buf = ScopeSampleBuffer::from_history_flat(
            decoded.channels.clone(),
            defs,
            default_history_axis_groups(&live_with_hidden),
            &decoded.flat_rows,
        );
        assert_eq!(buf.len(), 20);
        assert!((buf.time_at(0) - 0.0).abs() < 1e-9);
        assert!(buf.raw_value_at(0, 3).unwrap().is_nan());
        assert_eq!(buf.raw_value_at(10, 3), Some(2048.0));
        assert_eq!(buf.raw_value_at(10, 4), Some(3.5));
    }

    #[test]
    fn calibration_loader_slices_exact_row_range_and_preserves_all_channels() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join(rt_shared::device_sn::DB_FILE);

        let db = Connection::open(&db_path).unwrap();
        db.execute_batch(
            "CREATE TABLE runs (id INTEGER PRIMARY KEY, session_id INTEGER, recorded_at TEXT, workflow TEXT, variant TEXT, first_row INTEGER, end_row INTEGER, friction_json TEXT, curve_json TEXT);\
             INSERT INTO runs VALUES (7, 55, '2026-12-20T18:00:00+08:00', 'friction_id', NULL, 2, 7, NULL, '{\"title\":\"摩擦辨识\",\"columns\":[{\"id\":\"iq_a\",\"label\":\"实测电流 (A)\"}]}');\
             CREATE TABLE layouts (id INTEGER PRIMARY KEY, channels_json TEXT NOT NULL UNIQUE);\
             CREATE TABLE blocks (session_id INTEGER, first_row INTEGER, nrows INTEGER, start_s REAL, end_s REAL, layout_id INTEGER, codec TEXT, payload BLOB);\
             INSERT INTO layouts VALUES (1, '[\"bus_voltage_v\",\"iq_a\",\"output_velocity_rad_s\"]');",
        )
        .unwrap();
        let vals: Vec<f64> = (0..10)
            .flat_map(|i| [10.0 + i as f64 * 0.1, 48.0, i as f64, i as f64 * 2.0])
            .collect();
        db.execute(
            "INSERT INTO blocks VALUES (55, 0, 10, 10.0, 10.9, 1, ?1, ?2)",
            params![SCOPE_CODEC, encode_block(&vals, 4)],
        )
        .unwrap();

        let decoded = load_calibration_history_scope(&db_path, "2", 7).unwrap();
        assert_eq!(decoded.title, "校准 · 摩擦辨识");
        assert_eq!(
            decoded.channels,
            vec!["bus_voltage_v", "iq_a", "output_velocity_rad_s"]
        );
        assert_eq!(decoded.preferred_channels, vec!["iq_a"]);
        assert_eq!(decoded.flat_rows.len(), 5 * 4);
        assert!((decoded.flat_rows[0] - 0.0).abs() < 1e-9);
        assert_eq!(decoded.flat_rows[2], 2.0);
        assert_eq!(decoded.flat_rows[4 * 4 + 2], 6.0);
    }

    #[test]
    fn history_scope_ids_are_detected_correctly() {
        assert!(is_history_scope_id("op::scope:hist-s2-12345"));
        assert!(is_history_scope_id("op::scope:hist-s2-12345::sub1"));
        assert!(!is_history_scope_id("op::scope"));
        assert!(!is_history_scope_id("op::scope:2"));
        assert!(!is_history_scope_id("op::scope:electrical_zero"));
    }

    #[test]
    fn phase_current_rms_and_legacy_tchl_sessions_resolve_phase_rms_labels() {
        let mut live_foc = ScopeSampleBuffer::default();
        live_foc.channels = vec!["id_a".into(), "iq_a".into()];
        live_foc.channel_defs = vec![
            json!({"id":"id_a","label":"Tx d 轴电流","unit":"A"}),
            json!({"id":"iq_a","label":"Tx q 轴电流","unit":"A"}),
        ];

        let defs_new = build_history_channel_defs(
            &["phase_current_rms_a".to_owned()],
            &live_foc,
            &Value::Null,
            &BTreeMap::new(),
        );
        assert_eq!(defs_new[0]["label"], "Tx 相电流有效值");
        assert_eq!(defs_new[0]["unit"], "A");

        let mut legacy_labels = BTreeMap::new();
        apply_legacy_external_channel_labels("TCHL", &["iq_a".to_owned()], &mut legacy_labels);
        let defs_legacy = build_history_channel_defs(
            &["iq_a".to_owned()],
            &live_foc,
            &Value::Null,
            &legacy_labels,
        );
        assert_eq!(defs_legacy[0]["label"], "Tx 相电流有效值");
    }
}
