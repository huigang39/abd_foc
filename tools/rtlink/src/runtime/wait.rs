use std::time::Duration;

pub struct DeadlineWaiter {
    #[cfg(windows)]
    timer: *mut std::ffi::c_void,
}

impl Default for DeadlineWaiter {
    fn default() -> Self {
        Self::new()
    }
}

impl DeadlineWaiter {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            timer: unsafe {
                windows::CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 2, 0x0010_0002)
            },
        }
    }

    pub fn wait(&self, duration: Duration) {
        if duration.is_zero() {
            return;
        }

        if duration < Duration::from_millis(1) {
            let deadline = std::time::Instant::now() + duration;
            loop {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    return;
                }
                if remaining > Duration::from_micros(60) {
                    std::thread::yield_now();
                } else {
                    std::hint::spin_loop();
                }
            }
        }
        #[cfg(windows)]
        if !self.timer.is_null() {
            let due = -(duration.as_nanos().div_ceil(100).min(i64::MAX as u128) as i64);
            unsafe {
                if windows::SetWaitableTimer(self.timer, &due, 0, None, std::ptr::null(), 0) != 0
                    && windows::WaitForSingleObject(self.timer, u32::MAX) == 0
                {
                    return;
                }
            }
        }
        std::thread::sleep(duration);
    }
}

#[cfg(windows)]
impl Drop for DeadlineWaiter {
    fn drop(&mut self) {
        if !self.timer.is_null() {
            unsafe {
                windows::CloseHandle(self.timer);
            }
        }
    }
}

#[cfg(windows)]
#[allow(non_snake_case)]
mod windows {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn CreateWaitableTimerExW(
            attributes: *const c_void,
            name: *const u16,
            flags: u32,
            access: u32,
        ) -> *mut c_void;
        pub fn SetWaitableTimer(
            timer: *mut c_void,
            due: *const i64,
            period: i32,
            callback: Option<unsafe extern "system" fn(*const c_void, u32, u32)>,
            arg: *const c_void,
            resume: i32,
        ) -> i32;
        pub fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        pub fn CloseHandle(handle: *mut c_void) -> i32;
    }
}
