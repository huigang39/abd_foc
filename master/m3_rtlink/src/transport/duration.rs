use std::time::{Duration, Instant};

pub const MAX_CAPTURE_MS: u64 = 86_400_000;
pub const MAX_CONTROL_MS: u64 = 600_000;

pub fn from_ms(ms: u64) -> Option<Duration> {
    (ms > 0).then(|| Duration::from_millis(ms))
}

pub fn text(ms: u64) -> String {
    if ms == 0 {
        "不限".to_owned()
    } else {
        format!("{ms} ms")
    }
}

pub fn validate(ms: u64, max: u64) -> Result<(), String> {
    if ms > max {
        return Err(format!("--duration-ms 须为 0(不限) 或 1~{max} ms"));
    }
    Ok(())
}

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
        #[cfg(windows)]
        {
            unsafe {
                timeBeginPeriod(1);
                let timer = CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 2, 0x1F0003);
                Self {
                    timer: if timer.is_null() {
                        CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0, 0x1F0003)
                    } else {
                        timer
                    },
                }
            }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }

    pub fn wait(&self, duration: Duration) {
        if duration.is_zero() {
            return;
        }
        let deadline = Instant::now() + duration;
        #[cfg(windows)]
        if !self.timer.is_null() {
            let sleep_part = duration.saturating_sub(Duration::from_micros(250));
            if !sleep_part.is_zero() {
                let due = -((sleep_part.as_nanos() / 100).max(1) as i64);
                let wait_ms = (sleep_part.as_millis().min(u32::MAX as u128 - 20) as u32)
                    .saturating_add(20)
                    .max(50);
                unsafe {
                    if SetWaitableTimer(self.timer, &due, 0, 0, 0, 0) != 0 {
                        WaitForSingleObject(self.timer, wait_ms);
                    }
                }
            }
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
            return;
        }
        let coarse = duration.saturating_sub(Duration::from_micros(500));
        if !coarse.is_zero() {
            std::thread::sleep(coarse);
        }
        while Instant::now() < deadline {
            std::hint::spin_loop();
        }
    }
}

#[cfg(windows)]
impl Drop for DeadlineWaiter {
    fn drop(&mut self) {
        unsafe {
            if !self.timer.is_null() {
                CloseHandle(self.timer);
            }
            timeEndPeriod(1);
        }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateWaitableTimerExW(
        attrs: *const std::ffi::c_void,
        name: *const u16,
        flags: u32,
        access: u32,
    ) -> *mut std::ffi::c_void;
    fn SetWaitableTimer(
        timer: *mut std::ffi::c_void,
        due: *const i64,
        period: i32,
        routine: usize,
        arg: usize,
        resume: i32,
    ) -> i32;
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, millis: u32) -> u32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "winmm")]
unsafe extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
    fn timeEndPeriod(period: u32) -> u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_unlimited_and_caps_are_enforced() {
        assert!(validate(0, MAX_CAPTURE_MS).is_ok());
        assert!(validate(1, MAX_CAPTURE_MS).is_ok());
        assert!(validate(MAX_CAPTURE_MS, MAX_CAPTURE_MS).is_ok());
        let error = validate(MAX_CAPTURE_MS + 1, MAX_CAPTURE_MS).unwrap_err();
        assert_eq!(error, "--duration-ms 须为 0(不限) 或 1~86400000 ms");
        assert!(validate(0, MAX_CONTROL_MS).is_ok());
        assert!(validate(MAX_CONTROL_MS, MAX_CONTROL_MS).is_ok());
        assert!(validate(MAX_CONTROL_MS + 1, MAX_CONTROL_MS).is_err());
        assert_eq!(from_ms(0), None);
        assert_eq!(from_ms(1500), Some(Duration::from_millis(1500)));
        assert_eq!(text(0), "不限");
        assert_eq!(text(250), "250 ms");
    }
}
