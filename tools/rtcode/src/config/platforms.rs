mod package {
    use super::*;
    use std::fs;

    pub(super) fn read(root: &Path) -> Result<Platform, String> {
        let path = contained(root, "platform.json")?;
        if fs::metadata(&path).map_err(|e| e.to_string())?.len() > 4 * 1024 * 1024 {
            return Err("平台描述文件过大".into());
        }
        let mut platform: Platform =
            serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| format!("平台描述格式无效: {e}"))?;
        platform.validate()?;
        if platform.backend != Backend::Generic {
            return Err("外部平台包须使用通用构建接口".into());
        }
        if platform.mcus.is_empty() {
            return Err("平台适配包缺少匹配的 MCU 能力定义".into());
        }
        platform.root = Some(root.canonicalize().map_err(|e| e.to_string())?);
        let build = platform.build.as_ref().unwrap();
        for path in build
            .sources
            .iter()
            .map(|s| &s.path)
            .chain(std::iter::once(&build.linker))
            .chain(build.armclang.iter().map(|a| &a.linker))
        {
            if !platform.source(path)?.is_file() {
                return Err(format!("缺少平台文件: {path}"));
            }
        }
        for path in &build.include_dirs {
            if !platform.source(path)?.is_dir() {
                return Err(format!("缺少头文件目录: {path}"));
            }
        }
        Ok(platform)
    }

    pub fn install(source: &Path, destination: &Path) -> Result<String, String> {
        let platform = read(source)?;
        let current = Registry::load(destination);
        current.check_unique(&platform)?;
        let files = package_files(source)?;
        fs::create_dir_all(destination).map_err(|e| e.to_string())?;
        let destination = destination.canonicalize().map_err(|e| e.to_string())?;
        let target = destination.join(&platform.id);
        if target.exists() {
            return Err("同名平台包已经存在".into());
        }

        let staging = tempfile::Builder::new()
            .prefix(".install-")
            .tempdir_in(&destination)
            .map_err(|e| e.to_string())?;
        for (from, relative) in files {
            let to = staging.path().join(relative);
            fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::copy(from, to).map_err(|e| e.to_string())?;
        }
        read(staging.path())?;
        fs::rename(staging.path(), &target).map_err(|e| e.to_string())?;
        Ok(format!("已安装 {}, 重启后可选择", platform.name))
    }

    pub fn package_files(root: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        fn visit(
            root: &Path,
            dir: &Path,
            depth: usize,
            files: &mut Vec<(PathBuf, PathBuf)>,
            bytes: &mut u64,
        ) -> Result<(), String> {
            if depth > 16 {
                return Err("平台包目录层级过深".into());
            }
            for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                let canonical = path.canonicalize().map_err(|e| e.to_string())?;
                if entry.file_type().map_err(|e| e.to_string())?.is_symlink()
                    || !canonical.starts_with(root)
                    || canonical != path
                {
                    return Err("平台包不能包含符号链接或目录联接".into());
                }
                if path.is_dir() {
                    visit(root, &path, depth + 1, files, bytes)?;
                } else {
                    *bytes += fs::metadata(&path).map_err(|e| e.to_string())?.len();
                    if files.len() >= 1024 || *bytes > 32 * 1024 * 1024 {
                        return Err("平台包超过 1024 个文件或 32 MiB, 请将厂商 SDK 单独安装".into());
                    }
                    let relative = path
                        .strip_prefix(root)
                        .map_err(|e| e.to_string())?
                        .to_path_buf();
                    if !matches!(
                        path.extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase()
                            .as_str(),
                        "c" | "h" | "s" | "ld" | "json" | "txt" | "md" | "inc"
                    ) {
                        return Err(format!("平台包包含不支持的文件: {}", relative.display()));
                    }
                    files.push((path, relative));
                }
            }
            Ok(())
        }
        visit(&root, &root, 0, &mut files, &mut 0)?;
        files.sort_by(|a, b| a.1.cmp(&b.1));
        Ok(files)
    }
}
pub use package::{install, package_files};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::RwLock,
};

pub mod bundled {
    include!(concat!(env!("OUT_DIR"), "/hardware.rs"));
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DebugInterface {
    #[default]
    Swd,
    Jtag,
}

impl DebugInterface {
    pub fn name(self) -> &'static str {
        match self {
            Self::Swd => "SWD",
            Self::Jtag => "JTAG",
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Swd => "swd",
            Self::Jtag => "jtag",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DebugTarget {
    pub device: String,
    pub interface: DebugInterface,
    pub mailbox: u32,
    pub parameters: u32,
    pub image_address: u32,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_address: Option<u32>,
    #[serde(default)]
    pub uid_address: u32,
    #[serde(default)]
    pub uid_bytes: usize,
    #[serde(default)]
    pub identity_address: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    #[serde(alias = "stm32h745")]
    Stm32h7,
    #[serde(alias = "hpm5e3y")]
    Hpm5e,
    #[serde(alias = "gcc", alias = "psc3")]
    Generic,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    pub path: String,
    pub module: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GccBuild {
    pub sources: Vec<Source>,
    #[serde(default)]
    pub include_dirs: Vec<String>,
    pub linker: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub armclang: Option<ArmclangBuild>,
    pub flags: Vec<String>,
    #[serde(default)]
    pub link_flags: Vec<String>,
    #[serde(default)]
    pub sdk_environment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdk_directory: Option<String>,
    #[serde(default)]
    pub sdk_sources: Vec<String>,
    #[serde(default)]
    pub sdk_include_dirs: Vec<String>,
    #[serde(default = "default_reset")]
    pub reset_symbol: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArmclangBuild {
    pub linker: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_symbol: Option<String>,
    pub flags: Vec<String>,
    #[serde(default)]
    pub source_overrides: BTreeMap<String, String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Constraint {
    pub path: String,
    pub message: String,
    #[serde(default)]
    pub minimum: Option<f64>,
    #[serde(default)]
    pub maximum: Option<f64>,
    #[serde(default)]
    pub values: Vec<Value>,
}
impl Constraint {
    pub fn accepts(&self, project: &Value) -> bool {
        let Some(value) = project.pointer(&self.path) else {
            return false;
        };
        self.minimum
            .is_none_or(|min| value.as_f64().is_some_and(|n| n >= min))
            && self
                .maximum
                .is_none_or(|max| value.as_f64().is_some_and(|n| n <= max))
            && (self.values.is_empty()
                || self.values.iter().any(|allowed| {
                    allowed == value
                        || allowed
                            .as_f64()
                            .zip(value.as_f64())
                            .is_some_and(|(a, b)| a == b)
                }))
    }
}
fn default_reset() -> String {
    "Reset_Handler".into()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Platform {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub backend: Backend,
    pub mcu_prefixes: Vec<String>,
    pub control_core: String,
    #[serde(default)]
    pub communication_core: Option<String>,
    #[serde(default)]
    pub source_feature: String,
    pub single_core: bool,
    #[serde(default)]
    pub capabilities: BTreeSet<String>,
    pub debug: DebugTarget,
    pub compiler_target: String,
    #[serde(default)]
    pub memory_policy: Value,
    #[serde(default)]
    pub build: Option<GccBuild>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bootloader: Option<crate::bootloader::BootPlatform>,
    #[serde(default)]
    pub mcus: Vec<Value>,
    #[serde(default)]
    pub boards: Vec<Value>,
    #[serde(default)]
    pub constraints: Vec<Constraint>,
    #[serde(skip)]
    pub root: Option<PathBuf>,
}
impl Platform {
    pub fn supports(&self, capability: &str) -> bool {
        self.capabilities.contains(capability)
    }
    pub fn matches(&self, mcu: &str) -> bool {
        self.mcu_prefixes
            .iter()
            .any(|prefix| mcu.to_ascii_uppercase().starts_with(prefix))
    }
    pub fn validate(&self) -> Result<(), String> {
        if let Some(bootloader) = &self.bootloader {
            bootloader.validate()?;
            if self.single_core
                && (bootloader.cores.len() != 1 || bootloader.cores[0].id != self.control_core)
            {
                return Err("单核平台只能声明本 MCU 的 BootLoader 运行核".into());
            }
        }
        if self.schema != 1
            || !identifier(&self.id)
            || self.name.trim().is_empty()
            || !identifier(&self.control_core)
            || self.mcu_prefixes.is_empty()
            || self.mcu_prefixes.iter().any(|p| {
                p.is_empty()
                    || !p
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            })
            || self.compiler_target.is_empty()
            || !self
                .compiler_target
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || self.debug.device.is_empty()
            || !self
                .debug
                .device
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
            || self.debug.mailbox == 0
            || self.debug.parameters == 0
            || !self.debug.mailbox.is_multiple_of(4)
            || !self.debug.parameters.is_multiple_of(4)
        {
            return Err("平台描述无效: 请检查版本, 标识, MCU, 编译目标和调试地址".into());
        }
        let mut regions = vec![
            (self.debug.mailbox, 256u64),
            (self.debug.parameters, 512u64),
        ];
        if self.debug.identity_address != 0 {
            regions.push((self.debug.identity_address, 64));
        }
        let mut occupied = Vec::new();
        for (address, bytes) in regions {
            let start = u64::from(address);
            let end = start + bytes;
            if !address.is_multiple_of(4)
                || end > 0x1_0000_0000
                || occupied.iter().any(|&(a, b)| start < b && end > a)
            {
                return Err("调试邮箱地址未对齐, 溢出或互相重叠".into());
            }
            occupied.push((start, end));
        }
        if self.capabilities.iter().any(|c| {
            !matches!(
                c.as_str(),
                "encoder"
                    | "ethercat"
                    | "canfd"
                    | "parameterStorage"
                    | "calibrationBackup"
                    | "hardwareTrip"
            )
        }) {
            return Err("平台包包含未知能力名称".into());
        }
        if self.supports("calibrationBackup")
            && (self.debug.uid_address == 0
                || self.debug.identity_address == 0
                || !(1..=32).contains(&self.debug.uid_bytes))
        {
            return Err("校准备份能力需要声明芯片 UID 和固件身份地址".into());
        }
        if self.backend == Backend::Generic {
            let build = self.build.as_ref().ok_or("平台适配包缺少构建配置")?;
            if !self.single_core || self.communication_core.is_some() {
                return Err("通用构建目前要求单核运行; 多核平台需提供专用构建后端".into());
            }
            if self
                .mcus
                .iter()
                .any(|m| !self.matches(m["prefix"].as_str().unwrap_or("")))
            {
                return Err("平台适配包缺少匹配的 MCU 能力定义".into());
            }
            for mcu in &self.mcus {
                if mcu["vendor"].as_str().is_none_or(str::is_empty)
                    || mcu["architecture"].as_str().is_none_or(str::is_empty)
                    || !mcu["cores"].as_array().is_some_and(|cores| {
                        cores.len() == 1 && cores[0]["id"] == self.control_core
                    })
                    || !mcu["coreFields"][&self.control_core].is_array()
                    || !mcu["routes"].is_array()
                    || !mcu["memory"]["layout"]["banks"].is_array()
                {
                    return Err(
                        "MCU 能力定义缺少厂商, 架构, 内核, 字段, 引脚路由或存储布局".into(),
                    );
                }
                if !matches!(mcu["architecture"].as_str(), Some("arm" | "riscv"))
                    || !mcu["mcu"].as_str().is_some_and(|name| self.matches(name))
                {
                    return Err("通用构建需要明确的 ARM 或 RISC-V MCU 型号".into());
                }
                for route in mcu["routes"].as_array().unwrap() {
                    if !route["kind"].is_string()
                        || !route["instance"].is_string()
                        || !route["pins"].as_object().is_some_and(|pins| {
                            pins.values().all(|v| {
                                v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
                            })
                        })
                    {
                        return Err("MCU 引脚路由格式无效".into());
                    }
                }
                for field in mcu["coreFields"][&self.control_core].as_array().unwrap() {
                    if !field["key"].is_string() || !field["type"].is_string() {
                        return Err("内核字段格式无效".into());
                    }
                }
                if let Some(codes) = mcu.get("pinCodes")
                    && !codes.as_object().is_some_and(|p| {
                        p.values().all(|v| {
                            v.as_array().is_some_and(|a| {
                                a.len() == 2
                                    && a.iter().all(|n| n.as_u64().is_some_and(|n| n <= 255))
                            })
                        })
                    })
                {
                    return Err("引脚编号应为两个 0–255 的整数".into());
                }
                if let Some(codes) = mcu.get("instanceCodes")
                    && !codes
                        .as_object()
                        .is_some_and(|p| p.values().all(|v| v.as_u64().is_some_and(|n| n <= 255)))
                {
                    return Err("外设编号应为 0–255 的整数".into());
                }
            }
            let mut names = BTreeSet::new();
            for board in &self.boards {
                let id = board["id"].as_str().unwrap_or("");
                let driver = &board["driver"];
                if !identifier(id)
                    || !names.insert(id)
                    || !board["name"].is_string()
                    || !self
                        .mcus
                        .iter()
                        .any(|m| driver["mcu"] == m["mcu"] && driver["vendor"] == m["vendor"])
                    || !driver["bindings"].is_array()
                {
                    return Err("驱动板预设缺少有效标识, 名称, MCU 或引脚绑定".into());
                }
                for module in ["hw-platform", "hw-peripherals", "hw-drivers"] {
                    if !driver["hardware"][module].is_object() {
                        return Err(format!("驱动板预设缺少 {module}"));
                    }
                }
                if !driver["hardware"]["hw-peripherals"]["resources"].is_array()
                    || !driver["hardware"]["hw-platform"]["coreConfigs"][&self.control_core]
                        .is_object()
                {
                    return Err("驱动板预设缺少外设资源或控制内核参数".into());
                }
            }
            if self.constraints.is_empty()
                || self.constraints.iter().any(|c| {
                    !c.path.starts_with('/')
                        || c.message.is_empty()
                        || (c.minimum.is_none() && c.maximum.is_none() && c.values.is_empty())
                        || c.minimum.zip(c.maximum).is_some_and(|(a, b)| a > b)
                })
            {
                return Err("平台包必须声明时钟和外设适用范围及可读的配置提示".into());
            }
            if self.supports("ethercat") {
                return Err("通用单核包尚未接入 EtherCAT 调度; 请勿声明 ethercat 能力".into());
            }
            if self.debug.identity_address == 0 {
                return Err("平台包必须声明固件身份地址".into());
            }
            if build.sdk_environment.is_none()
                && build.sdk_directory.is_none()
                && (!build.sdk_sources.is_empty() || !build.sdk_include_dirs.is_empty())
            {
                return Err("SDK 文件需要配置 sdkEnvironment".into());
            }
            if build.sources.is_empty() {
                return Err("平台适配包没有板级源文件".into());
            }
            if let Some(arm) = &build.armclang {
                if self.compiler_target != "arm-none-eabi"
                    || arm.flags.iter().any(|f| !compiler_flag(f))
                {
                    return Err("AC6 构建仅适用于 ARM 平台, 且必须使用受支持的编译选项".into());
                }
                relative_path(&arm.linker)?;
                for (from, to) in &arm.source_overrides {
                    if !build.sdk_sources.contains(from) {
                        return Err("AC6 源文件替换项必须引用已声明的 SDK 文件".into());
                    }
                    relative_path(to)?;
                }
            }
            for path in build
                .sources
                .iter()
                .map(|s| &s.path)
                .chain(&build.include_dirs)
                .chain(std::iter::once(&build.linker))
                .chain(&build.sdk_sources)
                .chain(&build.sdk_include_dirs)
                .chain(&build.sdk_directory)
            {
                relative_path(path)?;
            }
            for source in &build.sources {
                if !matches!(
                    source.module.as_str(),
                    "hw-platform" | "hw-peripherals" | "hw-drivers"
                ) {
                    return Err("平台包源文件只能归属驱动板模块".into());
                }
            }
            if build.reset_symbol.is_empty()
                || build
                    .armclang
                    .as_ref()
                    .and_then(|a| a.entry_symbol.as_ref())
                    .is_some_and(|s| {
                        s.is_empty()
                            || !s.bytes().enumerate().all(|(i, b)| {
                                b == b'_'
                                    || b.is_ascii_alphabetic()
                                    || (i > 0 && b.is_ascii_digit())
                            })
                    })
                || !build.reset_symbol.bytes().enumerate().all(|(i, b)| {
                    b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit())
                })
                || build
                    .flags
                    .iter()
                    .chain(&build.link_flags)
                    .any(|flag| !compiler_flag(flag))
            {
                return Err("平台包包含不支持的编译选项或启动符号".into());
            }
            if build.sdk_environment.as_ref().is_some_and(|name| {
                name.is_empty()
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            }) {
                return Err("SDK 环境变量名称无效".into());
            }
        }
        Ok(())
    }
    pub fn source(&self, relative: &str) -> Result<PathBuf, String> {
        contained(
            self.root.as_deref().ok_or("平台包源目录不可用")?,
            relative,
        )
    }
}
fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn compiler_flag(value: &str) -> bool {
    if value.bytes().any(|b| b.is_ascii_whitespace() || b == 0) {
        return false;
    }
    [
        "-mcpu=",
        "-march=",
        "-mabi=",
        "-mfpu=",
        "-mfloat-abi=",
        "-mtune=",
        "-D",
        "-U",
    ]
    .iter()
    .any(|prefix| value.starts_with(prefix))
        || matches!(
            value,
            "-mthumb"
                | "-mcmse"
                | "--target=arm-arm-none-eabi"
                | "-fno-short-enums"
                | "-marm"
                | "-nostartfiles"
                | "-nostdlib"
                | "-ffreestanding"
                | "-fno-builtin"
                | "-fno-common"
                | "-static"
                | "-Wl,--gc-sections"
                | "--specs=nano.specs"
                | "--specs=nosys.specs"
                | "-lm"
                | "-lc"
                | "-lgcc"
                | "-lnosys"
        )
}
pub fn relative_path(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.contains(['\\', ':'])
        || value
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
        || Path::new(value)
            .components()
            .any(|p| !matches!(p, std::path::Component::Normal(_)))
    {
        return Err(format!("平台包路径必须位于包内: {value}"));
    }
    Ok(())
}
pub fn contained(root: &Path, relative: &str) -> Result<PathBuf, String> {
    relative_path(relative)?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(|e| format!("找不到 {relative}: {e}"))?;
    if !path.starts_with(&root) {
        return Err(format!("平台包路径越界: {relative}"));
    }
    Ok(path)
}
pub struct Registry {
    pub platforms: Vec<Platform>,
    pub errors: Vec<String>,
}
impl Registry {
    pub fn load(directory: &Path) -> Self {
        let mut registry = Self {
            platforms: vec![],
            errors: vec![],
        };
        for text in bundled::PLATFORMS {
            let platform: Platform = serde_json::from_str(text).expect("bundled platform");
            platform.validate().expect("bundled platform contract");
            registry.platforms.push(platform);
        }
        let repo_platforms = crate::paths::workspace_root().join("configuration/platforms");
        if let Ok(entries) = std::fs::read_dir(&repo_platforms) {
            let mut files: Vec<_> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")))
                .collect();
            files.sort();
            for file in files {
                if let Ok(bytes) = std::fs::read(&file)
                    && let Ok(platform) = serde_json::from_slice::<Platform>(&bytes)
                    && platform.validate().is_ok()
                {
                    registry.platforms.retain(|existing| existing.id != platform.id);
                    registry.platforms.push(platform);
                }
            }
        }
        let mut paths: Vec<_> = std::fs::read_dir(directory)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        paths.sort();
        for path in paths.into_iter().filter(|p| {
            p.is_dir()
                && p.file_name()
                    .is_none_or(|n| !n.to_string_lossy().starts_with('.'))
        }) {
            match package::read(&path).and_then(|p| {
                registry.check_unique(&p)?;
                Ok(p)
            }) {
                Ok(p) => registry.platforms.push(p),
                Err(e) => registry.errors.push(format!("{}: {e}", path.display())),
            }
        }
        registry
    }
    pub fn check_unique(&self, platform: &Platform) -> Result<(), String> {
        if self.platforms.iter().any(|p| {
            p.id == platform.id
                || p.mcu_prefixes.iter().any(|a| {
                    platform
                        .mcu_prefixes
                        .iter()
                        .any(|b| a.starts_with(b) || b.starts_with(a))
                })
        }) {
            return Err("平台标识或 MCU 型号范围与已安装适配包重叠".into());
        }
        let builtins = crate::configuration::load_presets("boards");
        for board in &platform.boards {
            if builtins
                .iter()
                .chain(self.platforms.iter().flat_map(|p| &p.boards))
                .any(|b| b["id"] == board["id"])
            {
                return Err("驱动板预设标识已存在".into());
            }
        }
        Ok(())
    }
    pub fn for_mcu(&self, mcu: &str) -> Option<&Platform> {
        self.platforms.iter().find(|p| p.matches(mcu))
    }
}
pub fn directory() -> PathBuf {
    std::env::var_os("ABD_FOC_PLATFORMS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::paths::data_directory().join("platforms"))
}
static REGISTRY: RwLock<Option<&'static Registry>> = RwLock::new(None);

pub fn registry() -> &'static Registry {
    if let Some(cached) = *REGISTRY.read().unwrap() {
        return cached;
    }
    let mut guard = REGISTRY.write().unwrap();
    *guard.get_or_insert_with(|| Box::leak(Box::new(Registry::load(&directory()))))
}

pub fn reload() {
    let next: &'static Registry = Box::leak(Box::new(Registry::load(&directory())));
    *REGISTRY.write().unwrap() = Some(next);
}
pub fn for_mcu(mcu: &str) -> Option<&'static Platform> {
    registry().for_mcu(mcu)
}
pub fn for_project(project: &Value) -> Option<&'static Platform> {
    for_mcu(project["target"]["mcu"].as_str().unwrap_or(""))
}


