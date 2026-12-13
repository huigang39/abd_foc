# 工程结构与命名规范

本规范适用于工作台、工具库、命令行程序、固件源码、测试与脚本。第三方库、厂商 SDK、用户工程名及生成产物由各自的来源管理。生成器输出与源码库使用相同的模块名称。

## 仓库目录划分

| 目录 | 职责 |
| --- | --- |
| `tools/rtcode/src/terminal/` | 四个工具共用的命令行参数、帮助和输出格式，以及三个终端界面的快捷键帮助和终端状态管理 |
| `tools/rtstudio/` | 桌面工作台。窗口与启动流程在 `src/shell/`，服务管理与通信在 `src/cli_client/`，状态在 `src/state/`，面板在 `src/renderer/`，通用控件在 `src/widgets/`，绘图在 `src/canvas_plot/` |
| `tools/rtcode/` | 工程、配置校验、代码生成与构建。`src/serve/` 负责工程状态与操作，`src/rtlink_profile/` 负责通信配置和参数描述 |
| `tools/rtlink/` | J-Link、EtherCAT 和 CAN-FD 通信。`src/daemon/` 区分硬件轮询、参数邮箱、运动控制、工作流、状态快照及波形传输 |
| `tools/rtscope/` | 波形采集和分析。`src/daemon/` 区分采样缓存、通道描述、视图、游标与 RPC |
| `configuration/` | 工程结构、芯片与平台配置、工作台模板 |
| `presets/` | 执行器、驱动板及配套预设 |
| `codebase/` | 固件与引导程序源码、组合清单和许可声明 |
| `projects/` | 工程及其配套配置、生成源码和构建产物 |
| `assets/` | 字体、图标、语言资源与 MIDI 文件 |
| `scripts/` | 资源处理、工程导入、打包和台架实验 |
| `tests/firmware/` | 主机侧固件算法和通信测试 |
| `vendor/` | 第三方补丁与平台 SDK |

在仓库根目录执行 `cargo build --workspace --release --locked` 构建配套的四个程序。工作台启动时优先使用同目录的工具，开发目录中缺失的工具会尝试自动构建。修改工具源码或内嵌配置后需重新构建工作区。

## 示波器与参数

- 采样数据依次经过 `rtlink/src/daemon/scope_stream.rs`、`rtscope/src/daemon/samples.rs` 和 `rtstudio/src/state/samples.rs`。通道定义随版本更新，采样点按序号增量传输。
- 工作台的示波器操作在 `renderer/scope/`，时域和频谱共用 `canvas_plot/scope/` 绘制。滚轮调整时间范围，拖动平移，双击切换全览与跟随。点击通道名切换显隐，点击色点或右键打开样式面板。点击频谱和眼睛图标之间的标签按钮可切换读数，也可在采样设置中切换「右侧数值标签」。默认开启，关闭时绘图区自动加宽，重启后保留选择。
- SDO 在离线时按当前工程展示运行参数的只读参考值。连接后只显示设备确认可写的运行参数，包括已编入固件的功能所提供的在线开关。标记为需停机修改的参数要先失能。未编入固件的功能必须在配置页选择并重新编译、烧录。

## 命令行与终端操作

四个工具都支持 `--help`、`help <命令>`、`<命令> -h` 和 `-V`。用 `--json` 输出 JSON，`--compact` 输出单行 JSON，`--output-file <文件>` 另存结果，`--no-color` 关闭命令行颜色。脚本可用 `schema --json` 获取命令列表，用退出码判断是否成功。

从仓库根目录运行下面的 PowerShell 命令可直接使用本次构建的程序。开发时运行 `cargo build --workspace --locked`，把路径中的 `release` 换成 `debug` 即可。

```powershell
.\target\release\rtstudio.exe gui
.\target\release\rtstudio.exe inspect --compact
.\target\release\rtlink.exe tui
.\target\release\rtscope.exe tui --demo
.\target\release\rtcode.exe tui --project projects/NEO_125E/NEO_125E.rtcode.json
```

`rtstudio inspect` 读取正在运行的工作台状态。四个工具都可以用 `gui` 或 `--gui` 打开工作台。`rtlink`、`rtscope` 和 `rtcode` 还支持 `tui` 或 `--tui`，在交互式终端中运行。

- 按 `F1` 或 `?` 查看快捷键，`Tab` 和 `Shift+Tab` 切换视图，`Esc` 返回，主界面按 `q` 或 `Ctrl+C` 退出。
- `rtcode tui` 省略 `--project` 时列出仓库下的工程。按 `Enter` 或 `r` 重新检查工程，`g` 生成源码，`b` 编译固件。生成和编译会写入工程输出目录，可用 `--output <目录>` 指定其他位置。
- 工作台底栏显示编译和烧录进度。百分比按阶段和已完成文件数计算。警告黄灯慢闪，错误红灯快闪。长消息可从通知的「查看详情」打开、滚动和复制。

### 从命令行操作工作台

`rtstudio start` 启动并等待工作台就绪。`rtstudio open` 可以直接打开工程。已有工作台时会复用窗口，未启动时自动启动。控制命令连接当前用户临时目录中最后登记的本机工作台实例。更新程序后先保存工程并重启旧窗口。

下面的 PowerShell 示例从仓库根目录打开工程，查看构建页面，切到示波器并选择通道。

```powershell
$studio = ".\target\release\rtstudio.exe"
& $studio open YITA_100P
& $studio page build
& $studio panel scope
& $studio list channels
& $studio scope channels output_position_rad output_speed_rad_s
& $studio scope window 0.5
& $studio scope labels off
& $studio inspect --compact
```

| 操作 | 命令 |
| --- | --- |
| 列出可用 ID | `list`、`list projects`、`list pages`、`list panels`、`list presets`、`list channels` |
| 打开工程 | `open YITA_100P`、`open projects/NEO_125E`、`open <文件>`。对话框优先显示工程和工作台文件，选择同名 `.rtlink.json` 或 `.rtscope.json` 时会查找工程文件 |
| 切换页面、面板或布局 | `navigate 构建`、`panel sdo`、`preset dual_tuning`、`workspace configure` |
| 查看和修改配置 | `get /name`、`get '$code/validation'`、`set /name 新工程名`。`set` 只修改现有字段，类型必须匹配。用 `--string` 明确传入字符串 |
| 保存、生成和编译 | `project save`、`project generate --wait`、`project build --wait`。不加 `--wait` 时，生成和编译只返回任务已启动，进度可通过 `inspect` 查询 |
| 控制波形 | `scope pause`、`scope resume`、`scope clear`、`scope all`、`scope follow`、`scope fft on`、`scope scale normalized`、`scope trigger normal output_speed_rad_s 1 rising` |
| 多个示波器 | `scope new` 会返回面板 ID。用 `scope window 2 --panel op::scope:2` 指定面板。右侧数值标签为全局设置 |
| 调试和通知 | `sdo search 闭环`、`pdo group 输出轴`、`modal status on`、`modal notification <ID>`、`modal notification off` |
| 外观与退出 | `theme light`、`theme dark`、`theme system`、`quit`。退出前需先保存修改并等待任务完成 |

先用 `help scope` 或 `help project` 查看完整参数。`open`、`project new` 检测到未保存的修改时会停止，明确需要放弃修改时可加 `--discard`。`rpc rtcode project.state --compact` 读取工程服务结果。`action --file actions.json` 可发送工作台模板使用的动作，返回发送状态。`batch` 按顺序发起动作，其中的异步任务可能同时运行。有先后依赖的操作请分别调用命令并检查退出码。

```json
{
  "action": "batch",
  "steps": [
    {"action": "set_appearance", "mode": "dark"},
    {"action": "navigate", "workspace": "configure", "page": "build"}
  ]
}
```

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
