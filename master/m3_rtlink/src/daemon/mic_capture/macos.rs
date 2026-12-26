use super::{AudioInputDevice, AudioSourceKind, MicShared, is_virtual_cable_name};
use rt_shared::sound::{LiveVoiceProcessor, SOUND_PCM_SAMPLE_RATE_HZ};
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

type AudioObjectId = u32;
type AudioQueueRef = *mut c_void;
type AudioQueueBufferRef = *mut AudioQueueBuffer;
type CFStringRef = *const c_void;
type OsStatus = i32;

const AUDIO_OBJECT_SYSTEM_OBJECT: AudioObjectId = 1;
const AUDIO_HARDWARE_PROPERTY_DEVICES: u32 = u32::from_be_bytes(*b"dev#");
const AUDIO_DEVICE_PROPERTY_STREAMS: u32 = u32::from_be_bytes(*b"stm#");
const AUDIO_DEVICE_PROPERTY_NAME: u32 = u32::from_be_bytes(*b"lnam");
const AUDIO_DEVICE_PROPERTY_UID: u32 = u32::from_be_bytes(*b"uid ");
const AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL: u32 = u32::from_be_bytes(*b"glob");
const AUDIO_OBJECT_PROPERTY_SCOPE_INPUT: u32 = u32::from_be_bytes(*b"inpt");
const AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN: u32 = 0;

const AUDIO_FORMAT_LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");
const AUDIO_FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
const AUDIO_FORMAT_FLAG_IS_PACKED: u32 = 1 << 3;
const AUDIO_QUEUE_PROPERTY_CURRENT_DEVICE: u32 = u32::from_be_bytes(*b"aqcd");
const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

const BUFFER_COUNT: usize = 4;
const BLOCK_SAMPLES: usize = 320;

#[repr(C)]
struct AudioObjectPropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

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

type AudioQueueInputCallback = extern "C" fn(
    *mut c_void,
    AudioQueueRef,
    AudioQueueBufferRef,
    *const c_void,
    u32,
    *const c_void,
);

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(
        in_object_id: AudioObjectId,
        in_address: *const AudioObjectPropertyAddress,
        in_qualifier_data_size: u32,
        in_qualifier_data: *const c_void,
        out_data_size: *mut u32,
    ) -> OsStatus;
    fn AudioObjectGetPropertyData(
        in_object_id: AudioObjectId,
        in_address: *const AudioObjectPropertyAddress,
        in_qualifier_data_size: u32,
        in_qualifier_data: *const c_void,
        io_data_size: *mut u32,
        out_data: *mut c_void,
    ) -> OsStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> u8;
    fn CFStringCreateWithCString(
        alloc: *const c_void,
        c_str: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewInput(
        in_format: *const AudioStreamBasicDescription,
        in_callback_proc: AudioQueueInputCallback,
        in_user_data: *mut c_void,
        in_callback_run_loop: *mut c_void,
        in_callback_run_loop_mode: *const c_void,
        in_flags: u32,
        out_aq: *mut AudioQueueRef,
    ) -> OsStatus;
    fn AudioQueueSetProperty(
        in_aq: AudioQueueRef,
        in_id: u32,
        in_data: *const c_void,
        in_data_size: u32,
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

fn cfstring_to_rust(cf: CFStringRef) -> Option<String> {
    if cf.is_null() {
        return None;
    }
    let mut buf = [0 as c_char; 512];
    let ok = unsafe {
        CFStringGetCString(
            cf,
            buf.as_mut_ptr(),
            buf.len() as isize,
            CF_STRING_ENCODING_UTF8,
        )
    };
    unsafe { CFRelease(cf) };
    if ok == 0 {
        return None;
    }
    let s = unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .trim()
        .to_owned();
    (!s.is_empty()).then_some(s)
}

fn device_cfstring_prop(dev_id: AudioObjectId, selector: u32) -> Option<String> {
    let addr = AudioObjectPropertyAddress {
        selector,
        scope: AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
        element: AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
    };
    let mut cf: CFStringRef = ptr::null();
    let mut size = std::mem::size_of::<CFStringRef>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            dev_id,
            &addr,
            0,
            ptr::null(),
            &mut size,
            (&mut cf as *mut CFStringRef).cast(),
        )
    };
    if status != 0 {
        return None;
    }
    cfstring_to_rust(cf)
}

fn device_has_input_streams(dev_id: AudioObjectId) -> bool {
    let addr = AudioObjectPropertyAddress {
        selector: AUDIO_DEVICE_PROPERTY_STREAMS,
        scope: AUDIO_OBJECT_PROPERTY_SCOPE_INPUT,
        element: AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
    };
    let mut size = 0u32;
    let status =
        unsafe { AudioObjectGetPropertyDataSize(dev_id, &addr, 0, ptr::null(), &mut size) };
    status == 0 && size > 0
}

pub(super) fn list_devices() -> Vec<AudioInputDevice> {
    let addr = AudioObjectPropertyAddress {
        selector: AUDIO_HARDWARE_PROPERTY_DEVICES,
        scope: AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
        element: AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
    };
    let mut size = 0u32;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(AUDIO_OBJECT_SYSTEM_OBJECT, &addr, 0, ptr::null(), &mut size)
    };
    if status != 0 || size == 0 {
        return Vec::new();
    }
    let count = (size as usize) / std::mem::size_of::<AudioObjectId>();
    let mut ids = vec![0u32; count];
    let status = unsafe {
        AudioObjectGetPropertyData(
            AUDIO_OBJECT_SYSTEM_OBJECT,
            &addr,
            0,
            ptr::null(),
            &mut size,
            ids.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for dev_id in ids {
        if !device_has_input_streams(dev_id) {
            continue;
        }
        let Some(uid) = device_cfstring_prop(dev_id, AUDIO_DEVICE_PROPERTY_UID) else {
            continue;
        };
        let label =
            device_cfstring_prop(dev_id, AUDIO_DEVICE_PROPERTY_NAME).unwrap_or_else(|| uid.clone());
        let is_virtual = is_virtual_cable_name(&label) || is_virtual_cable_name(&uid);
        out.push(AudioInputDevice {
            id: uid,
            label,
            is_virtual,
        });
    }
    out
}

struct CallbackContext {
    shared: Arc<MicShared>,
    dsp: Mutex<(LiveVoiceProcessor, u64)>,
    stopping: Arc<AtomicBool>,
}

extern "C" fn input_callback(
    user_data: *mut c_void,
    queue: AudioQueueRef,
    buffer: AudioQueueBufferRef,
    _start_time: *const c_void,
    _num_packets: u32,
    _packet_desc: *const c_void,
) {
    if user_data.is_null() || queue.is_null() || buffer.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const CallbackContext) };
    if ctx.stopping.load(Ordering::Acquire) {
        return;
    }
    let buf = unsafe { &*buffer };
    let byte_len = (buf.audio_data_byte_size.min(buf.audio_data_bytes_capacity) as usize) & !3usize;
    let sample_n = byte_len / std::mem::size_of::<f32>();
    if !buf.audio_data.is_null() && sample_n > 0 {
        let raw = unsafe { std::slice::from_raw_parts(buf.audio_data as *const u8, byte_len) };
        let mut samples = Vec::with_capacity(sample_n);
        for chunk in raw.chunks_exact(4) {
            samples.push(f32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        if let Ok(mut guard) = ctx.dsp.try_lock() {
            let (ref mut dsp, ref mut acoustic_seen) = *guard;
            ctx.shared.push_raw_pcm(&samples);
            let mut ulaw = Vec::with_capacity(sample_n);
            dsp.set_tone(ctx.shared.tone());
            ctx.shared.sync_acoustic_comp(dsp, acoustic_seen);
            let lvl = dsp.process_f32(
                &samples,
                SOUND_PCM_SAMPLE_RATE_HZ,
                ctx.shared.gain(),
                ctx.shared.noise_gate(),
                ctx.shared.music_mode(),
                &mut ulaw,
            );
            ctx.shared.push_processed(&ulaw, lvl);
        }
    }
    if !ctx.stopping.load(Ordering::Acquire) {
        unsafe {
            AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null());
        }
    }
}

pub(super) struct PlatformCapture {
    queue: AudioQueueRef,
    stopping: Arc<AtomicBool>,
    ctx_ptr: *mut CallbackContext,
}

unsafe impl Send for PlatformCapture {}

impl PlatformCapture {
    pub(super) fn start(
        source: AudioSourceKind,
        device_id: &str,
        shared: Arc<MicShared>,
    ) -> Result<(Self, String), String> {
        let devices = list_devices();
        let (target_uid, active_label) = match source {
            AudioSourceKind::Loopback | AudioSourceKind::VirtualSpeaker => {
                let picked = if !device_id.trim().is_empty() {
                    devices.iter().find(|d| d.id == device_id)
                } else {
                    devices.iter().find(|d| d.is_virtual)
                };
                if let Some(dev) = picked {
                    (Some(dev.id.clone()), format!("虚拟扬声器 ({})", dev.label))
                } else {
                    return Err(
                        "未检测到 macOS 虚拟音频设备 (如 BlackHole). 请先安装 BlackHole 2ch (brew install blackhole-2ch), 将系统输出切至 BlackHole 2ch 后即可让电机作为独立扬声器播放; 或切换为\"麦克风\"直接收音."
                            .into(),
                    );
                }
            }
            AudioSourceKind::Mic => {
                if let Some(dev) = devices.iter().find(|d| d.id == device_id) {
                    (Some(dev.id.clone()), dev.label.clone())
                } else {
                    (None, "默认麦克风".to_owned())
                }
            }
        };

        let bytes_per_frame = std::mem::size_of::<f32>() as u32;
        let format = AudioStreamBasicDescription {
            sample_rate: f64::from(SOUND_PCM_SAMPLE_RATE_HZ),
            format_id: AUDIO_FORMAT_LINEAR_PCM,
            format_flags: AUDIO_FORMAT_FLAG_IS_FLOAT | AUDIO_FORMAT_FLAG_IS_PACKED,
            bytes_per_packet: bytes_per_frame,
            frames_per_packet: 1,
            bytes_per_frame,
            channels_per_frame: 1,
            bits_per_channel: 32,
            reserved: 0,
        };

        let stopping = Arc::new(AtomicBool::new(false));
        let ctx_box = Box::new(CallbackContext {
            shared,
            dsp: Mutex::new((LiveVoiceProcessor::new(SOUND_PCM_SAMPLE_RATE_HZ), 0)),
            stopping: Arc::clone(&stopping),
        });
        let ctx_ptr = Box::into_raw(ctx_box);

        let mut queue: AudioQueueRef = ptr::null_mut();
        let status = unsafe {
            AudioQueueNewInput(
                &format,
                input_callback,
                ctx_ptr.cast(),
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
            return Err(format!("无法创建 macOS 音频采集队列 (OSStatus {status})"));
        }

        if let Some(uid) = target_uid
            && let Ok(c_uid) = CString::new(uid)
        {
            let cf_uid = unsafe {
                CFStringCreateWithCString(ptr::null(), c_uid.as_ptr(), CF_STRING_ENCODING_UTF8)
            };
            if !cf_uid.is_null() {
                let st = unsafe {
                    AudioQueueSetProperty(
                        queue,
                        AUDIO_QUEUE_PROPERTY_CURRENT_DEVICE,
                        (&cf_uid as *const CFStringRef).cast(),
                        std::mem::size_of::<CFStringRef>() as u32,
                    )
                };
                unsafe { CFRelease(cf_uid) };
                if st != 0 {
                    unsafe {
                        AudioQueueDispose(queue, 1);
                        drop(Box::from_raw(ctx_ptr));
                    }
                    return Err(format!("无法切换到指定 macOS 音频输入设备 (OSStatus {st})"));
                }
            }
        }

        let buf_bytes = (BLOCK_SAMPLES * std::mem::size_of::<f32>()) as u32;
        for _ in 0..BUFFER_COUNT {
            let mut buf: AudioQueueBufferRef = ptr::null_mut();
            let st = unsafe { AudioQueueAllocateBuffer(queue, buf_bytes, &mut buf) };
            if st != 0 || buf.is_null() {
                unsafe {
                    AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err(format!("无法分配 macOS 音频缓冲 (OSStatus {st})"));
            }
            let st = unsafe { AudioQueueEnqueueBuffer(queue, buf, 0, ptr::null()) };
            if st != 0 {
                unsafe {
                    AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err(format!("无法入队 macOS 音频缓冲 (OSStatus {st})"));
            }
        }

        let st = unsafe { AudioQueueStart(queue, ptr::null()) };
        if st != 0 {
            unsafe {
                AudioQueueDispose(queue, 1);
                drop(Box::from_raw(ctx_ptr));
            }
            return Err(format!(
                "无法启动 macOS 音频采集 (请检查系统隐私中的麦克风权限, OSStatus {st})"
            ));
        }

        Ok((
            Self {
                queue,
                stopping,
                ctx_ptr,
            },
            active_label,
        ))
    }
}

impl Drop for PlatformCapture {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        unsafe {
            AudioQueueStop(self.queue, 1);
            AudioQueueDispose(self.queue, 1);
            drop(Box::from_raw(self.ctx_ptr));
        }
    }
}
