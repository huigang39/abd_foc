use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::thread;

pub struct SystemVolumeMonitor {
    gain_bits: Arc<AtomicU32>,
    stopping: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl SystemVolumeMonitor {
    pub fn fixed(level: f32) -> Self {
        Self {
            gain_bits: Arc::new(AtomicU32::new(level.clamp(0.0, 1.0).to_bits())),
            stopping: Arc::new(AtomicBool::new(true)),
            worker: None,
        }
    }

    pub fn new_live() -> Self {
        #[cfg(target_os = "windows")]
        {
            let gain_bits = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
            let stopping = Arc::new(AtomicBool::new(false));
            let g_slot = Arc::clone(&gain_bits);
            let stop_flag = Arc::clone(&stopping);
            let worker = thread::Builder::new()
                .name("sys-vol".into())
                .spawn(move || windows_impl::run_loop(g_slot, stop_flag))
                .ok();
            Self {
                gain_bits,
                stopping,
                worker,
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            Self::fixed(1.0)
        }
    }

    pub fn gain(&self) -> f64 {
        let v = f32::from_bits(self.gain_bits.load(Ordering::Relaxed));
        if v.is_finite() {
            f64::from(v.clamp(0.0, 1.0))
        } else {
            1.0
        }
    }
}

impl Drop for SystemVolumeMonitor {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    };
    use std::thread;
    use std::time::{Duration, Instant};

    type HResult = i32;

    const COINIT_MULTITHREADED: u32 = 0;
    const CLSCTX_ALL: u32 = 23;
    const E_RENDER: u32 = 0;
    const E_CONSOLE: u32 = 0;
    const S_OK: HResult = 0;
    const S_FALSE: HResult = 1;
    const RPC_E_CHANGED_MODE: HResult = -2_147_417_850;

    #[repr(C)]
    #[derive(Clone, Copy)]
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
    const IID_IAUDIO_ENDPOINT_VOLUME: Guid = Guid {
        data1: 0x5CDF_2C82,
        data2: 0x841E,
        data3: 0x4546,
        data4: [0x97, 0x22, 0x0C, 0xF7, 0x40, 0x78, 0x22, 0x9A],
    };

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

    unsafe fn acquire_endpoint_volume() -> *mut c_void {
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
            return ptr::null_mut();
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
            return ptr::null_mut();
        }
        let mut vol: *mut c_void = ptr::null_mut();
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
                &IID_IAUDIO_ENDPOINT_VOLUME,
                CLSCTX_ALL,
                ptr::null_mut(),
                &mut vol,
            )
        };
        unsafe { com_release(device) };
        if hr < 0 {
            return ptr::null_mut();
        }
        vol
    }

    unsafe fn read_endpoint_gain(vol: *mut c_void) -> Option<f32> {
        if vol.is_null() {
            return None;
        }
        let get_scalar: unsafe extern "system" fn(*mut c_void, *mut f32) -> HResult =
            unsafe { std::mem::transmute(*com_vtable(vol).add(9)) };
        let get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> HResult =
            unsafe { std::mem::transmute(*com_vtable(vol).add(15)) };
        let mut scalar = 1.0_f32;
        let mut muted = 0_i32;
        let hr_s = unsafe { get_scalar(vol, &mut scalar) };
        let hr_m = unsafe { get_mute(vol, &mut muted) };
        if hr_s < 0 || hr_m < 0 {
            return None;
        }
        if muted != 0 {
            Some(0.0)
        } else if scalar.is_finite() {
            Some(scalar.clamp(0.0, 1.0))
        } else {
            Some(1.0)
        }
    }

    pub(super) fn run_loop(gain_bits: Arc<AtomicU32>, stopping: Arc<AtomicBool>) {
        let co_hr = unsafe { CoInitializeEx(ptr::null_mut(), COINIT_MULTITHREADED) };
        let should_uninit = co_hr == S_OK || co_hr == S_FALSE;
        if co_hr < 0 && co_hr != RPC_E_CHANGED_MODE {
            return;
        }

        let mut vol: *mut c_void = ptr::null_mut();
        let mut last_reacquire = Instant::now() - Duration::from_secs(10);

        while !stopping.load(Ordering::Acquire) {
            if vol.is_null() || last_reacquire.elapsed() >= Duration::from_secs(2) {
                unsafe { com_release(vol) };
                vol = unsafe { acquire_endpoint_volume() };
                last_reacquire = Instant::now();
            }
            if let Some(level) = unsafe { read_endpoint_gain(vol) } {
                gain_bits.store(level.to_bits(), Ordering::Relaxed);
            } else {
                unsafe { com_release(vol) };
                vol = ptr::null_mut();
            }
            thread::sleep(Duration::from_millis(50));
        }

        unsafe { com_release(vol) };
        if should_uninit {
            unsafe { CoUninitialize() };
        }
    }

    #[cfg(test)]
    pub(super) fn read_once_for_test() -> Option<f32> {
        let co_hr = unsafe { CoInitializeEx(ptr::null_mut(), COINIT_MULTITHREADED) };
        let should_uninit = co_hr == S_OK || co_hr == S_FALSE;
        if co_hr < 0 && co_hr != RPC_E_CHANGED_MODE {
            return None;
        }
        let vol = unsafe { acquire_endpoint_volume() };
        let res = unsafe { read_endpoint_gain(vol) };
        unsafe { com_release(vol) };
        if should_uninit {
            unsafe { CoUninitialize() };
        }
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_monitor_clamps_to_unit_range() {
        assert_eq!(SystemVolumeMonitor::fixed(1.5).gain(), 1.0);
        assert_eq!(SystemVolumeMonitor::fixed(-0.5).gain(), 0.0);
        assert!((SystemVolumeMonitor::fixed(0.4).gain() - 0.4).abs() < 1e-6);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_endpoint_volume_reads_cleanly_in_range() {
        if let Some(v) = windows_impl::read_once_for_test() {
            assert!((0.0..=1.0).contains(&v));
        }
    }
}
