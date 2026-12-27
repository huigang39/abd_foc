use crate::transport::duration::DeadlineWaiter;
use std::path::Path;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RealtimeMode {
    #[default]
    Normal,
    HighPerformance,
    Extreme,
}

impl RealtimeMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "extreme" | "top" | "ultra" | "elevated" | "realtime_elevated" | "admin" | "sudo" => {
                Self::Extreme
            }
            "high_performance" | "high-performance" | "performance" | "high" | "realtime"
            | "spin" | "perf" => Self::HighPerformance,
            _ => Self::Normal,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::HighPerformance => "high_performance",
            Self::Extreme => "extreme",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "普通",
            Self::HighPerformance => "性能",
            Self::Extreme => "顶级",
        }
    }
}

pub enum ElevationOutcome {
    AlreadyElevated,
    Spawned,
    Cancelled,
    Failed(String),
}

pub fn is_process_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(detect_process_elevated)
}

#[cfg(windows)]
fn detect_process_elevated() -> bool {
    unsafe {
        let mut token: *mut std::ffi::c_void = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 || token.is_null() {
            return false;
        }
        let mut elevation = TokenElevation {
            token_is_elevated: 0,
        };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            (&mut elevation as *mut TokenElevation).cast(),
            std::mem::size_of::<TokenElevation>() as u32,
            &mut ret_len,
        );
        let _ = CloseHandle(token);
        ok != 0 && elevation.token_is_elevated != 0
    }
}

#[cfg(target_os = "linux")]
fn detect_process_elevated() -> bool {
    if unsafe { libc::geteuid() == 0 } {
        return true;
    }
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(hex) = line.strip_prefix("CapEff:")
                && let Ok(mask) = u64::from_str_radix(hex.trim(), 16)
            {
                const CAP_SYS_NICE_BIT: u64 = 1u64 << 23;
                if (mask & CAP_SYS_NICE_BIT) != 0 {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(all(unix, not(target_os = "linux")))]
fn detect_process_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}

#[cfg(not(any(windows, unix)))]
fn detect_process_elevated() -> bool {
    false
}

fn build_daemon_args(
    profile_path: Option<&Path>,
    scope_shm_path: Option<&Path>,
    prefs_path: Option<&Path>,
    command_shm_path: &Path,
) -> Vec<String> {
    let mut args = vec![
        "daemon".to_owned(),
        "--shm".to_owned(),
        command_shm_path.display().to_string(),
    ];
    if let Some(scope_shm) = scope_shm_path {
        args.push("--scope-shm".to_owned());
        args.push(scope_shm.display().to_string());
    }
    if let Some(prof) = profile_path {
        args.push("--profile".to_owned());
        args.push(prof.display().to_string());
    }
    if let Some(prefs) = prefs_path {
        args.push("--prefs-path".to_owned());
        args.push(prefs.display().to_string());
    }
    args
}

#[cfg(windows)]
fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| matches!(c, ' ' | '\t' | '\n' | '"')) {
        return arg.to_owned();
    }
    let mut out = String::with_capacity(arg.len() + 4);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

pub fn spawn_elevated_daemon(
    exe: &Path,
    profile_path: Option<&Path>,
    scope_shm_path: Option<&Path>,
    prefs_path: Option<&Path>,
    command_shm_path: &Path,
) -> ElevationOutcome {
    if is_process_elevated() {
        return ElevationOutcome::AlreadyElevated;
    }
    let args = build_daemon_args(profile_path, scope_shm_path, prefs_path, command_shm_path);
    spawn_elevated_platform(exe, &args, command_shm_path)
}

#[cfg(windows)]
fn spawn_elevated_platform(
    exe: &Path,
    args: &[String],
    _discovery_path: &Path,
) -> ElevationOutcome {
    use std::os::windows::ffi::OsStrExt;
    let verb: Vec<u16> = std::ffi::OsStr::new("runas")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let file: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let joined = args
        .iter()
        .map(|a| quote_windows_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    let params: Vec<u16> = std::ffi::OsStr::new(&joined)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut sei = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: std::ptr::null_mut(),
        lp_verb: verb.as_ptr(),
        lp_file: file.as_ptr(),
        lp_parameters: params.as_ptr(),
        lp_directory: std::ptr::null(),
        n_show: SW_HIDE,
        h_inst_app: std::ptr::null_mut(),
        lp_id_list: std::ptr::null_mut(),
        lp_class: std::ptr::null(),
        hkey_class: std::ptr::null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: std::ptr::null_mut(),
        h_process: std::ptr::null_mut(),
    };
    let ok = unsafe { ShellExecuteExW(&mut sei) };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_CANCELLED {
            return ElevationOutcome::Cancelled;
        }
        return ElevationOutcome::Failed(format!("Win32 错误码 {err}"));
    }
    if !sei.h_process.is_null() {
        unsafe {
            let _ = CloseHandle(sei.h_process);
        }
    }
    ElevationOutcome::Spawned
}

#[cfg(target_os = "linux")]
fn spawn_elevated_platform(exe: &Path, args: &[String], discovery_path: &Path) -> ElevationOutcome {
    use std::process::{Command, Stdio};
    if Command::new("sudo")
        .args(["-n", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        return match Command::new("sudo")
            .arg("-n")
            .arg(exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => ElevationOutcome::Spawned,
            Err(e) => ElevationOutcome::Failed(format!("启动 sudo 失败: {e}")),
        };
    }

    let has_gui =
        std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some();
    if !has_gui {
        return ElevationOutcome::Failed(
            "当前终端无图形授权窗口且免密 sudo 不可用, 请使用 sudo rtlink daemon 启动".into(),
        );
    }

    let my_pid = u64::from(std::process::id());
    let mut child = match Command::new("pkexec")
        .arg(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return ElevationOutcome::Failed(format!("调用 pkexec 失败: {e}")),
    };

    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(45) {
        if let Ok(client) = rt_shared::shm::ShmCommandClient::open(discovery_path)
            && u64::from(client.server_pid()) != my_pid
        {
            return ElevationOutcome::Spawned;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return ElevationOutcome::Spawned;
                }
                if matches!(status.code(), Some(126 | 127)) {
                    return ElevationOutcome::Cancelled;
                }
                return ElevationOutcome::Failed(format!("pkexec 退出码 {:?}", status.code()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(e) => return ElevationOutcome::Failed(format!("等待 pkexec 失败: {e}")),
        }
    }
    ElevationOutcome::Failed("等待管理员授权超时".into())
}

#[cfg(target_os = "macos")]
fn spawn_elevated_platform(
    exe: &Path,
    args: &[String],
    _discovery_path: &Path,
) -> ElevationOutcome {
    use std::process::{Command, Stdio};
    if Command::new("sudo")
        .args(["-n", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        return match Command::new("sudo")
            .arg("-n")
            .arg(exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => ElevationOutcome::Spawned,
            Err(e) => ElevationOutcome::Failed(format!("启动 sudo 失败: {e}")),
        };
    }

    let shell_quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let mut cmd = shell_quote(&exe.display().to_string());
    for a in args {
        cmd.push(' ');
        cmd.push_str(&shell_quote(a));
    }
    cmd.push_str(" >/dev/null 2>&1 &");
    let escaped = cmd.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("do shell script \"{escaped}\" with administrator privileges");
    match Command::new("osascript")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(s) if s.success() => ElevationOutcome::Spawned,
        Ok(_) => ElevationOutcome::Cancelled,
        Err(e) => ElevationOutcome::Failed(format!("调用 osascript 失败: {e}")),
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn spawn_elevated_platform(
    _exe: &Path,
    _args: &[String],
    _discovery_path: &Path,
) -> ElevationOutcome {
    ElevationOutcome::Failed("当前平台不支持自动提权".into())
}

#[cfg(any(windows, target_os = "linux", test))]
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
    applied_mode: Option<RealtimeMode>,
    pinned_core: Option<usize>,
    #[cfg(windows)]
    saved_affinity: Option<usize>,
    #[cfg(windows)]
    saved_priority: Option<i32>,
    #[cfg(windows)]
    saved_priority_class: Option<u32>,
    #[cfg(windows)]
    mmcss_handle: *mut std::ffi::c_void,
    #[cfg(windows)]
    timer_res_active: bool,
    #[cfg(windows)]
    working_set_locked: bool,
    #[cfg(target_os = "linux")]
    saved_cpuset: Option<libc::cpu_set_t>,
    #[cfg(target_os = "linux")]
    dma_latency_file: Option<std::fs::File>,
    #[cfg(target_os = "linux")]
    memory_locked: bool,
    #[cfg(target_os = "macos")]
    mach_rt_active: bool,
}

unsafe impl Send for RealtimeScheduler {}

impl Default for RealtimeScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl RealtimeScheduler {
    pub fn new() -> Self {
        Self {
            applied_mode: None,
            pinned_core: None,
            #[cfg(windows)]
            saved_affinity: None,
            #[cfg(windows)]
            saved_priority: None,
            #[cfg(windows)]
            saved_priority_class: None,
            #[cfg(windows)]
            mmcss_handle: std::ptr::null_mut(),
            #[cfg(windows)]
            timer_res_active: false,
            #[cfg(windows)]
            working_set_locked: false,
            #[cfg(target_os = "linux")]
            saved_cpuset: None,
            #[cfg(target_os = "linux")]
            dma_latency_file: None,
            #[cfg(target_os = "linux")]
            memory_locked: false,
            #[cfg(target_os = "macos")]
            mach_rt_active: false,
        }
    }

    pub fn is_busy_spin(&self) -> bool {
        matches!(
            self.applied_mode,
            Some(RealtimeMode::HighPerformance | RealtimeMode::Extreme)
        )
    }

    pub fn active_mode(&self) -> Option<RealtimeMode> {
        self.applied_mode
    }

    pub fn apply(&mut self, mode: RealtimeMode, connected: bool) -> Option<usize> {
        let target = connected.then_some(mode);
        if target == self.applied_mode {
            return self.pinned_core;
        }
        if self.applied_mode.is_some() {
            self.leave_active();
            self.applied_mode = None;
            self.pinned_core = None;
        }
        if let Some(next_mode) = target {
            self.enter_mode(next_mode);
            self.applied_mode = Some(next_mode);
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

    pub fn wait_until_hybrid(
        &self,
        deadline: Instant,
        waiter: &DeadlineWaiter,
        shutdown: &AtomicBool,
    ) {
        let now = Instant::now();
        if deadline <= now {
            return;
        }
        let rem = deadline - now;
        match self.applied_mode {
            Some(RealtimeMode::Extreme) => {
                if rem > Duration::from_millis(12) {
                    waiter.wait(rem - Duration::from_micros(1200));
                }
                self.wait_until(deadline, shutdown);
            }
            Some(RealtimeMode::HighPerformance) => {
                if rem > Duration::from_micros(950) {
                    waiter.wait(rem - Duration::from_micros(550));
                }
                self.wait_until(deadline, shutdown);
            }
            _ => {
                waiter.wait(rem.min(Duration::from_millis(10)));
            }
        }
    }

    #[cfg(windows)]
    fn enter_mode(&mut self, mode: RealtimeMode) {
        let process = unsafe { GetCurrentProcess() };
        let thread = unsafe { GetCurrentThread() };

        let prev_class = unsafe { GetPriorityClass(process) };
        if prev_class != 0 && self.saved_priority_class.is_none() {
            self.saved_priority_class = Some(prev_class);
        }
        let prev_prio = unsafe { GetThreadPriority(thread) };
        if prev_prio != THREAD_PRIORITY_ERROR_RETURN && self.saved_priority.is_none() {
            self.saved_priority = Some(prev_prio);
        }

        unsafe {
            set_windows_process_power_throttling(process, false);
            set_windows_power_throttling(thread, false);
        }
        if set_windows_timer_resolution(true) {
            self.timer_res_active = true;
        }

        if mode == RealtimeMode::Normal {
            unsafe {
                let _ = SetPriorityClass(process, ABOVE_NORMAL_PRIORITY_CLASS);
                let _ = SetThreadPriority(thread, THREAD_PRIORITY_ABOVE_NORMAL);
            }
            return;
        }

        let cores = windows_preferred_rt_cores();
        if let Some(core) = pick_dedicated_core_from_list(&cores)
            && core < usize::BITS as usize
        {
            let mask = 1usize << core;
            let prev = unsafe { SetThreadAffinityMask(thread, mask) };
            if prev != 0 {
                if self.saved_affinity.is_none() {
                    self.saved_affinity = Some(prev);
                }
                self.pinned_core = Some(core);
            }
        }

        unsafe {
            let _ = SetThreadPriorityBoost(thread, 0);
        }

        if mode == RealtimeMode::Extreme {
            enable_windows_realtime_privileges();
            let set_rt = unsafe { SetPriorityClass(process, REALTIME_PRIORITY_CLASS) };
            let actual_class = unsafe { GetPriorityClass(process) };
            if set_rt == 0 || actual_class != REALTIME_PRIORITY_CLASS {
                unsafe {
                    let _ = SetPriorityClass(process, HIGH_PRIORITY_CLASS);
                }
                self.mmcss_handle = enter_windows_mmcss();
            } else {
                self.working_set_locked = lock_windows_working_set(process, true);
            }
            let target_prio = if cores.len() >= 4 && self.pinned_core.is_some() {
                THREAD_PRIORITY_TIME_CRITICAL
            } else {
                THREAD_PRIORITY_HIGHEST
            };
            unsafe {
                let _ = SetThreadPriority(thread, target_prio);
            }
        } else {
            unsafe {
                let _ = SetPriorityClass(process, HIGH_PRIORITY_CLASS);
            }
            self.mmcss_handle = enter_windows_mmcss();
            let target_prio = if cores.len() >= 4 && self.pinned_core.is_some() {
                THREAD_PRIORITY_TIME_CRITICAL
            } else {
                THREAD_PRIORITY_HIGHEST
            };
            unsafe {
                let _ = SetThreadPriority(thread, target_prio);
            }
        }
    }

    #[cfg(windows)]
    fn leave_active(&mut self) {
        let process = unsafe { GetCurrentProcess() };
        let thread = unsafe { GetCurrentThread() };
        if !self.mmcss_handle.is_null() {
            leave_windows_mmcss(self.mmcss_handle);
            self.mmcss_handle = std::ptr::null_mut();
        }
        if let Some(mask) = self.saved_affinity.take() {
            unsafe {
                let _ = SetThreadAffinityMask(thread, mask);
            }
        }
        if let Some(prio) = self.saved_priority.take() {
            unsafe {
                let _ = SetThreadPriority(thread, prio);
            }
        }
        if let Some(cls) = self.saved_priority_class.take() {
            unsafe {
                let _ = SetPriorityClass(process, cls);
            }
        }
        if self.working_set_locked {
            let _ = lock_windows_working_set(process, false);
            self.working_set_locked = false;
        }
        if self.timer_res_active {
            let _ = set_windows_timer_resolution(false);
            self.timer_res_active = false;
        }
        unsafe {
            set_windows_power_throttling(thread, true);
            set_windows_process_power_throttling(process, true);
        }
    }

    #[cfg(target_os = "linux")]
    fn enter_mode(&mut self, mode: RealtimeMode) {
        unsafe {
            let _ = libc::prctl(libc::PR_SET_TIMERSLACK, 1, 0, 0, 0);
        }
        if mode == RealtimeMode::Normal {
            unsafe {
                let _ = libc::setpriority(libc::PRIO_PROCESS, 0, -5);
            }
            return;
        }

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

        if mode == RealtimeMode::Extreme {
            unsafe {
                if libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE) == 0 {
                    self.memory_locked = true;
                }
                let param = libc::sched_param { sched_priority: 80 };
                if libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) != 0 {
                    let rr = libc::sched_param { sched_priority: 50 };
                    let _ = libc::sched_setscheduler(0, libc::SCHED_RR, &rr);
                    let _ = libc::setpriority(libc::PRIO_PROCESS, 0, -20);
                }
            }
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .write(true)
                .open("/dev/cpu_dma_latency")
            {
                use std::io::Write;
                if f.write_all(&0i32.to_ne_bytes()).is_ok() {
                    self.dma_latency_file = Some(f);
                }
            }
        } else {
            unsafe {
                let rr = libc::sched_param { sched_priority: 20 };
                let _ = libc::sched_setscheduler(0, libc::SCHED_RR, &rr);
                let _ = libc::setpriority(libc::PRIO_PROCESS, 0, -15);
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn leave_active(&mut self) {
        self.dma_latency_file = None;
        unsafe {
            let normal = libc::sched_param { sched_priority: 0 };
            let _ = libc::sched_setscheduler(0, libc::SCHED_OTHER, &normal);
            let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 0);
            let _ = libc::prctl(libc::PR_SET_TIMERSLACK, 0, 0, 0, 0);
            if self.memory_locked {
                let _ = libc::munlockall();
                self.memory_locked = false;
            }
        }
        if let Some(prev) = self.saved_cpuset.take() {
            unsafe {
                let _ = libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &prev);
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn enter_mode(&mut self, mode: RealtimeMode) {
        unsafe {
            let _ = libc::pthread_set_qos_class_self_np(
                libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE,
                0,
            );
            if mode == RealtimeMode::Extreme {
                let _ = libc::setpriority(libc::PRIO_PROCESS, 0, -20);
                let _ = libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE);
                self.mach_rt_active = set_macos_mach_time_constraint(500_000, 350_000, 500_000);
            } else if mode == RealtimeMode::HighPerformance {
                let _ = libc::setpriority(libc::PRIO_PROCESS, 0, -10);
                self.mach_rt_active = set_macos_mach_time_constraint(1_000_000, 600_000, 1_000_000);
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn leave_active(&mut self) {
        if self.mach_rt_active {
            restore_macos_mach_standard_policy();
            self.mach_rt_active = false;
        }
        unsafe {
            let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 0);
            let _ = libc::munlockall();
        }
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    fn enter_mode(&mut self, _mode: RealtimeMode) {}

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    fn leave_active(&mut self) {}
}

impl Drop for RealtimeScheduler {
    fn drop(&mut self) {
        if self.applied_mode.is_some() {
            self.leave_active();
            self.applied_mode = None;
            self.pinned_core = None;
        }
    }
}

#[cfg(target_os = "macos")]
#[repr(C)]
struct MachTimebaseInfo {
    numer: u32,
    denom: u32,
}

#[cfg(target_os = "macos")]
#[repr(C)]
struct ThreadTimeConstraintPolicy {
    period: u32,
    computation: u32,
    constraint: u32,
    preemptible: i32,
}

#[cfg(target_os = "macos")]
#[repr(C)]
struct ThreadStandardPolicy {
    no_data: u32,
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
    fn thread_policy_set(thread: u32, flavor: u32, policy_info: *const u32, count: u32) -> i32;
}

#[cfg(target_os = "macos")]
fn set_macos_mach_time_constraint(period_ns: u64, computation_ns: u64, constraint_ns: u64) -> bool {
    const THREAD_TIME_CONSTRAINT_POLICY: u32 = 2;
    const THREAD_TIME_CONSTRAINT_POLICY_COUNT: u32 = 4;
    let mut tb = MachTimebaseInfo { numer: 0, denom: 0 };
    if unsafe { mach_timebase_info(&mut tb) } != 0 || tb.numer == 0 || tb.denom == 0 {
        return false;
    }
    let to_abs = |ns: u64| -> u32 {
        let ticks = (ns.saturating_mul(u64::from(tb.denom))) / u64::from(tb.numer);
        ticks.clamp(1, u64::from(u32::MAX)) as u32
    };
    let policy = ThreadTimeConstraintPolicy {
        period: to_abs(period_ns),
        computation: to_abs(computation_ns),
        constraint: to_abs(constraint_ns),
        preemptible: 1,
    };
    let thread_port = unsafe { libc::pthread_mach_thread_np(libc::pthread_self()) };
    if thread_port == 0 {
        return false;
    }
    unsafe {
        thread_policy_set(
            thread_port,
            THREAD_TIME_CONSTRAINT_POLICY,
            (&policy as *const ThreadTimeConstraintPolicy).cast(),
            THREAD_TIME_CONSTRAINT_POLICY_COUNT,
        ) == 0
    }
}

#[cfg(target_os = "macos")]
fn restore_macos_mach_standard_policy() {
    const THREAD_STANDARD_POLICY: u32 = 1;
    const THREAD_STANDARD_POLICY_COUNT: u32 = 1;
    let policy = ThreadStandardPolicy { no_data: 0 };
    let thread_port = unsafe { libc::pthread_mach_thread_np(libc::pthread_self()) };
    if thread_port != 0 {
        unsafe {
            let _ = thread_policy_set(
                thread_port,
                THREAD_STANDARD_POLICY,
                (&policy as *const ThreadStandardPolicy).cast(),
                THREAD_STANDARD_POLICY_COUNT,
            );
        }
    }
}

#[cfg(windows)]
const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
#[cfg(windows)]
const HIGH_PRIORITY_CLASS: u32 = 0x0000_0080;
#[cfg(windows)]
const REALTIME_PRIORITY_CLASS: u32 = 0x0000_0100;
#[cfg(windows)]
const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
#[cfg(windows)]
const THREAD_PRIORITY_HIGHEST: i32 = 2;
#[cfg(windows)]
const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;
#[cfg(windows)]
const THREAD_PRIORITY_ERROR_RETURN: i32 = 0x7FFF_FFFF;
#[cfg(windows)]
const THREAD_POWER_THROTTLING_INFO_CLASS: u32 = 4;
#[cfg(windows)]
const PROCESS_POWER_THROTTLING_INFO_CLASS: u32 = 4;
#[cfg(windows)]
const POWER_THROTTLING_CURRENT_VERSION: u32 = 1;
#[cfg(windows)]
const POWER_THROTTLING_EXECUTION_SPEED: u32 = 1;
#[cfg(windows)]
const POWER_THROTTLING_IGNORE_TIMER_RESOLUTION: u32 = 4;
#[cfg(windows)]
const TOKEN_QUERY: u32 = 0x0008;
#[cfg(windows)]
const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
#[cfg(windows)]
const TOKEN_ELEVATION_CLASS: u32 = 20;
#[cfg(windows)]
const SE_PRIVILEGE_ENABLED: u32 = 0x0000_0002;
#[cfg(windows)]
const QUOTA_LIMITS_HARDWS_MIN_ENABLE: u32 = 0x0000_0001;
#[cfg(windows)]
const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
#[cfg(windows)]
const SEE_MASK_NOASYNC: u32 = 0x0000_0100;
#[cfg(windows)]
const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
#[cfg(windows)]
const SW_HIDE: i32 = 0;
#[cfg(windows)]
const ERROR_CANCELLED: u32 = 1223;

#[cfg(windows)]
#[repr(C)]
struct TokenElevation {
    token_is_elevated: u32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct Luid {
    low_part: u32,
    high_part: i32,
}

#[cfg(windows)]
#[repr(C)]
struct LuidAndAttributes {
    luid: Luid,
    attributes: u32,
}

#[cfg(windows)]
#[repr(C)]
struct TokenPrivileges1 {
    privilege_count: u32,
    privileges: [LuidAndAttributes; 1],
}

#[cfg(windows)]
#[repr(C)]
struct PowerThrottlingState {
    version: u32,
    control_mask: u32,
    state_mask: u32,
}

#[cfg(windows)]
#[repr(C)]
struct SystemCpuSetInformation {
    size: u32,
    info_type: u32,
    id: u32,
    group: u16,
    logical_processor_index: u8,
    core_index: u8,
    last_level_cache_index: u8,
    numa_node_index: u8,
    efficiency_class: u8,
    all_flags: u8,
    reserved: u32,
    allocation_tag: u64,
}

#[cfg(windows)]
#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    f_mask: u32,
    hwnd: *mut std::ffi::c_void,
    lp_verb: *const u16,
    lp_file: *const u16,
    lp_parameters: *const u16,
    lp_directory: *const u16,
    n_show: i32,
    h_inst_app: *mut std::ffi::c_void,
    lp_id_list: *mut std::ffi::c_void,
    lp_class: *const u16,
    hkey_class: *mut std::ffi::c_void,
    dw_hot_key: u32,
    h_icon_or_monitor: *mut std::ffi::c_void,
    h_process: *mut std::ffi::c_void,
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
fn windows_preferred_rt_cores() -> Vec<usize> {
    let available = windows_available_cores();
    if available.len() < 4 {
        return available;
    }
    let mut needed: u32 = 0;
    unsafe {
        let _ = GetSystemCpuSetInformation(
            std::ptr::null_mut(),
            0,
            &mut needed,
            GetCurrentProcess(),
            0,
        );
    }
    if needed == 0 || needed > 262_144 {
        return available;
    }
    let mut buf = vec![0u8; needed as usize];
    let ok = unsafe {
        GetSystemCpuSetInformation(
            buf.as_mut_ptr().cast(),
            needed,
            &mut needed,
            GetCurrentProcess(),
            0,
        )
    };
    if ok == 0 {
        return available;
    }

    let mut entries: Vec<(usize, u8, u8)> = Vec::new();
    let mut offset = 0usize;
    let total = (needed as usize).min(buf.len());
    while offset + std::mem::size_of::<SystemCpuSetInformation>() <= total {
        let info = unsafe { &*(buf.as_ptr().add(offset) as *const SystemCpuSetInformation) };
        let step = info.size as usize;
        if step == 0 {
            break;
        }
        if info.info_type == 0 && info.group == 0 {
            let idx = info.logical_processor_index as usize;
            if available.contains(&idx) {
                entries.push((idx, info.efficiency_class, info.core_index));
            }
        }
        offset += step;
    }
    if entries.is_empty() {
        return available;
    }
    let max_eff = entries.iter().map(|e| e.1).max().unwrap_or(0);
    let mut p_primary: Vec<usize> = Vec::new();
    let mut seen_phys: Vec<u8> = Vec::new();
    for &(idx, eff, phys) in &entries {
        if eff == max_eff && !seen_phys.contains(&phys) {
            seen_phys.push(phys);
            p_primary.push(idx);
        }
    }
    if p_primary.len() >= 2 {
        return p_primary;
    }
    let p_all: Vec<usize> = entries
        .iter()
        .filter(|e| e.1 == max_eff)
        .map(|e| e.0)
        .collect();
    if p_all.len() >= 2 { p_all } else { available }
}

#[cfg(windows)]
unsafe fn set_windows_power_throttling(thread: *mut std::ffi::c_void, allow_throttling: bool) {
    let mask = POWER_THROTTLING_EXECUTION_SPEED | POWER_THROTTLING_IGNORE_TIMER_RESOLUTION;
    let state = PowerThrottlingState {
        version: POWER_THROTTLING_CURRENT_VERSION,
        control_mask: if allow_throttling { 0 } else { mask },
        state_mask: 0,
    };
    unsafe {
        let _ = SetThreadInformation(
            thread,
            THREAD_POWER_THROTTLING_INFO_CLASS,
            (&state as *const PowerThrottlingState).cast(),
            std::mem::size_of::<PowerThrottlingState>() as u32,
        );
    }
}

#[cfg(windows)]
unsafe fn set_windows_process_power_throttling(
    process: *mut std::ffi::c_void,
    allow_throttling: bool,
) {
    let mask = POWER_THROTTLING_EXECUTION_SPEED | POWER_THROTTLING_IGNORE_TIMER_RESOLUTION;
    let state = PowerThrottlingState {
        version: POWER_THROTTLING_CURRENT_VERSION,
        control_mask: if allow_throttling { 0 } else { mask },
        state_mask: 0,
    };
    unsafe {
        let _ = SetProcessInformation(
            process,
            PROCESS_POWER_THROTTLING_INFO_CLASS,
            (&state as *const PowerThrottlingState).cast(),
            std::mem::size_of::<PowerThrottlingState>() as u32,
        );
    }
}

#[cfg(windows)]
fn set_windows_timer_resolution(enable: bool) -> bool {
    type NtSetTimerResolutionFn = unsafe extern "system" fn(u32, u8, *mut u32) -> i32;
    static FN_PTR: OnceLock<Option<NtSetTimerResolutionFn>> = OnceLock::new();
    let Some(func) = *FN_PTR.get_or_init(|| unsafe {
        let lib = libloading::Library::new("ntdll.dll").ok()?;
        let sym: libloading::Symbol<'_, NtSetTimerResolutionFn> =
            lib.get(b"NtSetTimerResolution\0").ok()?;
        let raw = *sym;
        std::mem::forget(lib);
        Some(raw)
    }) else {
        return false;
    };
    let mut actual: u32 = 0;
    let status = unsafe { func(5000, u8::from(enable), &mut actual) };
    status == 0
}

#[cfg(windows)]
struct AvrtApi {
    set_chars: unsafe extern "system" fn(*const u16, *mut u32) -> *mut std::ffi::c_void,
    set_prio: unsafe extern "system" fn(*mut std::ffi::c_void, i32) -> i32,
    revert: unsafe extern "system" fn(*mut std::ffi::c_void) -> i32,
}

#[cfg(windows)]
fn avrt_api() -> Option<&'static AvrtApi> {
    static API: OnceLock<Option<AvrtApi>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let lib = libloading::Library::new("avrt.dll").ok()?;
        let set_chars = *lib
            .get::<unsafe extern "system" fn(*const u16, *mut u32) -> *mut std::ffi::c_void>(
                b"AvSetMmThreadCharacteristicsW\0",
            )
            .ok()?;
        let set_prio = *lib
            .get::<unsafe extern "system" fn(*mut std::ffi::c_void, i32) -> i32>(
                b"AvSetMmThreadPriority\0",
            )
            .ok()?;
        let revert = *lib
            .get::<unsafe extern "system" fn(*mut std::ffi::c_void) -> i32>(
                b"AvRevertMmThreadCharacteristics\0",
            )
            .ok()?;
        std::mem::forget(lib);
        Some(AvrtApi {
            set_chars,
            set_prio,
            revert,
        })
    })
    .as_ref()
}

#[cfg(windows)]
fn enter_windows_mmcss() -> *mut std::ffi::c_void {
    use std::os::windows::ffi::OsStrExt;
    let Some(api) = avrt_api() else {
        return std::ptr::null_mut();
    };
    let task_name: Vec<u16> = std::ffi::OsStr::new("Pro Audio")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut task_index: u32 = 0;
    let handle = unsafe { (api.set_chars)(task_name.as_ptr(), &mut task_index) };
    if !handle.is_null() {
        const AVRT_PRIORITY_CRITICAL: i32 = 2;
        unsafe {
            let _ = (api.set_prio)(handle, AVRT_PRIORITY_CRITICAL);
        }
    }
    handle
}

#[cfg(windows)]
fn leave_windows_mmcss(handle: *mut std::ffi::c_void) {
    if !handle.is_null()
        && let Some(api) = avrt_api()
    {
        unsafe {
            let _ = (api.revert)(handle);
        }
    }
}

#[cfg(windows)]
fn enable_windows_privilege(name: &str) {
    use std::os::windows::ffi::OsStrExt;
    unsafe {
        let mut token: *mut std::ffi::c_void = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
            || token.is_null()
        {
            return;
        }
        let wide: Vec<u16> = std::ffi::OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut luid = Luid {
            low_part: 0,
            high_part: 0,
        };
        if LookupPrivilegeValueW(std::ptr::null(), wide.as_ptr(), &mut luid) != 0 {
            let tp = TokenPrivileges1 {
                privilege_count: 1,
                privileges: [LuidAndAttributes {
                    luid,
                    attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            let _ =
                AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
        }
        let _ = CloseHandle(token);
    }
}

#[cfg(windows)]
fn enable_windows_realtime_privileges() {
    enable_windows_privilege("SeIncreaseBasePriorityPrivilege");
    enable_windows_privilege("SeIncreaseWorkingSetPrivilege");
    enable_windows_privilege("SeLockMemoryPrivilege");
}

#[cfg(windows)]
fn lock_windows_working_set(process: *mut std::ffi::c_void, lock: bool) -> bool {
    if lock {
        let min_ws: usize = 32 * 1024 * 1024;
        let max_ws: usize = 512 * 1024 * 1024;
        unsafe {
            SetProcessWorkingSetSizeEx(process, min_ws, max_ws, QUOTA_LIMITS_HARDWS_MIN_ENABLE) != 0
        }
    } else {
        unsafe { SetProcessWorkingSetSizeEx(process, usize::MAX, usize::MAX, 0) != 0 }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn GetCurrentThread() -> *mut std::ffi::c_void;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn GetLastError() -> u32;
    fn GetPriorityClass(process: *mut std::ffi::c_void) -> u32;
    fn SetPriorityClass(process: *mut std::ffi::c_void, priority_class: u32) -> i32;
    fn GetProcessAffinityMask(
        process: *mut std::ffi::c_void,
        process_mask: *mut usize,
        system_mask: *mut usize,
    ) -> i32;
    fn SetThreadAffinityMask(thread: *mut std::ffi::c_void, mask: usize) -> usize;
    fn GetThreadPriority(thread: *mut std::ffi::c_void) -> i32;
    fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
    fn SetThreadPriorityBoost(thread: *mut std::ffi::c_void, disable_priority_boost: i32) -> i32;
    fn SetThreadInformation(
        thread: *mut std::ffi::c_void,
        info_class: u32,
        info: *const std::ffi::c_void,
        size: u32,
    ) -> i32;
    fn SetProcessInformation(
        process: *mut std::ffi::c_void,
        info_class: u32,
        info: *const std::ffi::c_void,
        size: u32,
    ) -> i32;
    fn SetProcessWorkingSetSizeEx(
        process: *mut std::ffi::c_void,
        min_working_set_size: usize,
        max_working_set_size: usize,
        flags: u32,
    ) -> i32;
    fn GetSystemCpuSetInformation(
        information: *mut SystemCpuSetInformation,
        buffer_length: u32,
        returned_length: *mut u32,
        process: *mut std::ffi::c_void,
        flags: u32,
    ) -> i32;
}

#[cfg(windows)]
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(
        process_handle: *mut std::ffi::c_void,
        desired_access: u32,
        token_handle: *mut *mut std::ffi::c_void,
    ) -> i32;
    fn GetTokenInformation(
        token_handle: *mut std::ffi::c_void,
        token_information_class: u32,
        token_information: *mut std::ffi::c_void,
        token_information_length: u32,
        return_length: *mut u32,
    ) -> i32;
    fn LookupPrivilegeValueW(system_name: *const u16, name: *const u16, luid: *mut Luid) -> i32;
    fn AdjustTokenPrivileges(
        token_handle: *mut std::ffi::c_void,
        disable_all_privileges: i32,
        new_state: *const TokenPrivileges1,
        buffer_length: u32,
        previous_state: *mut TokenPrivileges1,
        return_length: *mut u32,
    ) -> i32;
}

#[cfg(windows)]
#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteExW(exec_info: *mut ShellExecuteInfoW) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn realtime_mode_parses_three_tiers_and_defaults_to_normal() {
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
            RealtimeMode::parse("performance"),
            RealtimeMode::HighPerformance
        );
        assert_eq!(
            RealtimeMode::parse("realtime"),
            RealtimeMode::HighPerformance
        );
        assert_eq!(RealtimeMode::parse("extreme"), RealtimeMode::Extreme);
        assert_eq!(RealtimeMode::parse("top"), RealtimeMode::Extreme);
        assert_eq!(RealtimeMode::parse("elevated"), RealtimeMode::Extreme);
        assert_eq!(RealtimeMode::Normal.as_str(), "normal");
        assert_eq!(RealtimeMode::HighPerformance.as_str(), "high_performance");
        assert_eq!(RealtimeMode::Extreme.as_str(), "extreme");
        assert_eq!(RealtimeMode::Normal.label(), "普通");
        assert_eq!(RealtimeMode::HighPerformance.label(), "性能");
        assert_eq!(RealtimeMode::Extreme.label(), "顶级");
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
    fn scheduler_transitions_across_normal_performance_and_extreme_cleanly() {
        let mut sched = RealtimeScheduler::new();
        assert!(!sched.is_busy_spin());
        assert_eq!(sched.apply(RealtimeMode::HighPerformance, false), None);
        assert!(!sched.is_busy_spin());

        assert_eq!(sched.apply(RealtimeMode::Normal, true), None);
        assert!(!sched.is_busy_spin());
        assert_eq!(sched.active_mode(), Some(RealtimeMode::Normal));

        let core_perf = sched.apply(RealtimeMode::HighPerformance, true);
        assert!(sched.is_busy_spin());
        assert_eq!(sched.active_mode(), Some(RealtimeMode::HighPerformance));
        let shutdown = AtomicBool::new(false);
        let start = Instant::now();
        sched.wait_until(start + Duration::from_micros(300), &shutdown);
        assert!(start.elapsed() >= Duration::from_micros(250));

        let core_ext = sched.apply(RealtimeMode::Extreme, true);
        assert!(sched.is_busy_spin());
        assert_eq!(sched.active_mode(), Some(RealtimeMode::Extreme));
        let waiter = DeadlineWaiter::new();
        let t1 = Instant::now();
        sched.wait_until_hybrid(t1 + Duration::from_micros(250), &waiter, &shutdown);
        assert!(t1.elapsed() >= Duration::from_micros(200));

        assert_eq!(sched.apply(RealtimeMode::Normal, true), None);
        assert!(!sched.is_busy_spin());
        assert_eq!(sched.apply(RealtimeMode::Normal, false), None);
        assert_eq!(sched.active_mode(), None);
        let _ = (core_perf, core_ext);
    }
}
