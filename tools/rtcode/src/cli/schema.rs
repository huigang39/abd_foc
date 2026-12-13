use super::{Value, json, tr};

pub fn schema() -> Value {
    json!({
        "tool": "rtcode",
        "version": env!("CARGO_PKG_VERSION"),
        "description": tr("Validate FOC projects, generate C firmware, cross-compile and export device profiles", "FOC 工程配置校验、C 固件代码生成、交叉编译与设备描述包生成 CLI"),
        "globalFlags": [
            {"flag":"--lang <en|zh>", "description":tr("CLI language (default en, environment RTCODE_LANG)", "命令行语言（默认 en，环境变量 RTCODE_LANG）")},
            {"flag": "--root <dir>", "description": tr("Workspace root containing codebase/ (auto-detected)", "指定包含 codebase/ 的工作区根目录（默认自动探测）")},
            {"flag": "--json", "description": tr("Print formatted JSON", "输出格式化的原始 JSON（不渲染终端表格）")},
            {"flag": "--compact", "description": tr("Print compact JSON on one line", "输出单行紧凑 JSON")},
            {"flag": "--no-color", "description": tr("Disable ANSI colors", "禁用终端 ANSI 颜色")},
            {"flag": "--output-file <path>", "description": tr("Write UTF-8 output to a file (.json selects JSON)", "将输出结果写入 UTF-8 文件（.json 后缀自动输出 JSON）")},
            {"flag": "--quiet", "description": tr("Suppress progress messages on stderr", "静默模式，抑制 stderr 阶段进度日志")}
        ],
        "commands": [
            {"name":"tui","args":["[--project <file>]","[--root <dir>]","[--output <dir>]"],"description":tr("Browse, inspect, generate and build projects in the terminal", "终端工程浏览、配置检查、源码生成与固件编译")},
            {"name":"gui","args":["[--project <file>]","[--workbench <file>]"],"description":tr("Open the RTStudio configuration workspace", "打开 rtstudio 的配置页面")},
            {
                "name": "schema",
                "aliases": ["help", "--help", "-h"],
                "description": tr("Show commands, global options and examples", "查看 CLI 命令说明、全局参数与常用示例")
            },
            {
                "name": "catalog",
                "args": ["[summary|platforms|mcus|boards|actuators|modules]", "[--kind <kind>]", "[--id <id>]"],
                "description": tr("List platforms, MCUs, driver boards, actuators and configuration modules", "查看内置硬件平台、芯片、驱动板、执行器预设与固件配置模块")
            },
            {
                "name": "toolchains",
                "args": ["[--cached]", "[--project <file>]"],
                "description": tr("Find ARM and RISC-V toolchains and check target compatibility", "扫描或列出 ARM / RISC-V 交叉编译工具链并检查目标芯片匹配性")
            },
            {
                "name": "inspect",
                "args": ["--project <file>", "[--profile <id|name>]", "[--deployment <tpl>]", "[--set <path=json>...]", "[--strict]"],
                "description": tr("Validate project settings, control loops, flash partitions and peripherals", "校验工程配置、控制环参数、Flash 分区策略与硬件外设能力")
            },
            {
                "name": "init",
                "args": ["--name <name>", "[--board <preset>]", "[--actuator <preset>]", "[--project <base_file>]", "--output <dir>"],
                "description": tr("Create a v3 project and profiles from board and actuator presets", "基于驱动板与执行器预设初始化或升级 v3 工程及配套运行描述包")
            },
            {
                "name": "migrate",
                "args": ["--project <file>", "[--set <path=json>...]", "[--write <file>]"],
                "description": tr("Convert a project to the current v3 schema", "规范化并迁移工程配置文件至当前 v3 Schema")
            },
            {
                "name": "generate",
                "args": ["--project <file>", "[--output <dir>]", "[--drivers <file>]", "[--set <path=json>...]"],
                "description": tr("Generate standalone C firmware sources and device profiles", "生成独立 C 固件源码树与配套运行描述包")
            },
            {
                "name": "build",
                "args": ["--project <file>", "[--output <dir>]", "[--compiler <gcc|armclang>]", "[--toolchain-id <id>]", "[--set <path=json>...]"],
                "description": tr("Generate C sources and cross-compile firmware (.hex, .bin, .elf)", "生成 C 固件源码并交叉编译目标芯片固件 (.hex / .bin / .elf)")
            },
            {
                "name": "profile",
                "args": ["--project <file>", "[--output <dir>]"],
                "description": tr("Generate RTStudio, RTLink and RTScope profiles", "生成配套 <project>.rtstudio.json、<project>.rtlink.json 与 <project>.rtscope.json")
            },
            {
                "name": "bootloader",
                "aliases": ["bootloader-generate"],
                "args": ["--project <file>", "--output <dir>"],
                "description": tr("Generate bootloader sources for the target MCU", "生成目标芯片 Bootloader 固件源码树")
            },
            {
                "name": "serve",
                "args": ["[--project <file>]", "[--port <port>]", "[--stdio]"],
                "description": tr("Start the RTStudio JSON-RPC configuration service", "启动供 rtstudio 调用的 JSON-RPC 2.0 工程配置守护服务")
            },
            {
                "name": "bundle",
                "args": ["--project <file>", "[--output <dir>]", "[--set <path=json>...]"],
                "description": tr("Export a portable configuration summary and pin assignments", "导出便携配置摘要包与引脚分配清单")
            },
            {
                "name": "module-source",
                "args": ["--module <module-id>"],
                "description": tr("List source files for a configuration module", "查看指定固件模块的源码文件组成")
            },
            {
                "name": "driver-source",
                "args": ["--descriptor <file>"],
                "description": tr("Generate C code from a device driver descriptor", "根据自定义驱动描述符生成 C 解析源码")
            },
            {
                "name": "driver-register",
                "args": ["--input <file>", "--document <file>"],
                "description": tr("Validate a custom driver registration package", "校验自定义外设驱动注册包")
            },
            {
                "name": "review-candidates",
                "args": ["--input <file>"],
                "description": tr("Validate build analysis and optimization candidates", "校验构建分析与优化候选项")
            }
        ],
        "examples": [
            "rtcode catalog summary",
            "rtcode catalog modules",
            "rtcode catalog modules --lang zh",
            "rtcode toolchains --project projects/NEO_75H_LD/NEO_75H_LD.rtcode.json",
            "rtcode inspect --project projects/NEO_75H_LD/NEO_75H_LD.rtcode.json",
            "rtcode build --project projects/NEO_75H_LD/NEO_75H_LD.rtcode.json",
            "rtcode profile --project projects/YITA_100P/YITA_100P.rtcode.json --output projects/YITA_100P"
        ]
    })
}
