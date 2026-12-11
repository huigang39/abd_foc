static RECORDING: std::sync::Mutex<Option<std::sync::Arc<dyn abd_core::SessionSink>>> =
    std::sync::Mutex::new(None);

pub fn set_recording_sink(sink: std::sync::Arc<dyn abd_core::SessionSink>) {
    if let Ok(mut current) = RECORDING.lock() {
        *current = Some(sink);
    }
}

#[cfg(windows)]
fn record(report: &str) {
    if let Ok(sink) = RECORDING.try_lock()
        && let Some(sink) = sink.as_ref()
    {
        sink.event(abd_core::SessionEvent::new(
            "panic",
            abd_core::EventLevel::Error,
            report,
            serde_json::json!({}),
        ));
    }
}

#[cfg(windows)]
mod windows {
    use std::{
        ffi::c_void,
        path::PathBuf,
        sync::{
            Once, OnceLock,
            atomic::{AtomicBool, Ordering},
        },
        time::{SystemTime, UNIX_EPOCH},
    };

    #[repr(C)]
    struct Record {
        code: u32,
        flags: u32,
        nested: *const Record,
        address: *const c_void,
        count: u32,
        information: [usize; 15],
    }

    #[repr(C)]
    struct Exception {
        record: *const Record,
        context: *const c_void,
    }

    type Handler = unsafe extern "system" fn(*const Exception) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(handler: Option<Handler>) -> Option<Handler>;
        fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut *mut c_void) -> i32;
        fn GetModuleFileNameW(module: *mut c_void, filename: *mut u16, size: u32) -> u32;
    }

    static PATH: OnceLock<PathBuf> = OnceLock::new();
    static PREVIOUS: OnceLock<Option<Handler>> = OnceLock::new();
    static WRITING: AtomicBool = AtomicBool::new(false);
    static PANIC_HOOK: Once = Once::new();

    unsafe extern "system" fn record_exception(exception: *const Exception) -> i32 {
        if !exception.is_null() && !WRITING.swap(true, Ordering::AcqRel) {
            let _ = std::panic::catch_unwind(|| {
                let record = unsafe { (*exception).record };
                if record.is_null() {
                    return;
                }
                let record = unsafe { &*record };
                let mut module = std::ptr::null_mut();
                let mut name = [0u16; 32768];
                let length = if unsafe { GetModuleHandleExW(6, record.address.cast(), &mut module) }
                    != 0
                {
                    (unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) })
                        as usize
                } else {
                    0
                };
                let timestamp = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |v| v.as_secs());
                let report = format!(
                    "time_unix={timestamp}\ncode=0x{:08X}\naddress={:p}\nmodule={}\noffset=0x{:X}\nparameters={:X?}\n",
                    record.code,
                    record.address,
                    String::from_utf16_lossy(&name[..length.min(name.len())]),
                    (record.address as usize).saturating_sub(module as usize),
                    &record.information[..(record.count as usize).min(15)]
                );
                super::record(&report);
                eprintln!("{report}");
                if let Some(path) = PATH.get() {
                    let _ = std::fs::write(path, report);
                }
            });
        }
        if let Some(Some(previous)) = PREVIOUS.get() {
            unsafe { previous(exception) }
        } else {
            0
        }
    }

    pub fn install() {
        let root = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let directory = abd_core::paths::renamed_directory(&root, "ABD-FOC", "ADB-FOC").join("logs");
        if std::fs::create_dir_all(&directory).is_ok() {
            let _ = PATH.set(directory.join("native-crash.txt"));
            PANIC_HOOK.call_once(|| {
                let path = directory.join("rust-panic.txt");
                let previous = std::panic::take_hook();
                std::panic::set_hook(Box::new(move |info| {
                    let timestamp = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |value| value.as_secs());
                    let report = format!(
                        "time_unix={timestamp}\nthread={}\n{info}\n{}\n",
                        std::thread::current().name().unwrap_or("unnamed"),
                        std::backtrace::Backtrace::force_capture(),
                    );
                    super::record(&report);
                    let _ = std::fs::write(&path, report);
                    previous(info);
                }));
            });
        }
        PREVIOUS.get_or_init(|| unsafe { SetUnhandledExceptionFilter(Some(record_exception)) });
    }

    
}

pub fn install() {
    #[cfg(windows)]
    windows::install();
}
