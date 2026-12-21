# ABD-FOC 目录说明

从 [固件与主机测试](tests/sil/firmware/README.md)、[SIL / HIL 测试体系与实机验收](docs/testing-and-release-gate.md)、[RTCode 工程服务](applications/firmware/README.md) 或 [RTStudio 面板](tools/rtstudio/README.md) 进入具体模块。

## 安装与组件管理

Windows 首次安装使用 `ABD-FOC-<版本>-windows-x64-setup.exe`。安装包包含 RTStudio、rtcode、rtlink、rtscope、源码库、编译器工具链、STM32H7、HPM5E、PSC3 平台 SDK 和 EtherCAT SSC。Arm Compiler 6 仍需要本机授权。默认安装即可编译三个平台的固件，C++、Fortran 和离线手册可在安装时勾选 **附加工具链文件**。

打开 **帮助 → 组件管理** 即可导入 ZIP 或目录，无需先打开工程。应用根据内容识别组件。平台 SDK 决定可用的 MCU、驱动板预设和示例工程。源码库和 EtherCAT SSC 单独管理。所有工程共用当前用户的组件选择，导入操作不会改写工程 JSON。

完整安装包默认支持三个平台。精简版只显示已安装的平台。例如，只导入 HPM5E SDK 时可打开 YITA_100P，再导入 STM32H7 SDK 后即可打开 NEO 系列工程。直接打开缺少 SDK 的工程时，App 会提示所需的组件。编译还需要源码库和相应的编译器。

PSC3 iGaN 预设使用两个 RS-485 端口。当前 PSC3 平台尚未实现参数 Flash 存储，导入 SDK 后仍无法将 SDO 参数保存到板卡 Flash。

- 使用 **检查更新** 获取版本清单。选中所需组件后才会下载。源码库和 SDK 在校验通过后切换，应用更新包下载到 `%LOCALAPPDATA%\ABD-FOC\updates`，退出应用和 CLI 后运行。
- 从 ZIP 导入的文件保存在 `%LOCALAPPDATA%\ABD-FOC\packages`，从目录导入时直接使用原目录。选择记录保存在 `build-paths.json`，优先于随安装包提供的版本。
- [Windows 打包与组件更新](scripts/packaging/README.md) 介绍发布文件、组件清单和验证方法。

## 在 RTStudio 中使用 Codex

点击左侧栏的星光图标打开 **AI 助手**，也可按 Ctrl + K 搜索「AI 助手」。在配置、运行和助手页面之间切换时，对话、草稿和进行中的任务会保留。Enter 发送，Shift + Enter 换行。

消息支持 Markdown 标题、加粗、列表、表格和代码块。行内公式可用 `$…$` 或 `\(…\)`，独立公式可用分行的 `$$…$$` 或 `\[…\]`。消息旁的复制按钮保留原文，代码块也可单独复制。

助手使用本机 Codex CLI 的 ChatGPT 登录。若找不到程序，请将支持 App Server 的 Codex 可执行文件加入 PATH。首次连接可点击「登录」。模型和思考强度取自当前账号，切换后下一条消息生效。偏好保存在本机，问答使用 ChatGPT 的 Codex 额度。底栏显示剩余额度。助手思考时，底栏用主题色缓慢闪动，故障和预警提示优先。助手不接受 API Key。

遇到多种调试方式、硬件接法、算法目标或数据分析方向时，助手会先查已有信息，再通过右上角的弹窗请你选择。选择一项或填写自定义回答，点击「确认选择」后继续。点击「稍后」会收起提问并保留已填内容，点击「等待选择」可重新打开。「取消本轮」会停止当前请求。选项不会自动提交，也不能替代设备操作确认。

代码块支持语法高亮、行号、折叠、换行和复制。点击「放大」可以在独立窗口查找内容、切换同一回复中的代码。开发者模式下可让助手直接展示库中多个文件的只读快照，包含未应用的修改时会标注「暂存」。

助手返回的 PNG、JPEG、WebP 和 GIF 可在对话中预览，点击后可放大、复制或另存为。外部图片链接需点击后打开。展示的图片和源码快照随对话保存在本机，继续历史对话时不会自动将这些卡片发送给模型。

- **用户模式** 可让助手切换页面、打开面板、调整示波器、查看频谱和查询 PDO、SDO 或最近日志。两种模式下，问题、附件和助手按需读取的资料都会发送给云端 Codex。仅使用允许分享的内容。文本版 PDF 需要本机能运行 pdftotext，扫描件可附关键页截图。
- **开发者模式** 也可以操作上位机，额外支持查阅和修改所选库的代码。选择包含 catalog 和 codebase 的根目录，附上手册并描述目标平台、接口和验收条件。点击「查看变更」核对差异，再点击「应用变更」写回源码工作区。应用前会检查文件冲突和扩展描述。不会自动提交 Git、下发设备指令、编译或烧录。
- 合入当前工程使用的源码库后，RTCode 刷新选型和配置卡片。按需导入 SDK，在配置页选择型号、填写设置，保存后按常规流程构建固件。支持范围和示例见[源码库扩展指南](catalog/extensions/README.md)。一个会话内的暂存修改保存在内存中，关闭应用前请处理变更。

在两个模式下都可以说「把示波器和 PDO 分别悬浮显示」或「关闭悬浮示波器」。也可以把标签拖到主窗口外松手，或右键单击标签。独立窗口可移至另一个显示器，关闭后面板回到原分组。

输入「看下无 SN 的历史数据」即可离线只读查询当前工程的 SQLite 历史库。选择有效录波和通道组后，历史示波器会打开录波末尾 10 秒，短记录显示全段。也可自填通道和时间段，或选「只看列表」。已明确记录和通道时可以直接要求画图。每次最多绘制六个通道、二十万行。统计查询的预览最多提供 96 个原始采样点，经过抽样时不能据此判断频谱。

读取和显示操作直接执行。工程修改、保存、导出、构建、连接、清故障、重启、标定、写入、运动及烧录等操作均需逐次在「操作确认」窗中核对。倒计时 90 秒，确认只对当前请求有效。用户拒绝、换设备或控制模式改变后需要重新发起。烧录会使用当前工程的构建产物和指定的 J-Link，包含工程参数，操作前须断开连接。

限时试转要求设备处于 CSV 模式，已使能，目标与前馈均为零。单次 0.1 至 60 秒，由 RTLink 在计时结束或反馈异常时撤销使能。执行前请确认行程和现场停机条件。持续手动指令没有试转计时，目标保持至新指令或失能。「停止回答」只取消对话请求，已经下发的运动请使用「失能」。

### 修改后如何生效

| 改动 | 生效方式 |
| --- | --- |
| `catalog/ui.json` 配色、密度和分栏 | 可先预览并还原，应用后立即刷新，外部保存通常约一秒内刷新 |
| 当前工作台 JSON、配置模板、扩展、板卡和 MCU 定义 | 自动刷新当前工作区，保留打开的工程。新增 MCU 需要匹配的平台定义和可用 SDK |
| 固件源文件 | 提示需要重新构建固件，已运行的设备保持原版本 |
| RTCode、RTLink、RTScope 的 Rust 实现 | 用仓库下的 `target/debug/rtstudio.exe` 或 `target/release/rtstudio.exe` 启动时，Cargo 会检查并增量构建由工作区管理的工具。手工配置的路径和独立版使用已有程序 |
| RTStudio 本身的 Rust 代码、新原生控件或构建后端 | 需要更新对应程序。助手仅能写入固件、测试和允许的声明文件 |

## 按任务找入口

| 任务 | 入口 | 下一步 |
| --- | --- | --- |
| 配置工程、校验与编译 | [rtcode 命令行](applications/firmware/cli/src/bin/rtcode.rs) | [命令分发](applications/firmware/src/commands/mod.rs) · [构建流程](applications/firmware/src/project/pipeline.rs) · [增量编译](tools/rtcode/src/incremental.rs) |
| 修改桌面面板与参数显示 | [RTStudio 启动](applications/workbench/src/main.rs) | [面板注册](applications/workbench/src/registration.rs) · [数据绑定](tools/rtstudio/src/data_bind.rs) · [渲染](tools/rtstudio/src/renderer/) |
| 读写设备参数与查看状态 | [rtlink 命令行](applications/runtime/cli/src/main.rs) | [参数请求](applications/runtime/src/daemon/parameters.rs) · [状态快照](applications/runtime/src/daemon/snapshot.rs) · [传输驱动](tools/rtlink/transport/src/) |
| 解析 EtherCAT 对象字典 | [ESI 文件](tools/rtlink/transport/src/ethercat/esi.rs) | [设备内的类型和对象查找](tools/rtlink/transport/src/ethercat/esi/dictionary.rs) |
| 导入波形、查找触发与分析频谱 | [rtscope 命令行](applications/workbench/scope/src/main.rs) | [数据输入](tools/rtscope/src/input/) · [触发与统计](tools/rtscope/src/daemon/frame/) · [共享 FFT](tools/shared/src/spectrum_math.rs) |
| 修改运动与激励算法 | [运动库](applications/motion/src/lib.rs) | [摩擦辨识](applications/motion/src/friction/) · [重力补偿](applications/motion/src/gravity/) · [MIDI 节拍换算](applications/motion/src/midi/tempo.rs) |

在仓库根目录运行 `python3 tests/run.py` 执行全部 SIL 自动化回归（`tests/sil/` 下的上位机、固件、虚拟执行器仿真；`tests/hil/` 实机测试请在 RTStudio 左侧栏「测试」工作区连接真机后人工逐项验收）。可按子域执行 `python3 tests/run.py --layer host|firmware|sim`，日常快速回归运行 `python3 tests/run.py --quick`，无头 CI 环境使用 `python3 tests/run.py --ci`。也可以分别运行 `cargo test --workspace --locked`、`python3 tests/sil/host/architecture.py` 和 `python3 tests/sil/firmware/run.py`。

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
| [tools/rtscope/](tools/rtscope/) | 示波器采样、波形、频谱分析、TUI 与数据导出库 |
| [tools/shared/](tools/shared/) | 四个工具共用的界面组件、诊断和数据处理 |

## 执行器应用

| 路径 | 内容 |
| --- | --- |
| [applications/model/](applications/model/) | 工程与设备状态的数据模型 |
| [applications/firmware/](applications/firmware/) | 工程配置、校验、源码生成、编译和固件分区，[cli/](applications/firmware/cli/) 组装 rtcode 命令 |
| [applications/motion/](applications/motion/) | 摩擦辨识、重力补偿和 MIDI 激励 |
| [applications/runtime/](applications/runtime/) | 设备诊断、控制指令和记录归档，[cli/](applications/runtime/cli/) 组装 rtlink 命令 |
| [applications/updates/](applications/updates/) | 应用自更新、版本路由回滚、组件签名校验与 `rt-publish` 发布工具 |
| [applications/workbench/](applications/workbench/) | RTStudio 桌面入口、命令行控制、执行器面板、更新界面与 [scope/](applications/workbench/scope/) 组装 rtscope 命令 |

## 资源与构建

| 路径 | 内容 |
| --- | --- |
| [assets/](assets/) | 图标、字体、界面文案和 MIDI 资源 |
| [vendor/](vendor/) | 第三方板级支持文件和来源记录 |
| [scripts/](scripts/) | 台架测试、数据分析、目录维护和 Windows 打包脚本 |
| [tests/](tests/) | `sil/`（全自动上位机/固件/仿真测试）与 `hil/`（实机人工验收） |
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

## 校准与示波器

指令卡片的「归零」在 PP、CSP 和 PD 模式下把目标设为当前输出轴多圈位置，速度和力矩前馈清零。切入位置模式时也采用当前位置。反馈无效或过期时不写入新位置。速度、电流和力矩模式下，归零会清除目标和前馈。

实时采集时，在「全览」下滚动滚轮会切换到「跟随」，缩放后继续显示最新数据。暂停或手动平移后，滚轮以鼠标所在时间点为中心缩放。双击放大后的波形回到全览，点「跟随」回到最新数据。缩放不暂停采集。点「+ 子示波器」可在同一个面板里左右或上下排布波形，每个子示波器单独选通道。日志区支持右键复制、清空以及 Ctrl+A、Ctrl+C。调参日志显示参数名称和单位，校准失败日志保留流程名、故障码和校准码，有对应诊断时附上原因。

摩擦辨识先做正反向预动作，再各测三次起动电流和回弹。稳速阶段按 0.02、0.05、0.10、0.20、0.50、1、2、3.5、5 rad/s 逐档正反向测量。第二轮重复同一组速度，用于核对同档同方向的电流重复性。固件跳过高于设备当前上限 `0x9320` 的档位，拟合至少需要三档。九档共 36 个稳速点。工程默认值与设备已保存的上限可能不同。

速度切换采用平滑轨迹。摩擦辨识期间按滤波后的电角速度推进电角度，并使用编码器反馈修正相位。校准不另设累计转角上限，开始前应确认台架固定、输出端空载、双向运动范围充足。摩擦辨识取 `0x9310` 和驱动电流上限中的较小值来限制电流指令。每次有效采样都检查电流矢量幅值，发现超限就关断输出，中止本次辨识并报告 `0x52`。这个保护无法消除已经发生的瞬时尖峰。

LuGre 摩擦前馈在电流指令中独立叠加，关闭力矩闭环仍可生效。有速度参考时由参考速度驱动模型。辨识用稳速点拟合摩擦曲线，用起动瞬态估算刚度 `0x82A0` 和阻尼 `0x82B0`。瞬态数据不足时用估算刚度和零阻尼。核对曲线后点「写入」保存标定。

校准卡片的「查看」可打开摩擦、倍频和标零特性图。在图内滚动滚轮，以指针为中心同时缩放两轴。在坐标轴刻度上滚动，只缩放该轴。左键框选局部，按住 Shift 加左键拖动或用鼠标中键拖动平移，双击恢复全览。各图的范围互相独立。

摩擦特性优先使用本次辨识报告。重新连接后，工作台从当前设备的本地记录中查找与生效参数匹配的报告，恢复实测点。没有匹配记录时只绘制读回参数对应的模型。电角度零位卡片在校准按钮左侧直接显示弧度值，保留五位小数。

- 「稳态特性」显示各档平均速度和 q 轴电流。「动态特性」按正反方向和次数切换起动实测波形。0 ms 对齐到撤流后进入静置的时刻。信号来自上位机录波，固件用独立的 4 ms 采样区间拟合 LuGre 瞬态参数。
- 倍频图以 rad 表示电机轴相位。正反向分别按一圈 360 个区间计算负载力矩均值，取两个方向都有数据的区间，平均后减去整圈直流量。散点来自上报力矩，包含上报滤波的影响。
- 标零图用输出轴相对往返中点的角位移 Δθ 作横轴。实测以标零起始位置为参考，分别显示断开 PWM 后 120 ms 内的回弹点和各次静置均值。纵轴扣去双向静置均值的中点。曲线按标定的残余和刚度绘制，回弹点和静置点均独立取自上报力矩录波。

## 输出轴承残余力矩补偿

带 KW、LD 或 SMH 反力矩传感器、输出编码器且配置了力矩标零的工程支持此功能。它只修改对外上报的负载力矩，内部力矩环、DOB 和电流指令保持原有信号路径。升级后默认关闭。

在 RTStudio 的「硬件 → 执行器 → 力矩传感器」中，可离线设置上报补偿和零点噪声带。保存工程会保留这两项固件默认值。「校准 → 力矩传感器标零」中的正向残余和辨识刚度只读，未从设备取得数值时显示「暂无设备读数」。要修改已连接的设备，在失能状态下通过在线参数的「力矩传感器」分组设置并保存参数。

建议先完成电流和编码器校准、确认力矩传感器增益，再按需做摩擦辨识和负载力矩倍频辨识。支持输出轴承双向标零的工程保留独立零点，倍频辨识只更新倍频参数。其他工程仍使用整圈拟合的直流分量更新零点。修改传感器增益后，原倍频系数的比例或符号可能失效。使用倍频补偿时，应先重新辨识倍频并设置补偿增益，再做双向标零。

确认输出端空载、温度稳定且允许执行双向回位动作后，运行力矩标零并确认结果。标零和换向刚度拟合都使用同一帧的 `传感器原始力矩 × 传感器增益 − 已启用的倍频修正`。倍频关闭时修正量为 0。旧零偏、摩擦前馈、上报滤波和滞回补偿不参与标零。固件仅在 PWM 关闭、静止且电流符合要求时计算静置均值，按增益后的数值检查噪声、漂移、双向差和重复性。

通过检查后，零点、带符号的正向残余和刚度均直接以增益后的物理单位保存。运行时用 `原始力矩 × 传感器增益 − 已存零点 − 倍频修正` 计算校正力矩。修改 `0x1210` 传感器增益后需重新执行双向标零。拒绝标定会恢复原参数。

「摩擦辨识」用电机编码器和实测 Iq 拟合整机起动及运行时的摩擦电流，供电流前馈使用。「力矩标零」中的滞回辨识用输出编码器和反力矩传感器估算换向后的残余读数，供力矩上报使用。两者可能包含同一轴承的影响，不能直接叠加为两份驱动力矩补偿。

| SDO 索引 | 参数 | 含义 |
| --- | --- | --- |
| `0x1230` | 上报补偿 | 0 关闭，1 残余力矩记忆，2 动态滞回 |
| `0x1240` | 正向残余，标定只读 | 增益后带符号正向残余 N·m。反向取相反数 |
| `0x1250` | 辨识刚度，标定只读 | 增益后换向刚度 N·m/rad。0 表示缺少可信的双向拟合 |
| `0x1270` | 上报零点噪声带 | 默认 0 关闭。补偿生效后带内报零，到两倍带宽平滑恢复原比例。该设置影响总线数据 |

模式 1 按最后一次可分辨的运动方向保持标定残余，换向确认需要 8 个编码器计数，切换时读数可能跳变。模式 2 按输出轴位移更新有饱和限幅的 Maxwell-Slip 模型，静止时保持估计，刚度取自双向标零，未辨识出有效刚度时回退到模式 1。两种模式只会扣除一次补偿量。启动或反馈中断后若运动历史未知，先透传力矩，待方向或滞回状态可确定后再补偿。运行时不根据静止读数自动调零。

台架验证时先将噪声带保持为 0，同一角度分别从两侧回位，比较空载和正负小力矩加载、保持、卸载的读数。可同步观察 `drive.torque.uncompensated_nm`、`drive.torque.residual.applied_nm`、`drive.torque.residual.active_mode` 和 `drive.torque.reported_nm`。补偿无法恢复由轴承分流且传感器和编码器都未测到的外力，接入外部力控或碰撞检测前应单独验证。
