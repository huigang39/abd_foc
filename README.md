# ABD-FOC 目录说明

从 [固件与主机测试](tests/firmware/README.md)、[RTCode 工程服务](applications/firmware/README.md)、[RTStudio 面板](tools/rtstudio/README.md) 或 [性能测试](tests/performance/README.md) 进入具体模块。

## 安装与组件管理

Windows 首次安装使用 `ABD-FOC-<版本>-windows-x64-setup.exe`。安装包包含 RTStudio、rtcode、rtlink、rtscope、源码库、编译器工具链、STM32H7、HPM5E、PSC3 平台 SDK 和 EtherCAT SSC。Arm Compiler 6 仍需要本机授权。默认安装即可编译三个平台的固件，C++、Fortran 和离线手册可在安装时勾选 **附加工具链文件**。

打开 **帮助 → 组件管理** 即可导入 ZIP 或目录，无需先打开工程。应用根据内容识别组件。平台 SDK 决定可用的 MCU、驱动板预设和示例工程。源码库和 EtherCAT SSC 单独管理。所有工程共用当前用户的组件选择，导入操作不会改写工程 JSON。

完整安装包默认支持三个平台。精简版只显示已安装的平台。例如，只导入 HPM5E SDK 时可打开 YITA_100P，再导入 STM32H7 SDK 后即可打开 NEO 系列工程。直接打开缺少 SDK 的工程时，App 会提示所需的组件。编译还需要源码库和相应的编译器。

PSC3 iGaN 预设使用两个 RS-485 端口。当前 PSC3 平台尚未实现参数 Flash 存储，导入 SDK 后仍无法将 SDO 参数保存到板卡 Flash。

- 使用 **检查更新** 获取版本清单。选中所需组件后才会下载。源码库和 SDK 在校验通过后切换，应用更新包下载到 `%LOCALAPPDATA%\ABD-FOC\updates`，退出应用和 CLI 后运行。
- 从 ZIP 导入的文件保存在 `%LOCALAPPDATA%\ABD-FOC\packages`，从目录导入时直接使用原目录。选择记录保存在 `build-paths.json`，优先于随安装包提供的版本。
- [Windows 打包与组件更新](scripts/packaging/README.md) 介绍发布文件、组件清单和验证方法。

## 按任务找入口

| 任务 | 入口 | 下一步 |
| --- | --- | --- |
| 配置工程、校验与编译 | [rtcode 命令行](applications/firmware/cli/src/bin/rtcode.rs) | [命令分发](applications/firmware/src/commands/mod.rs) · [构建流程](applications/firmware/src/project/pipeline.rs) · [增量编译](tools/rtcode/src/incremental.rs) |
| 修改桌面面板与参数显示 | [RTStudio 启动](applications/workbench/src/main.rs) | [面板注册](applications/workbench/src/registration.rs) · [数据绑定](tools/rtstudio/src/data_bind.rs) · [渲染](tools/rtstudio/src/renderer/) |
| 读写设备参数与查看状态 | [rtlink 命令行](applications/runtime/cli/src/main.rs) | [参数请求](applications/runtime/src/daemon/parameters.rs) · [状态快照](applications/runtime/src/daemon/snapshot.rs) · [传输驱动](tools/rtlink/transport/src/) |
| 解析 EtherCAT 对象字典 | [ESI 文件](tools/rtlink/transport/src/ethercat/esi.rs) | [设备内的类型和对象查找](tools/rtlink/transport/src/ethercat/esi/dictionary.rs) |
| 导入波形、查找触发与分析频谱 | [rtscope 命令行](tools/rtscope/src/bin/rtscope.rs) | [数据输入](tools/rtscope/src/input/) · [触发与统计](tools/rtscope/src/daemon/frame/) · [共享 FFT](tools/shared/src/spectrum_math.rs) |
| 修改运动与激励算法 | [运动库](applications/motion/src/lib.rs) | [摩擦辨识](applications/motion/src/friction/) · [重力补偿](applications/motion/src/gravity/) · [MIDI 节拍换算](applications/motion/src/midi/tempo.rs) |

在仓库根目录运行 `cargo test --workspace --locked` 检查 Rust 工作区，运行 `python tests/architecture.py` 检查依赖边界和源码清单，运行 `python tests/firmware/run.py` 检查主机上的 C 固件逻辑。

## 工程与固件

| 路径 | 内容 |
| --- | --- |
| [projects/](projects/) | 每个型号一个工程，`<型号>.rtcode.json` 保存工程配置 |
| [catalog/](catalog/) | 执行器、驱动板、MCU、平台定义、SDO 参数和工作台模板 |
| [codebase/library.json](codebase/library.json) | 固件源码清单、模块归属和选用条件 |
| [codebase/firmware/hardware/](codebase/firmware/hardware/) | 执行器、驱动板和平台适配 |
| [codebase/firmware/algorithms/](codebase/firmware/algorithms/) | 电流环、控制环、调制器、观测器、滤波器、补偿器和校准 |
| [codebase/firmware/application/](codebase/firmware/application/) | 调度、状态机、通信和故障处理 |
| [codebase/firmware/sdo/](codebase/firmware/sdo/) | 对象字典、参数访问和存储 |
| [codebase/bootloader/](codebase/bootloader/) | 启动引导、平台适配和升级传输 |

## 通用工具

| 路径 | 内容 |
| --- | --- |
| [tools/rtstudio/](tools/rtstudio/) | 工作台框架、布局、交互、绘图和面板扩展接口 |
| [tools/rtcode/](tools/rtcode/) | 构建引擎、增量编译和工程服务接口 |
| [tools/rtlink/](tools/rtlink/) | 通用设备命令和会话管理，[transport/](tools/rtlink/transport/) 负责 J-Link、EtherCAT、CAN-FD 通信 |
| [tools/rtscope/](tools/rtscope/) | 示波器入口、采样、波形、频谱分析和数据导出 |
| [tools/shared/](tools/shared/) | 四个工具共用的界面组件、诊断和数据处理 |

## 执行器应用

| 路径 | 内容 |
| --- | --- |
| [applications/model/](applications/model/) | 工程与设备状态的数据模型 |
| [applications/firmware/](applications/firmware/) | 工程配置、校验、源码生成、编译和固件分区，[cli/](applications/firmware/cli/) 组装 rtcode 命令 |
| [applications/motion/](applications/motion/) | 摩擦辨识、重力补偿和 MIDI 激励 |
| [applications/runtime/](applications/runtime/) | 设备诊断、控制指令和记录归档，[cli/](applications/runtime/cli/) 组装 rtlink 命令 |
| [applications/workbench/](applications/workbench/) | RTStudio 桌面入口、命令行控制、执行器面板和诊断视图 |

## 资源与构建

| 路径 | 内容 |
| --- | --- |
| [assets/](assets/) | 图标、字体、界面文案和 MIDI 资源 |
| [vendor/](vendor/) | 第三方板级支持文件和来源记录 |
| [scripts/](scripts/) | 台架测试、数据分析、目录维护和 Windows 打包脚本 |
| [tests/](tests/) | 架构、固件和工作台测试 |
| [Cargo.toml](Cargo.toml)、[.cargo/](.cargo/) | Rust 工作区和构建配置 |
| `.tools/`、`target/`、`dist/` | 本地工具链与 SDK、构建产物、发布包 |

## 单个工程的本地文件

```text
projects/<型号>/
├── <型号>.rtcode.json    工程配置
├── firmware/             按配置生成的固件源码
├── build/                固件镜像、编译清单和报告
└── devices/<SN>/         未填写序列号时使用 _unassigned
    ├── parameters/       参数快照
    ├── calibration/      校准结果和特性曲线
    ├── logs/             运行日志和错误记录
    └── scope/            示波器采样记录
```

## 输出轴承残余力矩补偿

带 KW、LD 或 SMH 反力矩传感器、输出编码器且配置了力矩标零的工程支持此功能。它只修改对外上报的负载力矩，内部力矩环、DOB 和电流指令保持原有信号路径。升级后默认关闭。

在 RTStudio 的「硬件 → 执行器 → 力矩传感器」中，可离线设置上报补偿、指定刚度和零点噪声带。保存工程会保留这三项固件默认值。正向残余和辨识刚度只读，未从设备取得数值时显示「暂无设备读数」。要修改已连接的设备，在失能状态下通过在线参数的「力矩传感器」分组设置并保存参数。

建议先完成电流和编码器校准、确认力矩传感器增益，再按需做摩擦辨识和负载力矩倍频辨识。倍频辨识成功会把整圈拟合的直流分量写入零点，因此应在最终双向标零前完成，并预先设置好使用的倍频补偿增益。修改传感器增益后，原倍频系数的比例或符号可能失效。使用倍频补偿时，应重新辨识倍频，再做双向标零。

确认输出端空载、温度稳定且允许执行双向回位动作后，运行力矩标零并确认结果。标零和换向刚度拟合都使用同一帧的 `传感器原始力矩 × 传感器增益 − 已启用的倍频修正`。倍频关闭时修正量为 0。旧零偏、摩擦前馈、上报滤波和滞回补偿不参与标零。固件仅在 PWM 关闭、静止且电流符合要求时计算静置均值，按增益后的数值检查噪声、漂移、双向差和重复性。

通过检查后，零点和带符号的正向残余除以传感器增益，刚度除以增益绝对值，按原格式保存。运行时用 `(原始力矩 − 已存零点) × 传感器增益 − 倍频修正` 计算校正力矩。已有记录可继续读取，若要按新算法重新估计零点及滞回模型，需重新执行双向标零。拒绝标定会恢复原参数。

「摩擦辨识」用电机编码器和实测 Iq 拟合整机起动及运行时的摩擦电流，供电流前馈使用。「力矩标零」中的滞回辨识用输出编码器和反力矩传感器估算换向后的残余读数，供力矩上报使用。两者可能包含同一轴承的影响，不能直接叠加为两份驱动力矩补偿。

| SDO 索引 | 参数 | 含义 |
| --- | --- | --- |
| `0x1230` | 上报补偿 | 0 关闭，1 残余力矩记忆，2 动态滞回 |
| `0x1240` | 正向残余，标定只读 | 带符号，乘以 `0x1210` 的传感器增益得到正向残余 N·m。反向取相反数 |
| `0x1250` | 辨识刚度，标定只读 | 乘以传感器增益的绝对值得到 N·m/rad。0 表示缺少可信的双向拟合 |
| `0x1260` | 指定刚度 | 0 采用自动辨识值，正值直接使用输出端 N·m/rad |
| `0x1270` | 上报零点噪声带 | 默认 0 关闭。补偿生效后带内报零，到两倍带宽平滑恢复原比例。该设置影响总线数据 |

模式 1 按最后一次可分辨的运动方向保持标定残余，换向确认需要 8 个编码器计数，切换时读数可能跳变。模式 2 按输出轴位移更新有饱和限幅的 Maxwell-Slip 模型，静止时保持估计，自动和指定刚度均为 0 时回退到模式 1。两种模式只会扣除一次补偿量。启动或反馈中断后若运动历史未知，先透传力矩，待方向或滞回状态可确定后再补偿。运行时不根据静止读数自动调零。

台架验证时先将噪声带保持为 0，同一角度分别从两侧回位，比较空载和正负小力矩加载、保持、卸载的读数。可同步观察 `drive.torque.uncompensated_nm`、`drive.torque.residual.applied_nm`、`drive.torque.residual.active_mode` 和 `drive.torque.reported_nm`。补偿无法恢复由轴承分流且传感器和编码器都未测到的外力，接入外部力控或碰撞检测前应单独验证。
