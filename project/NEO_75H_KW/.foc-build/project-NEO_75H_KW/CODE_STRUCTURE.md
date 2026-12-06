# 项目代码结构说明

工程：NEO\_75H\_KW；目标芯片：STM32H745IIK6。

本文随源码自动更新。模块名称、目录、分组和顺序与 APP 配置页面共用同一份定义。

## 配置页面与源码

每个配置页面对应 `firmware/` 下的一个目录，集中放置该页的参数、配置与运行实现。执行器的电机、减速器参数及换算归 `hardware/actuator/`；驱动板归 `hardware/board/`；电角度源、电流环分频和角度延迟补偿归 `algorithms/current_loop/`；生命周期与输出许可归 `application/state_machine/`。

每页的 `configuration.json` 记录本次选中配置及原工程字段路径；`config.inc` 保存该页参与编译的派生参数，由 `application/scheduler/project_config.c` 汇总。尚未接入实现的页面只保存配置，不生成占位 C 代码。文件是否生成与运行时功能是否启用是两件事，具体使能条件仍由工程配置决定。

### 选型

| 配置模块 | 实现目录与职责 | 主要文件与配置 |
| --- | --- | --- |
| 执行器 | `hardware/actuator/` 电机与减速器参数、机械角与电角度换算、减速比换算及电磁转矩估算。 | [actuator.c](<firmware/hardware/actuator/actuator.c>)、[编译参数](<firmware/hardware/actuator/config.inc>)、[页面配置](<firmware/hardware/actuator/configuration.json>) |
| 驱动板 | `hardware/board/`；`hardware/board/drivers/`；`hardware/board/peripherals/`；`hardware/board/platform/`；`hardware/board/protection/` 启动服务、外设、器件驱动及硬件故障处理。 | [页面配置](<firmware/hardware/board/configuration.json>)、[encoder.c](<firmware/hardware/board/drivers/encoder/encoder.c>)、[driver\_project\_config.c](<firmware/hardware/board/drivers/driver_project_config.c>)、[neo.c](<firmware/hardware/board/peripherals/neo.c>)、[board\_project\_config.c](<firmware/hardware/board/peripherals/board_project_config.c>)、[runtime.c](<firmware/hardware/board/platform/stm32h7/runtime.c>)、[board\_protection.c](<firmware/hardware/board/protection/board_protection.c>) |

### 算法

| 配置模块 | 实现目录与职责 | 主要文件与配置 |
| --- | --- | --- |
| 电流环 | `algorithms/current_loop/`；`algorithms/current_loop/feedback/` 电角度源、角度延迟补偿、电流环分频、采样帧和 d/q 电流调节。 | [current\_loop.c](<firmware/algorithms/current_loop/current_loop.c>)、[编译参数](<firmware/algorithms/current_loop/config.inc>)、[页面配置](<firmware/algorithms/current_loop/configuration.json>)、[angle\_feedback.c](<firmware/algorithms/current_loop/feedback/angle_feedback.c>) |
| 调制器 | `algorithms/modulation/` 按所选 SVPWM / SPWM 将电压给定转换为占空比。 | [svpwm.c](<firmware/algorithms/modulation/svpwm.c>)、[编译参数](<firmware/algorithms/modulation/config.inc>)、[页面配置](<firmware/algorithms/modulation/configuration.json>) |
| 观测器 | `algorithms/observer/` 电气状态观测；编码器测速配置与实现归速度环。 | [flux\_observer.c](<firmware/algorithms/observer/flux_observer.c>)、[编译参数](<firmware/algorithms/observer/config.inc>)、[页面配置](<firmware/algorithms/observer/configuration.json>) |
| 滤波器 | `algorithms/filter/` 力矩传感器低通滤波及随转速变化的陷波处理。 | [torque\_filter.c](<firmware/algorithms/filter/torque_filter.c>)、[编译参数](<firmware/algorithms/filter/config.inc>)、[页面配置](<firmware/algorithms/filter/configuration.json>) |
| 补偿器 | `algorithms/compensator/` 摩擦与负载力矩倍频补偿，使用校准辨识结果和配置增益。角度延迟补偿归电流环。 | [friction.c](<firmware/algorithms/compensator/friction.c>)、[编译参数](<firmware/algorithms/compensator/config.inc>)、[页面配置](<firmware/algorithms/compensator/configuration.json>) |

### 应用

| 配置模块 | 实现目录与职责 | 主要文件与配置 |
| --- | --- | --- |
| 调度器 | `application/scheduler/`；`application/sound/` 启动装配、采样中断与后台任务调度，以及控制链配置和状态的装配类型。 | [main.c](<firmware/application/scheduler/main.c>)、[编译参数](<firmware/application/scheduler/config.inc>)、[页面配置](<firmware/application/scheduler/configuration.json>) |
| 状态机 | `application/state_machine/`；`application/state_machine/lifecycle/` CiA 402 状态、使能切换、输出许可和给定发布；内部生命周期位于 lifecycle 子目录。 | [lifecycle.c](<firmware/application/state_machine/lifecycle/lifecycle.c>)、[cia402.c](<firmware/application/state_machine/cia402.c>)、[编译参数](<firmware/application/state_machine/config.inc>)、[页面配置](<firmware/application/state_machine/configuration.json>) |
| 控制环 | `application/control_loop/` 位置、速度、PD 与力矩环的嵌套调度，Kt/Ks/Kv 力矩闭环及 DOB，生成电流给定。 | [control.c](<firmware/application/control_loop/control.c>)、[编译参数](<firmware/application/control_loop/config.inc>)、[页面配置](<firmware/application/control_loop/configuration.json>) |
| 通信 | `application/communication/` J-Link / EtherCAT 指令处理、协议状态及反馈发布。 | [host.c](<firmware/application/communication/host.c>)、[页面配置](<firmware/application/communication/configuration.json>) |
| 校准 | `application/calibration/` 电角度零位校准、结果恢复和进度。 | [calibration.c](<firmware/application/calibration/calibration.c>)、[编译参数](<firmware/application/calibration/config.inc>)、[页面配置](<firmware/application/calibration/configuration.json>) |
| 故障 | `application/fault/` 故障检测、温度保护、锁存、恢复与故障失能入口。 | [fault.c](<firmware/application/fault/fault.c>)、[编译参数](<firmware/application/fault/config.inc>)、[页面配置](<firmware/application/fault/configuration.json>) |

### 配参

| 配置模块 | 实现目录与职责 | 主要文件与配置 |
| --- | --- | --- |
| 配参 | `application/parameters/` 在线参数校验、应用及存储服务接口。 | [parameters.c](<firmware/application/parameters/parameters.c>)、[编译参数](<firmware/application/parameters/config.inc>)、[页面配置](<firmware/application/parameters/configuration.json>) |

控制链的配置、采样、给定与状态由调度器装配，类型和初始化入口见 [drive.h](<firmware/application/scheduler/drive.h>)。电流环、状态机、故障、校准和速度环的运行接口分别声明在各自模块的头文件中。

通用数学与校验工具位于 `hardware/board/protocol/`：[byte\_order.c](<firmware/hardware/board/protocol/byte_order.c>)、[checksum.c](<firmware/hardware/board/protocol/checksum.c>)。这里不存放控制链配置、状态或运行接口。

## 启动顺序

控制运行在 cm7 核，入口见 [main.c](<firmware/application/scheduler/main.c>)。

1. `hardware_runtime_prepare` 初始化时钟、引脚和采样/PWM 外设，发布固件标识。
2. 初始化电流与硬件交接通道，分配非零会话号；`current_runtime_init` 初始化电流工作服务。
3. `hardware_runtime_init` 初始化采样客户端、编码器、力矩传感器及校准服务；`application_runtime_init` 初始化应用状态、通信、参数和调度。
4. `hardware_runtime_start` 启动看门狗与采样/PWM 时序，保持失能。
5. 主循环分别调用 `hardware_runtime_poll` 和 `application_runtime_poll`；硬件层在控制帧完成后喂看门狗。

## 控制与后台执行顺序

### 电流采样中断

`board_control_frame` 组装电流、母线、编码器和温度反馈，由 `current_client_step` 提交采样请求。`current_service_poll` 检查会话、周期与期限后调用 `current_loop_step`，硬件端只接受本周期且未过期的结果。同核配置直接通知工作服务；跨核配置通过共享快照和 HSEM 中断通知算法核。

`current_loop_step` 的主要顺序：采样/时序及保护检查 → 上电电流零点采集 → 相电流换算 → 电流环分频 → 电角度计算 → `current_controller_step` 电流调节 → `modulation_step` 生成占空比。失能或检查未通过时不进入正常驱动流程。

返回后检查控制计算耗时，再由 `board_apply` 写入 PWM 占空比和使能状态；完成后通过 `current_client_commit` 发布硬件反馈。应用不能提前确认参数生效，超时与过期结果会关闭输出并等待清故障。

### 后台任务

速度反馈在速度环内采用锁相环计算；实现位于 `application/control_loop/feedback/`，只生成所选算法。

先由 `scheduler_poll` 判断到期任务，通过 `control_exchange_read` 接收已应用的硬件反馈，再执行 `drive_state_capture` 更新状态。诊断按请求序号交接峰值和事件，等待确认期间继续累积。多个任务同时到期时，执行顺序为：

1. `fault_update_diagnostics`：故障与状态检查。
2. `control_loop_step`：处理轮廓轨迹、回零、位置/速度/PD 闭环或开环频率斜坡；按所选模式生成给定。
3. 读取通信指令，`drive_state_command` 处理使能、模式与给定，并处理在线参数请求。
4. `calibration_step`：按校准配置及请求推进电角度零位校准。
5. `drive_state_setpoint` 生成给定，经 `control_exchange_publish` 发布给硬件端，供后续采样周期读取。
6. 执行参数服务；通信任务到期时发布反馈，J-Link 反馈按主机请求刷新。

各周期任务只在到期时执行。温度采集由板级轮询按温度任务周期推进。

| 周期项 | 当前配置 |
| --- | --- |
| 电流采样 | 50 μs |
| 电流环 | 50 μs（每 1 次采样计算一次） |
| 故障检查 | 1000 μs |
| 控制任务基准 | 1000 μs |
| 通信 | 1000 μs |
| 校准 | 1000 μs |
| 温度采集 | 20000 μs |

以上为配置周期；后台实际执行时间取决于主循环调度。

控制任务频率来自调度器；力矩环相对此任务分频，速度/PD 环相对力矩环分频，位置环相对速度环分频。未到执行时刻的环路保持上一次给定；失能与故障不等待分频。

| 环路 | 分频系数 | 运行频率 |
| --- | --- | --- |
| 力矩 | 1 | 1000.000 Hz |
| 速度 | 1 | 1000.000 Hz |
| 位置 | 1 | 1000.000 Hz |
| PD | 1 | 1000.000 Hz |

## 配置与进一步阅读

- [工程参数入口](firmware/application/scheduler/project_config.c)：引用各模块目录下的 `config.inc`。修改工程配置后重新生成。
- [电流环配置](firmware/algorithms/current_loop/project_current_config.c)：仅包含电流内核所需的参数，不依赖应用状态。
- [配置映射](build/reports/configuration-map.json)：APP 页面、内部模块、实际生成文件和参数成员的对应关系。
- [运行参数](build/reports/runtime-config.json) 与 [执行计划](build/reports/execution-plan.json)：本次生成采用的参数和周期。
- [编译清单](build/reports/build-manifest.json)：各核源文件、头文件目录和编译设置；构建时再装配所需 SDK/启动文件。

源码生成不等于固件已编译或可烧录，请以构建和平台装配结果为准。
