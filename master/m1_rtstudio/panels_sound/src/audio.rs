use super::synth::{BLOCK_FRAMES, CHANNELS, MidiSynth, SAMPLE_RATE};
use std::sync::{Arc, Mutex};

pub(super) struct AudioOutput {
    _inner: PlatformAudio,
}

impl AudioOutput {
    pub(super) fn start(synth: Arc<Mutex<MidiSynth>>) -> Result<Self, String> {
        Ok(Self {
            _inner: PlatformAudio::start(synth)?,
        })
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};

    type AudioQueueRef = *mut c_void;
    type AudioQueueBufferRef = *mut AudioQueueBuffer;
    type OsStatus = i32;

    const AUDIO_FORMAT_LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");
    const AUDIO_FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
    const AUDIO_FORMAT_FLAG_IS_PACKED: u32 = 1 << 3;
    const BUFFER_COUNT: usize = 3;

    #[repr(C)]
    struct AudioStreamBasicDescription {
        sample_rate: f64,
        format_id: u32,
        format_flags: u32,
        bytes_per_packet: u32,
        frames_per_packet: u32,
        bytes_per_frame: u32,
        channels_per_frame: u32,
        bits_per_channel: u32,
        reserved: u32,
    }

    #[repr(C)]
    struct AudioQueueBuffer {
        audio_data_bytes_capacity: u32,
        audio_data: *mut c_void,
        audio_data_byte_size: u32,
        user_data: *mut c_void,
        packet_description_capacity: u32,
        packet_descriptions: *mut c_void,
        packet_description_count: u32,
    }

    type AudioQueueOutputCallback = extern "C" fn(*mut c_void, AudioQueueRef, AudioQueueBufferRef);

    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        fn AudioQueueNewOutput(
            in_format: *const AudioStreamBasicDescription,
            in_callback_proc: AudioQueueOutputCallback,
            in_user_data: *mut c_void,
            in_callback_run_loop: *mut c_void,
            in_callback_run_loop_mode: *const c_void,
            in_flags: u32,
            out_aq: *mut AudioQueueRef,
        ) -> OsStatus;
        fn AudioQueueAllocateBuffer(
            in_aq: AudioQueueRef,
            in_buffer_byte_size: u32,
            out_buffer: *mut AudioQueueBufferRef,
        ) -> OsStatus;
        fn AudioQueueEnqueueBuffer(
            in_aq: AudioQueueRef,
            in_buffer: AudioQueueBufferRef,
            in_num_packet_descs: u32,
            in_packet_descs: *const c_void,
        ) -> OsStatus;
        fn AudioQueueStart(in_aq: AudioQueueRef, in_start_time: *const c_void) -> OsStatus;
        fn AudioQueueStop(in_aq: AudioQueueRef, in_immediate: u8) -> OsStatus;
        fn AudioQueueDispose(in_aq: AudioQueueRef, in_immediate: u8) -> OsStatus;
    }

    struct CallbackContext {
        synth: Arc<Mutex<MidiSynth>>,
        stopping: Arc<AtomicBool>,
    }

    extern "C" fn output_callback(
        user_data: *mut c_void,
        queue: AudioQueueRef,
        buffer: AudioQueueBufferRef,
    ) {
        if user_data.is_null() || queue.is_null() || buffer.is_null() {
            return;
        }
        let ctx = unsafe { &*(user_data as *const CallbackContext) };
        if ctx.stopping.load(Ordering::Acquire) {
            return;
        }
        let sample_count = BLOCK_FRAMES * CHANNELS;
        let buf = unsafe { &mut *buffer };
        let byte_len = (sample_count * std::mem::size_of::<f32>()) as u32;
        if buf.audio_data.is_null() || buf.audio_data_bytes_capacity < byte_len {
            return;
        }
        let slice =
            unsafe { std::slice::from_raw_parts_mut(buf.audio_data as *mut f32, sample_count) };
        if let Ok(mut synth) = ctx.synth.try_lock() {
            synth.render_stereo_f32(slice);
        } else {
            slice.fill(0.0);
        }
        buf.audio_data_byte_size = byte_len;
        if !ctx.stopping.load(Ordering::Acquire) {
            unsafe {
                AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null());
            }
        }
    }

    pub(super) struct PlatformAudio {
        queue: AudioQueueRef,
        stopping: Arc<AtomicBool>,
        ctx_ptr: *mut CallbackContext,
    }

    impl PlatformAudio {
        pub(super) fn start(synth: Arc<Mutex<MidiSynth>>) -> Result<Self, String> {
            let bytes_per_frame = (CHANNELS * std::mem::size_of::<f32>()) as u32;
            let format = AudioStreamBasicDescription {
                sample_rate: f64::from(SAMPLE_RATE),
                format_id: AUDIO_FORMAT_LINEAR_PCM,
                format_flags: AUDIO_FORMAT_FLAG_IS_FLOAT | AUDIO_FORMAT_FLAG_IS_PACKED,
                bytes_per_packet: bytes_per_frame,
                frames_per_packet: 1,
                bytes_per_frame,
                channels_per_frame: CHANNELS as u32,
                bits_per_channel: 32,
                reserved: 0,
            };
            let stopping = Arc::new(AtomicBool::new(false));
            let ctx_ptr = Box::into_raw(Box::new(CallbackContext {
                synth,
                stopping: Arc::clone(&stopping),
            }));
            let mut queue: AudioQueueRef = ptr::null_mut();
            let status = unsafe {
                AudioQueueNewOutput(
                    &format,
                    output_callback,
                    ctx_ptr as *mut c_void,
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                    &mut queue,
                )
            };
            if status != 0 || queue.is_null() {
                unsafe {
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err(format!("无法打开系统音频输出 (错误码 {status})"));
            }

            let buffer_bytes = (BLOCK_FRAMES * CHANNELS * std::mem::size_of::<f32>()) as u32;
            for _ in 0..BUFFER_COUNT {
                let mut buffer: AudioQueueBufferRef = ptr::null_mut();
                let alloc_status =
                    unsafe { AudioQueueAllocateBuffer(queue, buffer_bytes, &mut buffer) };
                if alloc_status != 0 || buffer.is_null() {
                    stopping.store(true, Ordering::Release);
                    unsafe {
                        AudioQueueDispose(queue, 1);
                        drop(Box::from_raw(ctx_ptr));
                    }
                    return Err(format!("音频缓冲区分配失败 (错误码 {alloc_status})"));
                }
                output_callback(ctx_ptr as *mut c_void, queue, buffer);
            }

            let start_status = unsafe { AudioQueueStart(queue, ptr::null()) };
            if start_status != 0 {
                stopping.store(true, Ordering::Release);
                unsafe {
                    AudioQueueStop(queue, 1);
                    AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err(format!("无法启动系统音频播放 (错误码 {start_status})"));
            }

            Ok(Self {
                queue,
                stopping,
                ctx_ptr,
            })
        }
    }

    impl Drop for PlatformAudio {
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::Release);
            unsafe {
                AudioQueueStop(self.queue, 1);
                AudioQueueDispose(self.queue, 1);
                drop(Box::from_raw(self.ctx_ptr));
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::{self, JoinHandle};

    type HWaveOut = *mut c_void;
    type Handle = *mut c_void;
    type MmResult = u32;

    const WAVE_MAPPER: u32 = u32::MAX;
    const WAVE_FORMAT_PCM: u16 = 1;
    const CALLBACK_EVENT: u32 = 0x0005_0000;
    const WHDR_DONE: u32 = 0x0000_0001;
    const BUFFER_COUNT: usize = 3;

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
        fn waveOutOpen(
            phwo: *mut HWaveOut,
            device_id: u32,
            pwfx: *const WaveFormatEx,
            callback: usize,
            instance: usize,
            fdw_open: u32,
        ) -> MmResult;
        fn waveOutPrepareHeader(hwo: HWaveOut, pwh: *mut WaveHdr, cbwh: u32) -> MmResult;
        fn waveOutUnprepareHeader(hwo: HWaveOut, pwh: *mut WaveHdr, cbwh: u32) -> MmResult;
        fn waveOutWrite(hwo: HWaveOut, pwh: *mut WaveHdr, cbwh: u32) -> MmResult;
        fn waveOutReset(hwo: HWaveOut) -> MmResult;
        fn waveOutClose(hwo: HWaveOut) -> MmResult;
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

    pub(super) struct PlatformAudio {
        stopping: Arc<AtomicBool>,
        event_addr: usize,
        worker: Option<JoinHandle<()>>,
    }

    impl PlatformAudio {
        pub(super) fn start(synth: Arc<Mutex<MidiSynth>>) -> Result<Self, String> {
            let event = unsafe { CreateEventW(ptr::null_mut(), 0, 0, ptr::null()) };
            if event.is_null() {
                return Err("无法创建音频同步事件".into());
            }
            let block_align = (CHANNELS * std::mem::size_of::<i16>()) as u16;
            let format = WaveFormatEx {
                format_tag: WAVE_FORMAT_PCM,
                channels: CHANNELS as u16,
                samples_per_sec: SAMPLE_RATE,
                avg_bytes_per_sec: SAMPLE_RATE * u32::from(block_align),
                block_align,
                bits_per_sample: 16,
                cb_size: 0,
            };
            let mut hwo: HWaveOut = ptr::null_mut();
            let open_res = unsafe {
                waveOutOpen(
                    &mut hwo,
                    WAVE_MAPPER,
                    &format,
                    event as usize,
                    0,
                    CALLBACK_EVENT,
                )
            };
            if open_res != 0 || hwo.is_null() {
                unsafe {
                    CloseHandle(event);
                }
                return Err(format!("无法打开 Windows 音频输出 (错误码 {open_res})"));
            }

            let stopping = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stopping);
            let hwo_addr = hwo as usize;
            let event_addr = event as usize;
            let worker = thread::spawn(move || {
                let hwo = hwo_addr as HWaveOut;
                let event = event_addr as Handle;
                let sample_count = BLOCK_FRAMES * CHANNELS;
                let byte_len = (sample_count * std::mem::size_of::<i16>()) as u32;
                let mut pcm_buffers: Vec<Vec<i16>> = (0..BUFFER_COUNT)
                    .map(|_| vec![0_i16; sample_count])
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
                let mut prepared = 0usize;
                let mut failed = false;
                for i in 0..BUFFER_COUNT {
                    if let Ok(mut s) = synth.lock() {
                        s.render_stereo_i16(&mut pcm_buffers[i]);
                    }
                    let prep = unsafe { waveOutPrepareHeader(hwo, &mut headers[i], hdr_size) };
                    if prep != 0 {
                        failed = true;
                        break;
                    }
                    prepared += 1;
                    let wr = unsafe { waveOutWrite(hwo, &mut headers[i], hdr_size) };
                    if wr != 0 {
                        failed = true;
                        break;
                    }
                }

                while !failed && !stop_flag.load(Ordering::Acquire) {
                    unsafe {
                        WaitForSingleObject(event, 40);
                    }
                    if stop_flag.load(Ordering::Acquire) {
                        break;
                    }
                    for i in 0..BUFFER_COUNT {
                        let done =
                            unsafe { std::ptr::read_volatile(&headers[i].flags) & WHDR_DONE != 0 };
                        if done {
                            if let Ok(mut s) = synth.lock() {
                                s.render_stereo_i16(&mut pcm_buffers[i]);
                            } else {
                                pcm_buffers[i].fill(0);
                            }
                            let wr = unsafe { waveOutWrite(hwo, &mut headers[i], hdr_size) };
                            if wr != 0 {
                                failed = true;
                                break;
                            }
                        }
                    }
                }

                unsafe {
                    waveOutReset(hwo);
                    for hdr in &mut headers[..prepared] {
                        waveOutUnprepareHeader(hwo, hdr, hdr_size);
                    }
                    waveOutClose(hwo);
                }
            });

            Ok(Self {
                stopping,
                event_addr,
                worker: Some(worker),
            })
        }
    }

    impl Drop for PlatformAudio {
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::Release);
            unsafe {
                SetEvent(self.event_addr as Handle);
            }
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
            if self.event_addr != 0 {
                unsafe {
                    CloseHandle(self.event_addr as Handle);
                }
                self.event_addr = 0;
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::io::Write;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::{self, JoinHandle};

    fn spawn_pcm_sink() -> Result<Child, String> {
        let rate = SAMPLE_RATE.to_string();
        let channels = CHANNELS.to_string();
        let candidates: [(&str, Vec<String>); 3] = [
            (
                "pw-cat",
                vec![
                    "--playback".into(),
                    "--raw".into(),
                    "--rate".into(),
                    rate.clone(),
                    "--channels".into(),
                    channels.clone(),
                    "--format".into(),
                    "s16".into(),
                    "-".into(),
                ],
            ),
            (
                "paplay",
                vec![
                    "--raw".into(),
                    format!("--rate={rate}"),
                    format!("--channels={channels}"),
                    "--format=s16le".into(),
                ],
            ),
            (
                "aplay",
                vec![
                    "-q".into(),
                    "-f".into(),
                    "S16_LE".into(),
                    "-r".into(),
                    rate,
                    "-c".into(),
                    channels,
                    "-t".into(),
                    "raw".into(),
                ],
            ),
        ];
        for (bin, args) in candidates {
            if let Ok(child) = Command::new(bin)
                .args(&args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                return Ok(child);
            }
        }
        Err("未找到可用的系统音频播放程序 (pw-cat / paplay / aplay)".into())
    }

    pub(super) struct PlatformAudio {
        stopping: Arc<AtomicBool>,
        worker: Option<JoinHandle<()>>,
    }

    impl PlatformAudio {
        pub(super) fn start(synth: Arc<Mutex<MidiSynth>>) -> Result<Self, String> {
            let mut child = spawn_pcm_sink()?;
            let Some(mut stdin) = child.stdin.take() else {
                let _ = child.kill();
                let _ = child.wait();
                return Err("音频播放通道不可写".into());
            };
            let stopping = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stopping);
            let worker = thread::spawn(move || {
                let mut pcm = vec![0_i16; BLOCK_FRAMES * CHANNELS];
                let mut bytes = vec![0_u8; pcm.len() * 2];
                while !stop_flag.load(Ordering::Acquire) {
                    if let Ok(mut s) = synth.lock() {
                        s.render_stereo_i16(&mut pcm);
                    } else {
                        pcm.fill(0);
                    }
                    for (dst, &sample) in bytes.chunks_exact_mut(2).zip(pcm.iter()) {
                        dst.copy_from_slice(&sample.to_le_bytes());
                    }
                    if stdin.write_all(&bytes).is_err() {
                        break;
                    }
                }
                drop(stdin);
                let _ = child.kill();
                let _ = child.wait();
            });
            Ok(Self {
                stopping,
                worker: Some(worker),
            })
        }
    }

    impl Drop for PlatformAudio {
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::Release);
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod platform {
    use super::*;

    pub(super) struct PlatformAudio;

    impl PlatformAudio {
        pub(super) fn start(_synth: Arc<Mutex<MidiSynth>>) -> Result<Self, String> {
            Err("当前操作系统暂不支持本机音频输出".into())
        }
    }
}

use platform::PlatformAudio;
