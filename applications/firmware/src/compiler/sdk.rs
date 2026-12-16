use serde_json::Value;
use std::{fs, path::{Path, PathBuf}};

pub fn platform_sdk(workspace: &Path, project: &Value) -> Result<String, String> {
    let platform = crate::platforms::for_project(project).ok_or("请先安装当前 MCU 的平台适配包")?;
    match platform.backend {
        crate::platforms::Backend::Stm32h7 => cube_sdk(workspace).map(|p| p.display().to_string()),
        crate::platforms::Backend::Hpm5e => hpm_sdk(workspace).map(|p| p.display().to_string()),
        crate::platforms::Backend::Generic => crate::compiler_generic::sdk(workspace, platform)
            .map(|p| {
                p.map_or_else(
                    || "适配包已包含所需源文件".into(),
                    |p| p.display().to_string(),
                )
            }),
    }
}

pub fn hpm_sdk(workspace: &Path) -> Result<PathBuf, String> {
    crate::compiler_hpm::sdk(workspace)
}

fn check_cube_sdk_dir(candidate: &Path) -> Result<PathBuf, String> {
    let check_one = |dir: &Path| -> Result<PathBuf, String> {
        let dir = dir.canonicalize().map_err(|e| e.to_string())?;
        for file in [
            "Drivers/STM32H7xx_HAL_Driver/Inc/stm32h7xx_hal.h",
            "Drivers/CMSIS/Device/ST/STM32H7xx/Source/Templates/gcc/startup_stm32h745xx.s",
            "Drivers/CMSIS/Device/ST/STM32H7xx/Source/Templates/arm/startup_stm32h745xx.s",
            "Drivers/CMSIS/Device/ST/STM32H7xx/Source/Templates/system_stm32h7xx.c",
            "Drivers/CMSIS/Include/core_cm7.h",
        ] {
            if !dir.join(file).is_file() {
                return Err(format!("STM32CubeH7 SDK 缺少 {file}"));
            }
        }
        Ok(dir)
    };
    if let Ok(valid) = check_one(candidate) {
        return Ok(valid);
    }
    if let Ok(entries) = fs::read_dir(candidate) {
        let mut subdirs: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();
        for sub in subdirs.into_iter().rev() {
            if let Ok(valid) = check_one(&sub) {
                return Ok(valid);
            }
        }
    }
    check_one(candidate)
}

pub fn validate_platform_sdk_dir(
    project: &Value,
    candidate: &Path,
) -> Result<(String, String, PathBuf), String> {
    let platform =
        crate::platforms::for_project(project).ok_or("请先在驱动板页面选择支持的 MCU")?;
    let validated = validate_for_platform(platform, candidate)?;
    Ok((platform.id.clone(), platform.name.clone(), validated))
}

pub(crate) fn validate_for_platform(
    platform: &crate::platforms::Platform,
    candidate: &Path,
) -> Result<PathBuf, String> {
    let validated = match platform.backend {
        crate::platforms::Backend::Stm32h7 => check_cube_sdk_dir(candidate)?,
        crate::platforms::Backend::Hpm5e => crate::compiler_hpm::validate_sdk_dir(candidate)?,
        crate::platforms::Backend::Generic => {
            crate::compiler_generic::validate_sdk_dir(platform, candidate)?
        }
    };
    Ok(validated)
}

pub fn cube_sdk(workspace: &Path) -> Result<PathBuf, String> {
    if let Some(configured) = crate::paths::configured_sdk("stm32h7") {
        return check_cube_sdk_dir(&configured);
    }
    let explicit = std::env::var_os("STM32CUBE_H7")
        .map(PathBuf::from)
        .or_else(|| {
            [
                workspace.join("runtime/sdks/stm32h7"),
                workspace.join(".tools/stm32h7-sdk"),
            ]
            .into_iter()
            .find(|path| path.is_dir())
        });
    let candidate = explicit
        .or_else(|| {
            let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
            let mut choices: Vec<_> =
                fs::read_dir(PathBuf::from(home).join("STM32Cube/Repository"))
                    .ok()?
                    .filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("STM32Cube_FW_H7_V"))
                    })
                    .collect();
            choices.sort();
            choices.pop()
        })
        .ok_or("未找到 STM32CubeH7 SDK, 请在「组件管理」中导入平台 SDK 的 ZIP 或目录")?;
    check_cube_sdk_dir(&candidate)
}

pub(crate) fn validate_ssc_dir(path: &Path) -> Result<PathBuf, String> {
    for file in ["ecat_def.h", "ecatslv.c"] {
        if !path.join(file).is_file() {
            return Err(format!("EtherCAT SSC 缺少 {file}"));
        }
    }
    path.canonicalize().map_err(|e| format!("SSC 路径无效: {e}"))
}

pub(crate) fn ssc_sdk(workspace: &Path) -> Result<PathBuf, String> {
    crate::paths::configured_sdk("ethercat-ssc")
        .or_else(|| std::env::var_os("ABD_SSC_ROOT").map(PathBuf::from))
        .or_else(|| {
            [
                workspace.join("runtime/sdks/ethercat-ssc"),
                workspace.join(".workbench-local/dependencies/ssc-5.13"),
                workspace.join(".tools/ethercat-ssc"),
            ]
            .into_iter()
            .find(|path| path.join("ecat_def.h").is_file())
        })
        .filter(|path| path.join("ecat_def.h").is_file())
        .ok_or_else(|| "请在「组件管理」中导入 EtherCAT SSC 的 ZIP 或目录".to_owned())
        .and_then(|path| validate_ssc_dir(&path))
}
