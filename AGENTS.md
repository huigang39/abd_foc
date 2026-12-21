# ABD-FOC AI 协作规范

本文件仅对 `abd_foc` 仓库生效。所有在本仓库中工作的 AI 代理必须严格遵守以下规则。

## 1. 硬性编码红线：绝对零注释

- 严禁在任何代码文件（`.rs`、`.c`、`.h`、`.cc`、`.cpp`、`.hpp`、`.inc`、`.py`、`.sh`、`.ps1`、`.ld`、`.sct`、`.s`、`.js`、`.ts` 等）中新增或保留任何形式的注释，零例外：
  - 禁止单行注释（`//`、`#` 等）
  - 禁止块注释（`/* ... */`、`<# ... #>` 等）
  - 禁止文档注释（`///`、`//!`、`/** ... */`、Python docstring）
  - 禁止 `TODO` / `FIXME` 注释以及注释掉的废弃代码
- 仅允许非注释性质的语言语法或系统指令：脚本首行 shebang（如 `#!/bin/sh`、`#!/usr/bin/env python3`）、C/C++ 预处理指令（`#include`、`#define`、`#if`、`#pragma` 等）、Rust 属性（`#[...]`、`#![...]`）。
- 代码意图通过清晰命名、函数拆分和类型表达；背景说明、架构决策与踩坑记录统一写入 `docs/`、`README.md` 或对应目录的 `AGENTS.md`，禁止写入代码。
- 本仓库已在 `.agents/hooks.json` 配置 `PreToolUse` 自动拦截钩子；若写入被拦截，必须彻底清除代码中的注释后再重试，禁止绕过检查。

## 2. 统一命名与代码风格规范（`tests/sil/host/code_style.py` 强制门禁）

- **源码标识符与文件命名**
  - **Rust（`applications/`、`tools/`）**：文件名、模块、函数、变量、字段统一 `snake_case`；类型、Trait、枚举变体统一 `PascalCase`；常量与静态量统一 `UPPER_SNAKE`。严禁使用 `#[allow(non_snake_case)]` 或 `#[allow(non_camel_case_types)]`（仅外部 FFI 声明例外）。
  - **C（`codebase/`、`tests/sil/firmware/`、`tools/rtlink/native/`）**：文件名、函数、变量、结构体字段统一 `snake_case`；`typedef` 统一 `PascalCase`（不加 `_t` 后缀）；宏、枚举常量、头文件保护（`ABD_*`）统一 `UPPER_SNAKE`。仅 CMSIS / HAL / EtherCAT SSC / Win32 等外部 SDK 符号例外。
  - **Python（`tests/`、`scripts/`）**：文件名、函数、变量统一 `snake_case`；类统一 `PascalCase`；常量统一 `UPPER_SNAKE`（仅 `unittest.TestCase` 钩子与第三方库具名参数例外）。
- **JSON、Serde 与接口契约**
  - **JSON 结构字段（对象 Key）**：对外配置、Schema、RPC 参数与返回、UI 描述、持久化对象统一 `camelCase`。所有具名字段的 `Serialize` / `Deserialize` Rust 结构体必须显式标注 `#[serde(rename_all = "camelCase")]`（仅映射第三方外部 API 如 GitHub REST 的结构体例外）；内部固件 C 代码生成中间态直接镜像 C 结构体字段，保持 `snake_case`。
  - **JSON 枚举值、领域标识与信号**：纯枚举 `Serialize` / `Deserialize` 统一标注 `#[serde(rename_all = "snake_case")]`（含具名字段变体的枚举同时标注 `rename_all_fields = "camelCase"`）；固件信号/通道/PDO 名（如 `motor_position_rad`、`rxpdo.cal_command`）、故障与校准标识（如 `bus_overvoltage`、`electrical_zero`）、JSON-RPC 方法名（如 `project.scope_profile`、`extensions.validate_platforms`）、UI action 名（如 `set_ui`）统一 `snake_case`。
  - **SDO 参数 ID**：统一 `<module>.<camelCaseParam>` 或 `<module>.<snake_sub>.<camelCaseParam>`（参数叶节点与工程 JSON 字段一致，如 `actuator.resistanceOhm`、`board.maxCurrentA`、`app-scheduler.taskControlHz`）。
  - **CLI 选项、模块 ID 与文档**：CLI 长参数统一 `--kebab-case`；模块 ID 统一 `kebab-case`（如 `algo-current`、`app-control`）；`docs/*.md` 与 `catalog/schemas/`、`catalog/templates/` 文件名统一 `kebab-case`。
- **文案与标点规范**
  - `applications/`、`tools/`、`catalog/`、`tests/` 中的所有 UI、日志、错误、CLI 与配置文案（中文及中英混排）统一使用**英文半角标点**，禁止出现中文全角标点与中文引号/省略号（`，`、`。`、`、`、`：`、`；`、`！`、`？`、`（`、`）`、`【`、`】`、`《`、`》`、`「`、`」`、`『`、`』`、`“`、`”`、`‘`、`’`、`～`、`／`、`＋`、`…` 等）：
    - 句号统一用 `.`（句中后接空格 `. `，句末用 `.`）；逗号/顿号用 `, `；冒号用 `: `；分号用 `; `；括号用 `(...)`；引号用 `"..."`；省略号用 `...`。
    - 仅允许保留物理单位、数学符号与界面图标字符（如 `°C`、`N·m`、`μs`、`Ω`、`±`、`≥`、`≤`、`→`、`·`、`—`、`–`），以及用户输入容错解析与标点规范化器本身（`tools/shared/src/diagnostics.rs` 等）。
- **代码格式**
  - **Rust**：严格遵循根目录 `rustfmt.toml`（Edition 2024、100 列宽、4 空格缩进），提交前通过 `cargo fmt --all -- --check`。
  - **C**：严格遵循 `codebase/.clang-format`（LLVM、4 空格缩进、100 列宽、`BreakBeforeBraces: Attach`）。
  - **编辑器基础约定**：遵循根目录 `.editorconfig`。

## 3. 操作与安全红线

- 未经用户明确要求，禁止执行 `git commit`、`git push`、`git reset --hard` 或其他改写提交历史与远端的操作。
- 未经用户明确要求，禁止向真实硬件下发使能、运动控制、标定写入、参数持久化或固件烧录指令。
- 禁止修改 `vendor/` 下的第三方源码。
- 禁止直接修改 `projects/*/firmware/`、`projects/*/build/` 等生成或构建产物目录；必须修改源头（`codebase/`、`catalog/`、`applications/firmware/`）。

## 4. 模块边界（`tests/sil/host/architecture.py` 强制门禁）

- `tools/*`（`rt-shared`、`rtlink-transport`、`rtcode-engine`、`rtlink-cli`、`rtstudio-ui`、`rtscope-cli`）严禁依赖 `applications/*`。
- `applications/*` 后端 crate（`actuator-firmware`、`actuator-model`、`actuator-motion`、`actuator-runtime`、`actuator-updates`）严禁依赖工具前端（`rtstudio`、`rtstudio-ui`、`rtlink`、`rtlink-cli`、`rtcode`、`rtscope`、`rtscope-cli`）。
- 增删或移动 `codebase/firmware/`、`codebase/bootloader/` 下任意文件时，必须同步更新 `codebase/library.json` 并保证无重复、完全一一对应。
- 修改固件与 Bootloader 代码时必须同步遵守 `codebase/AGENTS.md`。

## 5. 文档导航（改代码前先查阅，禁止猜测）

- 仓库总览、按任务找代码入口与本地目录说明：`README.md`
- 功能、控制算法、通信、SDO、故障与测试体系总目录：`docs/README.md`
  - 工程配置与构建：`docs/project-and-build.md`
  - FOC 电机控制与补偿：`docs/foc-control.md`
  - 自动校准与参数辨识：`docs/calibration-and-identification.md`
  - J-Link / EtherCAT / CAN-FD 与动态 PDO：`docs/communication-and-pdo.md`
  - 在线调参（SDO）与 Flash 存储：`docs/sdo-and-storage.md`
  - 状态机与故障保护：`docs/fault-and-diagnostics.md`
  - 运动控制、重力补偿与激励：`docs/motion-and-excitation.md`
  - 示波器与频谱分析：`docs/scope-and-analysis.md`
  - Bootloader 升级与组件管理：`docs/bootloader-and-updates.md`
  - SIL 与 HIL 测试体系及发版门禁：`docs/testing-and-release-gate.md`
- RTCode 工程服务与参数生成链路：`applications/firmware/README.md`
- RTStudio 桌面渲染、数据绑定与示波器架构：`tools/rtstudio/README.md`
- 源码库扩展（配置卡片 / 传感器 / MCU / UI 主题）：`catalog/extensions/README.md`
- 固件代码入口与主机单测指南：`tests/sil/firmware/README.md`

## 6. 构建与回归验证（`tests/sil/` 全自动，`tests/hil/` 需真机人工介入）

- 日常快速回归（架构边界 + 风格门禁 + C 固件单测 + Rust 工作区单测）：`python tests/run.py --quick`
- 按 SIL 子域回归：
  - 上位机（`tests/sil/host/`）：`python tests/run.py --layer host`
  - 固件（`tests/sil/firmware/`）：`python tests/run.py --layer firmware`
  - 虚拟执行器仿真（`tests/sil/sim/`）：`python tests/run.py --layer sim`
- 完整 SIL 自动化回归：`python tests/run.py`
- 常用专项命令：
  - 架构与固件清单校验：`python tests/sil/host/architecture.py`
  - 命名、零注释与格式校验：`python tests/sil/host/code_style.py`
  - Rust 全工作区单测：`cargo test --workspace --locked`
  - RTStudio 单测：`cargo test --locked -p rtstudio-ui -p rtstudio`
  - 固件 C 单测：`python tests/sil/firmware/run.py`（可追加具体测试名）
  - 固件 ABI / SDO / PDO 契约比对：`python tests/sil/firmware/contracts.py --bin-dir target/debug`
- SIL 虚拟仿真与 HIL 实机验收共用 `catalog/hardware_tests.json`；改动 SDO 字典、PDO 映射、Flash 存储布局或主机通信二进制 ABI 时，必须跑固件契约检查，仅在确认属于预期变更后才更新 `tests/sil/firmware/snapshots/`。
