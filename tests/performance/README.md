# 性能测试

从仓库根目录运行。对照时使用同一台机器、相同构建选项、工程、字典和工具链。先完成编译再单独计时。默认测试检查功能，带计时的用例需要单独运行。耗时随主机负载和输入变化，测试不设置固定的倍数门槛。

## 命令行与工程服务

`--before` 指向保留的旧版程序，省略时只测当前版本。以下示例使用 Windows 开发构建。建议把旧版程序放在当前工作区的独立目录中，保持目录资源一致。

```powershell
cargo build --locked --bins -p rtcode -p rtlink -p rtscope -p rtstudio --target-dir target/rtstudio-tools
python tests/performance/rtcode.py target/rtstudio-tools/debug/rtcode.exe --before target/perf-before/rtcode.exe --rounds 15 --verify-workspace
python tests/performance/rtscope.py target/rtstudio-tools/debug/rtscope.exe --before target/perf-before/rtscope.exe --rounds 7
python tests/rtstudio/scope_navigation.py --bin-dir target/rtstudio-tools/debug
```

- [RTCode](rtcode.py) 测量 `inspect` 和 `init` 的完整进程耗时，后者每轮用 NEO_75H_LD 的板卡和执行器预设在新的临时目录生成工程，比较四份 JSON。常驻服务用 stdio 测量请求发出至收到整行响应的时间。每种请求预热一次，比较各轮结果。默认打开 NEO_75H_LD，可用 `--project` 指定要检查和打开的工程。修改分频和重新校验只作用于临时进程中的内存配置。`--verify-workspace` 还会逐个对照工作区内同名工程的状态和两份配套配置。
- [RTScope](rtscope.py) 生成 20 kHz、10 万行、8 列的 CSV，包含缺失值和科学计数法。交替启动两个版本执行检查、FFT 和跟踪分析，核对每一轮的 JSON。
- [RTStudio 导航](../rtstudio/scope_navigation.py) 启动隔离的工作台实例，验证切换工作区后两个示波器的 FFT 开关和点数仍独立。

### 本次主机对照

Windows 开发构建，RTCode 预热后取 15 次中位数，RTScope 预热后取 7 次中位数。17 个工程的状态、RTLink 配置和 RTScope 配置均通过新旧 JSON 对照。常驻服务计时包含标准输入输出，未启动设备会话。

| 任务 | 优化前 | 优化后 | 提速 |
| --- | ---: | ---: | ---: |
| RTCode 单次检查 | 110.14 ms | 110.31 ms | 1.00 倍 |
| RTCode 新建 NEO_75H_LD 并生成配套文件 | 248.95 ms | 104.99 ms | 2.37 倍 |
| RTCode 打开工程 | 26.10 ms | 21.97 ms | 1.19 倍 |
| RTCode 读取完整工程状态 | 24.52 ms | 19.38 ms | 1.27 倍 |
| RTCode 生成 RTLink 配置 | 14.96 ms | 11.19 ms | 1.34 倍 |
| RTCode 生成 RTScope 配置 | 2.14 ms | 2.07 ms | 1.04 倍 |
| RTCode 修改电流环分频并返回快照 | 37.17 ms | 17.88 ms | 2.08 倍 |
| RTCode 重新校验 | 73.72 ms | 46.23 ms | 1.59 倍 |
| RTScope 检查 CSV | 143.57 ms | 72.52 ms | 1.98 倍 |
| RTScope 完整分析含 FFT 和跟踪 | 150.64 ms | 108.80 ms | 1.38 倍 |

单次检查没有可辨别的提速。设备数据、录波文件大小和后台负载都会影响总耗时。各项倍数不能相加，也不能换算为桌面帧率或电流环频率。

## 库内性能

```powershell
cargo test --workspace --locked perf_ -- --ignored --nocapture --test-threads=1
cargo test --workspace --locked benchmark_ -- --ignored --nocapture --test-threads=1
```

以下数字是 Windows 主机一次开发构建的对照记录。RTStudio 在同一程序中调用两种实现并断言结果一致。其余 Rust 模块使用相同测试输入分别运行新旧实现。每项取 7 次运行的中位数。触发查询不含采样、设备通信、绘制或窗口合成。

| 测量范围 | 输入 | 优化前 | 优化后 |
| --- | --- | ---: | ---: |
| [RTStudio 位置触发](../../tools/rtstudio/src/state/samples/trigger.rs) | 150001 个候选样本，无上升交越 | 687.28 µs | 3.51 µs |
| RTStudio 单圈位置触发 | 同一组样本 | 1960.37 µs | 3.87 µs |
| [RTStudio 统计表数据准备](../../tools/rtstudio/src/renderer/statistics.rs) | 64 行里显示 4 行，包含文本准备 | 124.88 µs | 3.67 µs |
| [RTScope 触发查找](../../tools/rtscope/src/daemon/frame/trigger.rs) | 10 万点周期信号，500 次查询合计 | 87.13 ms | 0.198 ms |
| [RTLink 解析 ESI](../../tools/rtlink/transport/src/ethercat/esi/dictionary.rs) | 合成 XML，3072 个对象 | 150.23 ms | 3.35 ms |
| [RTLink 完整快照](../../applications/runtime/src/daemon/snapshot.rs) | YITA，160 条日志，100 次合计 | 87.97 ms | 54.82 ms |
| RTLink 快速快照 | 同一份记录，500 次合计 | 157.30 ms | 85.07 ms |
| [MIDI 导入](../../applications/motion/src/midi/tempo.rs) | 合成文件，4096 个音符及变速事件 | 29.38 ms | 0.628 ms |

[共享 FFT](../../tools/shared/src/spectrum_math/fft.rs) 按级复用旋转因子，每个进程最多保留约 256 KiB。超出 16384 点的级按需计算。[频谱基准](../../tools/shared/src/spectrum_math/tests.rs) 使用 65536 个采样点，按 1024、4096、16384 三种窗长分别测量。

## 固件

按 [固件测试说明](../firmware/README.md) 生成工程并运行 `actuator_sdo.py --benchmark`。NEO_75H_LD 的主机 GCC 测试中，148 项字典首次保存至 Flash 任务排队从 507.81 µs 降至 4.76 µs，未变更时重复保存从 25.20 µs 降至 2.07 µs。新旧快照均为 3668 字节，CRC32 为 `d23f2e4f`。该工程的 CM7 镜像中，代码和只读数据合计从 200684 B 增至 201716 B，data 和 bss 大小不变。后台参数记录索引占用 512 B 临时空间。实际 Flash 擦写、MCU 中断延迟和峰值栈占用需要独立上板测量。
