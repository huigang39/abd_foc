use crate::contracts::SampleChannelMeta;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};
use std::time::{Duration, Instant};

const SHM_RING_MAGIC: u64 = 0x5254_5348_4D52_4E47;
const SHM_TELEM_MAGIC: u64 = 0x5254_5348_4D54_4C4D;
pub const SHM_CMD_MAGIC: u64 = 0x5254_5348_4D43_4D44;
pub const SHM_VERSION: u32 = 2;

const RING_HEADER_BYTES: usize = 16384;
const RING_META_OFFSET: usize = 256;
const RING_META_CAP: usize = RING_HEADER_BYTES - RING_META_OFFSET;
pub const DEFAULT_SHM_RING_ROWS: usize = 131_072;
pub const DEFAULT_SHM_MAX_STRIDE: usize = 128;
const MAX_SHM_RING_ROWS: usize = 1_048_576;
const MAX_SHM_STRIDE: usize = 512;

const TELEM_HEADER_BYTES: usize = 128;
pub const DEFAULT_SHM_TELEM_PAYLOAD_CAP: usize = 256 * 1024;

pub const CMD_HEADER_BYTES: usize = 256;
pub const DEFAULT_SHM_CMD_PROGRESS_CAP: usize = 4096;
pub const DEFAULT_SHM_CMD_REQ_CAP: usize = 8 * 1024 * 1024;
pub const DEFAULT_SHM_CMD_RESP_CAP: usize = 16 * 1024 * 1024;
pub const CMD_STATE_IDLE: u32 = 0;
pub const CMD_STATE_READY: u32 = 1;
pub const CMD_STATE_RUNNING: u32 = 2;
pub const CMD_STATE_DONE: u32 = 3;
pub const CMD_CAP_BINARY_SAMPLES: u32 = 1;
const BINARY_SAMPLE_MAGIC: &[u8; 8] = b"RTSMPB01";
const BINARY_SAMPLE_HEADER_BYTES: usize = 32;

pub trait SampleSink: Send + Sync + 'static {
    fn ingest_rows(
        &self,
        channel_version: u64,
        seq: u64,
        channels: Option<&[SampleChannelMeta]>,
        row_stride: usize,
        flat_rows: &[f64],
    ) -> Result<(), String>;

    fn dispatch_action(&self, action: &str, params: serde_json::Value);
}

struct RawMapping {
    ptr: NonNull<u8>,
    len: usize,
    _file: File,
}

unsafe impl Send for RawMapping {}
unsafe impl Sync for RawMapping {}

impl RawMapping {
    fn open_or_create(path: &Path, size: usize, create: bool) -> Result<Self, String> {
        Self::open_with_mode(path, size, create, create)
    }

    fn open_with_mode(
        path: &Path,
        size: usize,
        create: bool,
        writable: bool,
    ) -> Result<Self, String> {
        if size == 0 {
            return Err("共享内存大小不能为 0".into());
        }
        if create && let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let file = if create {
            let mut opts = OpenOptions::new();
            opts.read(true).write(true).create(true).truncate(false);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(0x0000_0001 | 0x0000_0002 | 0x0000_0004);
            }
            let f = opts
                .open(path)
                .map_err(|e| format!("创建共享内存文件失败: {e}"))?;
            let cur_len = f.metadata().map(|m| m.len() as usize).unwrap_or(0);
            if cur_len < size {
                f.set_len(size as u64)
                    .map_err(|e| format!("扩展共享内存文件失败: {e}"))?;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o666));
            }
            f
        } else {
            let mut opts = OpenOptions::new();
            opts.read(true).write(writable);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(0x0000_0001 | 0x0000_0002 | 0x0000_0004);
            }
            let f = opts
                .open(path)
                .map_err(|e| format!("打开共享内存文件失败: {e}"))?;
            let cur_len = f.metadata().map(|m| m.len() as usize).unwrap_or(0);
            if cur_len < size {
                return Err("共享内存文件尚未就绪".into());
            }
            f
        };

        let ptr = map_file_region(&file, size, create || writable)?;
        Ok(Self {
            ptr,
            len: size,
            _file: file,
        })
    }

    #[inline]
    fn as_ptr(&self) -> *mut u8 {
        self.ptr.as_ptr()
    }
}

impl Drop for RawMapping {
    fn drop(&mut self) {
        unmap_file_region(self.ptr, self.len);
    }
}

#[cfg(windows)]
fn map_file_region(file: &File, size: usize, writable: bool) -> Result<NonNull<u8>, String> {
    use std::os::windows::io::AsRawHandle;
    const PAGE_READONLY: u32 = 0x02;
    const PAGE_READWRITE: u32 = 0x04;
    const FILE_MAP_READ: u32 = 0x0004;
    const FILE_MAP_WRITE: u32 = 0x0002;

    let protect = if writable {
        PAGE_READWRITE
    } else {
        PAGE_READONLY
    };
    let access = if writable {
        FILE_MAP_READ | FILE_MAP_WRITE
    } else {
        FILE_MAP_READ
    };
    let high = ((size as u64) >> 32) as u32;
    let low = (size as u64 & 0xFFFF_FFFF) as u32;
    unsafe {
        let mapping = CreateFileMappingW(
            file.as_raw_handle() as *mut std::ffi::c_void,
            std::ptr::null(),
            protect,
            high,
            low,
            std::ptr::null(),
        );
        if mapping.is_null() {
            return Err("创建共享内存映射句柄失败".into());
        }
        let view = MapViewOfFile(mapping, access, 0, 0, size);
        let _ = CloseHandle(mapping);
        NonNull::new(view.cast::<u8>()).ok_or_else(|| "映射共享内存视图失败".into())
    }
}

#[cfg(windows)]
fn unmap_file_region(ptr: NonNull<u8>, _len: usize) {
    unsafe {
        let _ = UnmapViewOfFile(ptr.as_ptr().cast());
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileMappingW(
        file: *mut std::ffi::c_void,
        attributes: *const std::ffi::c_void,
        protect: u32,
        max_size_high: u32,
        max_size_low: u32,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn MapViewOfFile(
        mapping: *mut std::ffi::c_void,
        desired_access: u32,
        offset_high: u32,
        offset_low: u32,
        bytes_to_map: usize,
    ) -> *mut std::ffi::c_void;
    fn UnmapViewOfFile(base_addr: *const std::ffi::c_void) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn CreateEventW(
        event_attributes: *const std::ffi::c_void,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn OpenEventW(
        desired_access: u32,
        inherit_handle: i32,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn SetEvent(handle: *mut std::ffi::c_void) -> i32;
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, milliseconds: u32) -> u32;
    fn OpenProcess(
        desired_access: u32,
        inherit_handle: i32,
        process_id: u32,
    ) -> *mut std::ffi::c_void;
    fn GetExitCodeProcess(process: *mut std::ffi::c_void, exit_code: *mut u32) -> i32;
    fn GetLastError() -> u32;
}

#[cfg(unix)]
fn map_file_region(file: &File, size: usize, writable: bool) -> Result<NonNull<u8>, String> {
    use std::os::fd::AsRawFd;
    const PROT_READ: i32 = 1;
    const PROT_WRITE: i32 = 2;
    const MAP_SHARED: i32 = 1;

    let prot = if writable {
        PROT_READ | PROT_WRITE
    } else {
        PROT_READ
    };
    unsafe {
        let addr = mmap(
            std::ptr::null_mut(),
            size,
            prot,
            MAP_SHARED,
            file.as_raw_fd(),
            0,
        );
        if addr == usize::MAX as *mut std::ffi::c_void || addr.is_null() {
            return Err("映射共享内存失败".into());
        }
        NonNull::new(addr.cast::<u8>()).ok_or_else(|| "共享内存映射返回空指针".into())
    }
}

#[cfg(unix)]
fn unmap_file_region(ptr: NonNull<u8>, len: usize) {
    unsafe {
        let _ = munmap(ptr.as_ptr().cast(), len);
    }
}

#[cfg(unix)]
unsafe extern "C" {
    fn mmap(
        addr: *mut std::ffi::c_void,
        len: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut std::ffi::c_void;
    fn munmap(addr: *mut std::ffi::c_void, len: usize) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}

#[repr(C)]
struct RingHeader {
    magic: AtomicU64,
    version: AtomicU32,
    capacity_rows: AtomicU32,
    max_stride: AtomicU32,
    producer_pid: AtomicU32,
    reserve_seq: AtomicU64,
    write_seq: AtomicU64,
    clear_seq: AtomicU64,
    ui_revision: AtomicU64,
    channel_version: AtomicU64,
    row_stride: AtomicU32,
    meta_len: AtomicU32,
    meta_seq: AtomicU64,
}

pub struct ShmSampleRingWriter {
    path: PathBuf,
    map: Option<RawMapping>,
    capacity_rows: usize,
    max_stride: usize,
}

#[derive(Debug, Clone)]
pub struct ShmSampleRead {
    pub seq: u64,
    pub clear_seq: u64,
    pub ui_revision: u64,
    pub channel_version: u64,
    pub row_stride: usize,
    pub truncated: bool,
    pub reset: bool,
    pub channels: Option<Vec<SampleChannelMeta>>,
    pub flat_rows: Vec<f64>,
}

pub struct ShmSampleRingReader {
    path: PathBuf,
    map: RawMapping,
    capacity_rows: usize,
    max_stride: usize,
    seen_channel_version: u64,
    seen_clear_seq: Option<u64>,
}

fn ring_total_bytes(capacity_rows: usize, max_stride: usize) -> Result<usize, String> {
    if capacity_rows == 0
        || max_stride < 2
        || capacity_rows > MAX_SHM_RING_ROWS
        || max_stride > MAX_SHM_STRIDE
    {
        return Err("共享内存采样环几何参数无效".into());
    }
    capacity_rows
        .checked_mul(max_stride)
        .and_then(|slots| slots.checked_mul(std::mem::size_of::<u64>()))
        .and_then(|data| data.checked_add(RING_HEADER_BYTES))
        .ok_or_else(|| "共享内存采样环容量溢出".into())
}

#[inline]
fn slot_index(seq: u64, capacity_rows: usize) -> usize {
    if capacity_rows.is_power_of_two() {
        (seq as usize) & (capacity_rows - 1)
    } else {
        (seq % (capacity_rows as u64)) as usize
    }
}

impl ShmSampleRingWriter {
    pub fn create(path: PathBuf, capacity_rows: usize, max_stride: usize) -> Result<Self, String> {
        let cap = capacity_rows.clamp(64, MAX_SHM_RING_ROWS);
        let stride_cap = max_stride.clamp(2, MAX_SHM_STRIDE);
        let total = ring_total_bytes(cap, stride_cap)?;
        let map = RawMapping::open_or_create(&path, total, true)?;
        let hdr = unsafe { &*(map.as_ptr() as *const RingHeader) };
        hdr.magic.store(0, Ordering::Release);
        hdr.version.store(SHM_VERSION, Ordering::Relaxed);
        hdr.capacity_rows.store(cap as u32, Ordering::Relaxed);
        hdr.max_stride.store(stride_cap as u32, Ordering::Relaxed);
        hdr.producer_pid
            .store(std::process::id(), Ordering::Relaxed);
        hdr.reserve_seq.store(0, Ordering::Relaxed);
        hdr.write_seq.store(0, Ordering::Relaxed);
        hdr.clear_seq.store(0, Ordering::Relaxed);
        hdr.ui_revision.store(1, Ordering::Relaxed);
        hdr.channel_version.store(0, Ordering::Relaxed);
        hdr.row_stride.store(0, Ordering::Relaxed);
        hdr.meta_len.store(0, Ordering::Relaxed);
        hdr.meta_seq.store(2, Ordering::Relaxed);
        fence(Ordering::Release);
        hdr.magic.store(SHM_RING_MAGIC, Ordering::Release);
        Ok(Self {
            path,
            map: Some(map),
            capacity_rows: cap,
            max_stride: stride_cap,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[inline]
    fn raw_ptr(&self) -> *mut u8 {
        self.map
            .as_ref()
            .expect("shared memory ring mapping active")
            .as_ptr()
    }

    #[inline]
    fn header(&self) -> &RingHeader {
        unsafe { &*(self.raw_ptr() as *const RingHeader) }
    }

    #[inline]
    fn data_slots(&self) -> &[AtomicU64] {
        let ptr = unsafe { self.raw_ptr().add(RING_HEADER_BYTES) as *const AtomicU64 };
        unsafe { std::slice::from_raw_parts(ptr, self.capacity_rows * self.max_stride) }
    }

    pub fn set_ui_revision(&self, ui_revision: u64) {
        self.header()
            .ui_revision
            .store(ui_revision, Ordering::Release);
    }

    pub fn reset(&self, clear_seq: u64, ui_revision: u64) {
        let hdr = self.header();
        hdr.reserve_seq.store(u64::MAX / 2, Ordering::Release);
        fence(Ordering::AcqRel);
        hdr.write_seq.store(0, Ordering::Relaxed);
        hdr.clear_seq.store(clear_seq, Ordering::Relaxed);
        hdr.ui_revision.store(ui_revision, Ordering::Relaxed);
        fence(Ordering::Release);
        hdr.reserve_seq.store(0, Ordering::Release);
    }

    pub fn update_channels(
        &mut self,
        channel_version: u64,
        ui_revision: u64,
        channels: &[SampleChannelMeta],
    ) {
        let stride = 1 + channels.len();
        let hdr = self.header();
        if stride > self.max_stride {
            hdr.row_stride.store(stride as u32, Ordering::Release);
            return;
        }
        let Ok(encoded) = serde_json::to_vec(channels) else {
            return;
        };
        if encoded.len() > RING_META_CAP {
            hdr.row_stride
                .store((self.max_stride + 1) as u32, Ordering::Release);
            return;
        }
        let next_odd = (hdr.meta_seq.load(Ordering::Relaxed) | 1).wrapping_add(2);
        hdr.meta_seq.store(next_odd, Ordering::Release);
        fence(Ordering::AcqRel);
        unsafe {
            let dst = self.raw_ptr().add(RING_META_OFFSET);
            std::ptr::copy_nonoverlapping(encoded.as_ptr(), dst, encoded.len());
        }
        hdr.meta_len.store(encoded.len() as u32, Ordering::Relaxed);
        hdr.row_stride.store(stride as u32, Ordering::Relaxed);
        hdr.channel_version
            .store(channel_version, Ordering::Relaxed);
        hdr.ui_revision.store(ui_revision, Ordering::Relaxed);
        fence(Ordering::Release);
        hdr.meta_seq
            .store(next_odd.wrapping_add(1), Ordering::Release);
    }

    pub fn push_row(
        &mut self,
        t_s: f64,
        total_channels: usize,
        columns_1based: &[usize],
        values: &[f64],
        sample_seq: u64,
        clear_seq: u64,
        ui_revision: u64,
    ) {
        let stride = 1 + total_channels;
        if stride < 2 || sample_seq == 0 {
            return;
        }
        let hdr = self.header();
        if stride > self.max_stride {
            hdr.row_stride.store(stride as u32, Ordering::Release);
            return;
        }
        hdr.reserve_seq.store(sample_seq, Ordering::Release);
        fence(Ordering::AcqRel);
        if hdr.row_stride.load(Ordering::Relaxed) as usize != stride {
            hdr.row_stride.store(stride as u32, Ordering::Relaxed);
        }
        let slot_idx = slot_index(sample_seq - 1, self.capacity_rows);
        let base = slot_idx * self.max_stride;
        let slots = self.data_slots();
        slots[base].store(t_s.to_bits(), Ordering::Relaxed);
        if columns_1based.len() == total_channels
            && columns_1based
                .iter()
                .enumerate()
                .all(|(idx, &col_1)| col_1 == idx + 1)
            && values.len() >= total_channels
        {
            for (c, &val) in values[..total_channels].iter().enumerate() {
                slots[base + 1 + c].store(val.to_bits(), Ordering::Relaxed);
            }
        } else {
            let nan_bits = f64::NAN.to_bits();
            for c in 1..stride {
                slots[base + c].store(nan_bits, Ordering::Relaxed);
            }
            for (&col_1, &val) in columns_1based.iter().zip(values.iter()) {
                if col_1 >= 1 && col_1 < stride {
                    slots[base + col_1].store(val.to_bits(), Ordering::Relaxed);
                }
            }
        }
        hdr.clear_seq.store(clear_seq, Ordering::Relaxed);
        hdr.ui_revision.store(ui_revision, Ordering::Relaxed);
        fence(Ordering::Release);
        hdr.write_seq.store(sample_seq, Ordering::Release);
    }

    pub fn push_flat_rows(
        &mut self,
        flat_rows: &[f64],
        stride: usize,
        end_sample_seq: u64,
        clear_seq: u64,
        ui_revision: u64,
    ) {
        if stride < 2 || flat_rows.is_empty() {
            return;
        }
        let hdr = self.header();
        if stride > self.max_stride {
            hdr.row_stride.store(stride as u32, Ordering::Release);
            return;
        }
        let nrows = flat_rows.len() / stride;
        if nrows == 0 {
            return;
        }
        hdr.reserve_seq.store(end_sample_seq, Ordering::Release);
        fence(Ordering::AcqRel);
        if hdr.row_stride.load(Ordering::Relaxed) as usize != stride {
            hdr.row_stride.store(stride as u32, Ordering::Relaxed);
        }
        let start_seq = end_sample_seq.saturating_sub(nrows as u64);
        let slots = self.data_slots();
        let skip = nrows.saturating_sub(self.capacity_rows);
        for r in skip..nrows {
            let row_seq = start_seq + r as u64;
            let slot_idx = slot_index(row_seq, self.capacity_rows);
            let dst_base = slot_idx * self.max_stride;
            let src = &flat_rows[r * stride..(r + 1) * stride];
            for (c, &v) in src.iter().enumerate() {
                slots[dst_base + c].store(v.to_bits(), Ordering::Relaxed);
            }
        }
        hdr.clear_seq.store(clear_seq, Ordering::Relaxed);
        hdr.ui_revision.store(ui_revision, Ordering::Relaxed);
        fence(Ordering::Release);
        hdr.write_seq.store(end_sample_seq, Ordering::Release);
    }
}

impl Drop for ShmSampleRingWriter {
    fn drop(&mut self) {
        if self.map.is_some() {
            self.header().magic.store(0, Ordering::Release);
        }
        self.map = None;
        let _ = fs::remove_file(&self.path);
    }
}

impl ShmSampleRingReader {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, String> {
        let path = path.into();
        let probe = RawMapping::open_or_create(&path, RING_HEADER_BYTES, false)?;
        let hdr = unsafe { &*(probe.as_ptr() as *const RingHeader) };
        if hdr.magic.load(Ordering::Acquire) != SHM_RING_MAGIC
            || hdr.version.load(Ordering::Relaxed) != SHM_VERSION
        {
            return Err("共享内存采样环尚未初始化".into());
        }
        let cap = hdr.capacity_rows.load(Ordering::Relaxed) as usize;
        let stride_cap = hdr.max_stride.load(Ordering::Relaxed) as usize;
        drop(probe);
        let total = ring_total_bytes(cap, stride_cap)?;
        let map = RawMapping::open_or_create(&path, total, false)?;
        Ok(Self {
            path,
            map,
            capacity_rows: cap,
            max_stride: stride_cap,
            seen_channel_version: 0,
            seen_clear_seq: None,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[inline]
    fn header(&self) -> &RingHeader {
        unsafe { &*(self.map.as_ptr() as *const RingHeader) }
    }

    #[inline]
    fn data_slots(&self) -> &[AtomicU64] {
        let ptr = unsafe { self.map.as_ptr().add(RING_HEADER_BYTES) as *const AtomicU64 };
        unsafe { std::slice::from_raw_parts(ptr, self.capacity_rows * self.max_stride) }
    }

    pub fn is_valid(&self) -> bool {
        let hdr = self.header();
        hdr.magic.load(Ordering::Acquire) == SHM_RING_MAGIC
            && hdr.version.load(Ordering::Relaxed) == SHM_VERSION
    }

    pub fn ui_revision(&self) -> u64 {
        self.header().ui_revision.load(Ordering::Acquire)
    }

    fn read_channel_meta(&self) -> Option<(u64, usize, Vec<SampleChannelMeta>)> {
        let hdr = self.header();
        for _ in 0..4 {
            let s1 = hdr.meta_seq.load(Ordering::Acquire);
            if (s1 & 1) != 0 {
                std::hint::spin_loop();
                continue;
            }
            let len = hdr.meta_len.load(Ordering::Relaxed) as usize;
            let ver = hdr.channel_version.load(Ordering::Relaxed);
            let stride = hdr.row_stride.load(Ordering::Relaxed) as usize;
            if len == 0 || len > RING_META_CAP {
                return None;
            }
            let mut raw = vec![0u8; len];
            unsafe {
                let src = self.map.as_ptr().add(RING_META_OFFSET);
                std::ptr::copy_nonoverlapping(src, raw.as_mut_ptr(), len);
            }
            fence(Ordering::Acquire);
            let s2 = hdr.meta_seq.load(Ordering::Acquire);
            if s1 == s2 {
                let parsed = serde_json::from_slice::<Vec<SampleChannelMeta>>(&raw).ok()?;
                return Some((ver, stride, parsed));
            }
        }
        None
    }

    pub fn read_since(&mut self, since_seq: u64, max_rows: usize) -> Option<ShmSampleRead> {
        if !self.is_valid() {
            return None;
        }
        let (end_seq, clear_seq, ui_revision, ch_ver, stride) = {
            let hdr = self.header();
            (
                hdr.write_seq.load(Ordering::Acquire),
                hdr.clear_seq.load(Ordering::Acquire),
                hdr.ui_revision.load(Ordering::Acquire),
                hdr.channel_version.load(Ordering::Acquire),
                hdr.row_stride.load(Ordering::Acquire) as usize,
            )
        };
        if stride > self.max_stride {
            return None;
        }

        let clear_changed = self
            .seen_clear_seq
            .is_some_and(|prev_clear| prev_clear != clear_seq);
        let reset = clear_changed || since_seq > end_seq;
        let effective_since = if reset { 0 } else { since_seq };

        let mut channels = None;
        if ch_ver != 0
            && (reset || ch_ver != self.seen_channel_version)
            && let Some((v, _, meta)) = self.read_channel_meta()
        {
            self.seen_channel_version = v;
            channels = Some(meta);
        }

        if end_seq == effective_since || stride < 2 {
            self.seen_clear_seq = Some(clear_seq);
            return Some(ShmSampleRead {
                seq: end_seq,
                clear_seq,
                ui_revision,
                channel_version: ch_ver,
                row_stride: stride,
                truncated: false,
                reset,
                channels,
                flat_rows: Vec::new(),
            });
        }

        let cap = self.capacity_rows as u64;
        let guard = (cap / 16).clamp(1, 256);
        let limit = (max_rows.max(1) as u64).min(cap.saturating_sub(guard).max(1));

        for _ in 0..4 {
            let (cur_clear, cur_end, cur_ui_rev) = {
                let hdr = self.header();
                (
                    hdr.clear_seq.load(Ordering::Acquire),
                    hdr.write_seq.load(Ordering::Acquire),
                    hdr.ui_revision.load(Ordering::Acquire),
                )
            };
            let cur_reset = self
                .seen_clear_seq
                .is_some_and(|prev_clear| prev_clear != cur_clear)
                || since_seq > cur_end;
            let cur_since = if cur_reset { 0 } else { since_seq };
            if cur_end <= cur_since {
                self.seen_clear_seq = Some(cur_clear);
                return Some(ShmSampleRead {
                    seq: cur_end,
                    clear_seq: cur_clear,
                    ui_revision: cur_ui_rev,
                    channel_version: ch_ver,
                    row_stride: stride,
                    truncated: false,
                    reset: cur_reset,
                    channels,
                    flat_rows: Vec::new(),
                });
            }
            let delta = cur_end - cur_since;
            let take = delta.min(limit);
            let start = cur_end - take;
            let truncated = !cur_reset && delta > take;
            let out = {
                let slots = self.data_slots();
                let mut buf = Vec::with_capacity((take as usize) * stride);
                for seq_idx in start..cur_end {
                    let slot_idx = slot_index(seq_idx, self.capacity_rows);
                    let base = slot_idx * self.max_stride;
                    for c in 0..stride {
                        buf.push(f64::from_bits(slots[base + c].load(Ordering::Relaxed)));
                    }
                }
                buf
            };
            fence(Ordering::Acquire);
            let (after_reserve, after_clear, after_stride, after_ui_rev) = {
                let hdr = self.header();
                (
                    hdr.reserve_seq.load(Ordering::Acquire),
                    hdr.clear_seq.load(Ordering::Acquire),
                    hdr.row_stride.load(Ordering::Acquire) as usize,
                    hdr.ui_revision.load(Ordering::Acquire),
                )
            };
            if after_clear == cur_clear
                && after_stride == stride
                && after_reserve >= cur_end
                && after_reserve.saturating_sub(start) <= cap
            {
                self.seen_clear_seq = Some(cur_clear);
                return Some(ShmSampleRead {
                    seq: cur_end,
                    clear_seq: cur_clear,
                    ui_revision: after_ui_rev,
                    channel_version: ch_ver,
                    row_stride: stride,
                    truncated,
                    reset: cur_reset,
                    channels,
                    flat_rows: out,
                });
            }
            std::hint::spin_loop();
        }
        None
    }
}

#[repr(C)]
struct TelemetryHeader {
    magic: AtomicU64,
    version: AtomicU32,
    payload_cap: AtomicU32,
    producer_pid: AtomicU32,
    payload_len: AtomicU32,
    seqlock: AtomicU64,
    revision: AtomicU64,
    full_revision: AtomicU64,
    feedback_seq: AtomicU64,
    updated_unix_ms: AtomicU64,
}

pub struct ShmTelemetryWriter {
    path: PathBuf,
    map: Option<RawMapping>,
    payload_cap: usize,
}

pub struct ShmTelemetryReader {
    path: PathBuf,
    map: RawMapping,
    payload_cap: usize,
}

pub enum ShmTelemetryPoll {
    Unchanged {
        seqlock: u64,
        revision: u64,
        full_revision: u64,
    },
    Updated {
        seqlock: u64,
        revision: u64,
        full_revision: u64,
        doc: serde_json::Value,
    },
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl ShmTelemetryWriter {
    pub fn create(path: PathBuf, payload_cap: usize) -> Result<Self, String> {
        let cap = payload_cap.clamp(4096, 16 * 1024 * 1024);
        let map = RawMapping::open_or_create(&path, TELEM_HEADER_BYTES + cap, true)?;
        let hdr = unsafe { &*(map.as_ptr() as *const TelemetryHeader) };
        hdr.magic.store(0, Ordering::Release);
        hdr.version.store(SHM_VERSION, Ordering::Relaxed);
        hdr.payload_cap.store(cap as u32, Ordering::Relaxed);
        hdr.producer_pid
            .store(std::process::id(), Ordering::Relaxed);
        hdr.payload_len.store(0, Ordering::Relaxed);
        hdr.seqlock.store(2, Ordering::Relaxed);
        hdr.revision.store(0, Ordering::Relaxed);
        hdr.full_revision.store(0, Ordering::Relaxed);
        hdr.feedback_seq.store(0, Ordering::Relaxed);
        hdr.updated_unix_ms.store(0, Ordering::Relaxed);
        fence(Ordering::Release);
        hdr.magic.store(SHM_TELEM_MAGIC, Ordering::Release);
        Ok(Self {
            path,
            map: Some(map),
            payload_cap: cap,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[inline]
    fn raw_ptr(&self) -> *mut u8 {
        self.map
            .as_ref()
            .expect("shared memory telemetry mapping active")
            .as_ptr()
    }

    #[inline]
    fn header(&self) -> &TelemetryHeader {
        unsafe { &*(self.raw_ptr() as *const TelemetryHeader) }
    }

    pub fn touch_heartbeat(&self) {
        if self.map.is_some() {
            let hdr = self.header();
            if hdr.payload_len.load(Ordering::Relaxed) > 0 {
                hdr.updated_unix_ms.store(now_unix_ms(), Ordering::Release);
            }
        }
    }

    pub fn publish(
        &mut self,
        revision: u64,
        full_revision: u64,
        feedback_seq: u64,
        json_bytes: &[u8],
    ) -> bool {
        if json_bytes.is_empty() || json_bytes.len() > self.payload_cap {
            return false;
        }
        let hdr = self.header();
        let odd = (hdr.seqlock.load(Ordering::Relaxed) | 1).wrapping_add(2);
        hdr.seqlock.store(odd, Ordering::Release);
        fence(Ordering::AcqRel);
        unsafe {
            let dst = self.raw_ptr().add(TELEM_HEADER_BYTES);
            std::ptr::copy_nonoverlapping(json_bytes.as_ptr(), dst, json_bytes.len());
        }
        hdr.payload_len
            .store(json_bytes.len() as u32, Ordering::Relaxed);
        hdr.revision.store(revision, Ordering::Relaxed);
        hdr.full_revision.store(full_revision, Ordering::Relaxed);
        hdr.feedback_seq.store(feedback_seq, Ordering::Relaxed);
        hdr.updated_unix_ms.store(now_unix_ms(), Ordering::Relaxed);
        fence(Ordering::Release);
        hdr.seqlock.store(odd.wrapping_add(1), Ordering::Release);
        true
    }
}

impl Drop for ShmTelemetryWriter {
    fn drop(&mut self) {
        if self.map.is_some() {
            self.header().magic.store(0, Ordering::Release);
        }
        self.map = None;
        let _ = fs::remove_file(&self.path);
    }
}

impl ShmTelemetryReader {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, String> {
        let path = path.into();
        let probe = RawMapping::open_or_create(&path, TELEM_HEADER_BYTES, false)?;
        let hdr = unsafe { &*(probe.as_ptr() as *const TelemetryHeader) };
        if hdr.magic.load(Ordering::Acquire) != SHM_TELEM_MAGIC
            || hdr.version.load(Ordering::Relaxed) != SHM_VERSION
        {
            return Err("共享内存遥测页尚未初始化".into());
        }
        let cap = hdr.payload_cap.load(Ordering::Relaxed) as usize;
        drop(probe);
        if cap == 0 || cap > 16 * 1024 * 1024 {
            return Err("共享内存遥测页容量无效".into());
        }
        let map = RawMapping::open_or_create(&path, TELEM_HEADER_BYTES + cap, false)?;
        Ok(Self {
            path,
            map,
            payload_cap: cap,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[inline]
    fn header(&self) -> &TelemetryHeader {
        unsafe { &*(self.map.as_ptr() as *const TelemetryHeader) }
    }

    pub fn is_valid(&self) -> bool {
        let hdr = self.header();
        hdr.magic.load(Ordering::Acquire) == SHM_TELEM_MAGIC
            && hdr.version.load(Ordering::Relaxed) == SHM_VERSION
    }

    pub fn poll_latest(
        &self,
        known_seqlock: Option<u64>,
        max_age_ms: u64,
    ) -> Option<ShmTelemetryPoll> {
        let hdr = self.header();
        if !self.is_valid() {
            return None;
        }
        for _ in 0..4 {
            let s1 = hdr.seqlock.load(Ordering::Acquire);
            if s1 == 0 || (s1 & 1) != 0 {
                std::hint::spin_loop();
                continue;
            }
            let len = hdr.payload_len.load(Ordering::Relaxed) as usize;
            let rev = hdr.revision.load(Ordering::Relaxed);
            let full_rev = hdr.full_revision.load(Ordering::Relaxed);
            let ts = hdr.updated_unix_ms.load(Ordering::Relaxed);
            if len == 0 || len > self.payload_cap || ts == 0 {
                return None;
            }
            if max_age_ms > 0 && now_unix_ms().saturating_sub(ts) > max_age_ms {
                return None;
            }
            if known_seqlock == Some(s1) {
                fence(Ordering::Acquire);
                if hdr.seqlock.load(Ordering::Acquire) == s1 {
                    return Some(ShmTelemetryPoll::Unchanged {
                        seqlock: s1,
                        revision: rev,
                        full_revision: full_rev,
                    });
                }
                continue;
            }
            let mut buf = vec![0u8; len];
            unsafe {
                let src = self.map.as_ptr().add(TELEM_HEADER_BYTES);
                std::ptr::copy_nonoverlapping(src, buf.as_mut_ptr(), len);
            }
            fence(Ordering::Acquire);
            let s2 = hdr.seqlock.load(Ordering::Acquire);
            if s1 == s2 {
                let doc = serde_json::from_slice::<serde_json::Value>(&buf).ok()?;
                return Some(ShmTelemetryPoll::Updated {
                    seqlock: s1,
                    revision: rev,
                    full_revision: full_rev,
                    doc,
                });
            }
        }
        None
    }

    pub fn read_latest(&self, max_age_ms: u64) -> Option<(u64, u64, serde_json::Value)> {
        match self.poll_latest(None, max_age_ms)? {
            ShmTelemetryPoll::Updated {
                revision,
                full_revision,
                doc,
                ..
            } => Some((revision, full_revision, doc)),
            ShmTelemetryPoll::Unchanged { .. } => None,
        }
    }
}

pub fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if pid == std::process::id() {
        return true;
    }
    #[cfg(windows)]
    unsafe {
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const STILL_ACTIVE: u32 = 259;
        const ERROR_ACCESS_DENIED: u32 = 5;
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut code);
        let _ = CloseHandle(handle);
        ok != 0 && code == STILL_ACTIVE
    }
    #[cfg(unix)]
    unsafe {
        if kill(pid as i32, 0) == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(1)
    }
}

struct DoorbellPair {
    #[cfg(windows)]
    req_event: *mut std::ffi::c_void,
    #[cfg(windows)]
    rsp_event: *mut std::ffi::c_void,
}

unsafe impl Send for DoorbellPair {}
unsafe impl Sync for DoorbellPair {}

impl DoorbellPair {
    fn create(tag: u64) -> Self {
        #[cfg(windows)]
        unsafe {
            let req_name: Vec<u16> = format!("Local\\rt_shm_req_{tag:016x}\0")
                .encode_utf16()
                .collect();
            let rsp_name: Vec<u16> = format!("Local\\rt_shm_rsp_{tag:016x}\0")
                .encode_utf16()
                .collect();
            let req_event = CreateEventW(std::ptr::null(), 0, 0, req_name.as_ptr());
            let rsp_event = CreateEventW(std::ptr::null(), 0, 0, rsp_name.as_ptr());
            Self {
                req_event,
                rsp_event,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = tag;
            Self {}
        }
    }

    fn open(tag: u64) -> Self {
        #[cfg(windows)]
        unsafe {
            const EVENT_ACCESS: u32 = 0x0010_0002;
            let req_name: Vec<u16> = format!("Local\\rt_shm_req_{tag:016x}\0")
                .encode_utf16()
                .collect();
            let rsp_name: Vec<u16> = format!("Local\\rt_shm_rsp_{tag:016x}\0")
                .encode_utf16()
                .collect();
            let req_event = OpenEventW(EVENT_ACCESS, 0, req_name.as_ptr());
            let rsp_event = OpenEventW(EVENT_ACCESS, 0, rsp_name.as_ptr());
            Self {
                req_event,
                rsp_event,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = tag;
            Self {}
        }
    }

    #[inline]
    fn notify_server(&self) {
        #[cfg(windows)]
        if !self.req_event.is_null() {
            unsafe {
                let _ = SetEvent(self.req_event);
            }
        }
    }

    #[inline]
    fn notify_client(&self) {
        #[cfg(windows)]
        if !self.rsp_event.is_null() {
            unsafe {
                let _ = SetEvent(self.rsp_event);
            }
        }
    }

    #[inline]
    fn wait_server(&self, max_wait: Duration) {
        #[cfg(windows)]
        if !self.req_event.is_null() {
            let ms = (max_wait.as_millis() as u32).max(1);
            unsafe {
                let _ = WaitForSingleObject(self.req_event, ms);
            }
            return;
        }
        std::thread::sleep(max_wait.min(Duration::from_micros(50)));
    }

    #[inline]
    fn wait_client(&self, max_wait: Duration) {
        #[cfg(windows)]
        if !self.rsp_event.is_null() {
            let ms = (max_wait.as_millis() as u32).max(1);
            unsafe {
                let _ = WaitForSingleObject(self.rsp_event, ms);
            }
            return;
        }
        std::thread::sleep(max_wait.min(Duration::from_micros(50)));
    }
}

impl Drop for DoorbellPair {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            if !self.req_event.is_null() {
                let _ = CloseHandle(self.req_event);
            }
            if !self.rsp_event.is_null() {
                let _ = CloseHandle(self.rsp_event);
            }
        }
    }
}

#[repr(C)]
struct CommandHeader {
    magic: AtomicU64,
    version: AtomicU32,
    alive: AtomicU32,
    server_pid: AtomicU32,
    progress_cap: AtomicU32,
    req_cap: AtomicU32,
    resp_cap: AtomicU32,
    client_lock: AtomicU32,
    req_state: AtomicU32,
    lock_lease_ms: AtomicU64,
    heartbeat_ms: AtomicU64,
    req_seq: AtomicU64,
    resp_seq: AtomicU64,
    req_len: AtomicU32,
    resp_len: AtomicU32,
    resp_is_err: AtomicU32,
    progress_pct: AtomicU32,
    progress_len: AtomicU32,
    reserved_u32: AtomicU32,
    progress_seqlock: AtomicU64,
    event_tag: AtomicU64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShmActionRequest {
    pub action: String,
    #[serde(default)]
    pub params: serde_json::Value,
}

fn compute_event_tag(path: &Path) -> u64 {
    static NEXT_NONCE: AtomicU64 = AtomicU64::new(1);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in path.to_string_lossy().as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^= u64::from(std::process::id()).rotate_left(17);
    h ^= now_unix_ms().rotate_left(31);
    h ^= NEXT_NONCE.fetch_add(1, Ordering::Relaxed).rotate_left(47);
    if h == 0 { 1 } else { h }
}

fn cmd_total_bytes(progress_cap: usize, req_cap: usize, resp_cap: usize) -> Result<usize, String> {
    if progress_cap < 256 || req_cap < 1024 || resp_cap < 1024 {
        return Err("共享内存信箱缓冲区容量过小".into());
    }
    CMD_HEADER_BYTES
        .checked_add(progress_cap)
        .and_then(|v| v.checked_add(req_cap))
        .and_then(|v| v.checked_add(resp_cap))
        .ok_or_else(|| "共享内存信箱容量溢出".into())
}

pub struct ShmCommandServer {
    path: PathBuf,
    map: Option<RawMapping>,
    doorbell: DoorbellPair,
    progress_cap: usize,
    req_cap: usize,
    resp_cap: usize,
}

pub struct ShmCommandClient {
    path: PathBuf,
    map: RawMapping,
    doorbell: DoorbellPair,
    progress_cap: usize,
    req_cap: usize,
    resp_cap: usize,
}

impl ShmCommandServer {
    pub fn create(path: impl Into<PathBuf>) -> Result<Self, String> {
        Self::create_with_caps(
            path,
            DEFAULT_SHM_CMD_PROGRESS_CAP,
            DEFAULT_SHM_CMD_REQ_CAP,
            DEFAULT_SHM_CMD_RESP_CAP,
        )
    }

    pub fn create_with_caps(
        path: impl Into<PathBuf>,
        progress_cap: usize,
        req_cap: usize,
        resp_cap: usize,
    ) -> Result<Self, String> {
        let path = path.into();
        let total = cmd_total_bytes(progress_cap, req_cap, resp_cap)?;
        let map = RawMapping::open_with_mode(&path, total, true, true)?;
        let tag = compute_event_tag(&path);
        let doorbell = DoorbellPair::create(tag);
        let hdr = unsafe { &*(map.as_ptr() as *const CommandHeader) };
        hdr.magic.store(0, Ordering::Release);
        hdr.version.store(SHM_VERSION, Ordering::Relaxed);
        hdr.alive.store(1, Ordering::Relaxed);
        hdr.server_pid.store(std::process::id(), Ordering::Relaxed);
        hdr.progress_cap
            .store(progress_cap as u32, Ordering::Relaxed);
        hdr.req_cap.store(req_cap as u32, Ordering::Relaxed);
        hdr.resp_cap.store(resp_cap as u32, Ordering::Relaxed);
        hdr.client_lock.store(0, Ordering::Relaxed);
        hdr.req_state.store(CMD_STATE_IDLE, Ordering::Relaxed);
        hdr.lock_lease_ms.store(0, Ordering::Relaxed);
        hdr.heartbeat_ms.store(now_unix_ms(), Ordering::Relaxed);
        hdr.req_seq.store(0, Ordering::Relaxed);
        hdr.resp_seq.store(0, Ordering::Relaxed);
        hdr.req_len.store(0, Ordering::Relaxed);
        hdr.resp_len.store(0, Ordering::Relaxed);
        hdr.resp_is_err.store(0, Ordering::Relaxed);
        hdr.progress_pct.store(0, Ordering::Relaxed);
        hdr.progress_len.store(0, Ordering::Relaxed);
        hdr.reserved_u32.store(0, Ordering::Relaxed);
        hdr.progress_seqlock.store(2, Ordering::Relaxed);
        hdr.event_tag.store(tag, Ordering::Relaxed);
        fence(Ordering::Release);
        hdr.magic.store(SHM_CMD_MAGIC, Ordering::Release);
        Ok(Self {
            path,
            map: Some(map),
            doorbell,
            progress_cap,
            req_cap,
            resp_cap,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[inline]
    fn raw_ptr(&self) -> *mut u8 {
        self.map
            .as_ref()
            .expect("shared memory command mapping active")
            .as_ptr()
    }

    #[inline]
    fn header(&self) -> &CommandHeader {
        unsafe { &*(self.raw_ptr() as *const CommandHeader) }
    }

    pub fn shutdown(&self) {
        if self.map.is_some() {
            let hdr = self.header();
            hdr.alive.store(0, Ordering::Release);
            self.doorbell.notify_server();
            self.doorbell.notify_client();
        }
    }

    pub fn touch_heartbeat(&self) {
        if self.map.is_some() {
            self.header()
                .heartbeat_ms
                .store(now_unix_ms(), Ordering::Release);
        }
    }

    fn write_progress(&self, pct: u8, detail: &str) {
        let hdr = self.header();
        let bytes = detail.as_bytes();
        let copy_len = bytes.len().min(self.progress_cap);
        let odd = (hdr.progress_seqlock.load(Ordering::Relaxed) | 1).wrapping_add(2);
        hdr.progress_seqlock.store(odd, Ordering::Release);
        fence(Ordering::AcqRel);
        if copy_len > 0 {
            unsafe {
                let dst = self.raw_ptr().add(CMD_HEADER_BYTES);
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, copy_len);
            }
        }
        hdr.progress_pct
            .store(u32::from(pct.min(100)), Ordering::Relaxed);
        hdr.progress_len.store(copy_len as u32, Ordering::Relaxed);
        let now = now_unix_ms();
        hdr.heartbeat_ms.store(now, Ordering::Relaxed);
        let min_lease = now.saturating_add(30_000);
        if hdr.lock_lease_ms.load(Ordering::Relaxed) < min_lease {
            hdr.lock_lease_ms.store(min_lease, Ordering::Relaxed);
        }
        fence(Ordering::Release);
        hdr.progress_seqlock
            .store(odd.wrapping_add(1), Ordering::Release);
        self.doorbell.notify_client();
    }

    pub fn poll_once<F>(&self, handler: &mut F) -> bool
    where
        F: FnMut(&[u8], &(dyn Fn(u8, &str) + Send + Sync)) -> Result<Vec<u8>, String>,
    {
        let hdr = self.header();
        let now = now_unix_ms();
        hdr.heartbeat_ms.store(now, Ordering::Release);
        if hdr
            .req_state
            .compare_exchange(
                CMD_STATE_READY,
                CMD_STATE_RUNNING,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_err()
        {
            return false;
        }

        let seq = hdr.req_seq.load(Ordering::Acquire);
        let len = hdr.req_len.load(Ordering::Acquire) as usize;
        let req_offset = CMD_HEADER_BYTES + self.progress_cap;
        let resp_offset = req_offset + self.req_cap;

        let outcome = if len > self.req_cap {
            Err(format!(
                "共享内存请求长度超出上限: {} > {}",
                len, self.req_cap
            ))
        } else {
            let req_slice = unsafe {
                let src = self.raw_ptr().add(req_offset);
                std::slice::from_raw_parts(src, len)
            };
            let progress_cb = |pct: u8, detail: &str| {
                self.write_progress(pct, detail);
            };
            handler(req_slice, &progress_cb)
        };

        let (is_err, payload) = match outcome {
            Ok(bytes) if bytes.len() <= self.resp_cap => (0u32, bytes),
            Ok(bytes) => (
                1u32,
                format!(
                    "共享内存响应长度超出上限: {} > {}",
                    bytes.len(),
                    self.resp_cap
                )
                .into_bytes(),
            ),
            Err(err) => {
                let mut b = err.into_bytes();
                if b.len() > self.resp_cap {
                    b.truncate(self.resp_cap);
                }
                (1u32, b)
            }
        };

        if !payload.is_empty() {
            unsafe {
                let dst = self.raw_ptr().add(resp_offset);
                std::ptr::copy_nonoverlapping(payload.as_ptr(), dst, payload.len());
            }
        }
        hdr.resp_len.store(payload.len() as u32, Ordering::Relaxed);
        hdr.resp_is_err.store(is_err, Ordering::Relaxed);
        hdr.resp_seq.store(seq, Ordering::Relaxed);
        hdr.heartbeat_ms.store(now_unix_ms(), Ordering::Relaxed);
        fence(Ordering::Release);
        if hdr
            .client_lock
            .compare_exchange(2, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            hdr.req_state.store(CMD_STATE_IDLE, Ordering::Release);
        } else {
            hdr.req_state.store(CMD_STATE_DONE, Ordering::Release);
            self.doorbell.notify_client();
        }
        true
    }

    pub fn poll_action_once<F>(&self, handler: &mut F) -> bool
    where
        F: FnMut(
            &str,
            &serde_json::Value,
            &(dyn Fn(u8, &str) + Send + Sync),
        ) -> Result<serde_json::Value, String>,
    {
        self.poll_once(&mut |raw, progress| {
            let parsed: ShmActionRequest =
                serde_json::from_slice(raw).map_err(|e| format!("解析共享内存请求失败: {e}"))?;
            let val = handler(&parsed.action, &parsed.params, progress)?;
            serde_json::to_vec(&val).map_err(|e| format!("序列化共享内存响应失败: {e}"))
        })
    }

    pub fn serve_raw<F>(&self, stop: &AtomicBool, mut handler: F)
    where
        F: FnMut(&[u8], &(dyn Fn(u8, &str) + Send + Sync)) -> Result<Vec<u8>, String>,
    {
        let mut idle_iters = 0u32;
        while !stop.load(Ordering::Acquire) && self.header().alive.load(Ordering::Acquire) != 0 {
            if self.poll_once(&mut handler) {
                idle_iters = 0;
                continue;
            }
            idle_iters = idle_iters.saturating_add(1);
            if idle_iters <= 32 {
                std::hint::spin_loop();
            } else if idle_iters <= 64 {
                std::thread::yield_now();
            } else {
                let wait = if idle_iters < 512 {
                    Duration::from_millis(2)
                } else {
                    Duration::from_millis(5)
                };
                self.doorbell.wait_server(wait);
            }
        }
        let drain_start = Instant::now();
        while self.header().req_state.load(Ordering::Acquire) == CMD_STATE_DONE
            && drain_start.elapsed() < Duration::from_millis(50)
        {
            std::thread::yield_now();
        }
        self.shutdown();
    }

    pub fn serve_actions<F>(&self, stop: &AtomicBool, mut handler: F)
    where
        F: FnMut(
            &str,
            &serde_json::Value,
            &(dyn Fn(u8, &str) + Send + Sync),
        ) -> Result<serde_json::Value, String>,
    {
        self.serve_raw(stop, |raw, progress| {
            let parsed: ShmActionRequest =
                serde_json::from_slice(raw).map_err(|e| format!("解析共享内存请求失败: {e}"))?;
            let val = handler(&parsed.action, &parsed.params, progress)?;
            serde_json::to_vec(&val).map_err(|e| format!("序列化共享内存响应失败: {e}"))
        });
    }

    pub fn serve_actions_with_samples<F>(
        &self,
        stop: &AtomicBool,
        sample_sink: &dyn SampleSink,
        mut handler: F,
    ) where
        F: FnMut(
            &str,
            &serde_json::Value,
            &(dyn Fn(u8, &str) + Send + Sync),
        ) -> Result<serde_json::Value, String>,
    {
        self.header()
            .reserved_u32
            .fetch_or(CMD_CAP_BINARY_SAMPLES, Ordering::Release);
        self.serve_raw(stop, |raw, progress| {
            if raw.len() >= BINARY_SAMPLE_HEADER_BYTES && &raw[..8] == BINARY_SAMPLE_MAGIC {
                dispatch_binary_sample_frame(raw, sample_sink)?;
                return Ok(b"{\"ok\":true}".to_vec());
            }
            let parsed: ShmActionRequest =
                serde_json::from_slice(raw).map_err(|e| format!("解析共享内存请求失败: {e}"))?;
            let val = handler(&parsed.action, &parsed.params, progress)?;
            serde_json::to_vec(&val).map_err(|e| format!("序列化共享内存响应失败: {e}"))
        });
    }
}

fn align_up_8(n: usize) -> usize {
    (n + 7) & !7
}

fn dispatch_binary_sample_frame(raw: &[u8], sink: &dyn SampleSink) -> Result<(), String> {
    if raw.len() < BINARY_SAMPLE_HEADER_BYTES {
        return Err("二进制采样帧头部不完整".into());
    }
    let channel_version = u64::from_le_bytes(raw[8..16].try_into().unwrap());
    let seq = u64::from_le_bytes(raw[16..24].try_into().unwrap());
    let row_stride = u32::from_le_bytes(raw[24..28].try_into().unwrap()) as usize;
    let meta_len = u32::from_le_bytes(raw[28..32].try_into().unwrap()) as usize;
    let padded_meta = align_up_8(meta_len);
    let data_offset = BINARY_SAMPLE_HEADER_BYTES
        .checked_add(padded_meta)
        .ok_or_else(|| "二进制采样帧偏移溢出".to_owned())?;
    if data_offset > raw.len() {
        return Err("二进制采样帧通道元数据越界".into());
    }
    let parsed_meta = if meta_len > 0 {
        let meta_slice = &raw[BINARY_SAMPLE_HEADER_BYTES..BINARY_SAMPLE_HEADER_BYTES + meta_len];
        let decoded: Vec<SampleChannelMeta> = serde_json::from_slice(meta_slice)
            .map_err(|e| format!("解析二进制采样通道元数据失败: {e}"))?;
        Some(decoded)
    } else {
        None
    };
    let data_bytes = &raw[data_offset..];
    if !data_bytes.len().is_multiple_of(std::mem::size_of::<f64>()) {
        return Err("二进制采样帧数据字节未对齐 f64".into());
    }
    let count = data_bytes.len() / std::mem::size_of::<f64>();
    if row_stride < 2 || (count > 0 && !count.is_multiple_of(row_stride)) {
        return Err("二进制采样帧步长不匹配".into());
    }
    let ptr = data_bytes.as_ptr();
    if (ptr as usize).is_multiple_of(std::mem::align_of::<f64>()) {
        let rows = unsafe { std::slice::from_raw_parts(ptr.cast::<f64>(), count) };
        sink.ingest_rows(
            channel_version,
            seq,
            parsed_meta.as_deref(),
            row_stride,
            rows,
        )?;
    } else {
        let mut aligned = Vec::with_capacity(count);
        for chunk in data_bytes.chunks_exact(8) {
            aligned.push(f64::from_le_bytes(chunk.try_into().unwrap()));
        }
        sink.ingest_rows(
            channel_version,
            seq,
            parsed_meta.as_deref(),
            row_stride,
            &aligned,
        )?;
    }
    Ok(())
}

impl Drop for ShmCommandServer {
    fn drop(&mut self) {
        if self.map.is_some() {
            let hdr = self.header();
            hdr.alive.store(0, Ordering::Release);
            hdr.magic.store(0, Ordering::Release);
            self.doorbell.notify_server();
            self.doorbell.notify_client();
        }
        self.map = None;
        let _ = fs::remove_file(&self.path);
    }
}

impl ShmCommandClient {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, String> {
        let path = path.into();
        let probe = RawMapping::open_with_mode(&path, CMD_HEADER_BYTES, false, false)?;
        let hdr = unsafe { &*(probe.as_ptr() as *const CommandHeader) };
        if hdr.magic.load(Ordering::Acquire) != SHM_CMD_MAGIC
            || hdr.version.load(Ordering::Relaxed) != SHM_VERSION
        {
            return Err("共享内存信箱尚未初始化".into());
        }
        if hdr.alive.load(Ordering::Acquire) == 0 {
            return Err("共享内存服务已关闭".into());
        }
        let pid = hdr.server_pid.load(Ordering::Relaxed);
        if !is_process_alive(pid) {
            return Err("共享内存宿主进程已退出".into());
        }
        let progress_cap = hdr.progress_cap.load(Ordering::Relaxed) as usize;
        let req_cap = hdr.req_cap.load(Ordering::Relaxed) as usize;
        let resp_cap = hdr.resp_cap.load(Ordering::Relaxed) as usize;
        let tag = hdr.event_tag.load(Ordering::Relaxed);
        drop(probe);
        let total = cmd_total_bytes(progress_cap, req_cap, resp_cap)?;
        let map = RawMapping::open_with_mode(&path, total, false, true)?;
        let doorbell = DoorbellPair::open(tag);
        Ok(Self {
            path,
            map,
            doorbell,
            progress_cap,
            req_cap,
            resp_cap,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[inline]
    fn header(&self) -> &CommandHeader {
        unsafe { &*(self.map.as_ptr() as *const CommandHeader) }
    }

    pub fn server_pid(&self) -> u32 {
        self.header().server_pid.load(Ordering::Relaxed)
    }

    pub fn supports_binary_samples(&self) -> bool {
        (self.header().reserved_u32.load(Ordering::Acquire) & CMD_CAP_BINARY_SAMPLES) != 0
    }

    pub fn is_alive(&self) -> bool {
        let hdr = self.header();
        hdr.magic.load(Ordering::Acquire) == SHM_CMD_MAGIC
            && hdr.version.load(Ordering::Relaxed) == SHM_VERSION
            && hdr.alive.load(Ordering::Acquire) != 0
            && is_process_alive(hdr.server_pid.load(Ordering::Relaxed))
    }

    fn next_lock_token() -> u32 {
        static SEQ: AtomicU32 = AtomicU32::new(3);
        let pid_mix = (std::process::id() & 0xFFFF) << 16;
        loop {
            let low = SEQ.fetch_add(1, Ordering::Relaxed) & 0xFFFF;
            let token = pid_mix | low;
            if token >= 3 {
                return token;
            }
        }
    }

    fn acquire_lock(&self, deadline: Instant, lease_duration_ms: u64) -> Result<u32, String> {
        let hdr = self.header();
        let token = Self::next_lock_token();
        let mut spins = 0u32;
        loop {
            if !self.is_alive() {
                return Err("本地通信服务未运行或已退出".into());
            }
            let cur_lock = hdr.client_lock.load(Ordering::Acquire);
            let cur_state = hdr.req_state.load(Ordering::Acquire);
            let now_ms = now_unix_ms();
            if cur_lock == 0
                && cur_state == CMD_STATE_IDLE
                && hdr
                    .client_lock
                    .compare_exchange(0, token, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            {
                hdr.lock_lease_ms
                    .store(now_ms.saturating_add(lease_duration_ms), Ordering::Release);
                return Ok(token);
            }
            if cur_lock != 0 && cur_lock != token && cur_state != CMD_STATE_RUNNING {
                let lease = hdr.lock_lease_ms.load(Ordering::Acquire);
                if lease > 0
                    && now_ms > lease
                    && hdr.client_lock.load(Ordering::Acquire) == cur_lock
                    && hdr
                        .client_lock
                        .compare_exchange(cur_lock, token, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                {
                    hdr.req_state.store(CMD_STATE_IDLE, Ordering::Release);
                    hdr.lock_lease_ms
                        .store(now_ms.saturating_add(lease_duration_ms), Ordering::Release);
                    return Ok(token);
                }
            }
            if Instant::now() >= deadline {
                return Err("等待本地通信服务响应超时".into());
            }
            spins = spins.saturating_add(1);
            if spins <= 32 {
                std::hint::spin_loop();
            } else if spins <= 64 {
                std::thread::yield_now();
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    fn read_progress_snapshot(&self, last_seq: &mut u64) -> Option<(u8, String)> {
        let hdr = self.header();
        let s1 = hdr.progress_seqlock.load(Ordering::Acquire);
        if (s1 & 1) != 0 || s1 == *last_seq {
            return None;
        }
        let pct = hdr.progress_pct.load(Ordering::Relaxed).min(100) as u8;
        let len = (hdr.progress_len.load(Ordering::Relaxed) as usize).min(self.progress_cap);
        let mut raw = vec![0u8; len];
        if len > 0 {
            unsafe {
                let src = self.map.as_ptr().add(CMD_HEADER_BYTES);
                std::ptr::copy_nonoverlapping(src, raw.as_mut_ptr(), len);
            }
        }
        fence(Ordering::Acquire);
        let s2 = hdr.progress_seqlock.load(Ordering::Acquire);
        if s1 != s2 {
            return None;
        }
        *last_seq = s1;
        Some((pct, String::from_utf8_lossy(&raw).into_owned()))
    }

    pub fn call_raw(
        &self,
        req_bytes: &[u8],
        timeout: Duration,
        on_progress: Option<&mut dyn FnMut(u8, &str)>,
    ) -> Result<Vec<u8>, String> {
        self.call_raw_writer(
            req_bytes.len(),
            |dst| {
                if !req_bytes.is_empty() {
                    unsafe {
                        std::ptr::copy_nonoverlapping(req_bytes.as_ptr(), dst, req_bytes.len());
                    }
                }
            },
            timeout,
            on_progress,
        )
    }

    fn call_raw_writer<W>(
        &self,
        total_len: usize,
        write_payload: W,
        timeout: Duration,
        mut on_progress: Option<&mut dyn FnMut(u8, &str)>,
    ) -> Result<Vec<u8>, String>
    where
        W: FnOnce(*mut u8),
    {
        if total_len > self.req_cap {
            return Err(format!(
                "共享内存请求大小超出上限: {} > {}",
                total_len, self.req_cap
            ));
        }
        let deadline = Instant::now() + timeout;
        let lease_ms = (timeout.as_millis() as u64).saturating_add(5_000);
        let lock_token = self.acquire_lock(deadline, lease_ms)?;

        let hdr = self.header();
        let req_offset = CMD_HEADER_BYTES + self.progress_cap;
        let resp_offset = req_offset + self.req_cap;

        let mut seen_progress_seq = hdr.progress_seqlock.load(Ordering::Acquire);
        hdr.progress_pct.store(0, Ordering::Relaxed);
        hdr.progress_len.store(0, Ordering::Relaxed);
        let dst = unsafe { self.map.as_ptr().add(req_offset) };
        write_payload(dst);
        hdr.req_len.store(total_len as u32, Ordering::Relaxed);
        let my_seq = hdr
            .req_seq
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1)
            .max(1);
        fence(Ordering::Release);
        hdr.req_state.store(CMD_STATE_READY, Ordering::Release);
        self.doorbell.notify_server();

        let mut spins = 0u32;
        loop {
            if let Some(cb) = on_progress.as_deref_mut()
                && let Some((pct, detail)) = self.read_progress_snapshot(&mut seen_progress_seq)
            {
                cb(pct, &detail);
            }
            let state = hdr.req_state.load(Ordering::Acquire);
            if state == CMD_STATE_DONE && hdr.resp_seq.load(Ordering::Acquire) == my_seq {
                if let Some(cb) = on_progress.as_deref_mut()
                    && let Some((pct, detail)) = self.read_progress_snapshot(&mut seen_progress_seq)
                {
                    cb(pct, &detail);
                }
                let resp_len = hdr.resp_len.load(Ordering::Acquire) as usize;
                let is_err = hdr.resp_is_err.load(Ordering::Acquire) != 0;
                let copy_len = resp_len.min(self.resp_cap);
                let mut out = vec![0u8; copy_len];
                if copy_len > 0 {
                    unsafe {
                        let src = self.map.as_ptr().add(resp_offset);
                        std::ptr::copy_nonoverlapping(src, out.as_mut_ptr(), copy_len);
                    }
                }
                fence(Ordering::Acquire);
                hdr.lock_lease_ms.store(0, Ordering::Release);
                hdr.req_state.store(CMD_STATE_IDLE, Ordering::Release);
                let _ = hdr.client_lock.compare_exchange(
                    lock_token,
                    0,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                if is_err {
                    return Err(String::from_utf8_lossy(&out).into_owned());
                }
                return Ok(out);
            }
            if !self.is_alive() {
                hdr.lock_lease_ms.store(0, Ordering::Release);
                hdr.req_state.store(CMD_STATE_IDLE, Ordering::Release);
                let _ = hdr.client_lock.compare_exchange(
                    lock_token,
                    0,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                return Err("本地通信服务在执行期间退出".into());
            }
            if Instant::now() >= deadline {
                if hdr
                    .req_state
                    .compare_exchange(
                        CMD_STATE_READY,
                        CMD_STATE_IDLE,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .is_ok()
                {
                    hdr.lock_lease_ms.store(0, Ordering::Release);
                    let _ = hdr.client_lock.compare_exchange(
                        lock_token,
                        0,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                } else if hdr.req_state.load(Ordering::Acquire) == CMD_STATE_DONE {
                    hdr.lock_lease_ms.store(0, Ordering::Release);
                    hdr.req_state.store(CMD_STATE_IDLE, Ordering::Release);
                    let _ = hdr.client_lock.compare_exchange(
                        lock_token,
                        0,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                } else {
                    let _ = hdr.client_lock.compare_exchange(
                        lock_token,
                        2,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                }
                return Err("本地通信服务调用超时".into());
            }
            spins = spins.saturating_add(1);
            if spins <= 48 {
                std::hint::spin_loop();
            } else if spins <= 96 {
                std::thread::yield_now();
            } else {
                let rem = deadline.saturating_duration_since(Instant::now());
                self.doorbell.wait_client(rem.min(Duration::from_millis(2)));
            }
        }
    }

    pub fn call_action(
        &self,
        action: &str,
        params: &serde_json::Value,
        timeout: Duration,
    ) -> Result<serde_json::Value, String> {
        self.call_action_with_progress(action, params, timeout, None)
    }

    pub fn call_action_with_progress(
        &self,
        action: &str,
        params: &serde_json::Value,
        timeout: Duration,
        on_progress: Option<&mut dyn FnMut(u8, &str)>,
    ) -> Result<serde_json::Value, String> {
        let req = ShmActionRequest {
            action: action.to_owned(),
            params: params.clone(),
        };
        let encoded = serde_json::to_vec(&req).map_err(|e| format!("编码共享内存请求失败: {e}"))?;
        let resp = self.call_raw(&encoded, timeout, on_progress)?;
        serde_json::from_slice(&resp).map_err(|e| format!("解码共享内存响应失败: {e}"))
    }

    pub fn send_sample_batch(
        &self,
        channel_version: u64,
        seq: u64,
        channels: Option<&[SampleChannelMeta]>,
        row_stride: usize,
        flat_rows: &[f64],
        timeout: Duration,
    ) -> Result<(), String> {
        let meta_bytes = match channels {
            Some(ch) => {
                Some(serde_json::to_vec(ch).map_err(|e| format!("编码采样通道定义失败: {e}"))?)
            }
            None => None,
        };
        let meta_len = meta_bytes.as_ref().map_or(0, Vec::len);
        let padded_meta = align_up_8(meta_len);
        let data_bytes_len = std::mem::size_of_val(flat_rows);
        let total_len = BINARY_SAMPLE_HEADER_BYTES
            .checked_add(padded_meta)
            .and_then(|v| v.checked_add(data_bytes_len))
            .ok_or_else(|| "二进制采样批次长度溢出".to_owned())?;
        let _ = self.call_raw_writer(
            total_len,
            |dst| unsafe {
                std::ptr::copy_nonoverlapping(BINARY_SAMPLE_MAGIC.as_ptr(), dst, 8);
                std::ptr::copy_nonoverlapping(
                    channel_version.to_le_bytes().as_ptr(),
                    dst.add(8),
                    8,
                );
                std::ptr::copy_nonoverlapping(seq.to_le_bytes().as_ptr(), dst.add(16), 8);
                std::ptr::copy_nonoverlapping(
                    (row_stride as u32).to_le_bytes().as_ptr(),
                    dst.add(24),
                    4,
                );
                std::ptr::copy_nonoverlapping(
                    (meta_len as u32).to_le_bytes().as_ptr(),
                    dst.add(28),
                    4,
                );
                if let Some(ref meta) = meta_bytes {
                    if !meta.is_empty() {
                        std::ptr::copy_nonoverlapping(
                            meta.as_ptr(),
                            dst.add(BINARY_SAMPLE_HEADER_BYTES),
                            meta.len(),
                        );
                    }
                    let pad = padded_meta - meta.len();
                    if pad > 0 {
                        std::ptr::write_bytes(
                            dst.add(BINARY_SAMPLE_HEADER_BYTES + meta.len()),
                            0,
                            pad,
                        );
                    }
                }
                if data_bytes_len > 0 {
                    std::ptr::copy_nonoverlapping(
                        flat_rows.as_ptr().cast::<u8>(),
                        dst.add(BINARY_SAMPLE_HEADER_BYTES + padded_meta),
                        data_bytes_len,
                    );
                }
            },
            timeout,
            None,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shm_sample_ring_roundtrips_channels_wraparound_reset_and_cleanup() {
        let path =
            std::env::temp_dir().join(format!("rt_shm_ring_test_{}.shm", std::process::id()));
        {
            let mut writer = ShmSampleRingWriter::create(path.clone(), 64, 8).unwrap();
            let meta = vec![
                SampleChannelMeta {
                    name: "iq_a".into(),
                    unit: "A".into(),
                },
                SampleChannelMeta {
                    name: "vel".into(),
                    unit: "rad/s".into(),
                },
            ];
            writer.update_channels(3, 7, &meta);

            let mut reader = ShmSampleRingReader::open(&path).unwrap();
            let empty = reader.read_since(0, 100).unwrap();
            assert_eq!(empty.seq, 0);
            assert_eq!(empty.channels.as_ref().map(Vec::len), Some(2));

            let mut flat = Vec::new();
            for i in 0..80 {
                flat.extend_from_slice(&[i as f64 * 0.001, i as f64, -(i as f64)]);
            }
            writer.push_flat_rows(&flat, 3, 80, 0, 7);

            let snap = reader.read_since(30, 32).unwrap();
            assert_eq!(snap.seq, 80);
            assert!(snap.truncated);
            assert_eq!(snap.row_stride, 3);
            assert_eq!(snap.flat_rows.len(), 32 * 3);
            assert!((snap.flat_rows[0] - 0.048).abs() < 1e-9);
            assert!((snap.flat_rows[1] - 48.0).abs() < 1e-9);

            writer.reset(1, 8);
            let mut post_reset = Vec::new();
            for i in 0..90 {
                post_reset.extend_from_slice(&[i as f64 * 0.01, 100.0 + i as f64, 0.0]);
            }
            writer.push_flat_rows(&post_reset, 3, 90, 1, 8);
            let after_reset = reader.read_since(80, 32).unwrap();
            assert!(after_reset.reset);
            assert_eq!(after_reset.seq, 90);
            assert_eq!(after_reset.clear_seq, 1);
        }
        assert!(!path.exists());
    }

    #[test]
    fn shm_telemetry_seqlock_roundtrips_and_skips_unchanged_revision() {
        let path =
            std::env::temp_dir().join(format!("rt_shm_telem_test_{}.shm", std::process::id()));
        {
            let mut writer = ShmTelemetryWriter::create(path.clone(), 16384).unwrap();
            let payload = serde_json::to_vec(&serde_json::json!({
                "connected": true,
                "revision": 42,
                "fullRevision": 999,
                "actualSampleHz": 1000.0
            }))
            .unwrap();
            assert!(writer.publish(42, 999, 7, &payload));
            let reader = ShmTelemetryReader::open(&path).unwrap();
            let first = reader.poll_latest(None, 0).unwrap();
            let seq = match first {
                ShmTelemetryPoll::Updated {
                    seqlock,
                    revision,
                    full_revision,
                    doc,
                } => {
                    assert_eq!(revision, 42);
                    assert_eq!(full_revision, 999);
                    assert_eq!(doc["actualSampleHz"], 1000.0);
                    seqlock
                }
                ShmTelemetryPoll::Unchanged { .. } => panic!("expected updated"),
            };
            assert!(matches!(
                reader.poll_latest(Some(seq), 0),
                Some(ShmTelemetryPoll::Unchanged {
                    seqlock,
                    revision: 42,
                    full_revision: 999
                }) if seqlock == seq
            ));
        }
        assert!(!path.exists());
    }

    #[test]
    fn shm_command_header_offsets_match_cross_language_abi() {
        assert_eq!(std::mem::offset_of!(CommandHeader, magic), 0);
        assert_eq!(std::mem::offset_of!(CommandHeader, version), 8);
        assert_eq!(std::mem::offset_of!(CommandHeader, alive), 12);
        assert_eq!(std::mem::offset_of!(CommandHeader, server_pid), 16);
        assert_eq!(std::mem::offset_of!(CommandHeader, progress_cap), 20);
        assert_eq!(std::mem::offset_of!(CommandHeader, req_cap), 24);
        assert_eq!(std::mem::offset_of!(CommandHeader, resp_cap), 28);
        assert_eq!(std::mem::offset_of!(CommandHeader, client_lock), 32);
        assert_eq!(std::mem::offset_of!(CommandHeader, req_state), 36);
        assert_eq!(std::mem::offset_of!(CommandHeader, lock_lease_ms), 40);
        assert_eq!(std::mem::offset_of!(CommandHeader, heartbeat_ms), 48);
        assert_eq!(std::mem::offset_of!(CommandHeader, req_seq), 56);
        assert_eq!(std::mem::offset_of!(CommandHeader, resp_seq), 64);
        assert_eq!(std::mem::offset_of!(CommandHeader, req_len), 72);
        assert_eq!(std::mem::offset_of!(CommandHeader, resp_len), 76);
        assert_eq!(std::mem::offset_of!(CommandHeader, resp_is_err), 80);
        assert_eq!(std::mem::offset_of!(CommandHeader, progress_pct), 84);
        assert_eq!(std::mem::offset_of!(CommandHeader, progress_len), 88);
        assert_eq!(std::mem::offset_of!(CommandHeader, progress_seqlock), 96);
        assert_eq!(std::mem::offset_of!(CommandHeader, event_tag), 104);
        assert_eq!(std::mem::size_of::<CommandHeader>(), 112);
    }

    #[test]
    fn shm_command_channel_handles_concurrency_progress_and_errors() {
        use std::sync::Arc;

        let path = std::env::temp_dir().join(format!("rt_shm_cmd_test_{}.shm", std::process::id()));
        let stop = Arc::new(AtomicBool::new(false));
        let server = ShmCommandServer::create_with_caps(&path, 1024, 65536, 65536).unwrap();
        let stop_bg = Arc::clone(&stop);
        let worker = std::thread::spawn(move || {
            server.serve_actions(&stop_bg, |action, params, progress| match action {
                "echo" => Ok(serde_json::json!({
                    "echo": params,
                    "ok": true
                })),
                "job" => {
                    progress(25, "阶段一");
                    std::thread::sleep(Duration::from_millis(5));
                    progress(75, "阶段二");
                    Ok(serde_json::json!({ "done": true }))
                }
                "fail" => Err("模拟业务失败".into()),
                other => Err(format!("未知动作: {other}")),
            });
        });

        let mut threads = Vec::new();
        for idx in 0..4 {
            let p = path.clone();
            threads.push(std::thread::spawn(move || {
                let client = ShmCommandClient::open(&p).unwrap();
                for round in 0..15 {
                    let res = client
                        .call_action(
                            "echo",
                            &serde_json::json!({ "worker": idx, "round": round }),
                            Duration::from_secs(2),
                        )
                        .unwrap();
                    assert_eq!(res["echo"]["worker"], idx);
                    assert_eq!(res["echo"]["round"], round);
                }
            }));
        }
        for t in threads {
            t.join().unwrap();
        }

        let client = ShmCommandClient::open(&path).unwrap();
        let mut stages = Vec::new();
        let mut cb = |pct: u8, detail: &str| {
            stages.push((pct, detail.to_owned()));
        };
        let done = client
            .call_action_with_progress(
                "job",
                &serde_json::json!({}),
                Duration::from_secs(2),
                Some(&mut cb),
            )
            .unwrap();
        assert_eq!(done["done"], true);
        assert!(!stages.is_empty());
        assert!(stages.iter().any(|(pct, _)| *pct == 75));

        let err = client
            .call_action("fail", &serde_json::json!({}), Duration::from_secs(2))
            .unwrap_err();
        assert_eq!(err, "模拟业务失败");

        stop.store(true, Ordering::Release);
        worker.join().unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn shm_binary_sample_batch_streams_zero_base64_f64_rows() {
        use std::sync::{Arc, Mutex};

        #[derive(Default)]
        struct TestSink {
            batches: Mutex<Vec<(u64, u64, Option<Vec<SampleChannelMeta>>, usize, Vec<f64>)>>,
        }
        impl SampleSink for TestSink {
            fn ingest_rows(
                &self,
                channel_version: u64,
                seq: u64,
                channels: Option<&[SampleChannelMeta]>,
                row_stride: usize,
                flat_rows: &[f64],
            ) -> Result<(), String> {
                self.batches.lock().unwrap().push((
                    channel_version,
                    seq,
                    channels.map(|c| c.to_vec()),
                    row_stride,
                    flat_rows.to_vec(),
                ));
                Ok(())
            }
            fn dispatch_action(&self, _action: &str, _params: serde_json::Value) {}
        }

        let path =
            std::env::temp_dir().join(format!("rt_shm_binsmp_test_{}.shm", std::process::id()));
        let stop = Arc::new(AtomicBool::new(false));
        let sink = Arc::new(TestSink::default());
        let server = ShmCommandServer::create_with_caps(&path, 512, 65536, 4096).unwrap();
        let stop_bg = Arc::clone(&stop);
        let sink_bg = Arc::clone(&sink);
        let worker = std::thread::spawn(move || {
            server.serve_actions_with_samples(&stop_bg, sink_bg.as_ref(), |action, _, _| {
                Ok(serde_json::json!({ "action": action }))
            });
        });

        let client = ShmCommandClient::open(&path).unwrap();
        let deadline = Instant::now() + Duration::from_secs(1);
        while !client.supports_binary_samples() && Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert!(client.supports_binary_samples());

        let channels = vec![SampleChannelMeta {
            name: "iq_a".into(),
            unit: "A".into(),
        }];
        client
            .send_sample_batch(
                2,
                1,
                Some(&channels),
                2,
                &[0.001, 1.25, 0.002, 2.5],
                Duration::from_secs(1),
            )
            .unwrap();
        client
            .send_sample_batch(2, 2, None, 2, &[0.003, 3.75], Duration::from_secs(1))
            .unwrap();

        let captured = sink.batches.lock().unwrap().clone();
        assert_eq!(captured.len(), 2);
        assert_eq!(captured[0].0, 2);
        assert_eq!(captured[0].1, 1);
        assert_eq!(captured[0].2, Some(channels));
        assert_eq!(captured[0].3, 2);
        assert_eq!(captured[0].4, vec![0.001, 1.25, 0.002, 2.5]);
        assert_eq!(captured[1].1, 2);
        assert_eq!(captured[1].2, None);
        assert_eq!(captured[1].4, vec![0.003, 3.75]);

        stop.store(true, Ordering::Release);
        worker.join().unwrap();
        assert!(!path.exists());
    }
}
