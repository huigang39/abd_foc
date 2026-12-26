pub(crate) mod library {
    use crate::transport::jlink::installation::{jlink_library, library_names};
    use libloading::Library;
    use std::{
        path::PathBuf,
        sync::{
            OnceLock,
            atomic::{AtomicBool, Ordering},
        },
    };

    pub(in crate::transport::jlink) struct Sdk {
        pub library: Library,
        pub path: PathBuf,
    }

    pub(in crate::transport::jlink) fn sdk() -> Result<&'static Sdk, String> {
        static SDK: OnceLock<Result<Sdk, String>> = OnceLock::new();
        SDK.get_or_init(|| {
            let path = jlink_library().ok_or_else(|| {
                format!(
                    "未找到 SEGGER J-Link 运行库 ({}), 请安装 SEGGER J-Link 驱动或设置 JLINK_PATH",
                    library_names().join(" / ")
                )
            })?;
            #[cfg(windows)]
            let loaded = unsafe {
                libloading::os::windows::Library::load_with_flags(&path, 0x00000100 | 0x00000800)
                    .map(Library::from)
            };
            #[cfg(not(windows))]
            let loaded = unsafe { Library::new(&path) };
            let library = loaded.map_err(|e| format!("加载 {} 失败: {e}", path.display()))?;
            Ok(Sdk { library, path })
        })
        .as_ref()
        .map_err(Clone::clone)
    }

    static IN_USE: AtomicBool = AtomicBool::new(false);

    pub(in crate::transport::jlink) struct Lease;

    impl Lease {
        pub fn acquire() -> Result<Self, String> {
            IN_USE
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .map(|_| Self)
                .map_err(|_| "J-Link 正在完成其他操作, 请稍后重试".into())
        }
    }

    impl Drop for Lease {
        fn drop(&mut self) {
            IN_USE.store(false, Ordering::Release);
        }
    }
}
