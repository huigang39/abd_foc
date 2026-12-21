# `codebase/` 固件与 Bootloader 开发规范

本文件补充根目录 `AGENTS.md`，适用于 `codebase/firmware/` 与 `codebase/bootloader/` 下的所有嵌入式 C、头文件、组合片段与链接脚本。

## 1. 绝对零注释与代码格式

- 所有 `.c`、`.h`、`.inc`、`.ld`、`.sct`、`.s` 文件必须保持绝对零注释：严禁任何 `//`、`/* ... */`、文件头注释、函数头注释或注释掉的代码块。
- 严格遵循 `codebase/.clang-format`：LLVM 风格、4 空格缩进、100 列宽、`BreakBeforeBraces: Attach`、禁止单行短函数/短 `if`/短循环/短块、`SortIncludes: Never`。
- 命名统一遵循：文件名、函数、变量、结构体字段全 `snake_case`；`typedef` 全 `PascalCase`（不加 `_t`）；宏、枚举常量、头文件保护（`ABD_*`）全 `UPPER_SNAKE`；仅 CMSIS / HAL / EtherCAT SSC 外部符号保留原名。

## 2. 源码清单与生成目录

- 所有固件源码改动必须在 `codebase/firmware/` 或 `codebase/bootloader/` 进行，严禁编辑 `projects/*/firmware/` 下的生成副本。
- 新增、删除或重命名 `codebase/firmware/`、`codebase/bootloader/` 下任意文件时，必须同步更新 `codebase/library.json`（核对 `path`、`moduleId`、`layer`、`feature`、`vendor`），并运行 `python tests/sil/host/architecture.py` 确认完全匹配。
- 扩展配置卡片、传感器、MCU 或新平台前，先阅读 `catalog/extensions/README.md`，保持新功能默认关闭时不改变已有工程行为，不篡改已有型号的 `wireId` 或运行时 SDO 槽位。

## 3. 模块边界与关键不变量

- `firmware/algorithms/`：电流环、控制环、调制、观测器、滤波、补偿与校准。
  - `composition/*.inc` 是按工程功能组合被 `#include` 拼装的代码片段，修改时必须检查所有引用点与组合分支。
  - 摩擦辨识前馈作用于电机侧电流指令；输出轴承残余力矩补偿仅作用于对外上报力矩，禁止重复叠加到同一驱动力矩链路。
- `firmware/application/`：调度、CiA 402 状态机、故障保护与通信（J-Link / EtherCAT / CAN-FD / 共享内存）。
  - 禁止削弱或绕过过流、过温、失步、急停等故障保护与安全互锁逻辑。
  - 中断与高速电流环路径严禁动态内存分配、阻塞等待或无界循环。
- `firmware/hardware/`：执行器、驱动板、传感器驱动及 STM32H7 / HPM5E / PSC3 平台适配；不绕过 `applications/firmware/src/generator/` 的生成与校验约束。
- `firmware/sdo/`：对象字典、参数服务与 Flash 持久化。修改 SDO 索引、记录编码或 Flash 几何布局时，必须同步核对 `applications/firmware/src/generator/`、`applications/firmware/src/profiles/sdo.rs` 以及 `tests/sil/firmware/contracts.py`。
- `bootloader/`：启动引导、镜像哈希校验、试运行回滚与 FoE 传输；必须保持升级失败自动回滚路径完整。

## 4. 固件验证命令

- 新增固件单元测试 `tests/sil/firmware/test_*.c` 时，同步在 `tests/sil/firmware/run.py` 的 `SOURCES` 中登记依赖源文件。
- 全部固件主机单测：`python tests/sil/firmware/run.py`
- 指定用例单测：`python tests/sil/firmware/run.py test_parameter_records test_protocol`
- SDO 与模拟 Flash 集成回归：`python tests/sil/firmware/integration/actuator_sdo.py target/after`
- 清单完整性校验：`python tests/sil/host/architecture.py`
- 固件层完整回归（含契约与全工程矩阵）：`python tests/run.py --layer firmware`
