use std::path::{Path, PathBuf};

pub struct FlashCapability {
    pub available: bool,
    pub reason: &'static str,
}

pub fn capability() -> FlashCapability {
    FlashCapability {
        available: false,
        reason: rtcore::tr!("rtflash.firmware_required"),
    }
}

pub fn build_output_root() -> Option<PathBuf> {
    let root = std::env::var("ADB_FOC_ROOT").unwrap_or_else(|_| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .display()
            .to_string()
    });
    let dir = Path::new(&root).join("project");
    dir.is_dir().then_some(dir)
}

pub fn latest_hex(dir: &Path) -> Option<PathBuf> {
    let mut hex: Vec<PathBuf> = walk(dir)
        .into_iter()
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("hex"))
        .collect();
    hex.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    hex.pop()
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

pub fn jlink_executable() -> Option<&'static str> {
    for name in ["JLinkExe", "JLink.exe"] {
        if let Ok(path) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path) {
                if dir.join(name).is_file() {
                    return Some(name);
                }
            }
        }
    }
    None
}

pub fn jlink_script(hex: &Path) -> String {
    let hex = hex.display().to_string();
    format!(
        "exitonerror 1\nsi SWD\nspeed 4000\nconnect\nr\nh\ncload \"{hex}\"\nverifybin \"{bin_cm7}\", 0x08000000\nverifybin \"{bin_cm4}\", 0x08100000\nr\ng\nqc\n",
        bin_cm7 = std::path::Path::new(&hex)
            .with_file_name("build/cm7.bin")
            .display(),
        bin_cm4 = std::path::Path::new(&hex)
            .with_file_name("build/cm4.bin")
            .display(),
        hex = hex
    )
}

pub fn flash(hex: &Path) -> Result<PathBuf, String> {
    let Some(jlink) = jlink_executable() else {
        return Err("未找到 SEGGER J-Link(JLinkExe)。".into());
    };
    if !hex.is_file() {
        return Err("固件 HEX 不存在,请先编译固件。".into());
    }
    let script = jlink_script(hex);
    let script_path = std::env::temp_dir().join("adb-foc-flash.jlink");
    std::fs::write(&script_path, script).map_err(|e| e.to_string())?;
    let output = std::process::Command::new(jlink)
        .arg("-device")
        .arg("STM32H745II")
        .arg("-if")
        .arg("SWD")
        .arg("-speed")
        .arg("4000")
        .arg("-autoconnect")
        .arg("1")
        .arg("-CommandFile")
        .arg(&script_path)
        .output()
        .map_err(|error| format!("J-Link 启动失败:{error}"))?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.status.success() || !text.contains("O.K.") && !text.contains("Downloading") {
        return Err(format!(
            "烧录失败:\n{}",
            text.lines().rev().take(6).collect::<Vec<_>>().join("\n")
        ));
    }
    Ok(script_path)
}
