# ABD-FOC 功能文档

ABD-FOC 是一套面向机器人关节与伺服执行器的 FOC 固件开发、调试与运行平台，包含嵌入式固件库以及 RTStudio（桌面工作台）、RTCode（工程构建）、RTLink（设备通信）和 RTScope（示波器分析）四个工具。

## 功能目录

| 文档 | 说明 |
| --- | --- |
| [工程配置与固件构建](project-and-build.md) | 硬件选型、参数配置、固件生成、多平台编译、烧录与源码扩展 |
| [电机控制与补偿算法](foc-control.md) | 电流环、多模式运动控制、无感观测、滤波及各类力矩/摩擦补偿 |
| [自动校准与参数辨识](calibration-and-identification.md) | 电角度零位、编码器非线性、摩擦、倍频、力矩标零与标定审阅 |
| [设备通信与动态 PDO](communication-and-pdo.md) | J-Link、EtherCAT（支持分组动态 PDO）、CAN-FD 与共享内存通信 |
| [在线调参（SDO）与持久化](sdo-and-storage.md) | 在线参数读写、版本校验、Flash 断电保存、快照备份与恢复 |
| [状态机与故障保护](fault-and-diagnostics.md) | CiA 402 驱动状态机、软硬件保护、故障诊断与安全互锁 |
| [运动控制、重力补偿与激励](motion-and-excitation.md) | 手动/限时试转、波形激励、摆臂重力辨识与补偿、MIDI 试听激励 |
| [示波器与数据分析](scope-and-analysis.md) | 实时多子图波形、变量监视、触发、统计、频谱分析与历史录波 |
| [AI 助手](ai-assistant.md) | 工作台内嵌助手、只读查询、安全操作确认与开发者扩展模式 |
| [固件升级与组件管理](bootloader-and-updates.md) | Bootloader 升级回滚、平台 SDK/源码库组件管理与应用自更新 |
| [测试体系与发版门禁](testing-and-release-gate.md) | L1–L4 四层回归测试、全工程矩阵、契约快照、虚拟执行器 SIL、台架 HIL 与组件测试接口 |
