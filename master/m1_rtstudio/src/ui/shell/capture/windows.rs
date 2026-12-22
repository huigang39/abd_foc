use super::{RecordingOutcome, encode_bgra_top_down_png};
use std::{
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{GlobalFree, HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, ClientToScreen, CreateCompatibleDC,
            CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HALFTONE, HBITMAP,
            HDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject, SetBrushOrgEx, SetStretchBltMode,
            StretchBlt,
        },
        Media::MediaFoundation::{
            IMFAttributes, IMFSinkWriter, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE,
            MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
            MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
            MF_VERSION, MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer,
            MFCreateSample, MFCreateSinkWriterFromURL, MFMediaType_Video, MFSTARTUP_NOSOCKET,
            MFShutdown, MFStartup, MFVideoFormat_H264, MFVideoFormat_RGB32,
            MFVideoInterlace_Progressive,
        },
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::CF_HDROP,
            Threading::GetCurrentProcessId,
        },
        UI::{
            Shell::DROPFILES,
            WindowsAndMessaging::{
                CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, EnumWindows, GA_ROOT,
                GWL_EXSTYLE, GetAncestor, GetClientRect, GetCursorInfo, GetForegroundWindow,
                GetIconInfo, GetWindowLongW, GetWindowThreadProcessId, ICONINFO, IsIconic,
                IsWindow, IsWindowVisible, WS_EX_TOOLWINDOW,
            },
        },
    },
    core::{BOOL, PCWSTR},
};

const PW_CLIENTONLY_RENDERFULLCONTENT: u32 = 0x0000_0003;
const RECORDING_FPS: u32 = 30;
const MAX_VIDEO_WIDTH: u32 = 3840;
const MAX_VIDEO_HEIGHT: u32 = 2160;

pub(super) fn recording_extension() -> &'static str {
    "mp4"
}

pub(super) fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    use windows::Win32::Foundation::HANDLE;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0u16, 0u16]).collect();
    let header_bytes = std::mem::size_of::<DROPFILES>();
    let total_bytes = header_bytes + wide.len() * std::mem::size_of::<u16>();

    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total_bytes)
            .map_err(|e| format!("分配剪贴板内存失败: {e}"))?;
        let ptr = GlobalLock(mem) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err("锁定剪贴板内存失败".to_owned());
        }
        let drop_files = DROPFILES {
            pFiles: header_bytes as u32,
            pt: POINT { x: 0, y: 0 },
            fNC: BOOL(0),
            fWide: BOOL(1),
        };
        std::ptr::write(ptr as *mut DROPFILES, drop_files);
        std::ptr::copy_nonoverlapping(
            wide.as_ptr() as *const u8,
            ptr.add(header_bytes),
            wide.len() * std::mem::size_of::<u16>(),
        );
        let _ = GlobalUnlock(mem);

        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        if !opened {
            let _ = GlobalFree(Some(mem));
            return Err("无法打开系统剪贴板".to_owned());
        }
        let result = EmptyClipboard()
            .and_then(|_| SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(mem.0))).map(|_| ()));
        let _ = CloseClipboard();
        if let Err(err) = result {
            let _ = GlobalFree(Some(mem));
            return Err(format!("写入系统剪贴板失败: {err}"));
        }
    }
    Ok(())
}

pub(super) fn resolve_target_window() -> Option<usize> {
    let pid = unsafe { GetCurrentProcessId() };
    let fg = unsafe { GetForegroundWindow() };
    if !fg.0.is_null() {
        let root = unsafe { GetAncestor(fg, GA_ROOT) };
        let candidate = if root.0.is_null() { fg } else { root };
        if is_capturable_process_window(candidate, pid) {
            return Some(candidate.0 as usize);
        }
    }
    find_largest_process_window(pid).map(|hwnd| hwnd.0 as usize)
}

fn is_capturable_process_window(hwnd: HWND, pid: u32) -> bool {
    unsafe {
        if hwnd.0.is_null() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        let mut owner_pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut owner_pid));
        if owner_pid != pid {
            return false;
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }
        let mut rect = RECT::default();
        if GetClientRect(hwnd, &mut rect).is_err() {
            return false;
        }
        (rect.right - rect.left) >= 64 && (rect.bottom - rect.top) >= 64
    }
}

fn find_largest_process_window(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        best: Option<(i64, HWND)>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = unsafe { &mut *(lparam.0 as *mut Search) };
        if is_capturable_process_window(hwnd, state.pid) {
            let mut rect = RECT::default();
            if unsafe { GetClientRect(hwnd, &mut rect) }.is_ok() {
                let area = i64::from(rect.right - rect.left) * i64::from(rect.bottom - rect.top);
                if state.best.is_none_or(|(best_area, _)| area > best_area) {
                    state.best = Some((area, hwnd));
                }
            }
        }
        BOOL(1)
    }

    let mut search = Search { pid, best: None };
    let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(&mut search as *mut Search as isize)) };
    search.best.map(|(_, hwnd)| hwnd)
}

fn target_hwnd(preferred: Option<usize>) -> Result<HWND, String> {
    if let Some(raw) = preferred {
        let hwnd = HWND(raw as *mut c_void);
        if unsafe { IsWindow(Some(hwnd)).as_bool() && !IsIconic(hwnd).as_bool() } {
            return Ok(hwnd);
        }
    }
    let pid = unsafe { GetCurrentProcessId() };
    find_largest_process_window(pid).ok_or_else(|| "未找到可截取的工作台窗口".to_owned())
}

struct DibSurface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl DibSurface {
    fn new(width: u32, height: u32, top_down: bool) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("窗口尺寸无效".to_owned());
        }
        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.0.is_null() {
                return Err("无法获取屏幕绘制上下文".to_owned());
            }
            let dc = CreateCompatibleDC(Some(screen_dc));
            ReleaseDC(None, screen_dc);
            if dc.0.is_null() {
                return Err("无法创建内存绘制上下文".to_owned());
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: if top_down {
                        -(height as i32)
                    } else {
                        height as i32
                    },
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits_ptr: *mut c_void = std::ptr::null_mut();
            let bitmap =
                match CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) {
                    Ok(bmp) if !bmp.0.is_null() && !bits_ptr.is_null() => bmp,
                    _ => {
                        let _ = DeleteDC(dc);
                        return Err("无法分配截屏图像缓冲区".to_owned());
                    }
                };
            let old = SelectObject(dc, HGDIOBJ(bitmap.0));
            Ok(Self {
                dc,
                bitmap,
                old,
                bits: bits_ptr as *mut u8,
                width,
                height,
            })
        }
    }

    fn byte_len(&self) -> usize {
        (self.width as usize) * (self.height as usize) * 4
    }

    fn pixels(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, self.byte_len()) }
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.byte_len()) }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

fn client_size(hwnd: HWND) -> Result<(u32, u32), String> {
    let mut rect = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rect) }.map_err(|_| "无法读取窗口尺寸".to_owned())?;
    let w = (rect.right - rect.left).max(0) as u32;
    let h = (rect.bottom - rect.top).max(0) as u32;
    if w == 0 || h == 0 {
        return Err("窗口已最小化或不可见".to_owned());
    }
    Ok((w, h))
}

fn render_window_into_dib(
    hwnd: HWND,
    surface: &mut DibSurface,
    draw_cursor: bool,
) -> Result<(), String> {
    unsafe {
        let ok = PrintWindow(
            hwnd,
            surface.dc,
            PRINT_WINDOW_FLAGS(PW_CLIENTONLY_RENDERFULLCONTENT),
        )
        .as_bool();
        if !ok {
            let mut origin = POINT::default();
            if !ClientToScreen(hwnd, &mut origin).as_bool() {
                return Err("无法读取窗口屏幕坐标".to_owned());
            }
            let screen_dc = GetDC(None);
            if screen_dc.0.is_null() {
                return Err("无法读取屏幕画面".to_owned());
            }
            let copied = BitBlt(
                surface.dc,
                0,
                0,
                surface.width as i32,
                surface.height as i32,
                Some(screen_dc),
                origin.x,
                origin.y,
                SRCCOPY,
            );
            ReleaseDC(None, screen_dc);
            copied.map_err(|_| "无法复制窗口画面".to_owned())?;
        }
        if draw_cursor {
            overlay_cursor(
                hwnd,
                surface.dc,
                surface.width as i32,
                surface.height as i32,
            );
        }
    }
    Ok(())
}

unsafe fn overlay_cursor(hwnd: HWND, target_dc: HDC, width: i32, height: i32) {
    let mut info = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetCursorInfo(&mut info) }.is_err()
        || info.flags != CURSOR_SHOWING
        || info.hCursor.0.is_null()
    {
        return;
    }
    let mut origin = POINT::default();
    if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
        return;
    }
    let local_x = info.ptScreenPos.x - origin.x;
    let local_y = info.ptScreenPos.y - origin.y;
    if local_x < 0 || local_y < 0 || local_x >= width || local_y >= height {
        return;
    }
    let mut hotspot_x = 0i32;
    let mut hotspot_y = 0i32;
    let mut icon_info = ICONINFO::default();
    if unsafe { GetIconInfo(info.hCursor.into(), &mut icon_info) }.is_ok() {
        hotspot_x = icon_info.xHotspot as i32;
        hotspot_y = icon_info.yHotspot as i32;
        if !icon_info.hbmMask.0.is_null() {
            let _ = unsafe { DeleteObject(HGDIOBJ(icon_info.hbmMask.0)) };
        }
        if !icon_info.hbmColor.0.is_null() {
            let _ = unsafe { DeleteObject(HGDIOBJ(icon_info.hbmColor.0)) };
        }
    }
    let _ = unsafe {
        DrawIconEx(
            target_dc,
            local_x - hotspot_x,
            local_y - hotspot_y,
            info.hCursor.into(),
            0,
            0,
            0,
            None,
            DI_NORMAL,
        )
    };
}

pub(super) fn capture_window_png(preferred_window: Option<usize>) -> Result<Vec<u8>, String> {
    let hwnd = target_hwnd(preferred_window)?;
    let (w, h) = client_size(hwnd)?;
    let mut surface = DibSurface::new(w, h, true)?;
    render_window_into_dib(hwnd, &mut surface, false)?;
    encode_bgra_top_down_png(w, h, surface.pixels())
}

fn normalized_video_size(width: u32, height: u32) -> (u32, u32) {
    let mut w = width.max(2);
    let mut h = height.max(2);
    if w > MAX_VIDEO_WIDTH || h > MAX_VIDEO_HEIGHT {
        let scale_w = MAX_VIDEO_WIDTH as f64 / w as f64;
        let scale_h = MAX_VIDEO_HEIGHT as f64 / h as f64;
        let scale = scale_w.min(scale_h);
        w = ((w as f64 * scale).floor() as u32).max(2);
        h = ((h as f64 * scale).floor() as u32).max(2);
    }
    ((w & !1).max(2), (h & !1).max(2))
}

fn pack_u64(hi: u32, lo: u32) -> u64 {
    (u64::from(hi) << 32) | u64::from(lo)
}

fn compute_bitrate(width: u32, height: u32, fps: u32) -> u32 {
    let pixels_per_sec = u64::from(width) * u64::from(height) * u64::from(fps);
    (pixels_per_sec / 10).clamp(2_500_000, 16_000_000) as u32
}

struct ComMfGuard {
    com_initialized: bool,
    mf_started: bool,
}

impl ComMfGuard {
    fn new() -> Result<Self, String> {
        let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let com_initialized = com_hr.is_ok();
        if let Err(e) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) } {
            if com_initialized {
                unsafe { CoUninitialize() };
            }
            return Err(format!("初始化 Media Foundation 失败: {e}"));
        }
        Ok(Self {
            com_initialized,
            mf_started: true,
        })
    }
}

impl Drop for ComMfGuard {
    fn drop(&mut self) {
        if self.mf_started {
            let _ = unsafe { MFShutdown() };
        }
        if self.com_initialized {
            unsafe { CoUninitialize() };
        }
    }
}

struct Mp4Writer {
    writer: IMFSinkWriter,
    stream_index: u32,
    width: u32,
    height: u32,
    fps: u32,
    last_timestamp_hns: Option<i64>,
    frames_written: u64,
    _guard: ComMfGuard,
}

impl Mp4Writer {
    fn create(path: &Path, width: u32, height: u32, fps: u32) -> Result<Self, String> {
        let guard = ComMfGuard::new()?;
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let writer = unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            let writer_res = if MFCreateAttributes(&mut attrs, 1).is_ok() {
                if let Some(ref a) = attrs {
                    let _ = a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
                }
                MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, attrs.as_ref())
            } else {
                MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, None)
            };
            writer_res.or_else(|_| MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, None))
        }
        .map_err(|e| format!("无法创建 MP4 写入器: {e}"))?;

        let out_type =
            unsafe { MFCreateMediaType() }.map_err(|e| format!("无法创建视频输出格式: {e}"))?;
        unsafe {
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .and_then(|_| out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264))
                .and_then(|_| {
                    out_type.SetUINT32(&MF_MT_AVG_BITRATE, compute_bitrate(width, height, fps))
                })
                .and_then(|_| {
                    out_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                })
                .and_then(|_| out_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height)))
                .and_then(|_| out_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1)))
                .and_then(|_| out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1)))
        }
        .map_err(|e| format!("配置 H.264 输出参数失败: {e}"))?;

        let stream_index =
            unsafe { writer.AddStream(&out_type) }.map_err(|e| format!("添加视频流失败: {e}"))?;

        let in_type =
            unsafe { MFCreateMediaType() }.map_err(|e| format!("无法创建视频输入格式: {e}"))?;
        unsafe {
            in_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .and_then(|_| in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32))
                .and_then(|_| {
                    in_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                })
                .and_then(|_| in_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(width, height)))
                .and_then(|_| in_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps, 1)))
                .and_then(|_| in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1)))
                .and_then(|_| in_type.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4))
        }
        .map_err(|e| format!("配置 RGB32 输入参数失败: {e}"))?;

        unsafe { writer.SetInputMediaType(stream_index, &in_type, None) }
            .map_err(|e| format!("绑定视频编码输入格式失败: {e}"))?;
        unsafe { writer.BeginWriting() }.map_err(|e| format!("启动视频写入失败: {e}"))?;

        Ok(Self {
            writer,
            stream_index,
            width,
            height,
            fps,
            last_timestamp_hns: None,
            frames_written: 0,
            _guard: guard,
        })
    }

    fn write_frame(&mut self, bgra_top_down: &[u8], timestamp_hns: i64) -> Result<(), String> {
        let expected = (self.width as usize) * (self.height as usize) * 4;
        if bgra_top_down.len() < expected {
            return Err("视频帧缓冲区大小不足".to_owned());
        }
        let sample_time = match self.last_timestamp_hns {
            Some(prev) if timestamp_hns <= prev => prev + 1,
            _ => timestamp_hns.max(0),
        };
        let duration_hns = 10_000_000i64 / i64::from(self.fps.max(1));

        unsafe {
            let buffer = MFCreateMemoryBuffer(expected as u32)
                .map_err(|e| format!("分配视频帧缓冲失败: {e}"))?;
            let mut dest_ptr = std::ptr::null_mut();
            buffer
                .Lock(&mut dest_ptr, None, None)
                .map_err(|e| format!("锁定视频帧缓冲失败: {e}"))?;
            std::ptr::copy_nonoverlapping(bgra_top_down.as_ptr(), dest_ptr, expected);
            let _ = buffer.Unlock();
            buffer
                .SetCurrentLength(expected as u32)
                .map_err(|e| format!("设置视频帧长度失败: {e}"))?;

            let sample = MFCreateSample().map_err(|e| format!("创建视频帧样本失败: {e}"))?;
            sample
                .AddBuffer(&buffer)
                .and_then(|_| sample.SetSampleTime(sample_time))
                .and_then(|_| sample.SetSampleDuration(duration_hns))
                .and_then(|_| self.writer.WriteSample(self.stream_index, &sample))
                .map_err(|e| format!("写入视频帧失败: {e}"))?;
        }
        self.last_timestamp_hns = Some(sample_time);
        self.frames_written += 1;
        Ok(())
    }

    fn finalize(self) -> Result<u64, String> {
        unsafe { self.writer.Finalize() }.map_err(|e| format!("封装 MP4 文件失败: {e}"))?;
        Ok(self.frames_written)
    }
}

fn blit_fitted(src: &DibSurface, dst: &mut DibSurface) {
    dst.pixels_mut().fill(0);
    let scale = (dst.width as f64 / src.width as f64).min(dst.height as f64 / src.height as f64);
    let draw_w = ((src.width as f64 * scale).round() as i32).clamp(1, dst.width as i32);
    let draw_h = ((src.height as f64 * scale).round() as i32).clamp(1, dst.height as i32);
    let offset_x = (dst.width as i32 - draw_w) / 2;
    let offset_y = (dst.height as i32 - draw_h) / 2;
    unsafe {
        SetStretchBltMode(dst.dc, HALFTONE);
        let _ = SetBrushOrgEx(dst.dc, 0, 0, None);
        let _ = StretchBlt(
            dst.dc,
            offset_x,
            offset_y,
            draw_w,
            draw_h,
            Some(src.dc),
            0,
            0,
            src.width as i32,
            src.height as i32,
            SRCCOPY,
        );
    }
}

pub(super) fn spawn_recording(
    preferred_window: Option<usize>,
    output_path: PathBuf,
    stop: Arc<AtomicBool>,
) -> Result<JoinHandle<Result<RecordingOutcome, String>>, String> {
    let hwnd = target_hwnd(preferred_window)?;
    let (init_w, init_h) = client_size(hwnd)?;
    let (enc_w, enc_h) = normalized_video_size(init_w, init_h);
    let raw_hwnd = hwnd.0 as usize;

    thread::Builder::new()
        .name("rtstudio-screen-recorder".to_owned())
        .spawn(move || record_loop(raw_hwnd, enc_w, enc_h, output_path, stop))
        .map_err(|e| format!("无法启动录屏线程: {e}"))
}

fn record_loop(
    raw_hwnd: usize,
    enc_w: u32,
    enc_h: u32,
    output_path: PathBuf,
    stop: Arc<AtomicBool>,
) -> Result<RecordingOutcome, String> {
    let hwnd = HWND(raw_hwnd as *mut c_void);
    let mut writer = Mp4Writer::create(&output_path, enc_w, enc_h, RECORDING_FPS)?;
    let mut encode_surface = DibSurface::new(enc_w, enc_h, true)?;
    let mut scratch_surface: Option<DibSurface> = None;
    let started = Instant::now();
    let frame_period = Duration::from_nanos(1_000_000_000 / u64::from(RECORDING_FPS));
    let mut next_tick = started;
    let mut have_frame = false;

    loop {
        let should_stop = stop.load(Ordering::Acquire);
        if should_stop && have_frame {
            break;
        }
        if !unsafe { IsWindow(Some(hwnd)).as_bool() } {
            if have_frame {
                break;
            }
            return Err("目标窗口已关闭".to_owned());
        }
        let captured = if unsafe { IsIconic(hwnd).as_bool() } {
            have_frame
        } else if let Ok((cur_w, cur_h)) = client_size(hwnd) {
            if cur_w == enc_w && cur_h == enc_h {
                render_window_into_dib(hwnd, &mut encode_surface, true).is_ok()
            } else {
                let needs_realloc = scratch_surface
                    .as_ref()
                    .is_none_or(|s| s.width != cur_w || s.height != cur_h);
                if needs_realloc {
                    scratch_surface = DibSurface::new(cur_w, cur_h, true).ok();
                }
                if let Some(ref mut scratch) = scratch_surface {
                    if render_window_into_dib(hwnd, scratch, true).is_ok() {
                        blit_fitted(scratch, &mut encode_surface);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
        } else {
            false
        };

        if captured {
            have_frame = true;
            let ts_hns = (started.elapsed().as_nanos() / 100) as i64;
            writer.write_frame(encode_surface.pixels(), ts_hns)?;
        }

        if should_stop {
            break;
        }
        next_tick += frame_period;
        let now = Instant::now();
        if next_tick > now {
            let mut remaining = next_tick - now;
            while !remaining.is_zero() {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let slice = remaining.min(Duration::from_millis(10));
                thread::sleep(slice);
                remaining = remaining.saturating_sub(slice);
            }
        } else {
            next_tick = now;
        }
    }

    if !have_frame {
        return Err("未能捕获有效画面".to_owned());
    }
    let frames = writer.finalize()?;
    Ok(RecordingOutcome {
        path: output_path,
        frames,
        duration: started.elapsed(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::MediaFoundation::{
        MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
        MFCreateSourceReaderFromURL,
    };

    #[test]
    fn video_size_clamps_and_aligns_to_even_dimensions() {
        assert_eq!(normalized_video_size(1381, 861), (1380, 860));
        assert_eq!(normalized_video_size(1, 1), (2, 2));
        let (w, h) = normalized_video_size(5120, 2880);
        assert!(w <= MAX_VIDEO_WIDTH && h <= MAX_VIDEO_HEIGHT);
        assert_eq!(w % 2, 0);
        assert_eq!(h % 2, 0);
    }

    #[test]
    fn mp4_writer_encodes_top_down_rgb32_with_correct_orientation_and_colors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("orientation_check.mp4");
        let width = 320u32;
        let height = 240u32;
        let mut frame = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            let is_top = y < height / 2;
            for x in 0..width {
                let idx = ((y * width + x) * 4) as usize;
                if is_top {
                    frame[idx] = 0;
                    frame[idx + 1] = 0;
                    frame[idx + 2] = 255;
                    frame[idx + 3] = 255;
                } else {
                    frame[idx] = 255;
                    frame[idx + 1] = 0;
                    frame[idx + 2] = 0;
                    frame[idx + 3] = 255;
                }
            }
        }

        let mut writer = Mp4Writer::create(&path, width, height, 30).unwrap();
        for i in 0..6i64 {
            writer.write_frame(&frame, i * 333_333).unwrap();
        }
        let written = writer.finalize().unwrap();
        assert_eq!(written, 6);

        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() > 256);
        assert!(bytes.windows(4).any(|w| w == b"ftyp"));

        let _guard = ComMfGuard::new().unwrap();
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 1).unwrap();
            attrs
                .as_ref()
                .unwrap()
                .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
                .unwrap();
            let reader =
                MFCreateSourceReaderFromURL(PCWSTR(wide.as_ptr()), attrs.as_ref()).unwrap();
            let out_type = MFCreateMediaType().unwrap();
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .unwrap();
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .unwrap();
            reader
                .SetCurrentMediaType(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    None,
                    &out_type,
                )
                .unwrap();
            let actual = reader
                .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
                .unwrap();
            let stride = actual.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(width * 4) as i32;
            let mut flags = 0u32;
            let mut sample = None;
            reader
                .ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )
                .unwrap();
            let sample = sample.expect("decoded first frame");
            let buf = sample.ConvertToContiguousBuffer().unwrap();
            let mut ptr = std::ptr::null_mut();
            let mut len = 0u32;
            buf.Lock(&mut ptr, None, Some(&mut len)).unwrap();
            let decoded = std::slice::from_raw_parts(ptr, len as usize).to_vec();
            let _ = buf.Unlock();

            let row_bytes = stride.unsigned_abs() as usize;
            let top_y = if stride >= 0 {
                20usize
            } else {
                (height as usize) - 21
            };
            let bot_y = if stride >= 0 {
                (height as usize) - 21
            } else {
                20usize
            };
            let top_px = &decoded[top_y * row_bytes + 160 * 4..top_y * row_bytes + 160 * 4 + 4];
            let bot_px = &decoded[bot_y * row_bytes + 160 * 4..bot_y * row_bytes + 160 * 4 + 4];
            assert!(
                top_px[2] > 180 && top_px[0] < 80,
                "expected top half red (BGR), got {top_px:?}, stride={stride}"
            );
            assert!(
                bot_px[0] > 180 && bot_px[2] < 80,
                "expected bottom half blue (BGR), got {bot_px:?}, stride={stride}"
            );
        }
    }
}
