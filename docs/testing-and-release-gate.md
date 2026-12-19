# 测试体系、发版门禁与组件测试接口

ABD-FOC 采用 **L1–L4 四层递进测试体系**，统一归口于 `tests/l1`～`tests/l4`，由总入口 [`tests/run.py`](../tests/run.py) 串联，并在固件源码库及各工具组件内提供标准化测试接口。

## 四层测试架构

| 层级 | 目录 / 入口 | 覆盖内容 | 典型命令 |
| --- | --- | --- | --- |
| **L1 统一门禁 + CI** | `tests/l1/` + `tests/run.py` + `.github/workflows/ci.yml` | 依赖边界与源码清单（`tests/l1/architecture.py`）、主机侧 C 固件单测（`tests/l1/firmware/run.py`）、Rust 全工作区单测（`cargo test --workspace`）、SDO/Flash 集成（`tests/l1/firmware/integration/actuator_sdo.py`）、CLI/波形回归、Windows & macOS 双端 CI 与打包前置检查 | `python tests/run.py --level l1` |
| **L2 全工程矩阵 & 契约快照** | `tests/l2/` | 对 `projects/` 下全部 17 个执行器工程批量执行严格配置校验、描述包生成、固件代码生成与（可选）交叉编译及镜像体积检查（`tests/l2/matrix.py`）；对 SDO 字典、PDO 映射、Flash/ABI 布局执行 Golden Snapshot 比对（`tests/l2/contracts.py` + `tests/l2/snapshots/`） | `python tests/run.py --level l2` / `--cross-build auto` |
| **L3 虚拟执行器 E2E（SIL）** | `tests/l3/` | 基于 `rtlink` 内置内存环回虚拟执行器（完整 Seqlock-v4 + ParameterMailbox + 模拟 Flash 持久层 + 简化物理模型），自动跑通无头全链路（`tests/l3/virtual_e2e.py`）与 RTStudio 桌面 UI 状态机回归（`tests/l3/virtual_actuator_e2e.py`、`scope_navigation.py`、`live_presentation.py`） | `python tests/run.py --level l3` |
| **L4 实板台架冒烟（HIL）** | `tests/l4/hil_smoke.py` | 面向代表板（`neo` / `yita`）的固定五阶段台架冒烟：烧录校验 → 通信与遥测自检 → 零速/低速正反转闭环 → 温度与编码器静止稳定度 → SDO 写入保存与重启/掉电回读恢复；自动输出 JSON + Markdown 报告并支持 `--transport virtual` 离线干跑自检 | `python tests/l4/hil_smoke.py --board neo --probe <SN>` |

## 常用门禁命令

```bash
# 1. 开发快速闭环（L1 核心：边界 + C 固件 + Rust 单测）
python tests/run.py --quick

# 2. 完整本地发版前门禁（L1 + L2 + L3 无头与桌面 GUI + L4 虚拟干跑）
python tests/run.py

# 3. 无头 CI 套件（Windows / macOS 双端自动执行）
python tests/run.py --ci --keep-going --json-report target/test-report.json --md-report target/test-report.md

# 4. L2 矩阵含自动探测交叉编译与体积预算校验
python tests/l2/matrix.py --bin-dir target/debug --cross-build auto

# 5. 有意修改 SDO/PDO/Flash 协议契约后更新 Golden Snapshot 基线
python tests/l2/contracts.py --bin-dir target/debug --update

# 6. L4 实板台架冒烟（正式发版前在代表板上执行）
python tests/l4/hil_smoke.py --board neo --probe 175070275 --firmware build/cm7.bin --report-dir target/hil-reports
python tests/l4/hil_smoke.py --board yita --transport jlink --skip-flash --report-dir target/hil-reports
```

## 源码库与各组件内置测试接口

1. **固件 C 源码库（`codebase/firmware/`）**
   - `application/communication/host/host_test_probe.h/.c`：`HostContractAbi` 编译期结构体大小/偏移自省、Seqlock-v4 请求帧构造、反馈帧 CRC 校验与自检 `host_test_selftest()`。
   - `application/fault/fault_selftest.h/.c`：`FaultTestInjector` 确定性瞬态/持久故障注入、释放与 `fault_test_selftest()`。
   - `sdo/storage/parameter_test_probe.h/.c`：`ParameterStorageAbi` 存储布局常量自省、可复用内存模拟 NOR Flash 后端 `ParameterRamFlash`（支持读写擦除故障注入与操作计数）以及 `parameter_test_storage_selftest()`。
   - 主机测试程序 `test_test_interface --dump-contracts` 直接输出 C 端二进制 ABI 契约 JSON，供 L2 快照比对使用。

2. **RTCode（`applications/firmware`）**
   - CLI：`rtcode contracts [--project <file>] --json` 导出标准 SDO 字典、EtherCAT/CAN-FD/J-Link PDO 映射及平台 Flash 分区布局契约。
   - JSON-RPC：`test.contracts` 返回当前打开工程的完整契约快照。

3. **RTLink（`applications/runtime`）**
   - 内存环回虚拟执行器：`conn.set {"transport": "virtual"}` 或启动 `rtlink daemon --virtual`，完整运行真实 Seqlock-v4 主邮箱与 ParameterMailbox 协议栈及模拟持久 Flash。
   - 测试专用 JSON-RPC：`test.virtual_state`、`test.virtual_config`、`test.inject_fault`、`test.clear_condition`、`test.virtual_reboot`。

4. **RTScope（`tools/rtscope`）**
   - JSON-RPC：`scope.diagnostics` 返回采样序号、缓存行数、各通道 `min/max/mean/rms/last` 统计量、触发配置及视图状态，便于 E2E 精确断言波形与控件联动。

5. **RTStudio（`tools/rtstudio`）**
   - `rtstudio inspect --json` 暴露 `linkConnected`、`linkEnabled`、`linkTransport`、`actualSampleHz`、`faultBits`、`errorCode`、`sdoLoaded`、`sdoCount`、`sdoModifiedCount`、`workflows`、`scopeSampleRows`、`scopeChannels`、`scopeViews` 等 UI 状态机字段，配合 `rtstudio rpc` 完成无像素依赖的桌面端 E2E 测试。
