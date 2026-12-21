use super::codec::decode;
use actuator_model::status::{CpuLoadDiagnostics, DiagnosticFrame};

const BYTES_PER_SLICE: usize = 40;
const BASE_SLICE_COUNT: usize = 4;
const EXT_MAGIC: u32 = 0x3554_4c46;
const CPU_MAGIC: u32 = 0x3155_5043;

pub(super) struct DiagnosticsSlices {
    bytes: [u8; BYTES_PER_SLICE * BASE_SLICE_COUNT],
    next: usize,
    pending_frame: Option<DiagnosticFrame>,
}

impl Default for DiagnosticsSlices {
    fn default() -> Self {
        Self {
            bytes: [0; BYTES_PER_SLICE * BASE_SLICE_COUNT],
            next: 0,
            pending_frame: None,
        }
    }
}

impl DiagnosticsSlices {
    pub(super) fn receive(&mut self, payload: &[u8]) -> Option<DiagnosticFrame> {
        let data = payload.get(4..4 + BYTES_PER_SLICE)?;
        let index = usize::from(payload[1]);
        if index == 4 {
            let mut frame = self.pending_frame.take()?;
            let magic = u32::from_le_bytes(data[32..36].try_into().unwrap());
            if magic == EXT_MAGIC {
                for i in 0..4 {
                    let f_off = i * 4;
                    let w_off = 16 + i * 4;
                    frame.faults[i + 1] =
                        u32::from_le_bytes(data[f_off..f_off + 4].try_into().unwrap());
                    frame.warnings[i + 1] =
                        u32::from_le_bytes(data[w_off..w_off + 4].try_into().unwrap());
                }
                if let Some(cpu_bytes) = payload.get(40..64) {
                    let cpu_word = |i: usize| {
                        u32::from_le_bytes(cpu_bytes[i * 4..i * 4 + 4].try_into().unwrap())
                    };
                    if cpu_word(0) == CPU_MAGIC {
                        frame.cpu = Some(CpuLoadDiagnostics {
                            background_busy_bp: cpu_word(1).min(10_000),
                            background_peak_us: cpu_word(2),
                            background_skipped: cpu_word(3),
                            communication_skipped: cpu_word(4),
                            communication_hz: cpu_word(5),
                        });
                    }
                }
            }
            return Some(frame);
        }
        if index == 0 {
            self.next = 0;
            self.pending_frame = None;
        }
        if index != self.next || index >= BASE_SLICE_COUNT {
            self.next = 0;
            return None;
        }
        let start = index * BYTES_PER_SLICE;
        self.bytes[start..start + BYTES_PER_SLICE].copy_from_slice(data);
        self.next += 1;
        if self.next < BASE_SLICE_COUNT {
            return None;
        }
        self.next = 0;
        let mut frame = decode(1, &self.bytes[..148]).ok()?;
        super::storage::apply_canfd(&mut frame, payload);
        self.pending_frame = Some(frame.clone());
        Some(frame)
    }
}
