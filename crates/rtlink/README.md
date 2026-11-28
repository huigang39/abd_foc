# rtlink

设备通信层按 `ethercat`、`jlink`、`canfd` 三个模块组织，对外分别使用 `rtlink::ethercat`、`rtlink::jlink`、`rtlink::canfd`。`lib.rs` 统一提供能力查询。J-Link 的 SDK、探针查找和会话位于 `src/jlink/`；CAN FD 预留周立功适配，具体盒子型号和设备控制协议尚未确定，能力查询返回不可用。

J-Link 指令先写奇数提交标记，再写完整请求，最后以偶数序号提交。断开时的释放请求使用同一流程。一次请求最多尝试 3 次，重试保持相同序号；写入失败不会提交半包，也不会把校准脉冲改成新请求重复执行。读内存使用 `JLINKARM_ReadMemEx`，读写均核对实际字节数。

J-Link 实时读取关闭 SDK 内存缓存，并在读取反馈前后单独核对发布序号。固件在 J-Link 会话中每接受一条新请求发布一次反馈，随后保留快照至下一条请求，避免慢速 SWD 读取与后台更新冲突；通信任务仍按工程频率运行，EtherCAT 发布方式不变。没有 J-Link 会话时继续刷新只读反馈。无效的校准状态会有界重读，持续无效则报告通信数据错误。

J-Link 邮箱 v4 保持 256 字节布局，在原预留字段中校验请求和反馈的 CRC-32。提交序号也参与请求校验，损坏的请求不推进 MCU 的接收序号；反馈校验失败时重读，不把损坏内容解释为设备故障。APP 兼容 v2/v3 固件，但旧固件没有这项完整性校验。重复或倒退的反馈不进入示波器，连续 100 ms 没有新反馈时报告通信中断。

`cargo run -p rtlink --offline --example jlink_monitor -- <序列号> <SWD速度kHz> <秒数>` 仅执行失能收发和反馈检查，不发送使能或校准命令。排查 SDK 原始错误时可临时设置 `ABD_FOC_JLINK_LOG` 为日志路径；详细日志会影响采样时序，不应用于正常运行。

EtherCAT 位于 `src/ethercat/`。GUI 只负责展示和发送命令，网络访问由一个工作线程独占。

Windows 收包超时前会有界检查已入队的回包，避免线程被调度暂停后遗漏已经到达的响应。连续三次不完整收发仍断开连接；重试使用相同输出，不自动恢复使能。日志分别记录未完成收发次数、Npcap 收发数量、捕获缓冲区丢弃和驱动原始错误，未完成收发不等同于物理链路丢包。`tests/ethercat/run.ps1` 使用 Clang 和 Windows SDK 验证超时边界、乱序回包、有界排空、部分 WKC 和 Npcap 错误。

ABD-FOC revision 7 保持 68 字节 RxPDO，将 TxPDO 从 100 字节扩展到 132 字节，附带 MCU 已接收的速度、电流、模式、控制字、序号和有效性。M4 通过发布序号读取 M7 的完整反馈快照；APP 只使用设备回读，不用发送缓存代替。指令失效时保留最后接收值并显示失效。APP 同时内置 revision 6 和 7 的 ESI；旧固件没有指令回读扩展，需要同步更新固件，单独导入 XML 无法补出这些数据。第三方设备可将实际回读的输入 PDO 映射到这六个通道，未映射或无效的值保持未提供。

下表中的 Rust 文件均位于 `src/ethercat/`。

| 模块 | 职责 |
| --- | --- |
| `esi.rs` | 有大小限制的 XML 导入、设备身份、PDO/对象描述、启动命令检查 |
| `process.rs` | PDO 位布局、带范围检查的数值/字节转换 |
| `master.rs` | SOEM 会话、扫描、实际 PDO 映射、SDO、状态与 WKC 校验 |
| `foe.rs` | 原样文件传输、分段与 ACK、进度、BUSY、超时和取消 |
| `update.rs`、`update/neo.rs` | 厂商升级包校验、传输记录、版本核对；NEO 规则独立于通用 FoE |
| `profile.rs` | 独立的 CiA402 和 ABD-FOC 语义适配 |
| `session.rs` | 命令队列、周期调度、故障清理和 UI 快照 |
| `session/backend.rs` | 会话传输接口，供模拟从站回归测试使用 |
| `session/firmware.rs` | 重新连接原设备并读取软件版本，不写固件或触发复位 |
| `native/ethercat/bridge.c` | 有界 C ABI；SOEM 结构不跨越 Rust FFI |
| `native/ethercat/npcap.c` | 从系统 Npcap 目录动态加载驱动 API |

只允许一个主站实例；扫描不重置已处于 OP 的链路。扫描成功后等待 PREOP，PDO 映射完成后先配置 DC 再请求 SAFEOP/OP。重新启动会重建 FMMU 和 I/O 映射。子字节 PDO 读写保留相邻从站位。

Windows 保留 SOEM 的 `PCAP_OPENFLAG_NOCAPTURE_LOCAL` 和 `PCAP_OPENFLAG_MAX_RESPONSIVENESS`，并过滤 EtherType `0x88A4`。忽略这些标志会让发出的探测报文进入接收路径，可能出现错误的 WKC=0 或漏扫。关闭套接字时配对释放计时请求。

周期收包在 Windows 下每次等待最多 10 ms，其他平台为 2 ms；收到应答立即返回，不额外延长正常周期。同一份输出最多发送 3 次，只有 WKC 完整匹配才提交输入和采样，重试不递增指令序号。连续 3 次未收到完整应答后关闭链路。重试统计保留在连接设置的设备信息中；重试恢复不代表链路没有丢帧，也不保证 Windows 实时周期。

FoE 仅表示文件已由从站确认，不表示固件已生效。升级期间不启用输出，不自动重启整包传输。镜像适配、签名校验、断电恢复、双核写入顺序和回滚属于从站 Bootloader。

发送 WRQ 前清空旧邮箱应答；传输失败或取消后尽力发送 FoE ERROR，让从站清理未完成文件。最后一块数据（整块对齐时包括末尾空包）必须收到 ACK 才进入 `Transferred`。字节数达到 100% 而末包未确认时仍显示等待。

旧版 FSA NEO（厂商 `0x46494946`、产品 `0x41434341`）强制 BOOT，并检查目标文件名、2 MiB 上限、包头、CRC、Flash 分区、双核启动向量和版本信息内的长度/CRC。其他厂商不套用 NEO 格式。该检查仅证明本地文件格式有效，不能证明从站已保存或安装。

传输前读取 CoE `0x100A:0`；重启后的核对会重新检查设备身份，再读软件版本。空值、占位版本 `0`、读取失败及版本未变都不能报告升级成功；即使版本变化，也只报告变化并要求核对目标版本。ESI/EEPROM revision 不是安装成功的凭据。若从站只返回固定版本，需用厂商启动日志或固件校验接口验证。GUI 将不含密码的最近传输记录保存到设置目录 `ethercat-update.json`。

当前实现边界：单网卡、最多 199 个从站；PDO 每方向最多 65535 bit/从站；单次 SDO 最多 4096 字节；ESI 最多 8 MiB；升级文件最多 64 MiB。原生映射还会检查 SOEM 分段容量。Windows 是本次实际编译和扫描验证的平台，Linux/macOS 路径未在本次环境运行验证。

## 测试

标准软件版本对象说明参见 [Beckhoff CoE 0x100A](https://infosys.beckhoff.com/content/1033/ep20xx_ep28xx/11177924363.html)。是否实现以及返回的内容以实际从站为准。

`cargo test -p rtlink --offline` 使用模拟传输，不连接硬件。`examples/ethercat_diagnose.rs` 是显式运行的现场诊断工具；默认仅列网卡，`--probe` 只读，`--scan` 会初始化到 PREOP 并在退出时返回 INIT。

`--version <网卡>` 在 PREOP 读取 `0x100A:0`，退出时返回 INIT。`--check-neo <文件路径>` 仅离线校验 NEO OTA 包并显示版本、分区、SHA-256，不访问设备。

`cargo run -p rtlink --offline --example ethercat_monitor -- "<完整网卡名>" <秒数> <周期微秒>` 对单台 ABD-FOC 从站执行失能通信测试，使用与 APP 相同的会话和波形采集。它输出采样数、MCU 更新次数、重试统计和反馈，结束时断开；不发送使能或校准命令。

`examples/neo_ota.rs` 复用 GUI 的会话层，对单台旧版 FSA NEO 执行真实 FoE 写入。参数为 `transfer <网卡> <OTA文件> <预期SHA-256> <记录JSON>`；固定使用 BOOT 和目标文件名 `ota.bin`。它只记录传输结果，不自动复位，也不把 ACK 当作安装成功。2026-11-26 的 M4 A → B → A 实测逐轮通过版本、Flash 和 CRC 核对，随后恢复原固件并确认整片 Flash 一致。

## 第三方源码

`vendor/soem` 来自官方 [SOEM v1.4.0](https://github.com/OpenEtherCATsociety/SOEM/tree/v1.4.0)，保留 `soem`、`osal`、`oshw` 和原始 [LICENSE](vendor/soem/LICENSE)。`oshw/win32/nicdrv.c` 增加了收包超时后的有界队列检查。原始下载归档的 SHA-256：

`91a9c7cc470c63fc3e0b19a3aedba6a01641e254127108575445face948bc2ae`

SOEM 采用 GPL-2.0 加原文链接例外；分发时须保留许可并按其要求提供对应 SOEM 源码。EtherCAT 商标和主站许可条款见原始 LICENSE。Npcap 驱动不随本项目打包，需用户另行安装；Wpcap 头文件保留原版权和许可声明。
