use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

pub const MAGIC: &[u8; 8] = b"RTBLK01\0";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlockBundleEntry {
    pub first_row: i64,
    pub nrows: i64,
    pub start_s: Option<f64>,
    pub end_s: Option<f64>,
    pub layout_idx: usize,
    pub codec: String,
    pub payload_bytes: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlockBundleHeader {
    pub session_uuid: String,
    pub layouts: Vec<String>,
    pub blocks: Vec<BlockBundleEntry>,
}

pub fn write_bundle<W: Write>(
    writer: &mut W,
    header: &BlockBundleHeader,
    payloads: &[Vec<u8>],
) -> Result<usize, String> {
    if header.blocks.len() != payloads.len() {
        return Err("波形块头与负载数量不一致".into());
    }
    let header_bytes =
        serde_json::to_vec(header).map_err(|e| format!("序列化波形包头失败: {e}"))?;
    let header_len =
        u32::try_from(header_bytes.len()).map_err(|_| "波形包头超过最大长度".to_owned())?;
    writer
        .write_all(MAGIC)
        .map_err(|e| format!("写入波形包魔数失败: {e}"))?;
    writer
        .write_all(&header_len.to_le_bytes())
        .map_err(|e| format!("写入波形包头长度失败: {e}"))?;
    writer
        .write_all(&header_bytes)
        .map_err(|e| format!("写入波形包头失败: {e}"))?;
    let mut total = MAGIC.len() + 4 + header_bytes.len();
    for (entry, payload) in header.blocks.iter().zip(payloads.iter()) {
        if entry.payload_bytes != payload.len() {
            return Err("波形块字节长度与包头声明不一致".into());
        }
        writer
            .write_all(payload)
            .map_err(|e| format!("写入波形块负载失败: {e}"))?;
        total += payload.len();
    }
    Ok(total)
}

pub fn encode_bundle(header: &BlockBundleHeader, payloads: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    let payload_total: usize = payloads.iter().map(Vec::len).sum();
    let mut buf = Vec::with_capacity(payload_total + 4096);
    write_bundle(&mut buf, header, payloads)?;
    Ok(buf)
}

pub fn read_bundle_header<R: Read>(reader: &mut R) -> Result<BlockBundleHeader, String> {
    let mut magic = [0u8; 8];
    reader
        .read_exact(&mut magic)
        .map_err(|e| format!("读取波形包魔数失败: {e}"))?;
    if &magic != MAGIC {
        return Err("无效的波形包格式".into());
    }
    let mut len_buf = [0u8; 4];
    reader
        .read_exact(&mut len_buf)
        .map_err(|e| format!("读取波形包头长度失败: {e}"))?;
    let header_len = u32::from_le_bytes(len_buf) as usize;
    if header_len == 0 || header_len > 64 * 1024 * 1024 {
        return Err("波形包头长度非法".into());
    }
    let mut header_bytes = vec![0u8; header_len];
    reader
        .read_exact(&mut header_bytes)
        .map_err(|e| format!("读取波形包头失败: {e}"))?;
    let header: BlockBundleHeader =
        serde_json::from_slice(&header_bytes).map_err(|e| format!("解析波形包头失败: {e}"))?;
    for entry in &header.blocks {
        if entry.layout_idx >= header.layouts.len() {
            return Err("波形块引用了越界的通道布局索引".into());
        }
    }
    Ok(header)
}

pub fn decode_bundle(bytes: &[u8]) -> Result<(BlockBundleHeader, Vec<&[u8]>), String> {
    if bytes.len() < 12 {
        return Err("波形包过短".into());
    }
    if &bytes[..8] != MAGIC {
        return Err("无效的波形包格式".into());
    }
    let header_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let header_end = 12usize
        .checked_add(header_len)
        .ok_or_else(|| "波形包头长度溢出".to_owned())?;
    if header_end > bytes.len() {
        return Err("波形包头不完整".into());
    }
    let header: BlockBundleHeader = serde_json::from_slice(&bytes[12..header_end])
        .map_err(|e| format!("解析波形包头失败: {e}"))?;
    let mut cursor = header_end;
    let mut payloads = Vec::with_capacity(header.blocks.len());
    for entry in &header.blocks {
        if entry.layout_idx >= header.layouts.len() {
            return Err("波形块引用了越界的通道布局索引".into());
        }
        let next = cursor
            .checked_add(entry.payload_bytes)
            .ok_or_else(|| "波形块偏移溢出".to_owned())?;
        if next > bytes.len() {
            return Err("波形包负载数据被截断".into());
        }
        payloads.push(&bytes[cursor..next]);
        cursor = next;
    }
    if cursor != bytes.len() {
        return Err("波形包末尾存在多余字节".into());
    }
    Ok((header, payloads))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_block_bundle() {
        let header = BlockBundleHeader {
            session_uuid: "01950000-0000-7000-8000-000000000001".into(),
            layouts: vec![r#"["iq","id"]"#.into()],
            blocks: vec![
                BlockBundleEntry {
                    first_row: 0,
                    nrows: 100,
                    start_s: Some(0.0),
                    end_s: Some(0.1),
                    layout_idx: 0,
                    codec: "delta-f32-zlib-v1".into(),
                    payload_bytes: 4,
                },
                BlockBundleEntry {
                    first_row: 100,
                    nrows: 100,
                    start_s: Some(0.1),
                    end_s: Some(0.2),
                    layout_idx: 0,
                    codec: "delta-f32-zlib-v1".into(),
                    payload_bytes: 3,
                },
            ],
        };
        let payloads = vec![vec![1, 2, 3, 4], vec![9, 8, 7]];
        let encoded = encode_bundle(&header, &payloads).unwrap();
        let (decoded_hdr, decoded_payloads) = decode_bundle(&encoded).unwrap();
        assert_eq!(decoded_hdr, header);
        assert_eq!(
            decoded_payloads,
            vec![&[1u8, 2, 3, 4][..], &[9u8, 8, 7][..]]
        );
    }
}
