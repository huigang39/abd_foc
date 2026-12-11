pub(crate) mod installation {
    use std::path::PathBuf;

    pub(crate) fn library_names() -> &'static [&'static str] {
        if cfg!(windows) {
            if cfg!(target_pointer_width = "64") {
                &["JLink_x64.dll"]
            } else {
                &["JLinkARM.dll"]
            }
        } else if cfg!(target_os = "macos") {
            &["libjlinkarm.dylib"]
        } else {
            &["libjlinkarm.so"]
        }
    }

    fn directories() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(path) = std::env::var_os("JLINK_PATH") {
            dirs.push(path.into());
        }
        if let Ok(executable) = std::env::current_exe()
            && let Some(directory) = executable.parent()
        {
            dirs.push(directory.join("runtime").join("jlink"));
        }
        dirs.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        dirs.extend(
            [
                "C:/Program Files/SEGGER/JLink",
                "C:/Program Files (x86)/SEGGER/JLink",
                "D:/Program Files/SEGGER/JLink",
                "/Applications/SEGGER/JLink",
                "/opt/SEGGER/JLink",
            ]
            .map(PathBuf::from),
        );
        for root in [
            "C:/Program Files/SEGGER",
            "C:/Program Files (x86)/SEGGER",
            "/Applications/SEGGER",
        ] {
            if let Ok(entries) = std::fs::read_dir(root) {
                let mut versions: Vec<_> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .is_some_and(|name| name.to_string_lossy().starts_with("JLink"))
                    })
                    .collect();
                versions.sort();
                dirs.extend(versions.into_iter().rev());
            }
        }
        dirs
    }

    pub(crate) fn jlink_library() -> Option<PathBuf> {
        directories()
            .into_iter()
            .flat_map(|dir| library_names().iter().map(move |name| dir.join(name)))
            .find(|path| path.is_file())
    }

    pub fn jlink_executable() -> Option<PathBuf> {
        directories()
            .into_iter()
            .flat_map(|dir| [dir.join("JLink.exe"), dir.join("JLinkExe")])
            .find(|path| path.is_file())
    }
}

pub(crate) mod library {
    use super::installation::{jlink_library, library_names};
    use libloading::Library;
    use std::{
        path::PathBuf,
        sync::{
            OnceLock,
            atomic::{AtomicBool, Ordering},
        },
    };

    pub(in crate::jlink) struct Sdk {
        pub library: Library,
        pub path: PathBuf,
    }

    pub(in crate::jlink) fn sdk() -> Result<&'static Sdk, String> {
        static SDK: OnceLock<Result<Sdk, String>> = OnceLock::new();
        SDK.get_or_init(|| {
            let path = jlink_library().ok_or_else(|| {
                format!(
                    "未找到 SEGGER J-Link 运行库({}), 请安装 SEGGER J-Link 驱动或设置 JLINK_PATH",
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

    pub(in crate::jlink) struct Lease;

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
