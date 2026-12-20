#[cfg(target_os = "windows")]
use actuator_motion::midi::{LiveVoiceProcessor, SOUND_PCM_SAMPLE_RATE_HZ};
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

const MAX_QUEUE_BYTES: usize = 3200; // 200 ms @ 16 kHz

pub struct MicShared {
    queue: Mutex<VecDeque<u8>>,
    level_bits: AtomicU32,
    gain_bits: AtomicU32,
    noise_gate: AtomicBool,
}

impl MicShared {
    fn new(gain: f32, noise_gate: bool) -> Self {
        Self {
            queue: Mutex::new(VecDeque::with_capacity(MAX_QUEUE_BYTES)),
            level_bits: AtomicU32::new(0.0f32.to_bits()),
            gain_bits: AtomicU32::new(gain.clamp(0.25, 8.0).to_bits()),
            noise_gate: AtomicBool::new(noise_gate),
        }
    }

    pub fn level_pct(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed))
    }

    pub fn set_params(&self, gain: Option<f32>, noise_gate: Option<bool>) {
        if let Some(g) = gain {
            self.gain_bits
                .store(g.clamp(0.25, 8.0).to_bits(), Ordering::Relaxed);
        }
        if let Some(ng) = noise_gate {
            self.noise_gate.store(ng, Ordering::Relaxed);
        }
    }

    pub fn available(&self) -> usize {
        self.queue.lock().map_or(0, |q| q.len())
    }

    pub fn drain_into(&self, out: &mut Vec<u8>, max_bytes: usize) {
        if max_bytes == 0 {
            return;
        }
        if let Ok(mut q) = self.queue.lock() {
            let take = max_bytes.min(q.len());
            for _ in 0..take {
                if let Some(b) = q.pop_front() {
                    out.push(b);
                }
            }
        }
    }

    pub fn trim_to_latest(&self, keep_bytes: usize) {
        if let Ok(mut q) = self.queue.lock() {
            while q.len() > keep_bytes {
                q.pop_front();
            }
        }
    }

    #[allow(dead_code)]
    fn push_processed(&self, bytes: &[u8], level_pct: f32) {
        self.level_bits
            .store(level_pct.clamp(0.0, 100.0).to_bits(), Ordering::Relaxed);
        if let Ok(mut q) = self.queue.lock() {
            if q.len() + bytes.len() > MAX_QUEUE_BYTES {
                let drop_n = (q.len() + bytes.len()) - MAX_QUEUE_BYTES;
                for _ in 0..drop_n.min(q.len()) {
                    q.pop_front();
                }
            }
            q.extend(bytes.iter().copied());
        }
    }
}

pub struct MicCapture {
    pub shared: Arc<MicShared>,
    _platform: platform::PlatformMic,
}

impl MicCapture {
    pub fn start(gain: f32, noise_gate: bool) -> Result<Self, String> {
        let shared = Arc::new(MicShared::new(gain, noise_gate));
        let _platform = platform::PlatformMic::start(Arc::clone(&shared))?;
        Ok(Self { shared, _platform })
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::thread::{self, JoinHandle};

    type HWaveIn = *mut c_void;
    type Handle = *mut c_void;
    type MmResult = u32;

    const WAVE_MAPPER: u32 = u32::MAX;
    const WAVE_FORMAT_PCM: u16 = 1;
    const CALLBACK_EVENT: u32 = 0x0005_0000;
    const WHDR_DONE: u32 = 0x0000_0001;
    const BUFFER_COUNT: usize = 4;
    const BLOCK_SAMPLES: usize = 320; // 20 ms @ 16 kHz

    #[repr(C)]
    struct WaveFormatEx {
        format_tag: u16,
        channels: u16,
        samples_per_sec: u32,
        avg_bytes_per_sec: u32,
        block_align: u16,
        bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        data: *mut u8,
        buffer_length: u32,
        bytes_recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut WaveHdr,
        reserved: usize,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveInGetNumDevs() -> u32;
        fn waveInOpen(
            phwi: *mut HWaveIn,
            device_id: u32,
            pwfx: *const WaveFormatEx,
            callback: usize,
            instance: usize,
            fdw_open: u32,
        ) -> MmResult;
        fn waveInPrepareHeader(hwi: HWaveIn, pwh: *mut WaveHdr, cbwh: u32) -> MmResult;
        fn waveInUnprepareHeader(hwi: HWaveIn, pwh: *mut WaveHdr, cbwh: u32) -> MmResult;
        fn waveInAddBuffer(hwi: HWaveIn, pwh: *mut WaveHdr, cbwh: u32) -> MmResult;
        fn waveInStart(hwi: HWaveIn) -> MmResult;
        fn waveInStop(hwi: HWaveIn) -> MmResult;
        fn waveInReset(hwi: HWaveIn) -> MmResult;
        fn waveInClose(hwi: HWaveIn) -> MmResult;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateEventW(
            attrs: *mut c_void,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> Handle;
        fn SetEvent(handle: Handle) -> i32;
        fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    pub(super) struct PlatformMic {
        stopping: Arc<AtomicBool>,
        event_addr: usize,
        worker: Option<JoinHandle<()>>,
    }

    impl PlatformMic {
        pub(super) fn start(shared: Arc<MicShared>) -> Result<Self, String> {
            let devs = unsafe { waveInGetNumDevs() };
            if devs == 0 {
                return Err("未检测到可用的麦克风输入设备".into());
            }
            let event = unsafe { CreateEventW(ptr::null_mut(), 0, 0, ptr::null()) };
            if event.is_null() {
                return Err("无法创建麦克风采集事件".into());
            }
            let block_align = std::mem::size_of::<i16>() as u16;
            let format = WaveFormatEx {
                format_tag: WAVE_FORMAT_PCM,
                channels: 1,
                samples_per_sec: SOUND_PCM_SAMPLE_RATE_HZ,
                avg_bytes_per_sec: SOUND_PCM_SAMPLE_RATE_HZ * u32::from(block_align),
                block_align,
                bits_per_sample: 16,
                cb_size: 0,
            };
            let mut hwi: HWaveIn = ptr::null_mut();
            let open_res = unsafe {
                waveInOpen(
                    &mut hwi,
                    WAVE_MAPPER,
                    &format,
                    event as usize,
                    0,
                    CALLBACK_EVENT,
                )
            };
            if open_res != 0 || hwi.is_null() {
                unsafe {
                    CloseHandle(event);
                }
                return Err(format!("无法打开 Windows 麦克风（错误码 {open_res}）"));
            }

            let stopping = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stopping);
            let hwi_addr = hwi as usize;
            let event_addr = event as usize;

            let worker = thread::spawn(move || {
                let hwi = hwi_addr as HWaveIn;
                let event = event_addr as Handle;
                let byte_len = (BLOCK_SAMPLES * std::mem::size_of::<i16>()) as u32;
                let mut pcm_buffers: Vec<Vec<i16>> = (0..BUFFER_COUNT)
                    .map(|_| vec![0_i16; BLOCK_SAMPLES])
                    .collect();
                let mut headers: Vec<WaveHdr> = pcm_buffers
                    .iter_mut()
                    .map(|buf| WaveHdr {
                        data: buf.as_mut_ptr() as *mut u8,
                        buffer_length: byte_len,
                        bytes_recorded: 0,
                        user: 0,
                        flags: 0,
                        loops: 0,
                        next: ptr::null_mut(),
                        reserved: 0,
                    })
                    .collect();

                let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
                for hdr in &mut headers {
                    unsafe {
                        waveInPrepareHeader(hwi, hdr, hdr_size);
                        waveInAddBuffer(hwi, hdr, hdr_size);
                    }
                }
                unsafe {
                    waveInStart(hwi);
                }

                let mut dsp = LiveVoiceProcessor::new(SOUND_PCM_SAMPLE_RATE_HZ);
                let mut ulaw_scratch = Vec::with_capacity(BLOCK_SAMPLES);

                while !stop_flag.load(Ordering::Acquire) {
                    unsafe {
                        WaitForSingleObject(event, 40);
                    }
                    if stop_flag.load(Ordering::Acquire) {
                        break;
                    }
                    for i in 0..BUFFER_COUNT {
                        let done = unsafe {
                            std::ptr::read_volatile(&headers[i].flags) & WHDR_DONE != 0
                        };
                        if !done {
                            continue;
                        }
                        let recorded_bytes = unsafe {
                            std::ptr::read_volatile(&headers[i].bytes_recorded) as usize
                        };
                        let sample_n = (recorded_bytes / 2).min(pcm_buffers[i].len());
                        if sample_n > 0 {
                            let gain = f32::from_bits(shared.gain_bits.load(Ordering::Relaxed));
                            let ng = shared.noise_gate.load(Ordering::Relaxed);
                            ulaw_scratch.clear();
                            let level = dsp.process_i16(
                                &pcm_buffers[i][..sample_n],
                                gain,
                                ng,
                                &mut ulaw_scratch,
                            );
                            shared.push_processed(&ulaw_scratch, level);
                        }
                        headers[i].bytes_recorded = 0;
                        headers[i].flags &= !WHDR_DONE;
                        unsafe {
                            waveInAddBuffer(hwi, &mut headers[i], hdr_size);
                        }
                    }
                }

                unsafe {
                    waveInStop(hwi);
                    waveInReset(hwi);
                    for hdr in &mut headers {
                        waveInUnprepareHeader(hwi, hdr, hdr_size);
                    }
                    waveInClose(hwi);
                    CloseHandle(event);
                }
            });

            Ok(Self {
                stopping,
                event_addr,
                worker: Some(worker),
            })
        }
    }

    impl Drop for PlatformMic {
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::Release);
            unsafe {
                SetEvent(self.event_addr as Handle);
            }
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;

    pub(super) struct PlatformMic;

    impl PlatformMic {
        pub(super) fn start(_shared: Arc<MicShared>) -> Result<Self, String> {
            Err("当前平台暂未启用原生麦克风采集（当前支持 Windows）".into())
        }
    }
}
