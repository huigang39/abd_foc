use crate::bootloader::{
    BootConfiguration, BootRegion, DataSchema, FirmwareImage, Manifest, Package,
};
use serde_json::{Value, json};
use std::{fmt::Write, path::Path};
mod hpm;
mod stm32;

fn region(value: &BootRegion) -> String {
    format!(
        "{{0x{:08x}u, {}u, {}u, {}u}}",
        value.address, value.bytes, value.erase_bytes, value.program_bytes
    )
}

fn digest(value: &[u8; 32]) -> String {
    value
        .iter()
        .map(|byte| format!("0x{byte:02x}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn configuration_source(configuration: &BootConfiguration) -> String {
    let mut source = String::from(
        "#include \"boot_configuration.h\"\n\nconst BootConfiguration boot_configuration = {\n",
    );
    let _ = writeln!(
        source,
        "    .target = {{{}}},\n    .layout = {{{}}},\n    .core = {}u,\n    .image_count = {}u,",
        digest(&configuration.target),
        digest(&configuration.layout),
        configuration.core.code,
        configuration.applications.len()
    );
    let _ = writeln!(
        source,
        "    .data_versions = {{{}u, {}u, {}u}},\n    .loader = {},",
        configuration.data_versions[0],
        configuration.data_versions[1],
        configuration.data_versions[2],
        region(&configuration.loader)
    );
    let _ = writeln!(
        source,
        "    .journal = {{{}, {}}},\n    .package = {{{}, {}}},\n    .applications = {{",
        region(&configuration.journal[0]),
        region(&configuration.journal[1]),
        region(&configuration.package[0]),
        region(&configuration.package[1])
    );
    for (core, area) in &configuration.applications {
        let _ = writeln!(source, "        {{{}u, {}}},", core.code, region(area));
    }
    source.push_str("    },\n    .data = {\n");
    for name in ["parameters", "motion-calibration", "fault-records"] {
        let value = configuration
            .data
            .get(name)
            .map(region)
            .unwrap_or_else(|| "{0}".into());
        let _ = writeln!(source, "        {value},");
    }
    source.push_str("    }\n};\n");
    source
}

pub fn generate(project: &Value, library: &Path, output: &Path) -> Result<Value, String> {
    let configuration = crate::bootloader::resolve(project)?.ok_or("请先开启并配置 Bootloader")?;
    let bootloader = library.join("s1_boot");
    for (folder, units) in [
        (
            "core",
            &["bootloader", "boot_hash", "boot_handoff", "boot_trial"][..],
        ),
        ("transport", &["boot_foe", "boot_service"][..]),
    ] {
        for unit in units {
            for ext in ["h", "c"] {
                let name = format!("{unit}.{ext}");
                let source = bootloader.join(folder).join(&name);
                let bytes =
                    std::fs::read(&source).map_err(|e| format!("{}: {e}", source.display()))?;
                crate::generator::write(&output.join(name), bytes)?;
            }
        }
    }
    crate::generator::write(
        &output.join("boot_configuration.h"),
        "#ifndef BOOT_CONFIGURATION_H\n#define BOOT_CONFIGURATION_H\n#include \"bootloader.h\"\nextern const BootConfiguration boot_configuration;\n#endif\n",
    )?;
    crate::generator::write(
        &output.join("boot_configuration.c"),
        configuration_source(&configuration),
    )?;
    let mut platform_storage = json!({"provided":false,"runtimeIntegrated":false});
    let mut platform_startup = json!({"provided":false,"runtimeIntegrated":false});
    if matches!(configuration.platform.as_str(), "stm32h7" | "stm32h745") {
        let source = bootloader.join("platform/stm32h7");
        for name in [
            "boot_flash.h",
            "boot_flash.c",
            "boot_start.h",
            "boot_start.c",
            "boot_start_io.c",
            "boot_park.h",
            "boot_park.c",
            "boot_reset.c",
        ] {
            let bytes = std::fs::read(source.join(name)).map_err(|e| format!("{name}: {e}"))?;
            crate::generator::write(&output.join("platform").join(name), bytes)?;
        }
        let source = library.join("s2_hardware/board/platform/stm32h7");
        for name in [
            "boot_flash_io.h",
            "boot_flash_io.c",
            "arm_runtime.c",
            "stm32h7xx_hal_conf.h",
        ] {
            let bytes = std::fs::read(source.join(name)).map_err(|e| format!("{name}: {e}"))?;
            crate::generator::write(&output.join("platform").join(name), bytes)?;
        }
        platform_storage = json!({"provided":true,"runtimeIntegrated":false,
            "entry":"boot_flash_open","sources":["platform/boot_flash.c","platform/boot_flash_io.c"],
            "includeDirectories":[".","platform"],"sdk":"STM32CubeH7",
            "requires":["quiesce-callback","supply-voltage-millivolts","ramfunc-linker-placement",
                "boot_flash_fault-exception-handler","boot_flash_nmi-exception-handler"]});
        platform_startup = stm32::generate(&configuration, output)?;
    } else if configuration.platform == "hpm5e" {
        let source = bootloader.join("platform/hpm5e");
        if !source.is_dir() {
            return Err(format!(
                "当前源码库 ({}) 缺少 HPM5E3Y Bootloader 平台源码 (s1_boot/platform/hpm5e), 请在\"组件管理\"中更新源码库或选择工作区 slave 目录",
                library.display()
            ));
        }
        for name in [
            "boot_flash.h",
            "boot_flash.c",
            "boot_start.h",
            "boot_start.c",
            "boot_start_io.c",
        ] {
            let bytes = std::fs::read(source.join(name)).map_err(|e| format!("{name}: {e}"))?;
            crate::generator::write(&output.join("platform").join(name), bytes)?;
        }
        let source = library.join("s2_hardware/board/platform/hpm5e");
        for name in ["boot_flash_io.h", "boot_flash_io.c"] {
            let bytes = std::fs::read(source.join(name)).map_err(|e| format!("{name}: {e}"))?;
            crate::generator::write(&output.join("platform").join(name), bytes)?;
        }
        platform_storage = json!({
            "provided": true,
            "runtimeIntegrated": true,
            "entry": "boot_flash_open",
            "sources": ["platform/boot_flash.c", "platform/boot_flash_io.c"],
            "includeDirectories": [".", "platform"],
            "sdk": "hpm_sdk",
            "requires": ["quiesce-callback", "ramfunc-linker-placement"]
        });
        platform_startup = hpm::generate(&configuration, output)?;
    }
    let result = json!({"schema":1,"artifactKind":"portable-bootloader-core","configuration":configuration,
        "sources":["bootloader.c","boot_hash.c","boot_handoff.c","boot_foe.c","boot_trial.c","boot_service.c","boot_configuration.c"],
        "platformStorage":platform_storage,
        "platformStartup":platform_startup,
        "transport":"ethercat-foe","remoteName":"slave.bin","headerBytes":512,
        "dataMigration":"reject-incompatible-write-format","firmwareReady":false,"hardwareVerified":false,
        "requiredPlatformServices":["startup-and-core-parking","flash-read-erase-program","esc-mailbox","application-confirmation","validated-image-entry"]});
    crate::generator::write_json(&output.join("bootloader.json"), &result)?;
    Ok(result)
}

pub fn package(
    configuration: &BootConfiguration,
    release: u32,
    payloads: &[(&str, &[u8])],
) -> Result<Package, String> {
    if payloads.len() != configuration.applications.len() {
        return Err("升级包必须包含本次部署的全部应用内核".into());
    }
    let mut images = Vec::new();
    let mut bytes = Vec::new();
    for (core, area) in &configuration.applications {
        let matching: Vec<_> = payloads.iter().filter(|(id, _)| *id == core.id).collect();
        if matching.len() != 1 {
            return Err(format!("升级包缺少或重复 {} 镜像", core.id));
        }
        let payload = matching[0].1;
        if payload.is_empty() || payload.len() > area.bytes as usize {
            return Err(format!("{} 镜像超出应用分区", core.id));
        }
        images.push(FirmwareImage {
            core: core.code,
            address: area.address,
            bytes: 0,
            offset: 0,
            sha256: [0; 32],
        });
        bytes.push(payload);
    }
    let manifest = Manifest {
        release,
        minimum_boot_version: 1,
        target: configuration.target,
        layout: configuration.layout,
        data: configuration.data_versions.map(|version| DataSchema {
            read_min: version,
            read_max: version,
            write: version,
        }),
        images,
    };
    let package = crate::bootloader::pack(manifest, &bytes)?;
    if let Some(region) = configuration
        .package
        .iter()
        .find(|region| package.bytes.len() > region.bytes as usize)
    {
        return Err(format!(
            "完整升级包超过升级存储分区 ({} / {} B); 原固件未被修改",
            package.bytes.len(),
            region.bytes
        ));
    }
    Ok(package)
}
