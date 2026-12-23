use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RealtimeMode {
    #[default]
    Normal,
    HighPerformance,
}

impl RealtimeMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "high_performance" | "high-performance" | "high" | "realtime" | "spin" | "perf" => {
                Self::HighPerformance
            }
            _ => Self::Normal,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::HighPerformance => "high_performance",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "普通",
            Self::HighPerformance => "高性能",
        }
    }
}

pub fn pick_dedicated_core_from_list(cores: &[usize]) -> Option<usize> {
    if cores.len() >= 4 {
        Some(cores[2])
    } else if cores.len() >= 2 {
        cores.last().copied()
    } else {
        None
    }
}

pub struct RealtimeScheduler {
    active: bool,
    pinned_core: Option<usize>,
    #[cfg(windows)]
    saved_affinity: Option<usize>,
    #[cfg(windows)]
    saved_priority: Option<i32>,
    #[cfg(target_os = "linux")]
    saved_cpuset: Option<libc::cpu_set_t>,
}

impl Default for RealtimeScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl RealtimeScheduler {
    pub fn new() -> Self {
        Self {
            active: false,
            pinned_core: None,
            #[cfg(windows)]
            saved_affinity: None,
            #[cfg(windows)]
            saved_priority: None,
            #[cfg(target_os = "linux")]
            saved_cpuset: None,
        }
    }

    pub fn is_busy_spin(&self) -> bool {
        self.active
    }

    pub fn apply(&mut self, mode: RealtimeMode, connected: bool) -> Option<usize> {
        let want_active = mode == RealtimeMode::HighPerformance && connected;
        if want_active == self.active {
            return self.pinned_core;
        }
        if want_active {
            self.enter_high_performance();
            self.active = true;
        } else {
            self.leave_high_performance();
            self.active = false;
            self.pinned_core = None;
        }
        self.pinned_core
    }

    pub fn wait_until(&self, deadline: Instant, shutdown: &AtomicBool) {
        while Instant::now() < deadline {
            if shutdown.load(Ordering::Acquire) {
                break;
            }
            std::hint::spin_loop();
        }
    }

    #[cfg(windows)]
    fn enter_high_performance(&mut self) {
        let cores = windows_available_cores();
        if let Some(core) = pick_dedicated_core_from_list(&cores)
            && core < usize::BITS as usize
        {
            let mask = 1usize << core;
            let prev = unsafe { SetThreadAffinityMask(GetCurrentThread(), mask) };
            if prev != 0 {
                if self.saved_affinity.is_none() {
                    self.saved_affinity = Some(prev);
                }
                self.pinned_core = Some(core);
            }
        }
        let thread = unsafe { GetCurrentThread() };
        let prev_prio = unsafe { GetThreadPriority(thread) };
        if prev_prio != THREAD_PRIORITY_ERROR_RETURN && self.saved_priority.is_none() {
            self.saved_priority = Some(prev_prio);
        }
        let target_prio = if cores.len() >= 4 && self.pinned_core.is_some() {
            THREAD_PRIORITY_HIGHEST
        } else {
            THREAD_PRIORITY_ABOVE_NORMAL
        };
        unsafe {
            SetThreadPriority(thread, target_prio);
            set_windows_power_throttling(thread, false);
        }
    }

    #[cfg(windows)]
    fn leave_high_performance(&mut self) {
        let thread = unsafe { GetCurrentThread() };
        if let Some(mask) = self.saved_affinity.take() {
            unsafe {
                SetThreadAffinityMask(thread, mask);
            }
        }
        if let Some(prio) = self.saved_priority.take() {
            unsafe {
                SetThreadPriority(thread, prio);
            }
        }
        unsafe {
            set_windows_power_throttling(thread, true);
        }
    }

    #[cfg(target_os = "linux")]
    fn enter_high_performance(&mut self) {
        unsafe {
            let mut prev: libc::cpu_set_t = std::mem::zeroed();
            if libc::sched_getaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &mut prev) == 0 {
                let mut cores = Vec::new();
                for cpu in 0..libc::CPU_SETSIZE as usize {
                    if libc::CPU_ISSET(cpu, &prev) {
                        cores.push(cpu);
                    }
                }
                if let Some(core) = pick_dedicated_core_from_list(&cores) {
                    let mut target: libc::cpu_set_t = std::mem::zeroed();
                    libc::CPU_ZERO(&mut target);
                    libc::CPU_SET(core, &mut target);
                    if libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &target)
                        == 0
                    {
                        if self.saved_cpuset.is_none() {
                            self.saved_cpuset = Some(prev);
                        }
                        self.pinned_core = Some(core);
                    }
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn leave_high_performance(&mut self) {
        if let Some(prev) = self.saved_cpuset.take() {
            unsafe {
                libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &prev);
            }
        }
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    fn enter_high_performance(&mut self) {}

    #[cfg(not(any(windows, target_os = "linux")))]
    fn leave_high_performance(&mut self) {}
}

impl Drop for RealtimeScheduler {
    fn drop(&mut self) {
        if self.active {
            self.leave_high_performance();
            self.active = false;
            self.pinned_core = None;
        }
    }
}

#[cfg(windows)]
const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
#[cfg(windows)]
const THREAD_PRIORITY_HIGHEST: i32 = 2;
#[cfg(windows)]
const THREAD_PRIORITY_ERROR_RETURN: i32 = 0x7FFF_FFFF;
#[cfg(windows)]
const THREAD_POWER_THROTTLING_INFO_CLASS: u32 = 4;
#[cfg(windows)]
const THREAD_POWER_THROTTLING_CURRENT_VERSION: u32 = 1;
#[cfg(windows)]
const THREAD_POWER_THROTTLING_EXECUTION_SPEED: u32 = 1;

#[cfg(windows)]
#[repr(C)]
struct ThreadPowerThrottlingState {
    version: u32,
    control_mask: u32,
    state_mask: u32,
}

#[cfg(windows)]
fn windows_available_cores() -> Vec<usize> {
    let mut proc_mask: usize = 0;
    let mut sys_mask: usize = 0;
    let ok = unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut proc_mask, &mut sys_mask) };
    let mut cores = Vec::new();
    if ok != 0 && proc_mask != 0 {
        for bit in 0..usize::BITS as usize {
            if (proc_mask & (1usize << bit)) != 0 {
                cores.push(bit);
            }
        }
    }
    cores
}

#[cfg(windows)]
unsafe fn set_windows_power_throttling(thread: *mut std::ffi::c_void, allow_throttling: bool) {
    let state = ThreadPowerThrottlingState {
        version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
        control_mask: if allow_throttling {
            0
        } else {
            THREAD_POWER_THROTTLING_EXECUTION_SPEED
        },
        state_mask: 0,
    };
    unsafe {
        let _ = SetThreadInformation(
            thread,
            THREAD_POWER_THROTTLING_INFO_CLASS,
            (&state as *const ThreadPowerThrottlingState).cast(),
            std::mem::size_of::<ThreadPowerThrottlingState>() as u32,
        );
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn GetCurrentThread() -> *mut std::ffi::c_void;
    fn GetProcessAffinityMask(
        process: *mut std::ffi::c_void,
        process_mask: *mut usize,
        system_mask: *mut usize,
    ) -> i32;
    fn SetThreadAffinityMask(thread: *mut std::ffi::c_void, mask: usize) -> usize;
    fn GetThreadPriority(thread: *mut std::ffi::c_void) -> i32;
    fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
    fn SetThreadInformation(
        thread: *mut std::ffi::c_void,
        info_class: u32,
        info: *const std::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn realtime_mode_parses_aliases_and_defaults_to_normal() {
        assert_eq!(RealtimeMode::parse("normal"), RealtimeMode::Normal);
        assert_eq!(RealtimeMode::parse(""), RealtimeMode::Normal);
        assert_eq!(
            RealtimeMode::parse("high_performance"),
            RealtimeMode::HighPerformance
        );
        assert_eq!(
            RealtimeMode::parse("high-performance"),
            RealtimeMode::HighPerformance
        );
        assert_eq!(
            RealtimeMode::parse("realtime"),
            RealtimeMode::HighPerformance
        );
        assert_eq!(RealtimeMode::Normal.as_str(), "normal");
        assert_eq!(RealtimeMode::HighPerformance.as_str(), "high_performance");
    }

    #[test]
    fn pick_core_avoids_core_zero_when_multi_core() {
        assert_eq!(pick_dedicated_core_from_list(&[]), None);
        assert_eq!(pick_dedicated_core_from_list(&[0]), None);
        assert_eq!(pick_dedicated_core_from_list(&[0, 1]), Some(1));
        assert_eq!(pick_dedicated_core_from_list(&[0, 1, 2]), Some(2));
        assert_eq!(pick_dedicated_core_from_list(&[0, 1, 2, 3, 4, 5]), Some(2));
        assert_eq!(pick_dedicated_core_from_list(&[1, 3, 5, 7]), Some(5));
    }

    #[test]
    fn scheduler_toggles_high_performance_and_restores_cleanly() {
        let mut sched = RealtimeScheduler::new();
        assert!(!sched.is_busy_spin());
        assert_eq!(sched.apply(RealtimeMode::HighPerformance, false), None);
        assert!(!sched.is_busy_spin());

        let core = sched.apply(RealtimeMode::HighPerformance, true);
        assert!(sched.is_busy_spin());
        let shutdown = AtomicBool::new(false);
        let start = Instant::now();
        sched.wait_until(start + Duration::from_micros(300), &shutdown);
        assert!(start.elapsed() >= Duration::from_micros(250));

        assert_eq!(sched.apply(RealtimeMode::Normal, true), None);
        assert!(!sched.is_busy_spin());
        let _ = core;
    }
}
