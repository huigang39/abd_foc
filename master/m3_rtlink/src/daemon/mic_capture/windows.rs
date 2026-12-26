use super::{AudioInputDevice, AudioSourceKind, MicShared, is_virtual_cable_name};
use rt_shared::sound::{LiveVoiceProcessor, SOUND_PCM_SAMPLE_RATE_HZ};
use std::ffi::c_void;
use std::ptr;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::thread;
use std::time::Duration;

type HWaveIn = *mut c_void;
type Handle = *mut c_void;
type MmResult = u32;
type HResult = i32;

const WAVE_MAPPER: u32 = u32::MAX;
const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const CALLBACK_EVENT: u32 = 0x0005_0000;
const WHDR_DONE: u32 = 0x0000_0001;
const BUFFER_COUNT: usize = 4;
const BLOCK_SAMPLES: usize = 320;

const COINIT_MULTITHREADED: u32 = 0;
const CLSCTX_ALL: u32 = 23;
const E_RENDER: u32 = 0;
const E_CONSOLE: u32 = 0;
const AUDCLNT_SHAREMODE_SHARED: u32 = 0;
const AUDCLNT_STREAMFLAGS_LOOPBACK: u32 = 0x0002_0000;
const AUDCLNT_BUFFERFLAGS_SILENT: u32 = 0x0000_0002;
const S_OK: HResult = 0;
const S_FALSE: HResult = 1;
const RPC_E_CHANGED_MODE: HResult = -2_147_417_850;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
    data1: 0xBCDE_0395,
    data2: 0xE52F,
    data3: 0x467C,
    data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
};
const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
    data1: 0xA956_64D2,
    data2: 0x9614,
    data3: 0x4F35,
    data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
};
const IID_IAUDIO_CLIENT: Guid = Guid {
    data1: 0x1CB9_AD4C,
    data2: 0xDBFA,
    data3: 0x4C32,
    data4: [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2],
};
const IID_IAUDIO_CAPTURE_CLIENT: Guid = Guid {
    data1: 0xC8AD_BD64,
    data2: 0xE71E,
    data3: 0x48A0,
    data4: [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17],
};
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: Guid = Guid {
    data1: 0x0000_0003,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
};
const KSDATAFORMAT_SUBTYPE_PCM: Guid = Guid {
    data1: 0x0000_0001,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
};

#[repr(C, packed)]
struct WaveFormatEx {
    format_tag: u16,
    channels: u16,
    samples_per_sec: u32,
    avg_bytes_per_sec: u32,
    block_align: u16,
    bits_per_sample: u16,
    cb_size: u16,
}

#[repr(C, packed)]
struct WaveFormatExtensible {
    format: WaveFormatEx,
    valid_bits_per_sample: u16,
    channel_mask: u32,
    sub_format: Guid,
}

const _: () = {
    assert!(std::mem::size_of::<WaveFormatEx>() == 18);
    assert!(std::mem::size_of::<WaveFormatExtensible>() == 40);
    assert!(std::mem::offset_of!(WaveFormatExtensible, sub_format) == 24);
};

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

#[repr(C)]
struct WaveInCapsW {
    mid: u16,
    pid: u16,
    driver_version: u32,
    sz_pname: [u16; 32],
    formats: u32,
    channels: u16,
    reserved: u16,
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn waveInGetNumDevs() -> u32;
    fn waveInGetDevCapsW(device_id: usize, pwic: *mut WaveInCapsW, cbwic: u32) -> MmResult;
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

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> HResult;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const Guid,
        p_unk_outer: *mut c_void,
        dw_cls_context: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> HResult;
    fn CoTaskMemFree(pv: *mut c_void);
}

#[inline]
unsafe fn com_vtable(obj: *mut c_void) -> *const *const c_void {
    unsafe { *(obj as *const *const *const c_void) }
}

unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        let f: unsafe extern "system" fn(*mut c_void) -> u32 =
            unsafe { std::mem::transmute(*com_vtable(obj).add(2)) };
        unsafe {
            f(obj);
        }
    }
}

pub(super) fn list_devices() -> Vec<AudioInputDevice> {
    let count = unsafe { waveInGetNumDevs() };
    let mut out = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let mut caps: WaveInCapsW = unsafe { std::mem::zeroed() };
        let res = unsafe {
            waveInGetDevCapsW(
                idx as usize,
                &mut caps,
                std::mem::size_of::<WaveInCapsW>() as u32,
            )
        };
        if res != 0 {
            continue;
        }
        let end = caps
            .sz_pname
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(caps.sz_pname.len());
        let label = String::from_utf16_lossy(&caps.sz_pname[..end])
            .trim()
            .to_owned();
        if label.is_empty() {
            continue;
        }
        let is_virtual = is_virtual_cable_name(&label);
        out.push(AudioInputDevice {
            id: format!("wavein:{idx}"),
            label,
            is_virtual,
        });
    }
    out
}

pub(super) struct PlatformCapture {
    stopping: Arc<AtomicBool>,
    event_addr: Arc<AtomicUsize>,
    worker: Option<thread::JoinHandle<()>>,
}

impl PlatformCapture {
    pub(super) fn start(
        source: AudioSourceKind,
        device_id: &str,
        shared: Arc<MicShared>,
    ) -> Result<(Self, String), String> {
        match source {
            AudioSourceKind::Loopback => Self::start_wasapi_loopback(shared),
            AudioSourceKind::VirtualSpeaker => {
                let devices = list_devices();
                let picked = if !device_id.trim().is_empty() {
                    devices.iter().find(|d| d.id == device_id)
                } else {
                    devices.iter().find(|d| d.is_virtual)
                };
                if let Some(dev) = picked {
                    let idx = dev
                        .id
                        .strip_prefix("wavein:")
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(WAVE_MAPPER);
                    let cap = Self::start_wavein(idx, shared)?;
                    Ok((cap, format!("虚拟扬声器 ({})", dev.label)))
                } else {
                    Err(
                        "未检测到 Windows 虚拟音频线 (如 VB-Cable). 请直接切换到\"系统声音\"免驱播放本机音频, 或安装免费 VB-Cable 后将系统输出设为 CABLE Input."
                            .into(),
                    )
                }
            }
            AudioSourceKind::Mic => {
                let (idx, label) = if device_id.trim().is_empty() {
                    (WAVE_MAPPER, "默认麦克风".to_owned())
                } else {
                    let devices = list_devices();
                    if let Some(dev) = devices.iter().find(|d| d.id == device_id) {
                        let idx = dev
                            .id
                            .strip_prefix("wavein:")
                            .and_then(|s| s.parse::<u32>().ok())
                            .unwrap_or(WAVE_MAPPER);
                        (idx, dev.label.clone())
                    } else {
                        (WAVE_MAPPER, "默认麦克风".to_owned())
                    }
                };
                let cap = Self::start_wavein(idx, shared)?;
                Ok((cap, label))
            }
        }
    }

    fn start_wasapi_loopback(shared: Arc<MicShared>) -> Result<(Self, String), String> {
        let stopping = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stopping);
        let event_addr = Arc::new(AtomicUsize::new(0));

        let worker = thread::spawn(move || {
            let co_hr = unsafe { CoInitializeEx(ptr::null_mut(), COINIT_MULTITHREADED) };
            let should_uninit = co_hr == S_OK || co_hr == S_FALSE;
            if co_hr < 0 && co_hr != RPC_E_CHANGED_MODE {
                shared.set_error(format!("COM 初始化失败 (0x{:08X})", co_hr as u32));
                return;
            }

            let run = || -> Result<(), String> {
                let mut enumerator: *mut c_void = ptr::null_mut();
                let hr = unsafe {
                    CoCreateInstance(
                        &CLSID_MM_DEVICE_ENUMERATOR,
                        ptr::null_mut(),
                        CLSCTX_ALL,
                        &IID_IMM_DEVICE_ENUMERATOR,
                        &mut enumerator,
                    )
                };
                if hr < 0 || enumerator.is_null() {
                    return Err(format!("无法创建 Windows 音频枚举器 (0x{:08X})", hr as u32));
                }

                let mut device: *mut c_void = ptr::null_mut();
                let get_default: unsafe extern "system" fn(
                    *mut c_void,
                    u32,
                    u32,
                    *mut *mut c_void,
                ) -> HResult = unsafe { std::mem::transmute(*com_vtable(enumerator).add(4)) };
                let hr = unsafe { get_default(enumerator, E_RENDER, E_CONSOLE, &mut device) };
                unsafe { com_release(enumerator) };
                if hr < 0 || device.is_null() {
                    return Err(format!("未找到 Windows 默认播放设备 (0x{:08X})", hr as u32));
                }

                let mut audio_client: *mut c_void = ptr::null_mut();
                let activate: unsafe extern "system" fn(
                    *mut c_void,
                    *const Guid,
                    u32,
                    *mut c_void,
                    *mut *mut c_void,
                ) -> HResult = unsafe { std::mem::transmute(*com_vtable(device).add(3)) };
                let hr = unsafe {
                    activate(
                        device,
                        &IID_IAUDIO_CLIENT,
                        CLSCTX_ALL,
                        ptr::null_mut(),
                        &mut audio_client,
                    )
                };
                unsafe { com_release(device) };
                if hr < 0 || audio_client.is_null() {
                    return Err(format!("无法激活 WASAPI 音频客户端 (0x{:08X})", hr as u32));
                }

                let mut mix_fmt_ptr: *mut WaveFormatEx = ptr::null_mut();
                let get_mix: unsafe extern "system" fn(
                    *mut c_void,
                    *mut *mut WaveFormatEx,
                ) -> HResult = unsafe { std::mem::transmute(*com_vtable(audio_client).add(8)) };
                let hr = unsafe { get_mix(audio_client, &mut mix_fmt_ptr) };
                if hr < 0 || mix_fmt_ptr.is_null() {
                    unsafe { com_release(audio_client) };
                    return Err(format!("无法读取系统音频混音格式 (0x{:08X})", hr as u32));
                }

                let (src_rate, channels, is_float, bits_per_sample) = unsafe {
                    let format_tag = ptr::addr_of!((*mix_fmt_ptr).format_tag).read_unaligned();
                    let cb_size = ptr::addr_of!((*mix_fmt_ptr).cb_size).read_unaligned();
                    let samples_per_sec =
                        ptr::addr_of!((*mix_fmt_ptr).samples_per_sec).read_unaligned();
                    let ch = ptr::addr_of!((*mix_fmt_ptr).channels).read_unaligned();
                    let bits = ptr::addr_of!((*mix_fmt_ptr).bits_per_sample).read_unaligned();
                    let sub_format = if format_tag == WAVE_FORMAT_EXTENSIBLE && cb_size >= 22 {
                        let ext = mix_fmt_ptr as *const WaveFormatExtensible;
                        Some(ptr::addr_of!((*ext).sub_format).read_unaligned())
                    } else {
                        None
                    };
                    let is_float = format_tag == WAVE_FORMAT_IEEE_FLOAT
                        || sub_format == Some(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT);
                    let is_pcm = format_tag == WAVE_FORMAT_PCM
                        || sub_format == Some(KSDATAFORMAT_SUBTYPE_PCM);
                    if !is_float && !is_pcm {
                        CoTaskMemFree(mix_fmt_ptr as *mut c_void);
                        com_release(audio_client);
                        return Err(format!("不支持的系统音频格式 (tag=0x{format_tag:04X})"));
                    }
                    (samples_per_sec, usize::from(ch.max(1)), is_float, bits)
                };

                let initialize: unsafe extern "system" fn(
                    *mut c_void,
                    u32,
                    u32,
                    i64,
                    i64,
                    *const WaveFormatEx,
                    *const Guid,
                ) -> HResult = unsafe { std::mem::transmute(*com_vtable(audio_client).add(3)) };
                let hr = unsafe {
                    initialize(
                        audio_client,
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_LOOPBACK,
                        1_000_000,
                        0,
                        mix_fmt_ptr,
                        ptr::null(),
                    )
                };
                unsafe { CoTaskMemFree(mix_fmt_ptr as *mut c_void) };
                if hr < 0 {
                    unsafe { com_release(audio_client) };
                    return Err(format!("WASAPI 环回初始化失败 (0x{:08X})", hr as u32));
                }

                let mut capture_client: *mut c_void = ptr::null_mut();
                let get_service: unsafe extern "system" fn(
                    *mut c_void,
                    *const Guid,
                    *mut *mut c_void,
                ) -> HResult = unsafe { std::mem::transmute(*com_vtable(audio_client).add(14)) };
                let hr = unsafe {
                    get_service(
                        audio_client,
                        &IID_IAUDIO_CAPTURE_CLIENT,
                        &mut capture_client,
                    )
                };
                if hr < 0 || capture_client.is_null() {
                    unsafe { com_release(audio_client) };
                    return Err(format!("无法获取 WASAPI 采集接口 (0x{:08X})", hr as u32));
                }

                let start_fn: unsafe extern "system" fn(*mut c_void) -> HResult =
                    unsafe { std::mem::transmute(*com_vtable(audio_client).add(10)) };
                let stop_fn: unsafe extern "system" fn(*mut c_void) -> HResult =
                    unsafe { std::mem::transmute(*com_vtable(audio_client).add(11)) };
                let hr = unsafe { start_fn(audio_client) };
                if hr < 0 {
                    unsafe {
                        com_release(capture_client);
                        com_release(audio_client);
                    }
                    return Err(format!("启动 WASAPI 环回采集失败 (0x{:08X})", hr as u32));
                }

                let get_next_pkt: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult =
                    unsafe { std::mem::transmute(*com_vtable(capture_client).add(5)) };
                let get_buf: unsafe extern "system" fn(
                    *mut c_void,
                    *mut *const u8,
                    *mut u32,
                    *mut u32,
                    *mut u64,
                    *mut u64,
                ) -> HResult = unsafe { std::mem::transmute(*com_vtable(capture_client).add(3)) };
                let rel_buf: unsafe extern "system" fn(*mut c_void, u32) -> HResult =
                    unsafe { std::mem::transmute(*com_vtable(capture_client).add(4)) };

                let mut dsp = LiveVoiceProcessor::new(SOUND_PCM_SAMPLE_RATE_HZ);
                let mut acoustic_seen = 0u64;
                let mut mono_scratch = Vec::with_capacity(2048);
                let mut ulaw_scratch = Vec::with_capacity(1024);
                let silent_10ms = vec![0.0f32; (SOUND_PCM_SAMPLE_RATE_HZ / 100) as usize];

                while !stop_flag.load(Ordering::Acquire) {
                    let mut pkt_frames = 0u32;
                    let hr = unsafe { get_next_pkt(capture_client, &mut pkt_frames) };
                    if hr < 0 {
                        break;
                    }
                    if pkt_frames == 0 {
                        if shared.available() < 640 {
                            ulaw_scratch.clear();
                            dsp.set_tone(shared.tone());
                            shared.sync_acoustic_comp(&mut dsp, &mut acoustic_seen);
                            let lvl = dsp.process_f32(
                                &silent_10ms,
                                SOUND_PCM_SAMPLE_RATE_HZ,
                                shared.gain(),
                                shared.noise_gate(),
                                shared.music_mode(),
                                &mut ulaw_scratch,
                            );
                            shared.push_processed(&ulaw_scratch, lvl);
                        }
                        thread::sleep(Duration::from_millis(8));
                        continue;
                    }

                    while pkt_frames > 0 && !stop_flag.load(Ordering::Acquire) {
                        let mut data_ptr: *const u8 = ptr::null();
                        let mut num_frames = 0u32;
                        let mut flags = 0u32;
                        let mut dev_pos = 0u64;
                        let mut qpc_pos = 0u64;
                        let hr = unsafe {
                            get_buf(
                                capture_client,
                                &mut data_ptr,
                                &mut num_frames,
                                &mut flags,
                                &mut dev_pos,
                                &mut qpc_pos,
                            )
                        };
                        if hr < 0 {
                            break;
                        }
                        struct CaptureReleaseGuard {
                            client: *mut c_void,
                            frames: u32,
                            release: unsafe extern "system" fn(*mut c_void, u32) -> HResult,
                        }
                        impl Drop for CaptureReleaseGuard {
                            fn drop(&mut self) {
                                unsafe {
                                    let _ = (self.release)(self.client, self.frames);
                                }
                            }
                        }
                        let _release_guard = CaptureReleaseGuard {
                            client: capture_client,
                            frames: num_frames,
                            release: rel_buf,
                        };
                        let frames = num_frames as usize;
                        if frames > 0 {
                            mono_scratch.clear();
                            if (flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0 || data_ptr.is_null() {
                                mono_scratch.resize(frames, 0.0);
                            } else if is_float && bits_per_sample == 32 {
                                let Some(total_bytes) =
                                    frames.checked_mul(channels).and_then(|n| n.checked_mul(4))
                                else {
                                    break;
                                };
                                let raw =
                                    unsafe { std::slice::from_raw_parts(data_ptr, total_bytes) };
                                let inv = 1.0 / channels as f32;
                                for frame_bytes in raw.chunks_exact(channels * 4) {
                                    let mut sum = 0.0_f32;
                                    for sample in frame_bytes.as_chunks::<4>().0 {
                                        sum += f32::from_ne_bytes([
                                            sample[0], sample[1], sample[2], sample[3],
                                        ]);
                                    }
                                    mono_scratch.push(sum * inv);
                                }
                            } else if !is_float && bits_per_sample == 16 {
                                let Some(total_bytes) =
                                    frames.checked_mul(channels).and_then(|n| n.checked_mul(2))
                                else {
                                    break;
                                };
                                let raw =
                                    unsafe { std::slice::from_raw_parts(data_ptr, total_bytes) };
                                let inv = 1.0 / (channels as f32 * 32768.0);
                                for frame_bytes in raw.chunks_exact(channels * 2) {
                                    let mut sum = 0.0_f32;
                                    for sample in frame_bytes.as_chunks::<2>().0 {
                                        sum +=
                                            f32::from(i16::from_ne_bytes([sample[0], sample[1]]));
                                    }
                                    mono_scratch.push(sum * inv);
                                }
                            } else if !is_float && bits_per_sample == 32 {
                                let Some(total_bytes) =
                                    frames.checked_mul(channels).and_then(|n| n.checked_mul(4))
                                else {
                                    break;
                                };
                                let raw =
                                    unsafe { std::slice::from_raw_parts(data_ptr, total_bytes) };
                                let inv = 1.0 / (channels as f32 * 2_147_483_648.0);
                                for frame_bytes in raw.chunks_exact(channels * 4) {
                                    let mut sum = 0.0_f32;
                                    for sample in frame_bytes.as_chunks::<4>().0 {
                                        sum += i32::from_ne_bytes([
                                            sample[0], sample[1], sample[2], sample[3],
                                        ]) as f32;
                                    }
                                    mono_scratch.push(sum * inv);
                                }
                            }
                            if !mono_scratch.is_empty() {
                                ulaw_scratch.clear();
                                dsp.set_tone(shared.tone());
                                shared.sync_acoustic_comp(&mut dsp, &mut acoustic_seen);
                                let lvl = dsp.process_f32(
                                    &mono_scratch,
                                    src_rate,
                                    shared.gain(),
                                    shared.noise_gate(),
                                    shared.music_mode(),
                                    &mut ulaw_scratch,
                                );
                                shared.push_processed(&ulaw_scratch, lvl);
                            }
                        }
                        drop(_release_guard);
                        pkt_frames = 0;
                        if unsafe { get_next_pkt(capture_client, &mut pkt_frames) } < 0 {
                            break;
                        }
                    }
                }

                unsafe {
                    let _ = stop_fn(audio_client);
                    com_release(capture_client);
                    com_release(audio_client);
                }
                Ok(())
            };

            if let Err(err) = run() {
                shared.set_error(err);
            }
            if should_uninit {
                unsafe { CoUninitialize() };
            }
        });

        Ok((
            Self {
                stopping,
                event_addr,
                worker: Some(worker),
            },
            "系统扬声器 (WASAPI 环回)".to_owned(),
        ))
    }

    fn start_wavein(device_id: u32, shared: Arc<MicShared>) -> Result<Self, String> {
        let stopping = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stopping);
        let event_addr = Arc::new(AtomicUsize::new(0));
        let event_slot = Arc::clone(&event_addr);

        let worker = thread::spawn(move || {
            let devs = unsafe { waveInGetNumDevs() };
            if devs == 0 {
                shared.set_error("未检测到可用的麦克风输入设备".into());
                return;
            }
            let event = unsafe { CreateEventW(ptr::null_mut(), 0, 0, ptr::null()) };
            if event.is_null() {
                shared.set_error("无法创建音频采集事件".into());
                return;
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
                    device_id,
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
                shared.set_error(format!("无法打开 Windows 音频输入设备 (错误码 {open_res})"));
                return;
            }
            event_slot.store(event as usize, Ordering::Release);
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
            let mut prepared = 0usize;
            let mut setup_err: Option<String> = None;
            for hdr in &mut headers {
                let res = unsafe { waveInPrepareHeader(hwi, hdr, hdr_size) };
                if res != 0 {
                    setup_err = Some(format!("准备音频输入缓冲失败 (错误码 {res})"));
                    break;
                }
                prepared += 1;
                let res = unsafe { waveInAddBuffer(hwi, hdr, hdr_size) };
                if res != 0 {
                    setup_err = Some(format!("提交音频输入缓冲失败 (错误码 {res})"));
                    break;
                }
            }
            if setup_err.is_none() {
                let res = unsafe { waveInStart(hwi) };
                if res != 0 {
                    setup_err = Some(format!("启动 Windows 音频输入失败 (错误码 {res})"));
                }
            }
            if let Some(err) = setup_err {
                unsafe {
                    waveInReset(hwi);
                    for hdr in &mut headers[..prepared] {
                        waveInUnprepareHeader(hwi, hdr, hdr_size);
                    }
                    waveInClose(hwi);
                }
                shared.set_error(err);
                return;
            }

            let mut dsp = LiveVoiceProcessor::new(SOUND_PCM_SAMPLE_RATE_HZ);
            let mut acoustic_seen = 0u64;
            let mut mono_scratch = Vec::with_capacity(BLOCK_SAMPLES);
            let mut ulaw_scratch = Vec::with_capacity(BLOCK_SAMPLES);

            while !stop_flag.load(Ordering::Acquire) {
                unsafe {
                    WaitForSingleObject(event, 40);
                }
                if stop_flag.load(Ordering::Acquire) {
                    break;
                }
                for i in 0..BUFFER_COUNT {
                    let done =
                        unsafe { std::ptr::read_volatile(&headers[i].flags) & WHDR_DONE != 0 };
                    if !done {
                        continue;
                    }
                    let recorded_bytes =
                        unsafe { std::ptr::read_volatile(&headers[i].bytes_recorded) as usize };
                    let sample_n = (recorded_bytes / 2).min(pcm_buffers[i].len());
                    if sample_n > 0 {
                        mono_scratch.clear();
                        mono_scratch.extend(
                            pcm_buffers[i][..sample_n]
                                .iter()
                                .map(|&s| f32::from(s) * (1.0 / 32768.0)),
                        );
                        shared.push_raw_pcm(&mono_scratch);
                        ulaw_scratch.clear();
                        dsp.set_tone(shared.tone());
                        shared.sync_acoustic_comp(&mut dsp, &mut acoustic_seen);
                        let level = dsp.process_f32(
                            &mono_scratch,
                            SOUND_PCM_SAMPLE_RATE_HZ,
                            shared.gain(),
                            shared.noise_gate(),
                            shared.music_mode(),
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
            }
        });

        Ok(Self {
            stopping,
            event_addr,
            worker: Some(worker),
        })
    }
}

impl Drop for PlatformCapture {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        let ev = self.event_addr.load(Ordering::Acquire);
        if ev != 0 {
            unsafe {
                SetEvent(ev as Handle);
            }
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let ev = self.event_addr.swap(0, Ordering::AcqRel);
        if ev != 0 {
            unsafe {
                CloseHandle(ev as Handle);
            }
        }
    }
}
