# 测试体系、发版门禁与实机验收

ABD-FOC 将测试目录简洁划分为两大域，统一归口于 `tests/`，由 [`tests/run.py`](../tests/run.py) 驱动自动化回归：

- **`tests/sil/`（SIL 软件在环，全自动）**：完全在电脑上自动化运行，**无需任何真实硬件、无需人工介入**，覆盖上位机边界/风格/UI、主机侧 C 固件单测/契约/全工程构建、以及基于虚拟执行器的端到端联调仿真。
- **`tests/hil/`（HIL 硬件在环，需人工介入）**：面向真实板卡/关节执行器的出厂与发版验收，通过 RTStudio 左侧栏 **「测试」** 工作区（驱动统一清单 [`catalog/hardware_tests.json`](../catalog/hardware_tests.json)）或命令行台架脚本 `tests/hil/hil_smoke.py` 完成。

其中 **SIL 虚拟仿真（`tests/sil/sim/virtual_e2e.py`）与 HIL 实机验收（RTStudio「测试」工作区）共享同一份测试清单 [`catalog/hardware_tests.json`](../catalog/hardware_tests.json)**，保证仿真验证与真机验收流程完全一致。

## 目录与职责总览

| 分域 | 目录 / 载体 | 职责定位 | 覆盖内容 | 典型命令 / 入口 |
| --- | --- | --- | --- | --- |
| **SIL · 上位机** | `tests/sil/host/` | 测试上位机 UI、模块边界、代码规范与工具链逻辑（全自动，不连设备） | • 模块依赖边界与 `codebase/library.json` 清单检查（`architecture.py`）<br>• 命名、零注释、半角标点与格式门禁（`code_style.py`）<br>• Rust 全工作区单测（`cargo test --workspace`）与 `rtcode`/`rtscope` CLI 回归<br>• RTStudio 纯桌面 UI 回归：示波器导航（`scope_navigation.py`）、响应式布局/浮窗（`live_presentation.py`）、「测试」工作区清单与报告导出（`hardware_test_ui.py`） | `python tests/run.py --layer host` |
| **SIL · 固件** | `tests/sil/firmware/` | 测试 MCU 层 C 代码、代码生成、二进制 ABI 契约与全工程构建（全自动） | • 主机侧 C 固件 25+ 套件单测与源码测试探针自检（`run.py`）<br>• 固件代码生成 + SDO/Flash 集成回归（`integration/actuator_sdo.py`）<br>• SDO 字典 / PDO 映射 / Flash ABI Golden Snapshot 比对（`contracts.py` + `snapshots/`）<br>• 全部 17 个执行器工程严格校验、描述包、代码生成与（可选）交叉编译校验（`matrix.py`） | `python tests/run.py --layer firmware` |
| **SIL · 仿真** | `tests/sil/sim/` | 电脑内模拟「上位机 ↔ 固件」通信、协议、控制与状态机全链路（全自动，无需硬件） | • 基于 `rtlink` 内置内存环回虚拟执行器（完整 Seqlock-v4 + ParameterMailbox + 模拟 Flash + 多模式物理模型）<br>• 无头全清单仿真（`virtual_e2e.py`）：按 [`catalog/hardware_tests.json`](../catalog/hardware_tests.json) 自动跑通全部验收用例（硬件、PDO/SDO、5 项校准、单模式控制、性能、安全、存储与示波器/重力/MIDI）<br>• RTStudio 桌面端 + 虚拟执行器联调仿真（`virtual_actuator_e2e.py`），包含在「测试」工作区一键运行全部自动项并导出报告 | `python tests/run.py --layer sim` |
| **HIL · 实机** | `tests/hil/` + RTStudio「测试」工作区 | **需要真实硬件与人工介入**：连接真实板卡/关节执行出厂与发版验收 | • 在 RTStudio 左侧栏点击 **「测试」**，采用「左侧可折叠清单 + 右侧内嵌 Dock 工作区」布局（无需跳转其他页面，可在本页直接弹出构建、示波器、控制、PDO、SDO、日志等面板），按测试对象层级分为 8 组（并按当前工程自动显示力矩传感器与已启用的控制模式）：<br>&nbsp;&nbsp;1. 硬件（固件烧录、电流电压温度采样、编码器、力矩传感器）<br>&nbsp;&nbsp;2. 通信（PDO、SDO，均支持 J-Link / EtherCAT / CAN-FD 三种方式分别切换与记录）<br>&nbsp;&nbsp;3. 校准（按校准页顺序：编码器标定、电角度零位校准、摩擦辨识、负载力矩倍频辨识、力矩传感器标零）<br>&nbsp;&nbsp;4. 控制（逐模式单独验证 PP/PV/PT/CSP/CSV/CST/PD/HM/ASC/IF/VF）<br>&nbsp;&nbsp;5. 性能（额定负载、峰值输出、动态响应）<br>&nbsp;&nbsp;6. 安全（状态机、急停与故障恢复）<br>&nbsp;&nbsp;7. 存储（软重启保存、掉电保存）<br>&nbsp;&nbsp;8. 上位机（示波器、重力补偿、电机发声）<br>• 右侧独立「通过标准」卡片支持手动修改自动项数值阈值与判定说明；未测的「选测」项不阻断验收报告判定为 `PASS`，支持一键导出 Markdown + JSON 报告<br>• 命令行可选台架冒烟脚本：`tests/hil/hil_smoke.py` | RTStudio 左侧栏 **「测试」**（或 `python tests/hil/hil_smoke.py --board neo --probe <SN>`） |

## 常用命令

```bash
# 1. 开发快速闭环（SIL 快速门禁：边界 + 风格 + C 固件单测 + Rust 工作区单测）
python tests/run.py --quick

# 2. 按 SIL 子域单独执行
python tests/run.py --layer host       # SIL 上位机（含桌面 UI）
python tests/run.py --layer firmware   # SIL 固件（C 单测 + 集成 + 契约 + 矩阵）
python tests/run.py --layer sim        # SIL 仿真（无头 13 项 + 桌面端联动）

# 3. 完整 SIL 自动化回归（本地发版前全量门禁）
python tests/run.py

# 4. 无头 CI 套件（Windows / macOS / Linux 三端自动执行，默认跳过桌面窗口用例）
python tests/run.py --ci --keep-going --json-report target/test-report.json --md-report target/test-report.md

# 5. 固件层：全工程交叉编译与体积预算校验 / 更新契约基线
python tests/sil/firmware/matrix.py --bin-dir target/debug --cross-build auto
python tests/sil/firmware/contracts.py --bin-dir target/debug --update

# 6. HIL 实机：命令行台架冒烟与脚本虚拟干跑（正式验收推荐直接使用 RTStudio 左侧栏「测试」工作区）
python tests/hil/hil_smoke.py --board neo --probe 175070275 --firmware build/cm7.bin --report-dir target/hil-reports
python tests/run.py --layer hil-dryrun
```

## 源码库与各组件内置测试接口

1. **统一测试清单（`catalog/hardware_tests.json`）**
   - 定义 8 个测试层级、34 项测试用例（按当前工程配置自动匹配力矩传感器与控制模式）、模式（`auto` / `manual`）、选测标记、可手动修改的通过标准阈值及操作步骤；同时驱动 SIL 仿真套件与 HIL RTStudio「测试」工作区。
2. **固件 C 源码库（`codebase/firmware/`）**
   - `application/communication/host/host_test_probe.h/.c`：`HostContractAbi` 编译期结构体大小/偏移自省、Seqlock-v4 请求帧构造、反馈帧 CRC 校验与自检 `host_test_selftest()`。
   - `application/fault/fault_selftest.h/.c`：`FaultTestInjector` 确定性瞬态/持久故障注入、释放与 `fault_test_selftest()`。
   - `sdo/storage/parameter_test_probe.h/.c`：`ParameterStorageAbi` 存储布局常量自省、内存模拟 NOR Flash 后端 `ParameterRamFlash` 及 `parameter_test_storage_selftest()`。
   - 主机测试程序 `test_test_interface --dump-contracts` 输出 C 端二进制 ABI 契约 JSON，供 `tests/sil/firmware/contracts.py` 快照比对。
3. **RTCode（`applications/firmware`）**
   - CLI：`rtcode contracts [--project <file>] --json`；JSON-RPC：`test.contracts`。
4. **RTLink（`applications/runtime`）**
   - 内存环回虚拟执行器：`conn.set {"transport": "virtual"}` 或 `rtlink daemon --virtual`，支持 Seqlock-v4、ParameterMailbox、模拟持久 Flash、CSV/CSP/CST/PD 多模式、PDO 调参、力矩闭环/无感控制字开关及 5 类标定状态机。
   - 测试专用 JSON-RPC：`test.virtual_state`、`test.virtual_config`、`test.inject_fault`、`test.clear_condition`、`test.virtual_reboot`。
5. **RTScope（`tools/rtscope`）**
   - JSON-RPC：`scope.diagnostics` 返回采样序号、缓存行数、各通道 `min/max/mean/rms/last` 统计量、触发配置及视图状态。
6. **RTStudio（`tools/rtstudio` & `applications/workbench`）**
   - `rtstudio inspect --json` 暴露 `activeWorkspace`、`hardwareTest`、`linkConnected`、`linkEnabled`、`actualSampleHz`、`faultBits`、`sdoCount`、`workflows`、`scopeSampleRows`、`scopeViews` 等 UI 状态机字段，配合 `rtstudio action '{"action":"hw_test",...}'` 完成桌面端自动化回归。
