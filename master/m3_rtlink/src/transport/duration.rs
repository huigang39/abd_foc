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
    #[cfg(target_os = "macos")]
    numer: u32,
    #[cfg(target_os = "macos")]
    denom: u32,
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
        #[cfg(target_os = "macos")]
        {
            let mut tb = MacTimebase { numer: 1, denom: 1 };
            unsafe {
                if mach_timebase_info(&mut tb) != 0 || tb.numer == 0 || tb.denom == 0 {
                    tb = MacTimebase { numer: 1, denom: 1 };
                }
            }
            Self {
                numer: tb.numer,
                denom: tb.denom,
            }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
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
        #[cfg(target_os = "macos")]
        {
            let sleep_part = duration.saturating_sub(Duration::from_micros(120));
            if !sleep_part.is_zero() {
                let ns = sleep_part.as_nanos().min(u128::from(u64::MAX / 2)) as u64;
                let delta_ticks = (ns / u64::from(self.numer))
                    .saturating_mul(u64::from(self.denom))
                    .saturating_add(
                        ((ns % u64::from(self.numer)).saturating_mul(u64::from(self.denom)))
                            / u64::from(self.numer),
                    );
                unsafe {
                    let target = mach_absolute_time().saturating_add(delta_ticks);
                    let _ = mach_wait_until(target);
                }
            }
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
            return;
        }
        #[cfg(target_os = "linux")]
        {
            let sleep_part = duration.saturating_sub(Duration::from_micros(120));
            if !sleep_part.is_zero() {
                let mut now_ts = libc::timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                };
                if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now_ts) } == 0 {
                    let add_ns = sleep_part.as_nanos() as i64;
                    let total_ns = now_ts.tv_nsec as i64 + (add_ns % 1_000_000_000);
                    let target_ts = libc::timespec {
                        tv_sec: now_ts.tv_sec
                            + (add_ns / 1_000_000_000) as libc::time_t
                            + (total_ns / 1_000_000_000) as libc::time_t,
                        tv_nsec: (total_ns % 1_000_000_000) as _,
                    };
                    unsafe {
                        let _ = libc::clock_nanosleep(
                            libc::CLOCK_MONOTONIC,
                            libc::TIMER_ABSTIME,
                            &target_ts,
                            std::ptr::null_mut(),
                        );
                    }
                } else {
                    std::thread::sleep(sleep_part);
                }
            }
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
            return;
        }
        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        {
            let coarse = duration.saturating_sub(Duration::from_micros(500));
            if !coarse.is_zero() {
                std::thread::sleep(coarse);
            }
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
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

#[cfg(target_os = "macos")]
#[repr(C)]
struct MacTimebase {
    numer: u32,
    denom: u32,
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn mach_timebase_info(info: *mut MacTimebase) -> i32;
    fn mach_absolute_time() -> u64;
    fn mach_wait_until(deadline: u64) -> i32;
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
