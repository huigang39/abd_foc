use super::Downloaded;
#[cfg(all(windows, target_arch = "x86_64"))]
use super::network;
use std::path::PathBuf;

pub fn installed_directory() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::{
            RegKey,
            enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WOW64_64KEY},
        };
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{B26F7DF2-A603-4F7C-AF3D-75163BB547DA}_is1",
            KEY_READ | KEY_WOW64_64KEY,
        ).ok()?;
        let directory: String = key.get_value("Inno Setup: App Path").ok()?;
        let directory = PathBuf::from(directory).canonicalize().ok()?;
        let executable = std::env::current_exe().ok()?.canonicalize().ok()?;
        (executable == directory.join("abd_foc.exe")).then_some(directory)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn launch(downloaded: &Downloaded) -> Result<(), String> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        network::verify(&downloaded.path, &downloaded.release.artifact)?;
        let directory = abd_core::paths::data_directory().join("updates");
        std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let mut command = std::process::Command::new(&downloaded.path);
        command
            .args(["/SP-", "/NORESTART"])
            .arg(format!("/WAITPID={}", std::process::id()))
            .arg(format!("/LOG={}", directory.join("install.log").display()));
        if let Some(installed) = installed_directory() {
            command
                .args(["/APPUPDATE=1", "/SILENT"])
                .arg(format!("/DIR={}", installed.display()));
        }

        command
            .spawn()
            .map_err(|e| format!("无法启动更新安装程序：{e}"))?;
        Ok(())
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        let _ = downloaded;
        Err("应用内安装更新目前仅支持 Windows x64。".into())
    }
}
