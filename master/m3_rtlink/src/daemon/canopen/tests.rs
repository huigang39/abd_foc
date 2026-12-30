use super::*;
use crate::transport::canfd::{
    CanBusIo, CanFdFrame,
    canopen::{
        CANOPEN_LOAD_SIGNATURE, CANOPEN_SAVE_SIGNATURE, CanopenMaster, NMT_CMD_START,
        scan_canopen_nodes,
    },
};
use std::collections::{BTreeMap, VecDeque};

struct MockCanopenSlaveBus {
    node_id: u8,
    nmt_state: u8,
    statusword: u16,
    mode: i8,
    target_pos: i32,
    actual_pos: i32,
    actual_vel: i32,
    actual_trq: i16,
    saved_count: u32,
    restored_count: u32,
    objects: BTreeMap<(u16, u8), Vec<u8>>,
    rx_queue: VecDeque<CanFdFrame>,
    seg_upload_buf: Vec<u8>,
    seg_upload_off: usize,
    seg_upload_toggle: u8,
    seg_download_target: Option<(u16, u8)>,
    seg_download_buf: Vec<u8>,
    seg_download_toggle: u8,
}

impl MockCanopenSlaveBus {
    fn new(node_id: u8) -> Self {
        let mut objects = BTreeMap::new();
        objects.insert((0x1000, 0), 0x0002_0192u32.to_le_bytes().to_vec());
        objects.insert((0x1008, 0), b"MockCiA402Servo".to_vec());
        objects.insert((0x1017, 0), 1000u16.to_le_bytes().to_vec());
        objects.insert((0x1018, 1), 0x0000_0539u32.to_le_bytes().to_vec());
        objects.insert((0x1018, 2), 0x0000_1001u32.to_le_bytes().to_vec());
        objects.insert((0x1018, 3), 0x0001_0000u32.to_le_bytes().to_vec());
        objects.insert((0x1018, 4), 0x1234_5678u32.to_le_bytes().to_vec());
        objects.insert((0x603F, 0), 0u16.to_le_bytes().to_vec());
        objects.insert((0x6041, 0), 0x0021u16.to_le_bytes().to_vec());
        objects.insert((0x6065, 0), 4096u32.to_le_bytes().to_vec());
        objects.insert((0x6075, 0), 15_000u32.to_le_bytes().to_vec());
        objects.insert((0x6076, 0), 20_000u32.to_le_bytes().to_vec());
        objects.insert((0x608F, 1), 65_536u32.to_le_bytes().to_vec());
        objects.insert((0x608F, 2), 1u32.to_le_bytes().to_vec());
        objects.insert((0x6091, 1), 1u32.to_le_bytes().to_vec());
        objects.insert((0x6091, 2), 1u32.to_le_bytes().to_vec());
        objects.insert((0x6502, 0), 0x0000_03ADu32.to_le_bytes().to_vec());

        let mut rx_queue = VecDeque::new();
        rx_queue.push_back(CanFdFrame {
            id: 0x700 + u32::from(node_id),
            extended: false,
            brs: false,
            data: vec![0x7F],
            timestamp_us: 0,
        });

        Self {
            node_id,
            nmt_state: 0x7F,
            statusword: 0x0021,
            mode: 8,
            target_pos: 0,
            actual_pos: 0,
            actual_vel: 0,
            actual_trq: 0,
            saved_count: 0,
            restored_count: 0,
            objects,
            rx_queue,
            seg_upload_buf: Vec::new(),
            seg_upload_off: 0,
            seg_upload_toggle: 0,
            seg_download_target: None,
            seg_download_buf: Vec::new(),
            seg_download_toggle: 0,
        }
    }

    fn push_reply(&mut self, id: u32, data: Vec<u8>) {
        self.rx_queue.push_back(CanFdFrame {
            id,
            extended: false,
            brs: false,
            data,
            timestamp_us: 0,
        });
    }

    fn apply_controlword(&mut self, cw: u16) {
        if (cw & 0x0080) != 0 {
            self.statusword = 0x0021;
            self.objects
                .insert((0x603F, 0), 0u16.to_le_bytes().to_vec());
        } else if (cw & 0x000F) == 0x000F {
            self.statusword = match self.statusword & 0x006F {
                0x0021 => 0x0023,
                _ => 0x0027,
            };
        } else if (cw & 0x0007) == 0x0007 {
            self.statusword = 0x0023;
        } else {
            self.statusword = 0x0021;
        }
        self.objects
            .insert((0x6041, 0), self.statusword.to_le_bytes().to_vec());
    }

    fn emit_tpdos(&mut self) {
        let nid = u32::from(self.node_id);
        let mut tpdo1 = Vec::with_capacity(3);
        tpdo1.extend_from_slice(&self.statusword.to_le_bytes());
        tpdo1.push(self.mode as u8);
        self.push_reply(0x180 + nid, tpdo1);

        let mut tpdo2 = Vec::with_capacity(8);
        tpdo2.extend_from_slice(&self.actual_pos.to_le_bytes());
        tpdo2.extend_from_slice(&self.actual_vel.to_le_bytes());
        self.push_reply(0x280 + nid, tpdo2);

        self.push_reply(0x380 + nid, self.actual_trq.to_le_bytes().to_vec());
    }
}

impl CanBusIo for MockCanopenSlaveBus {
    fn clear_rx(&mut self) {
        self.rx_queue.clear();
    }

    fn send_classic(&mut self, id: u32, _extended: bool, payload: &[u8]) -> Result<(), String> {
        let nid = u32::from(self.node_id);
        if id == 0x000 && payload.len() >= 2 && (payload[1] == 0 || payload[1] == self.node_id) {
            if payload[0] == NMT_CMD_START {
                self.nmt_state = 0x05;
            }
            return Ok(());
        }
        if id == 0x080 {
            if (self.statusword & 0x006F) == 0x0027 {
                self.actual_vel = self.target_pos - self.actual_pos;
                self.actual_pos = self.target_pos;
                self.actual_trq = 250;
            }
            if self.nmt_state == 0x05 {
                self.emit_tpdos();
            }
            return Ok(());
        }
        if id == 0x200 + nid && payload.len() >= 3 {
            let cw = u16::from_le_bytes([payload[0], payload[1]]);
            self.mode = payload[2] as i8;
            self.apply_controlword(cw);
            return Ok(());
        }
        if id == 0x300 + nid && payload.len() >= 4 {
            self.target_pos = i32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
            return Ok(());
        }
        if id == 0x600 + nid && payload.len() == 8 {
            let cs = payload[0];
            let resp_cob = 0x580 + nid;
            match cs >> 5 {
                2 => {
                    let idx = u16::from_le_bytes([payload[1], payload[2]]);
                    let sub = payload[3];
                    if let Some(val) = self.objects.get(&(idx, sub)).cloned() {
                        if val.len() <= 4 {
                            let n = (4 - val.len()) as u8;
                            let mut r = [0x43 | (n << 2), payload[1], payload[2], sub, 0, 0, 0, 0];
                            r[4..4 + val.len()].copy_from_slice(&val);
                            self.push_reply(resp_cob, r.to_vec());
                        } else {
                            let sz = (val.len() as u32).to_le_bytes();
                            self.seg_upload_buf = val;
                            self.seg_upload_off = 0;
                            self.seg_upload_toggle = 0;
                            self.push_reply(
                                resp_cob,
                                vec![
                                    0x41, payload[1], payload[2], sub, sz[0], sz[1], sz[2], sz[3],
                                ],
                            );
                        }
                    } else {
                        let abort = 0x0602_0000u32.to_le_bytes();
                        self.push_reply(
                            resp_cob,
                            vec![
                                0x80, payload[1], payload[2], sub, abort[0], abort[1], abort[2],
                                abort[3],
                            ],
                        );
                    }
                }
                3 => {
                    let toggle = (cs >> 4) & 1;
                    let rem = self
                        .seg_upload_buf
                        .len()
                        .saturating_sub(self.seg_upload_off);
                    let chunk = rem.min(7);
                    let is_last = self.seg_upload_off + chunk >= self.seg_upload_buf.len();
                    let unused = (7 - chunk) as u8;
                    let mut r = [0u8; 8];
                    r[0] = (toggle << 4) | (unused << 1) | u8::from(is_last);
                    r[1..1 + chunk].copy_from_slice(
                        &self.seg_upload_buf[self.seg_upload_off..self.seg_upload_off + chunk],
                    );
                    self.seg_upload_off += chunk;
                    self.seg_upload_toggle ^= 1;
                    self.push_reply(resp_cob, r.to_vec());
                }
                1 => {
                    let idx = u16::from_le_bytes([payload[1], payload[2]]);
                    let sub = payload[3];
                    let expedited = (cs & 0x02) != 0;
                    if expedited {
                        let n = usize::from((cs >> 2) & 0x03);
                        let len = (4usize.saturating_sub(n)).max(1);
                        let bytes = payload[4..4 + len].to_vec();
                        if (idx, sub) == (0x1010, 1)
                            && bytes == CANOPEN_SAVE_SIGNATURE.to_le_bytes()
                        {
                            self.saved_count += 1;
                        } else if (idx, sub) == (0x1011, 1)
                            && bytes == CANOPEN_LOAD_SIGNATURE.to_le_bytes()
                        {
                            self.restored_count += 1;
                            self.objects
                                .insert((0x1017, 0), 1000u16.to_le_bytes().to_vec());
                        } else {
                            self.objects.insert((idx, sub), bytes);
                        }
                        self.push_reply(
                            resp_cob,
                            vec![0x60, payload[1], payload[2], sub, 0, 0, 0, 0],
                        );
                    } else {
                        self.seg_download_target = Some((idx, sub));
                        self.seg_download_buf.clear();
                        self.seg_download_toggle = 0;
                        self.push_reply(
                            resp_cob,
                            vec![0x60, payload[1], payload[2], sub, 0, 0, 0, 0],
                        );
                    }
                }
                0 => {
                    let toggle = (cs >> 4) & 1;
                    let unused = usize::from((cs >> 1) & 0x07);
                    let chunk = 7usize.saturating_sub(unused);
                    self.seg_download_buf
                        .extend_from_slice(&payload[1..1 + chunk]);
                    if (cs & 1) != 0
                        && let Some(key) = self.seg_download_target.take()
                    {
                        self.objects
                            .insert(key, std::mem::take(&mut self.seg_download_buf));
                    }
                    self.seg_download_toggle ^= 1;
                    self.push_reply(resp_cob, vec![0x20 | (toggle << 4), 0, 0, 0, 0, 0, 0, 0]);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn receive_classic(&mut self, _timeout_ms: i32) -> Result<Vec<CanFdFrame>, String> {
        Ok(self.rx_queue.drain(..).collect())
    }
}

#[test]
fn canopen_scan_segmented_sdo_and_cia402_cyclic_control() {
    let nodes = scan_canopen_nodes(MockCanopenSlaveBus::new(3), None);
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].node_id, 3);
    assert!(nodes[0].is_cia402());
    assert_eq!(nodes[0].device_name, "MockCiA402Servo");
    assert_eq!(nodes[0].serial_number, 0x1234_5678);

    let mut master = CanopenMaster::new(MockCanopenSlaveBus::new(3), 3);
    let long_name = b"CustomSegmentedActuatorName_2026";
    master
        .sdo_download(0x1008, 0, long_name, Duration::from_millis(50))
        .unwrap();
    let read_back = master
        .sdo_read_string(0x1008, 0, Duration::from_millis(50))
        .unwrap();
    assert_eq!(read_back, "CustomSegmentedActuatorName_2026");

    let mut rt = CanopenRuntimeState::connect_with_bus(
        Box::new(MockCanopenSlaveBus::new(3)),
        "MockZLG".into(),
        1_000_000,
        3,
    )
    .unwrap();
    assert_eq!(rt.device_name, "MockCiA402Servo");
    assert!(!rt.sdo.entries.is_empty());

    let (tx_step1, _, _) = rt.step_cycle(15, 8, 0.0, 0.0, 0.0).unwrap();
    assert_eq!(tx_step1["statusword"] as u16, 0x0023);
    let (tx_step2, _, _) = rt
        .step_cycle(15, 8, std::f64::consts::PI, 0.0, 0.0)
        .unwrap();
    assert_eq!(tx_step2["statusword"] as u16, 0x0027);
    let (tx_step3, _, _) = rt
        .step_cycle(15, 8, std::f64::consts::PI, 0.0, 0.0)
        .unwrap();
    assert!((tx_step3["output_position_rad"] - std::f64::consts::PI).abs() < 1e-3);
    assert!((tx_step3["em_torque_nm"] - 5.0).abs() < 1e-3);

    let (tx_dis, _, _) = rt.step_cycle(6, 8, 0.0, 0.0, 0.0).unwrap();
    assert_eq!(tx_dis["statusword"] as u16, 0x0021);
    rt.sdo
        .write(&mut rt.master, "co.1017_00", 500.0, false)
        .unwrap();
    rt.sdo.save(&mut rt.master, false).unwrap();
    rt.sdo.restore(&mut rt.master, false).unwrap();
}
