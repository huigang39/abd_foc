use super::{CanBusIo, CanFdFrame};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

pub const NMT_CMD_START: u8 = 0x01;
pub const NMT_CMD_STOP: u8 = 0x02;
pub const NMT_CMD_PRE_OP: u8 = 0x80;
pub const NMT_CMD_RESET_NODE: u8 = 0x81;
pub const NMT_CMD_RESET_COMM: u8 = 0x82;

pub const CANOPEN_SAVE_SIGNATURE: u32 = 0x6576_6173;
pub const CANOPEN_LOAD_SIGNATURE: u32 = 0x6461_6F6C;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanopenScannedNode {
    pub node_id: u8,
    pub device_type: u32,
    pub device_name: String,
    pub vendor_id: u32,
    pub product_code: u32,
    pub revision: u32,
    pub serial_number: u32,
    pub statusword: u16,
    pub nmt_state: u8,
}

impl CanopenScannedNode {
    pub fn is_cia402(&self) -> bool {
        (self.device_type & 0xFFFF) == 402
    }

    pub fn to_option_json(&self) -> Value {
        let title = if !self.device_name.is_empty() {
            self.device_name.clone()
        } else if self.is_cia402() {
            "CiA 402 伺服从站".into()
        } else {
            "CANopen 从站".into()
        };
        let state_note = if (self.statusword & 0x0008) != 0 {
            "故障".to_owned()
        } else if (self.statusword & 0x0004) != 0 {
            "使能".to_owned()
        } else {
            match self.nmt_state {
                0x05 => "Operational".to_owned(),
                0x7F => "Pre-Op".to_owned(),
                0x04 => "Stopped".to_owned(),
                _ => "在线".to_owned(),
            }
        };
        json!({
            "value": self.node_id,
            "label": format!("节点 #{} · {title}", self.node_id),
            "note": state_note
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdoFieldMap {
    pub index: u16,
    pub subindex: u8,
    pub bit_len: u8,
}

#[derive(Clone, Debug)]
pub struct PdoChannelMap {
    pub cob_id: u16,
    pub enabled: bool,
    pub fields: Vec<PdoFieldMap>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanopenEmcy {
    pub error_code: u16,
    pub error_register: u8,
    pub manufacturer: [u8; 5],
}

pub fn format_sdo_abort_code(code: u32) -> String {
    let desc = match code {
        0x0503_0000 => "Toggle 位未交替翻转",
        0x0504_0000 => "SDO 协议超时",
        0x0504_0001 => "客户端/服务端命令字未知",
        0x0601_0000 => "对象不支持访问",
        0x0601_0001 => "尝试读取只写对象",
        0x0601_0002 => "尝试写入只读对象",
        0x0602_0000 => "对象字典中不存在该索引",
        0x0604_0041 => "该对象不可映射至 PDO",
        0x0604_0042 => "映射对象总长度超出 PDO 容量",
        0x0606_0000 => "硬件错误导致访问失败",
        0x0607_0010 => "数据类型或长度不匹配",
        0x0609_0011 => "子索引不存在",
        0x0609_0030 => "写入参数超出允许范围",
        0x0609_0031 => "写入参数值过大",
        0x0609_0032 => "写入参数值过小",
        0x0800_0000 => "通用 SDO 传输错误",
        0x0800_0020 => "数据无法传输或保存至应用",
        0x0800_0021 => "本地控制状态下禁止传输或保存",
        0x0800_0022 => "当前设备运行状态下禁止写入该对象",
        _ => "未知 CiA 301 SDO 中止码",
    };
    format!("0x{code:08X} ({desc})")
}

pub struct CanopenMaster<B: CanBusIo> {
    pub bus: B,
    pub node_id: u8,
    pub tpdo_maps: [PdoChannelMap; 4],
    pub rpdo_maps: [PdoChannelMap; 4],
    pub last_nmt_state: u8,
    pub last_emcy: Option<CanopenEmcy>,
    pub rx_pdo_objects: BTreeMap<(u16, u8), Vec<u8>>,
    pub pdo_rx_seq: u64,
    pending_sdo_replies: VecDeque<[u8; 8]>,
}

impl<B: CanBusIo> CanopenMaster<B> {
    pub fn new(bus: B, node_id: u8) -> Self {
        let nid = u16::from(node_id.clamp(1, 127));
        Self {
            bus,
            node_id: node_id.clamp(1, 127),
            tpdo_maps: [
                PdoChannelMap {
                    cob_id: 0x180 + nid,
                    enabled: true,
                    fields: vec![
                        PdoFieldMap {
                            index: 0x6041,
                            subindex: 0,
                            bit_len: 16,
                        },
                        PdoFieldMap {
                            index: 0x6061,
                            subindex: 0,
                            bit_len: 8,
                        },
                    ],
                },
                PdoChannelMap {
                    cob_id: 0x280 + nid,
                    enabled: true,
                    fields: vec![
                        PdoFieldMap {
                            index: 0x6064,
                            subindex: 0,
                            bit_len: 32,
                        },
                        PdoFieldMap {
                            index: 0x606C,
                            subindex: 0,
                            bit_len: 32,
                        },
                    ],
                },
                PdoChannelMap {
                    cob_id: 0x380 + nid,
                    enabled: true,
                    fields: vec![PdoFieldMap {
                        index: 0x6077,
                        subindex: 0,
                        bit_len: 16,
                    }],
                },
                PdoChannelMap {
                    cob_id: 0x480 + nid,
                    enabled: false,
                    fields: Vec::new(),
                },
            ],
            rpdo_maps: [
                PdoChannelMap {
                    cob_id: 0x200 + nid,
                    enabled: true,
                    fields: vec![
                        PdoFieldMap {
                            index: 0x6040,
                            subindex: 0,
                            bit_len: 16,
                        },
                        PdoFieldMap {
                            index: 0x6060,
                            subindex: 0,
                            bit_len: 8,
                        },
                    ],
                },
                PdoChannelMap {
                    cob_id: 0x300 + nid,
                    enabled: true,
                    fields: vec![PdoFieldMap {
                        index: 0x607A,
                        subindex: 0,
                        bit_len: 32,
                    }],
                },
                PdoChannelMap {
                    cob_id: 0x400 + nid,
                    enabled: true,
                    fields: vec![PdoFieldMap {
                        index: 0x60FF,
                        subindex: 0,
                        bit_len: 32,
                    }],
                },
                PdoChannelMap {
                    cob_id: 0x500 + nid,
                    enabled: true,
                    fields: vec![PdoFieldMap {
                        index: 0x6071,
                        subindex: 0,
                        bit_len: 16,
                    }],
                },
            ],
            last_nmt_state: 0x7F,
            last_emcy: None,
            rx_pdo_objects: BTreeMap::new(),
            pdo_rx_seq: 0,
            pending_sdo_replies: VecDeque::new(),
        }
    }

    pub fn send_nmt(&mut self, command: u8, target_node_id: u8) -> Result<(), String> {
        self.bus
            .send_classic(0x000, false, &[command, target_node_id])
    }

    pub fn send_sync(&mut self) -> Result<(), String> {
        self.bus.send_classic(0x080, false, &[])
    }

    pub fn drain_bus(&mut self, timeout_ms: i32) -> Result<usize, String> {
        let frames = self.bus.receive_classic(timeout_ms)?;
        let count = frames.len();
        for frame in frames {
            self.ingest_frame(&frame);
        }
        Ok(count)
    }

    pub fn ingest_frame(&mut self, frame: &CanFdFrame) {
        if frame.extended {
            return;
        }
        let nid = u32::from(self.node_id);
        let id = frame.id;
        if id == 0x580 + nid && frame.data.len() == 8 {
            let mut arr = [0u8; 8];
            arr.copy_from_slice(&frame.data);
            self.pending_sdo_replies.push_back(arr);
            return;
        }
        if id == 0x700 + nid && !frame.data.is_empty() {
            self.last_nmt_state = frame.data[0] & 0x7F;
            return;
        }
        if id == 0x080 + nid && frame.data.len() >= 3 {
            let err_code = u16::from_le_bytes([frame.data[0], frame.data[1]]);
            let err_reg = frame.data[2];
            let mut mfr = [0u8; 5];
            for (i, b) in frame.data.iter().skip(3).take(5).enumerate() {
                mfr[i] = *b;
            }
            if err_code == 0 {
                self.last_emcy = None;
            } else {
                self.last_emcy = Some(CanopenEmcy {
                    error_code: err_code,
                    error_register: err_reg,
                    manufacturer: mfr,
                });
            }
            return;
        }
        for map in &self.tpdo_maps {
            if map.enabled && id == u32::from(map.cob_id) {
                let mut byte_off = 0usize;
                let mut any = false;
                for field in &map.fields {
                    let byte_len = usize::from(field.bit_len.div_ceil(8));
                    if byte_len == 0 || byte_off + byte_len > frame.data.len() {
                        break;
                    }
                    self.rx_pdo_objects.insert(
                        (field.index, field.subindex),
                        frame.data[byte_off..byte_off + byte_len].to_vec(),
                    );
                    byte_off += byte_len;
                    any = true;
                }
                if any {
                    self.pdo_rx_seq = self.pdo_rx_seq.wrapping_add(1);
                }
                return;
            }
        }
    }

    fn wait_sdo_reply(&mut self, timeout: Duration) -> Result<[u8; 8], String> {
        if let Some(reply) = self.pending_sdo_replies.pop_front() {
            return Ok(reply);
        }
        let deadline = Instant::now() + timeout.max(Duration::from_millis(15));
        while Instant::now() < deadline {
            self.drain_bus(6)?;
            if let Some(reply) = self.pending_sdo_replies.pop_front() {
                return Ok(reply);
            }
        }
        Err(format!(
            "CANopen 节点 #{} SDO 响应超时 (0x{:03X})",
            self.node_id,
            0x580 + u16::from(self.node_id)
        ))
    }

    pub fn sdo_upload(
        &mut self,
        index: u16,
        subindex: u8,
        timeout: Duration,
    ) -> Result<Vec<u8>, String> {
        self.pending_sdo_replies.clear();
        let req_cob = 0x600 + u32::from(self.node_id);
        let idx_le = index.to_le_bytes();
        let init = [0x40, idx_le[0], idx_le[1], subindex, 0, 0, 0, 0];
        self.bus.send_classic(req_cob, false, &init)?;
        let resp = self.wait_sdo_reply(timeout)?;

        if resp[0] == 0x80 {
            let abort = u32::from_le_bytes([resp[4], resp[5], resp[6], resp[7]]);
            return Err(format!(
                "SDO 读取 0x{index:04X}:0x{subindex:02X} 被从站中止: {}",
                format_sdo_abort_code(abort)
            ));
        }
        let scs = resp[0] >> 5;
        if scs != 2 {
            return Err(format!(
                "SDO 读取 0x{index:04X}:0x{subindex:02X} 响应命令字异常: 0x{:02X}",
                resp[0]
            ));
        }
        if resp[1..3] != idx_le || resp[3] != subindex {
            return Err(format!(
                "SDO 读取响应索引不匹配 (期望 0x{index:04X}:0x{subindex:02X})"
            ));
        }

        let expedited = (resp[0] & 0x02) != 0;
        let size_indicated = (resp[0] & 0x01) != 0;
        if expedited {
            let n = if size_indicated {
                usize::from((resp[0] >> 2) & 0x03)
            } else {
                0
            };
            let len = (4usize.saturating_sub(n)).max(1);
            return Ok(resp[4..4 + len].to_vec());
        }

        let expected_len = if size_indicated {
            Some(u32::from_le_bytes([resp[4], resp[5], resp[6], resp[7]]) as usize)
        } else {
            None
        };
        let mut out = Vec::with_capacity(expected_len.unwrap_or(32).min(4096));
        let mut toggle = 0u8;
        for _ in 0..512 {
            let seg_req = [0x60 | (toggle << 4), 0, 0, 0, 0, 0, 0, 0];
            self.bus.send_classic(req_cob, false, &seg_req)?;
            let seg_resp = self.wait_sdo_reply(timeout)?;
            if seg_resp[0] == 0x80 {
                let abort =
                    u32::from_le_bytes([seg_resp[4], seg_resp[5], seg_resp[6], seg_resp[7]]);
                return Err(format!(
                    "SDO 分段读取 0x{index:04X}:0x{subindex:02X} 中止: {}",
                    format_sdo_abort_code(abort)
                ));
            }
            if (seg_resp[0] >> 5) != 0 || ((seg_resp[0] >> 4) & 1) != toggle {
                return Err("SDO 分段读取 Toggle 位或命令字不匹配".into());
            }
            let unused = usize::from((seg_resp[0] >> 1) & 0x07);
            let chunk_len = 7usize.saturating_sub(unused);
            out.extend_from_slice(&seg_resp[1..1 + chunk_len]);
            if (seg_resp[0] & 0x01) != 0 {
                if let Some(exp) = expected_len
                    && out.len() > exp
                {
                    out.truncate(exp);
                }
                return Ok(out);
            }
            toggle ^= 1;
        }
        Err("SDO 分段读取超出最大分段数上限".into())
    }

    pub fn sdo_download(
        &mut self,
        index: u16,
        subindex: u8,
        data: &[u8],
        timeout: Duration,
    ) -> Result<(), String> {
        if data.is_empty() {
            return Err("SDO 写入数据不能为空".into());
        }
        self.pending_sdo_replies.clear();
        let req_cob = 0x600 + u32::from(self.node_id);
        let idx_le = index.to_le_bytes();

        if data.len() <= 4 {
            let n = (4 - data.len()) as u8;
            let cs = 0x23 | (n << 2);
            let mut frame = [cs, idx_le[0], idx_le[1], subindex, 0, 0, 0, 0];
            frame[4..4 + data.len()].copy_from_slice(data);
            self.bus.send_classic(req_cob, false, &frame)?;
            let resp = self.wait_sdo_reply(timeout)?;
            if resp[0] == 0x80 {
                let abort = u32::from_le_bytes([resp[4], resp[5], resp[6], resp[7]]);
                return Err(format!(
                    "SDO 写入 0x{index:04X}:0x{subindex:02X} 被从站中止: {}",
                    format_sdo_abort_code(abort)
                ));
            }
            if (resp[0] >> 5) != 3 {
                return Err(format!(
                    "SDO 写入 0x{index:04X}:0x{subindex:02X} 确认帧异常: 0x{:02X}",
                    resp[0]
                ));
            }
            return Ok(());
        }

        let total = data.len() as u32;
        let sz = total.to_le_bytes();
        let init = [
            0x21, idx_le[0], idx_le[1], subindex, sz[0], sz[1], sz[2], sz[3],
        ];
        self.bus.send_classic(req_cob, false, &init)?;
        let resp = self.wait_sdo_reply(timeout)?;
        if resp[0] == 0x80 {
            let abort = u32::from_le_bytes([resp[4], resp[5], resp[6], resp[7]]);
            return Err(format!(
                "SDO 分段写入初始化 0x{index:04X}:0x{subindex:02X} 中止: {}",
                format_sdo_abort_code(abort)
            ));
        }
        if (resp[0] >> 5) != 3 {
            return Err("SDO 分段写入初始化确认异常".into());
        }

        let mut offset = 0usize;
        let mut toggle = 0u8;
        while offset < data.len() {
            let chunk = (data.len() - offset).min(7);
            let is_last = offset + chunk >= data.len();
            let unused = (7 - chunk) as u8;
            let cs = (toggle << 4) | (unused << 1) | u8::from(is_last);
            let mut seg = [0u8; 8];
            seg[0] = cs;
            seg[1..1 + chunk].copy_from_slice(&data[offset..offset + chunk]);
            self.bus.send_classic(req_cob, false, &seg)?;
            let seg_resp = self.wait_sdo_reply(timeout)?;
            if seg_resp[0] == 0x80 {
                let abort =
                    u32::from_le_bytes([seg_resp[4], seg_resp[5], seg_resp[6], seg_resp[7]]);
                return Err(format!(
                    "SDO 分段写入 0x{index:04X}:0x{subindex:02X} 中止: {}",
                    format_sdo_abort_code(abort)
                ));
            }
            if (seg_resp[0] >> 5) != 1 || ((seg_resp[0] >> 4) & 1) != toggle {
                return Err("SDO 分段写入 Toggle 位确认不匹配".into());
            }
            offset += chunk;
            toggle ^= 1;
        }
        Ok(())
    }

    pub fn sdo_read_u8(&mut self, index: u16, sub: u8, timeout: Duration) -> Result<u8, String> {
        let b = self.sdo_upload(index, sub, timeout)?;
        Ok(*b.first().unwrap_or(&0))
    }

    pub fn sdo_read_u16(&mut self, index: u16, sub: u8, timeout: Duration) -> Result<u16, String> {
        let b = self.sdo_upload(index, sub, timeout)?;
        if b.len() < 2 {
            return Ok(u16::from(*b.first().unwrap_or(&0)));
        }
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn sdo_read_u32(&mut self, index: u16, sub: u8, timeout: Duration) -> Result<u32, String> {
        let b = self.sdo_upload(index, sub, timeout)?;
        let mut raw = [0u8; 4];
        let copy_len = b.len().min(4);
        raw[..copy_len].copy_from_slice(&b[..copy_len]);
        Ok(u32::from_le_bytes(raw))
    }

    pub fn sdo_read_string(
        &mut self,
        index: u16,
        sub: u8,
        timeout: Duration,
    ) -> Result<String, String> {
        let b = self.sdo_upload(index, sub, timeout)?;
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        Ok(String::from_utf8_lossy(&b[..end]).trim().to_owned())
    }

    pub fn sdo_save_parameters(&mut self) -> Result<(), String> {
        self.sdo_download(
            0x1010,
            0x01,
            &CANOPEN_SAVE_SIGNATURE.to_le_bytes(),
            Duration::from_millis(1200),
        )
    }

    pub fn sdo_restore_parameters(&mut self) -> Result<(), String> {
        self.sdo_download(
            0x1011,
            0x01,
            &CANOPEN_LOAD_SIGNATURE.to_le_bytes(),
            Duration::from_millis(1200),
        )
    }

    pub fn discover_pdo_mappings(&mut self) {
        let timeout = Duration::from_millis(45);
        for i in 0..4u16 {
            if let Ok(cob_raw) = self.sdo_read_u32(0x1800 + i, 1, timeout) {
                let valid = (cob_raw & 0x8000_0000) == 0;
                let cob_id = (cob_raw & 0x7FF) as u16;
                if valid
                    && cob_id != 0
                    && let Ok(cnt) = self.sdo_read_u8(0x1A00 + i, 0, timeout)
                    && (1..=8).contains(&cnt)
                {
                    let mut fields = Vec::new();
                    for sub in 1..=cnt {
                        if let Ok(entry) = self.sdo_read_u32(0x1A00 + i, sub, timeout) {
                            let bit_len = (entry & 0xFF) as u8;
                            let sub_idx = ((entry >> 8) & 0xFF) as u8;
                            let obj_idx = ((entry >> 16) & 0xFFFF) as u16;
                            if obj_idx != 0 && bit_len >= 8 {
                                fields.push(PdoFieldMap {
                                    index: obj_idx,
                                    subindex: sub_idx,
                                    bit_len,
                                });
                            }
                        }
                    }
                    if !fields.is_empty() {
                        self.tpdo_maps[i as usize] = PdoChannelMap {
                            cob_id,
                            enabled: true,
                            fields,
                        };
                    }
                }
            }
        }

        for i in 0..4u16 {
            if let Ok(cob_raw) = self.sdo_read_u32(0x1400 + i, 1, timeout) {
                let valid = (cob_raw & 0x8000_0000) == 0;
                let cob_id = (cob_raw & 0x7FF) as u16;
                if valid
                    && cob_id != 0
                    && let Ok(cnt) = self.sdo_read_u8(0x1600 + i, 0, timeout)
                    && (1..=8).contains(&cnt)
                {
                    let mut fields = Vec::new();
                    for sub in 1..=cnt {
                        if let Ok(entry) = self.sdo_read_u32(0x1600 + i, sub, timeout) {
                            let bit_len = (entry & 0xFF) as u8;
                            let sub_idx = ((entry >> 8) & 0xFF) as u8;
                            let obj_idx = ((entry >> 16) & 0xFFFF) as u16;
                            if obj_idx != 0 && bit_len >= 8 {
                                fields.push(PdoFieldMap {
                                    index: obj_idx,
                                    subindex: sub_idx,
                                    bit_len,
                                });
                            }
                        }
                    }
                    if !fields.is_empty() {
                        self.rpdo_maps[i as usize] = PdoChannelMap {
                            cob_id,
                            enabled: true,
                            fields,
                        };
                    }
                }
            }
        }
    }

    pub fn send_mapped_rpdos(
        &mut self,
        values: &BTreeMap<(u16, u8), Vec<u8>>,
    ) -> Result<usize, String> {
        let mut sent_count = 0usize;
        for idx in 0..self.rpdo_maps.len() {
            if !self.rpdo_maps[idx].enabled || self.rpdo_maps[idx].fields.is_empty() {
                continue;
            }
            let cob_id = self.rpdo_maps[idx].cob_id;
            let mut payload = Vec::with_capacity(8);
            let mut complete = true;
            for field in &self.rpdo_maps[idx].fields {
                let byte_len = usize::from(field.bit_len.div_ceil(8));
                if let Some(raw) = values.get(&(field.index, field.subindex)) {
                    if payload.len() + byte_len > 8 {
                        complete = false;
                        break;
                    }
                    for b_i in 0..byte_len {
                        payload.push(*raw.get(b_i).unwrap_or(&0));
                    }
                } else {
                    complete = false;
                    break;
                }
            }
            if complete && !payload.is_empty() {
                self.bus.send_classic(u32::from(cob_id), false, &payload)?;
                sent_count += 1;
            }
        }
        Ok(sent_count)
    }
}

pub fn scan_canopen_nodes<B: CanBusIo>(
    mut bus: B,
    preferred_node_id: Option<u8>,
) -> Vec<CanopenScannedNode> {
    let mut seen_states: BTreeMap<u8, u8> = BTreeMap::new();
    let passive_deadline = Instant::now() + Duration::from_millis(25);
    while Instant::now() < passive_deadline {
        let Ok(frames) = bus.receive_classic(5) else {
            break;
        };
        if frames.is_empty() {
            break;
        }
        for f in frames {
            if f.extended {
                continue;
            }
            if (0x701..=0x77F).contains(&f.id) && !f.data.is_empty() {
                seen_states.insert((f.id - 0x700) as u8, f.data[0] & 0x7F);
            } else if (0x181..=0x1FF).contains(&f.id) {
                seen_states.entry((f.id - 0x180) as u8).or_insert(0x05);
            }
        }
    }

    let mut candidates: Vec<u8> = (1..=16).collect();
    if let Some(pref) = preferred_node_id.filter(|&id| (1..=127).contains(&id))
        && !candidates.contains(&pref)
    {
        candidates.insert(0, pref);
    }
    for &id in seen_states.keys() {
        if !candidates.contains(&id) {
            candidates.push(id);
        }
    }

    for &nid in &candidates {
        let _ = bus.send_classic(
            0x600 + u32::from(nid),
            false,
            &[0x40, 0x00, 0x10, 0x00, 0, 0, 0, 0],
        );
    }

    let mut discovered: BTreeMap<u8, CanopenScannedNode> = BTreeMap::new();
    let collect_deadline = Instant::now() + Duration::from_millis(45);
    while Instant::now() < collect_deadline {
        let Ok(frames) = bus.receive_classic(8) else {
            break;
        };
        if frames.is_empty() {
            continue;
        }
        for f in frames {
            if f.extended {
                continue;
            }
            if (0x701..=0x77F).contains(&f.id) && !f.data.is_empty() {
                let nid = (f.id - 0x700) as u8;
                let st = f.data[0] & 0x7F;
                seen_states.insert(nid, st);
                discovered
                    .entry(nid)
                    .or_insert_with(|| CanopenScannedNode {
                        node_id: nid,
                        nmt_state: st,
                        ..CanopenScannedNode::default()
                    })
                    .nmt_state = st;
            } else if (0x581..=0x5FF).contains(&f.id) && f.data.len() == 8 {
                let nid = (f.id - 0x580) as u8;
                if (f.data[0] >> 5) == 2 && f.data[1] == 0x00 && f.data[2] == 0x10 && f.data[3] == 0
                {
                    let dev_type = u32::from_le_bytes([f.data[4], f.data[5], f.data[6], f.data[7]]);
                    let entry = discovered.entry(nid).or_insert_with(|| CanopenScannedNode {
                        node_id: nid,
                        nmt_state: *seen_states.get(&nid).unwrap_or(&0x7F),
                        ..CanopenScannedNode::default()
                    });
                    entry.device_type = dev_type;
                }
            }
        }
    }

    let ids: Vec<u8> = discovered.keys().copied().collect();
    let mut master = CanopenMaster::new(bus, 1);
    let q_timeout = Duration::from_millis(30);
    for nid in ids {
        master.node_id = nid;
        if let Some(node) = discovered.get_mut(&nid) {
            if node.device_type == 0
                && let Ok(dt) = master.sdo_read_u32(0x1000, 0, q_timeout)
            {
                node.device_type = dt;
            }
            if let Ok(name) = master.sdo_read_string(0x1008, 0, q_timeout) {
                node.device_name = name;
            }
            if let Ok(vid) = master.sdo_read_u32(0x1018, 1, q_timeout) {
                node.vendor_id = vid;
            }
            if let Ok(prod) = master.sdo_read_u32(0x1018, 2, q_timeout) {
                node.product_code = prod;
            }
            if let Ok(rev) = master.sdo_read_u32(0x1018, 3, q_timeout) {
                node.revision = rev;
            }
            if let Ok(sn) = master.sdo_read_u32(0x1018, 4, q_timeout) {
                node.serial_number = sn;
            }
            if let Ok(sw) = master.sdo_read_u16(0x6041, 0, q_timeout) {
                node.statusword = sw;
            }
        }
    }

    discovered.into_values().collect()
}
