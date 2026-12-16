use super::codec::decode;
use actuator_model::status::DiagnosticFrame;

const BYTES_PER_SLICE: usize = 40;
const SLICE_COUNT: usize = 4;

pub(super) struct DiagnosticsSlices {
    bytes: [u8; BYTES_PER_SLICE * SLICE_COUNT],
    next: usize,
}

impl Default for DiagnosticsSlices {
    fn default() -> Self {
        Self {
            bytes: [0; BYTES_PER_SLICE * SLICE_COUNT],
            next: 0,
        }
    }
}

impl DiagnosticsSlices {
    pub(super) fn receive(&mut self, payload: &[u8]) -> Option<DiagnosticFrame> {
        let data = payload.get(4..4 + BYTES_PER_SLICE)?;
        let index = usize::from(payload[1]);
        if index == 0 {
            self.next = 0;
        }
        if index != self.next {
            self.next = 0;
            return None;
        }
        let start = index * BYTES_PER_SLICE;
        self.bytes[start..start + BYTES_PER_SLICE].copy_from_slice(data);
        self.next += 1;
        if self.next < SLICE_COUNT {
            return None;
        }
        self.next = 0;
        let mut frame = decode(1, &self.bytes[..148]).ok()?;
        super::storage::apply_canfd(&mut frame, payload);
        Some(frame)
    }
}
