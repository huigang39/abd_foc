use super::installation::{jlink_library, library_names};
use libloading::Library;
use std::{
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) struct Sdk {
    pub library: Library,
    pub path: PathBuf,
}

pub(super) fn sdk() -> Result<&'static Sdk, String> {
    static SDK: OnceLock<Result<Sdk, String>> = OnceLock::new();
    SDK.get_or_init(|| {
        let path = jlink_library().ok_or_else(|| {
            format!(
                "未找到 SEGGER J-Link 动态库（{}）。请安装 J-Link 软件后重试。",
                library_names().join(" / ")
            )
        })?;
        let library = unsafe { Library::new(&path) }
            .map_err(|e| format!("加载 {} 失败：{e}", path.display()))?;
        eprintln!("J-Link SDK: {}", path.display());
        Ok(Sdk { library, path })
    })
    .as_ref()
    .map_err(Clone::clone)
}

static IN_USE: AtomicBool = AtomicBool::new(false);

pub(super) struct Lease;

impl Lease {
    pub fn acquire() -> Result<Self, String> {
        IN_USE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| "J-Link 正在完成其他操作，请稍后重试。".into())
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        IN_USE.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdk_session_is_exclusive_until_close_finishes() {
        let lease = Lease::acquire().unwrap();
        assert!(std::thread::spawn(Lease::acquire).join().unwrap().is_err());
        drop(lease);
        assert!(Lease::acquire().is_ok());
    }
}
