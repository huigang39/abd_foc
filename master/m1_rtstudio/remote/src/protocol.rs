use super::ticket::RemotePermission;
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use rt_shared::contracts::SampleChannelMeta;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::io::{Read, Write};

pub const COLLAB_ALPN: &[u8] = b"rtlink/collab/v1";

pub const BI_TAG_SESSION: u8 = 1;
pub const BI_TAG_ACTION: u8 = 2;
pub const UNI_TAG_TELEMETRY: u8 = 3;
pub const UNI_TAG_SAMPLES: u8 = 4;

const FRAME_FLAG_RAW: u8 = 0;
const FRAME_FLAG_DEFLATE: u8 = 1;
const MAX_WIRE_FRAME_BYTES: usize = 24 * 1024 * 1024;
const SAMPLE_WIRE_MAGIC: &[u8; 4] = b"RTSC";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientHello {
    pub version: u8,
    pub token: String,
    pub client_label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerWelcome {
    pub ok: bool,
    pub error: Option<String>,
    pub host_label: String,
    pub permission: RemotePermission,
    pub watchdog_enabled: bool,
    pub peer_count: usize,
    pub initial_full_state: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SessionClientMsg {
    Ping { client_mono_ms: u64 },
    ViewSync { view: Value },
    Bye,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SessionServerMsg {
    Pong {
        client_mono_ms: u64,
        permission: RemotePermission,
        watchdog_enabled: bool,
        peer_count: usize,
    },
    SessionUpdate {
        permission: RemotePermission,
        watchdog_enabled: bool,
        peer_count: usize,
    },
    Closing {
        reason: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionRequest {
    pub action: String,
    pub params: Value,
    pub client_label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResponse {
    pub ok: bool,
    pub payload: Option<Value>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum TelemetryPush {
    Fast { state: Value },
    Full { state: Value },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SampleControlMsg {
    Action { action: String, params: Value },
}

pub struct DecodedSampleBatch {
    pub channel_version: u64,
    pub seq: u64,
    pub channels: Option<Vec<SampleChannelMeta>>,
    pub stride: usize,
    pub flat_rows: Vec<f64>,
}

pub enum DecodedSamplePacket {
    Batch(DecodedSampleBatch),
    Control(SampleControlMsg),
}

pub fn inspect_connection_path(conn: &Connection) -> (&'static str, Option<f64>) {
    let paths = conn.paths();
    let active = paths
        .iter()
        .find(|p| p.is_selected())
        .or_else(|| paths.iter().find(|p| p.is_ip()))
        .or_else(|| paths.iter().next());
    match active {
        Some(path) => {
            let kind = if path.is_ip() {
                "direct"
            } else if path.is_relay() {
                "relay"
            } else {
                "probing"
            };
            let rtt_ms = path.rtt().as_secs_f64() * 1000.0;
            let valid_rtt = (rtt_ms.is_finite() && rtt_ms > 0.0 && rtt_ms < 60_000.0)
                .then_some((rtt_ms * 10.0).round() / 10.0);
            (kind, valid_rtt)
        }
        None => ("probing", None),
    }
}

pub async fn write_tag(send: &mut SendStream, tag: u8) -> Result<(), String> {
    send.write_all(&[tag])
        .await
        .map_err(|e| format!("写入流标识失败: {e}"))
}

pub async fn read_tag(recv: &mut RecvStream) -> Result<u8, String> {
    let mut b = [0u8; 1];
    recv.read_exact(&mut b)
        .await
        .map_err(|e| format!("读取流标识失败: {e}"))?;
    Ok(b[0])
}

pub async fn write_raw_frame(
    send: &mut SendStream,
    raw: &[u8],
    compress: bool,
) -> Result<(), String> {
    let (flag, body) = if compress && raw.len() > 256 {
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(raw)
            .map_err(|e| format!("压缩网络帧失败: {e}"))?;
        let out = enc
            .finish()
            .map_err(|e| format!("完成压缩网络帧失败: {e}"))?;
        if out.len() < raw.len() {
            (FRAME_FLAG_DEFLATE, out)
        } else {
            (FRAME_FLAG_RAW, raw.to_vec())
        }
    } else {
        (FRAME_FLAG_RAW, raw.to_vec())
    };
    if body.len() > MAX_WIRE_FRAME_BYTES {
        return Err("单帧负载超出传输上限".into());
    }
    let mut header = [0u8; 5];
    header[0] = flag;
    header[1..5].copy_from_slice(&(body.len() as u32).to_le_bytes());
    send.write_all(&header)
        .await
        .map_err(|e| format!("发送网络帧头失败: {e}"))?;
    send.write_all(&body)
        .await
        .map_err(|e| format!("发送网络帧体失败: {e}"))?;
    Ok(())
}

pub async fn read_raw_frame(recv: &mut RecvStream) -> Result<Vec<u8>, String> {
    let mut header = [0u8; 5];
    recv.read_exact(&mut header)
        .await
        .map_err(|e| format!("接收网络帧头失败: {e}"))?;
    let flag = header[0];
    let len = u32::from_le_bytes([header[1], header[2], header[3], header[4]]) as usize;
    if len > MAX_WIRE_FRAME_BYTES {
        return Err("对端发送了超出上限的数据帧".into());
    }
    let mut body = vec![0u8; len];
    recv.read_exact(&mut body)
        .await
        .map_err(|e| format!("接收网络帧体失败: {e}"))?;
    match flag {
        FRAME_FLAG_RAW => Ok(body),
        FRAME_FLAG_DEFLATE => {
            let mut dec = DeflateDecoder::new(&body[..]).take((MAX_WIRE_FRAME_BYTES + 1) as u64);
            let mut out = Vec::new();
            dec.read_to_end(&mut out)
                .map_err(|e| format!("解压网络帧失败: {e}"))?;
            if out.len() > MAX_WIRE_FRAME_BYTES {
                return Err("解压后数据帧超出安全上限".into());
            }
            Ok(out)
        }
        _ => Err("收到未知的网络帧编码标记".into()),
    }
}

pub async fn write_json_frame<T: Serialize>(
    send: &mut SendStream,
    value: &T,
) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|e| format!("序列化消息失败: {e}"))?;
    write_raw_frame(send, &bytes, true).await
}

pub async fn read_json_frame<T: DeserializeOwned>(recv: &mut RecvStream) -> Result<T, String> {
    let bytes = read_raw_frame(recv).await?;
    serde_json::from_slice(&bytes).map_err(|e| format!("解析对端消息失败: {e}"))
}

pub fn encode_sample_batch_packet(
    channel_version: u64,
    seq: u64,
    channels: Option<&[SampleChannelMeta]>,
    stride: usize,
    flat_rows: &[f64],
) -> Result<Vec<u8>, String> {
    if stride < 2 || flat_rows.is_empty() || !flat_rows.len().is_multiple_of(stride) {
        return Err("无效的采样帧批次".into());
    }
    let row_count = flat_rows.len() / stride;
    let meta_bytes = match channels {
        Some(ch) => serde_json::to_vec(ch).map_err(|e| format!("序列化通道定义失败: {e}"))?,
        None => Vec::new(),
    };
    let payload_bytes =
        4 + 1 + 8 + 8 + 4 + 4 + 4 + meta_bytes.len() + row_count * (8 + (stride - 1) * 4);
    let mut buf = Vec::with_capacity(payload_bytes);
    buf.extend_from_slice(SAMPLE_WIRE_MAGIC);
    buf.push(1u8);
    buf.extend_from_slice(&channel_version.to_le_bytes());
    buf.extend_from_slice(&seq.to_le_bytes());
    buf.extend_from_slice(&(stride as u32).to_le_bytes());
    buf.extend_from_slice(&(row_count as u32).to_le_bytes());
    buf.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
    buf.extend_from_slice(&meta_bytes);
    for row in flat_rows.chunks_exact(stride) {
        buf.extend_from_slice(&row[0].to_le_bytes());
        for &val in &row[1..] {
            buf.extend_from_slice(&(val as f32).to_le_bytes());
        }
    }
    Ok(buf)
}

pub fn encode_sample_control_packet(msg: &SampleControlMsg) -> Result<Vec<u8>, String> {
    let json_bytes = serde_json::to_vec(msg).map_err(|e| format!("序列化波形控制失败: {e}"))?;
    let mut buf = Vec::with_capacity(5 + json_bytes.len());
    buf.extend_from_slice(SAMPLE_WIRE_MAGIC);
    buf.push(2u8);
    buf.extend_from_slice(&json_bytes);
    Ok(buf)
}

pub fn decode_sample_packet(buf: &[u8]) -> Result<DecodedSamplePacket, String> {
    if buf.len() < 5 || &buf[0..4] != SAMPLE_WIRE_MAGIC {
        return Err("波形数据包魔数无效".into());
    }
    match buf[4] {
        1 => {
            if buf.len() < 33 {
                return Err("波形数据包头部过短".into());
            }
            let channel_version = u64::from_le_bytes(buf[5..13].try_into().unwrap());
            let seq = u64::from_le_bytes(buf[13..21].try_into().unwrap());
            let stride = u32::from_le_bytes(buf[21..25].try_into().unwrap()) as usize;
            let row_count = u32::from_le_bytes(buf[25..29].try_into().unwrap()) as usize;
            let meta_len = u32::from_le_bytes(buf[29..33].try_into().unwrap()) as usize;
            if !(2..=512).contains(&stride) {
                return Err("波形数据包通道跨度无效".into());
            }
            let meta_end = 33usize
                .checked_add(meta_len)
                .ok_or_else(|| "波形元数据长度溢出".to_owned())?;
            let row_wire_bytes = 8usize + (stride - 1) * 4;
            let expected_len = row_count
                .checked_mul(row_wire_bytes)
                .and_then(|n| meta_end.checked_add(n))
                .ok_or_else(|| "波形行数长度溢出".to_owned())?;
            if buf.len() != expected_len {
                return Err("波形数据包字节长度不匹配".into());
            }
            let channels = if meta_len > 0 {
                Some(
                    serde_json::from_slice::<Vec<SampleChannelMeta>>(&buf[33..meta_end])
                        .map_err(|e| format!("解析通道元数据失败: {e}"))?,
                )
            } else {
                None
            };
            let total_f64 = row_count
                .checked_mul(stride)
                .ok_or_else(|| "采样容量溢出".to_owned())?;
            let mut flat_rows = Vec::with_capacity(total_f64);
            let mut cursor = meta_end;
            for _ in 0..row_count {
                let t = f64::from_le_bytes(buf[cursor..cursor + 8].try_into().unwrap());
                cursor += 8;
                flat_rows.push(t);
                for _ in 1..stride {
                    let v = f32::from_le_bytes(buf[cursor..cursor + 4].try_into().unwrap());
                    cursor += 4;
                    flat_rows.push(f64::from(v));
                }
            }
            Ok(DecodedSamplePacket::Batch(DecodedSampleBatch {
                channel_version,
                seq,
                channels,
                stride,
                flat_rows,
            }))
        }
        2 => {
            let msg: SampleControlMsg = serde_json::from_slice(&buf[5..])
                .map_err(|e| format!("解析波形动作消息失败: {e}"))?;
            Ok(DecodedSamplePacket::Control(msg))
        }
        _ => Err("未知的波形数据包类型".into()),
    }
}
