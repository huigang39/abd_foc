# 固件代码与主机测试

固件源码位于 [codebase/firmware](../../codebase/firmware)，[library.json](../../codebase/library.json) 记录源码清单和组合条件。工程生成目录中的同名文件会随构建更新，请在源码目录修改。

| 要追踪的流程 | 代码入口 | 回归用例 |
| --- | --- | --- |
| PWM 采样和电流环执行 | [current_loop](../../codebase/firmware/algorithms/current_loop/) 下的 `current_loop.c` 和 `runtime/current_service.c` | [位置反馈](test_position_feedback.c)、[工程集成](integration/actuator_sdo.c) |
| 力矩采样、闭环和上报 | [传感器驱动](../../codebase/firmware/hardware/board/drivers/torque_sensor/) → [力矩控制](../../codebase/firmware/algorithms/control_loop/torque/) | [力矩控制](test_torque_control.c)、[标零](test_torque_zero_control.c) |
| SDO 写入、临时调试和保存 | [参数目录](../../codebase/firmware/sdo/catalog/parameter_catalog.c) → [邮箱请求](../../codebase/firmware/sdo/service/parameter_service.c) → [记录编码](../../codebase/firmware/sdo/storage/parameter_records.c) → [Flash 读写](../../codebase/firmware/sdo/storage/parameter_store.c) | [记录](test_parameter_records.c)、[存储布局](test_parameter_store_geometry.c)、[工程集成](integration/actuator_sdo.c) |
| 通信与数据校验 | [传输层](../../codebase/firmware/application/communication/) 和 [校验算法](../../codebase/firmware/hardware/board/protocol/checksum.c) | [协议](test_protocol.c)、[CAN-FD](test_canfd_transport.c)、[共享内存](test_shared_memory.c) |

## 本机回归

在仓库根目录使用 Python 3 和主机 GCC 运行。第一条命令执行全部单元测试，第二条命令只执行指定用例。

```shell
python tests/firmware/run.py
python tests/firmware/run.py test_parameter_records test_protocol
```

[run.py](run.py) 从固件清单生成组合头文件，编译结果写入 `target/firmware-tests/`。新增 `test_*.c` 时，在 `SOURCES` 登记其依赖的 C 文件名。

## 工程集成与性能对比

使用同一工程分别生成修改前、修改后两份构建。以下命令假定输出目录为 `target/before` 和 `target/after`，两者均应包含 `firmware/sdo/runtime_parameters.h`。可使用 NEO_75H_LD 的完整配置。

```shell
python tests/firmware/integration/actuator_sdo.py target/after
python tests/firmware/integration/actuator_sdo.py target/before --benchmark
python tests/firmware/integration/actuator_sdo.py target/after --benchmark
```

[集成测试](integration/actuator_sdo.c) 使用生成的对象字典、真实邮箱请求和 [RAM 模拟的 Flash](integration/sdo_fixture.h)，覆盖保存、重启恢复和临时调试。[性能测试](integration/benchmark_sdo.c) 用主机 GCC 的 `-O2 -flto` 编译，每项预热后计时五轮，输出每次操作耗时的中位数。比较前先核对字典项数、快照长度和 CRC32。

- 首次保存从空快照开始，重复保存使用已写入的同一批参数。两项都只计到请求提交给 Flash 任务，排除实际擦写和轮询。
- 记录校验遍历整份快照。CRC32 和 CRC16 分别使用 148 字节反馈数据和 15 字节传感器帧载荷。
- 主机测试不连接设备。MCU 中断耗时、峰值栈占用和实际 Flash 延迟需要在目标板上独立测量。
