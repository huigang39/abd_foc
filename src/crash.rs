#[cfg(windows)]
mod windows {
    use std::{
        ffi::c_void,
        path::PathBuf,
        sync::{
            OnceLock,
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
        let directory = rtcore::paths::renamed_directory(&root, "ABD-FOC", "ADB-FOC").join("logs");
        if std::fs::create_dir_all(&directory).is_ok() {
            let _ = PATH.set(directory.join("native-crash.txt"));
        }
        PREVIOUS.get_or_init(|| unsafe { SetUnhandledExceptionFilter(Some(record_exception)) });
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn native_report_contains_fault_code_module_and_access_address() {
            let path =
                std::env::temp_dir().join(format!("abd-native-report-{}.txt", std::process::id()));
            PATH.set(path.clone()).unwrap();
            let mut record = Record {
                code: 0xc0000005,
                flags: 0,
                nested: std::ptr::null(),
                address: record_exception as *const c_void,
                count: 2,
                information: [0; 15],
            };
            record.information[1] = 0x1234;
            let exception = Exception {
                record: &record,
                context: std::ptr::null(),
            };
            assert_eq!(unsafe { record_exception(&exception) }, 0);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains("code=0xC0000005"));
            assert!(text.contains(".exe"));
            assert!(text.contains("parameters=[0, 1234]"));
            std::fs::remove_file(path).unwrap();
        }
    }
}

pub fn install() {
    #[cfg(windows)]
    windows::install();
}
