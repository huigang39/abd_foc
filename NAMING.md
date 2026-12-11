# 工程结构与命名规范

本规范适用于仓库目录, 桌面主程序, 工具库与 CLI, 固件代码库, 工程目录, 测试, 脚本和自有资源. 第三方库, 厂商 SDK, 用户工程名及生成产物由各自的来源管理; 生成器必须输出与代码库一致的模块名称

## 仓库目录划分

| 顶层目录 | 职责说明 |
| --- | --- |
| `app/` | 桌面工作台主程序(Cargo 包名 `abd_foc`), `app/src/` 按 `<module>/mod.rs` 划分为 `app/`(`build/`, `device/`, `scope/`, `simulation/`, `tasks/`, `workspace/`), `views/`, `gui/`, `toolkit/`, `widgets/`, `store/`, `simulator/`, `notifications/`, `updates/` 等模块 |
| `core/` | 公共基础核心库(Cargo 包名 `abd_core`), `core/src/` 按功能域划分为 `config/`, `control/`, `device/`, `firmware/`, `runtime/`, `scope/`, `cli_format.rs`, `diagnostics.rs`, 供 `app/` 与 `tools/rtcode` 共同依赖 |
| `tools/rtcode/` | 配置校验, C 固件/Bootloader 源码生成与交叉编译工具库及 CLI(可执行文件 `rtcode`), `src/` 划分为 `project/`, `validation/`, `generator/`, `compiler/`, `packaging/`, `simulation/`, `cli/` |
| `tools/rtlink/` | 纯通用且无产品特化代码的 J-Link(保留直接 `mem-read`/`mem-write` 与 `flash-*` 裸读写擦除, 支持 DMR/HSS/RTT/RTT-Plus 四种采样模式且 HSS 不可用时自动回退 DMR), EtherCAT, CAN-FD 通信, 跨传输层统一的 SDO/PDO 数据模型(`sdo` 按需读写与 `pdo` 多频周期 `txpdo`/`rxpdo` 引擎, 零固件侵入兼容 J-Link 与 EtherCAT), TUI 终端界面及极简 CLI(可执行文件 `rtlink`), `src/` 划分为 `memory.rs`, `profile.rs`, `session/`, `jlink/`, `ethercat/`, `canfd/`, `stream/`, `tui/`, `cli/` |
| `tools/rtscope/` | 纯通用且无产品特化代码的波形信号处理, 统计, FFT 频谱, 实时网页示波器(`live`), 终端盲文波形示波器(`tui`)与桌面共用的绘图引擎及 CLI(可执行文件 `rtscope`), `src/` 划分为 `analysis/`, `render/`, `live/`, `tui/`, `cli/` |
| `codebase/` | 嵌入式 C 代码库模板, 包含 `firmware/`, `bootloader/` 与源码组合清单 `library.json` |
| `projects/` | 执行器工程目录, 每个工程子目录直接平铺 `<工程名>.json`(Schema v2), 生成的 `firmware/` 源码目录与 `build/` 编译产物目录(不嵌套多层隐藏目录) |
| `assets/` | 静态资源目录, 包含 `fonts/`, `icons/`, `locales/`(BCP 47 多语言文件), `midi/` 与应用图标资源 |
| `scripts/` | 脚本目录: 根目录存放仓库级资源与导入脚本, `scripts/packaging/` 存放安装包构建脚本与配置, `scripts/bench/` 存放台架实验与分析脚本 |
| `tests/` | 单元测试目录, 其中 `tests/firmware/` 存放主机侧 C 固件算法与通信单测 |
| `vendor/` | 仍在使用的本地第三方补丁与平台 SDK 资源 |

## 基本命名规则

| 对象 | 规则 | 示例 |
| --- | --- | --- |
| 目录, 文件 | 英文 `snake_case`, 目录表达职责 | `current_loop/current_controller.c`, `gate_driver/gpio_gate_driver.c` |
| 函数, 变量, 字段 | `snake_case`; 公共 C 函数带模块前缀 | `current_controller_step`, `board_emergency_stop`, `sample_frame` |
| 类型 | `PascalCase`, 说明对象及角色 | `GateDriverConfig`, `SpeedObserverState`, `ProtectionSettings` |
| 宏, 枚举常量 | `UPPER_SNAKE_CASE`, 带所属模块前缀 | `CONTROL_MODE_CST`, `TORQUE_SENSOR_KW` |
| 头文件保护 | `ABD_` 加代码库内完整路径的大写形式 | `ABD_BOARD_PROTECTION_BOARD_PROTECTION_H` |
| 物理量 | 名称包含单位; 单位换算放在边界 | `id_reference_a`, `voltage_limit_v`, `angle_rad`, `dt_s` |

`config`, `state`, `frame`, `mailbox` 等对象使用完整职责名称, 避免用 `c`, `s`, `f`, `m` 代替. 多个同类对象使用 `primary_host`, `secondary_host` 等区别. 短作用域中的循环下标 `i/j/k`, 数学坐标 `x/y`, 标准电气符号 `d/q` 以及 `ui/ctx` 可以保留. 布尔量表达状态或判断, 例如 `enabled`, `have_sample`, `is_open_loop`

`ADC`, `PWM`, `UART`, `GPIO`, `NTC`, `PLL`, `CRC` 是领域通用缩写; 按所在命名形式写为 `adc`, `Adc`, `ADC`. 器件型号与厂商协议代码保留原本含义. 避免另外创造 `ecat`, `predrv` 等同一概念的第二套简称

## 模块边界

- `board` 表示驱动板; `board/drivers` 表示连接在板上的器件驱动, 不能混用二者
- `board/protection` 提供与 MCU 无关的硬件紧急关断, 归属于 `hw-peripherals` 模块. 异常向量及寄存器操作位于 `board/platform/<platform>`(归属 `hw-platform` 模块), 按可共享底层实现的平台命名, 如 `stm32h7`, `hpm5e`, `psc3`, 不按完整芯片料号复制目录. 具体型号, 内核, Flash/RAM, 引脚复用和已验证能力放 MCU 配置; 启动和链接的芯片差异由选定构建配方处理
- 板卡接线, 门极极性, ADC/PWM 绑定以及板卡允许的 GPIO/UART 路由放 `board/peripherals` 的板型实现(`neo`, `ytd_hpm5e`, `psc3_igan`). 平台公共收发引擎通过绑定接口取得这些信息. 目录共用不表示该系列全部型号已适配; 未验证的型号不得自动匹配为可用
- 项目自有 App, 工具库, 固件, 测试和脚本不写源码注释, 说明放文档. 模块实现由 `library.json` 中的组合清单选择, 不使用模块开关宏; 组合片段放所属模块的 `composition/`, 按职责命名并登记归属
- 电流调节器位于 `algorithms/current_loop/current_controller.*`, 实时装配位于 `current_loop.*`, 采样反馈位于 `feedback/`
- 速度控制器和编码器测速位于 `application/control_loop`; 测速使用 `SpeedObserver*`, 与电气观测器区分
- 状态机位于 `application/state_machine`, 控制模式定义为 `control_mode.*`
- 通信代码统一使用 `ethercat_*`, `host_*`; 门极驱动统一使用 `gate_driver_*`, 外置力矩传感器使用 `torque_sensor_*`
- `drive` 专指调度器装配的整套控制链, 不表示硬件器件驱动. 各模块的运行函数使用所属模块前缀

## 兼容边界

标准接口按外部定义保留名称, 包括 MCU 的 `HardFault_Handler`, HAL 回调, SSC 的 `APPL_*` / `HW_*`, C 运行库入口, `Cargo.toml`, `README.md`, SDK 约定头文件, 以及 BCP 47 语言文件名 `zh-CN.json`

工程文档的既有字段和协议标识不是 C 标识符. JSON 字段遵循已有 schema; 校验算法标识 `xor8`, `crc16_modbus`, 模式编码, 参数 ID, PDO/邮箱布局保持兼容. 代码库目录保留完整单词(`algorithms`, `application`, `hardware`), 层标识与模块前缀缩写统一为 `algo`, `app`, `hw`(`algo-*`, `app-*`, `hw-*`). 旧 `alg-*`, `foc-*`, `bsp-*`, `alg-feedback`, `alg-lifecycle`, `bsp-protection` 等历史标识仅在导入时自动迁移为当前模块与参数结构, 新生成配置与目录统一使用规范名称

重命名必须同步源码清单, 头文件引用, 生成器, 构建脚本, 测试和文档. 工程子目录下的 `firmware/` 与 `build/` 通过 `rtcode` 重新生成更新, 不能手工修改; 生成器依据 `build/reports/source-inventory.json` 清理过期源码并保留用户工程文件
