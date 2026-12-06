# 命名规范

本规范适用于 App、Rust crates、固件代码库、测试、脚本和自有资源。第三方库、厂商 SDK、用户工程名及生成产物由各自的来源管理；生成器必须输出与代码库相同的模块名称。

## 基本规则

| 对象 | 规则 | 示例 |
| --- | --- | --- |
| 目录、文件 | 英文 `snake_case`，目录表达职责 | `current_loop/current_controller.c`、`gate_driver/gpio_gate_driver.c` |
| 函数、变量、字段 | `snake_case`；公共 C 函数带模块前缀 | `current_controller_step`、`board_emergency_stop`、`sample_frame` |
| 类型 | `PascalCase`，说明对象及角色 | `GateDriverConfig`、`SpeedObserverState`、`ProtectionSettings` |
| 宏、枚举常量 | `UPPER_SNAKE_CASE`，带所属模块前缀 | `CONTROL_MODE_CST`、`TORQUE_SENSOR_KW` |
| 头文件保护 | `ABD_` 加代码库内完整路径的大写形式 | `ABD_BOARD_PROTECTION_BOARD_PROTECTION_H` |
| 物理量 | 名称包含单位；单位换算放在边界 | `id_reference_a`、`voltage_limit_v`、`angle_rad`、`dt_s` |

`config`、`state`、`frame`、`mailbox` 等对象使用完整职责名称，避免用 `c`、`s`、`f`、`m` 代替。多个同类对象使用 `primary_host`、`secondary_host` 等区别。短作用域中的循环下标 `i/j/k`、数学坐标 `x/y`、标准电气符号 `d/q` 以及 `ui/ctx` 可以保留。布尔量表达状态或判断，例如 `enabled`、`have_sample`、`is_open_loop`。

`ADC`、`PWM`、`UART`、`GPIO`、`NTC`、`PLL`、`CRC` 是领域通用缩写；按所在命名形式写为 `adc`、`Adc`、`ADC`。器件型号与厂商协议代码保留原本含义。避免另外创造 `ecat`、`predrv` 等同一概念的第二套简称。

## 模块边界

- `board` 表示驱动板；`board/drivers` 表示连接在板上的器件驱动，不能混用二者。
- `board/protection` 提供与 MCU 无关的硬件紧急关断。异常向量及寄存器操作位于 `board/platform/<platform>`，按可共享底层实现的平台命名，如 `stm32h7`、`hpm5e`、`psc3`，不按完整芯片料号复制目录。具体型号、内核、Flash/RAM、引脚复用和已验证能力放 MCU 配置；启动和链接的芯片差异由选定构建配方处理。
- 板卡接线、门极极性、ADC/PWM 绑定以及板卡允许的 GPIO/UART 路由放 `board/peripherals` 的板型实现（`neo`、`ytd_hpm5e`、`psc3_igan`）。平台公共收发引擎通过绑定接口取得这些信息。目录共用不表示该系列全部型号已适配；未验证的型号不得自动匹配为可用。
- 项目自有 App、固件、测试和脚本不写源码注释，说明放文档。模块实现由 `library.json` 中的组合清单选择，不使用模块开关宏；组合片段放所属模块的 `composition/`，按职责命名并登记归属。
- 电流调节器位于 `algorithms/current_loop/current_controller.*`，实时装配位于 `current_loop.*`，采样反馈位于 `feedback/`。
- 速度控制器和编码器测速位于 `application/control_loop`；测速使用 `SpeedObserver*`，与电气观测器区分。
- 状态机位于 `application/state_machine`，控制模式定义为 `control_mode.*`。
- 通信代码统一使用 `ethercat_*`、`host_*`；门极驱动统一使用 `gate_driver_*`，外置力矩传感器使用 `torque_sensor_*`。
- `drive` 专指调度器装配的整套控制链，不表示硬件器件驱动。各模块的运行函数使用所属模块前缀。

## 兼容边界

标准接口按外部定义保留名称，包括 MCU 的 `HardFault_Handler`、HAL 回调、SSC 的 `APPL_*` / `HW_*`、C 运行库入口、`Cargo.toml`、`README.md`、SDK 约定头文件，以及 BCP 47 语言文件名 `zh-CN.json`。

工程文档的既有字段和协议标识不是 C 标识符。JSON 字段遵循已有 schema；校验算法标识 `xor8`、`crc16_modbus`、模式编码、参数 ID、PDO/邮箱布局保持兼容。Rust 的 `ProtectionSettings` 通过 Serde 保留旧 `safety` 存储字段，旧 `Safety` 页面值也继续可读。`bsp-safety` 和更早的 `hw-safety` 只在导入时迁移为 `bsp-protection`，新生成目录使用规范名称。

重命名必须同步源码清单、头文件引用、生成器、构建脚本、测试和文档。生成目录通过重新生成更新，不能手工修改；生成器依据旧清单清理过期源码并保留用户文件。

## 检查

运行 `python scripts/check_naming.py` 检查自有文件路径、C 函数和类型、主要状态参数、头文件保护及固件源码清单；运行 `python scripts/check_source_policy.py` 检查源码注释和模块开关宏。Rust 标识符继续由编译器与 `cargo clippy --workspace --all-targets -- -D warnings` 检查。

涉及固件接口或目录时，还需运行工作区测试、`tests/firmware/run.ps1`、`tests/firmware/run_parameters.ps1` 和所涉及 MCU 的实际交叉编译。外部平台包必须通过相同生成与链接检查。
