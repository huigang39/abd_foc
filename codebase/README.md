# 固件模块与配置

当前 `foc-v1` 的 UI、配置校验、生成器和源码清单使用同一组模块 ID。参数定义统一放在 `crates/rtcore/configuration/catalog.json`：类型、单位、默认值、范围、选项、子模块字段和故障检测字段均从这里读取。`crates/codeforge/src/generator/contracts.json` 只保留 C ABI 和入口信息，不重复定义 UI 参数。

| 模块 ID | 实现目录 | 职责 |
| --- | --- | --- |
| `alg-current` | `algorithms/current` | 电流 PI、采样帧处理、电流中断 |
| `alg-feedback` | `algorithms/feedback` | 机械角到电角度转换 |
| `alg-modulation` | `algorithms/modulation` | SVPWM / SPWM |
| `alg-observer` | `algorithms/observer` | 电机或出轴速度锁相环 |
| `alg-compensator` | `algorithms/compensator` | 角度延迟补偿 |
| `alg-lifecycle` | `algorithms/lifecycle` | 指令状态与控制使能条件 |
| `app-control` | `application/control` | 速度环及其反馈处理 |
| `app-state` | `application/state` | CiA 402 状态转换 |
| `app-calibration` | `application/calibration` | 电角度校准及内部策略校验 |
| `app-fault` | `application/fault` | 故障检测、恢复策略、温度警告与保护 |
| `app-scheduler` | `application/scheduler` | 后台任务时基 |
| `app-params` | `application/parameters` | 在线配参、批量应用与持久化 |
| `app-communication` | `application/communication` | J-Link / EtherCAT 命令和反馈 |
| `bsp-peripherals` | `hardware/board` | 板级采样与输出 |
| `bsp-drivers` | `hardware/drivers` | 编码器、力矩传感器、门极使能 |
| `bsp-platform` | `hardware/platform` | MCU 平台、Flash、链接布局 |
| `bsp-safety` | `hardware/protection` | 内核异常停机及 Flash 异常恢复入口 |

`application/runtime` 负责启动与模块协作，`common` 为共享数据解码和校验函数。这两个内部单元没有独立的用户配置页。`codebase` 只保留当前构建使用的源码；`alg-filter` 等尚未接入的功能由共享配置中的 `firmware.functions` 限制。已导入的未支持设置仍保留，构建校验会说明原因。

## 配置流向

1. UI 编辑工程文档中的标准字段；旧 `hw-*`、`foc-*` 等 ID 只在导入边界迁移。
2. 生成器校验配置，计算派生量。例如电流环带宽结合电机电阻、电感得到 PI 系数；百分比中断限制结合采样周期得到微秒值。
3. `firmware/configuration/<module-id>.inc` 分别保存各模块的配置成员，`application/runtime/project_config.c` 只负责组合。每个生成成员必须登记唯一归属，未知成员不能生成。共享结构体也按字段区分归属，例如 `current.angle_delay_cycles` 生成在补偿器片段中。
4. `build/reports/configuration-map.json` 列出 UI 定义、工程取值、源码文件和生成配置成员；`build-manifest.json` 列出实际编译的源码。

控制中断执行预算与最大间隔存放在 `app-fault.parameters`，旧调度器字段自动迁移。电机和逆变器的警告、过温及恢复温度来自 `design.faults`；校准内部策略仍由固件维护，不增加用户配置入口。

`library.json` 是源码清单。生成前会检查目录归属、重复路径、遗漏文件和缺失文件；源码和配置定义都会进入代码库指纹。已生成的固件目录是构建产物，应重新生成，不应手工维护。

## 修改方式

- 配置字段：修改共享 catalog，并接通该模块的生成逻辑及实际消费者。不要再添加一份前后端参数列表。
- 源文件：放入所属模块目录，并登记 `library.json.files`。
- 新功能：实现并验证后，再更新模块的 `firmware.functions` 或 `firmware.options`；UI 与生成器使用同一能力声明。
- 验证：运行 Rust 工作区测试、`tests/firmware/run-drive.sh`、`tests/firmware/run-parameters.sh`，以及目标 MCU 编译。原生行为测试从同一源码清单选择文件。

## YTD HPM5E3Y 板

`YTD-DRV-HPMMAIN62H-V101` 使用 HPM5E3YIGN1。接线依据随板原理图 `YTD-DRV-HPMMAIN62H-V101(2).pdf`，芯片资源依据 HPMicro HPM5E00 数据手册与 HPM SDK v1.13.0。新增配置位于 `crates/rtcore/configuration/mcus/hpm5e3y.json` 和 `boards/ytd_hpm5e3y.json`，通过共享 catalog 接入 UI 和生成器。

| 电路 | 固件接线 |
| --- | --- |
| 晶振 / 内核供电 | 24 MHz / 外部 1.2 V；CPU 360 MHz，AHB/PWM 180 MHz，ADC 45 MHz |
| UH/UL、VH/VL、WH/WL | PWM0 PE00/01、PE02/03、PE04/05 |
| FD6288Q 门极使能 | PF06 高有效，经 TXV0106 OE；无预驱 SPI |
| U/V/W 电流 | PF28/29/30，ADC0 IN5 / ADC1 IN4 / ADC0 IN6；2 mΩ × INA241A1 10 倍 = 0.02 V/A |
| 母线电压 | PF31 / ADC1 IN7；240 kΩ + 10 kΩ，比例 25 |
| 逆变器 NTC | PF21 / ADC0 IN2；NCP15XV103J03RC，高侧 NTC、3.3 kΩ 下拉 |
| 电机 NTC | PF20 / ADC1 IN3；J3 外接，高侧 NTC、10 kΩ 下拉，型号由电机配置指定 |
| J5 / J9 RS-485 | UART0 PC00/01/02、UART4 PC16/17/18，依次为 TX/RX/DE；传感器协议待确认 |
| 调试 | J4 JTAG，PA04～PA08；J-Link 型号 `HPM5E3YxGNx` |

外部 1.2 V 供电不能直接沿用开发板的 480 MHz 设置。本实现不调用 EVK 的 DCDC 调压程序。电源额定值、电流额定值和外接传感器型号不能由 MCU 或接口名称推定，板型预设留空，编译前填写实物参数。PD00/MT_FAULT 信号来源不明，未作为已实现的硬件保护输入。

平台实现独立位于 `hardware/platform/hpm5e3y`，板级采样与输出位于 `hardware/board/hpm5e3y.c`。共享算法、故障、温度阈值、调度器及在线 RAM 参数继续使用同一模块实现。PWM0 触发两个 ADC 的抢占队列并用 DMA 写入 AHB SRAM；U/V 同时采样，W 为 ADC0 的第二次转换。比较值按周期重载，门极在初始化、异常和无效采样时关闭。占空比、死区和 ADC 采样窗口的组合必须通过构建检查。指令和数据缓存由平台默认开启；AHB SRAM 的 32 KiB DMA/调试共享区通过 PMA 配置为不缓存、不缓冲，AXI SRAM 使用写穿透和读分配策略供 J-Link 实时变量观测，不提供用户缓存开关。

当前支持强制角度下的电流调试与 J-Link v4 邮箱。编码器及力矩传感器协议、内置 EtherCAT ESC、MCAN/USB 协议、参数 Flash 写入尚未接入；对应配置会阻止固件构建。RS-485 接口作为接线资料展示，不以未知波特率创建活动资源。HPM 固件不宣告电角度校准和校准备份能力，避免上位机访问 STM32 身份地址。在线参数可应用至 RAM，Flash 保存明确返回不可用。

Flash 从 `0x80000000` 开始，容量 1 MiB、擦除粒度 4 KiB；ROM 配置和启动头分别位于 `+0x400`、`+0x1000`，入口位于 `+0x3000`。调试、参数与构建身份邮箱分别为 `0xF0200000`、`0xF0200200`、`0xF0201FC0`。烧录 BIN 按 ELF 的初始化加载段生成，忽略 NOLOAD/TLS 空段，校验范围和重叠；HEX、BIN、ELF、MAP 及报告一起输出。

构建环境：

1. HPM SDK v1.13.0 放入 `.tools/hpm-sdk`，或设置 `HPM_SDK_BASE`。已验证提交 `ccc5ec467a047f3ea85cd2fa4565e91db7135a38`。
2. HPM RISC-V GCC（已验证 GCC 13.2.0 / HPM 2023.10.18）放入 `.tools/hpm-riscv/bin`，或通过 UI 选择已有安装；目标须为 `riscv32-unknown-elf`，使用 `rv32imafdc_zicsr_zifencei` / `ilp32d`。
3. macOS Intel 版工具链在 Apple Silicon 上需要 Rosetta 及其 Intel 动态库。若安装包未自带依赖，可将匹配库放在 `.tools/hpm-riscv/host-libs`；构建器仅对子进程设置该库路径。不要仅凭 `gcc --version` 判断编译子程序可运行。
4. 在驱动板页的统一“添加”菜单中选择 YTD HPM5E3Y，填写实际电压、电流和电机数据，使用强制角度调试，关闭编码器相关的观测器与校准、选择本地状态机和 J-Link 通道。保留现有工程算法选择，以便用户审查；不自动改写为通用电机参数。
5. 可运行 `cargo test -p codeforge generator::hpm_board::tests::real_hpm_firmware_build -- --ignored --nocapture` 进行完整构建；此测试使用明确标注的测试额定参数，覆盖 LTO 关闭/开启，生成到临时目录，不烧录、不连接设备。

已完成源码与实际交叉编译验证；尚未完成实板上电、采样极性/时序、PWM 波形、保护动作与闭环运行验证。`rv32.ld` 派生自 HPM SDK Flash XIP 链接脚本，文件内保留完整 BSD-3-Clause 许可；上游 SDK 及工具链不随工程源码提交。
