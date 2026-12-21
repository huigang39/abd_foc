# RTCode 工程服务

工程文件保存为 `actuator-project/v3`。工作台和 CLI 共用 [工程转换](src/project/schema/)、[配置校验](src/validation/) 与 [固件生成器](src/generator/)。设备端运行的 C 代码在 [codebase/firmware](../../codebase/firmware/)，工程生成目录中的副本会随构建更新。

## 工作台请求

| 请求 | 处理位置 | 结果 |
| --- | --- | --- |
| `project.open` | [读取文件](src/service/project.rs) → [展开 v3](src/project/schema/expand.rs) → [归一化](src/service/normalize.rs) | 记录工程路径和保存时的指纹 |
| `project.mutate` | [修改入口](src/service/mutations.rs) · [执行器](src/service/mutations/actuator.rs) · [驱动板](src/service/mutations/board.rs) · [NEO 引脚](src/neo_pins.rs) | 更新内存配置，向已启动的工具同步配置，返回新快照 |
| `project.state` | [组装快照](src/service/snapshot.rs) → [控制环摘要](src/service/snapshot/control.rs) · [校验结果](src/service/snapshot/validation.rs) · [构建环境](src/service/snapshot/build.rs) | 返回表单、参数预览、校验提示和构建信息 |
| `project.save` | [保存工程](src/service/project.rs) → [压缩至 v3](src/project/schema/compact.rs) | 写入工程文件并更新保存指纹 |
| `project.generate`、`project.build` | [构建流程](src/project/pipeline.rs) · [平台适配](src/generator/boards/) · [编译器](src/compiler/) | 生成固件源码和工具配置，构建时再编译链接 |

[JSON-RPC 入口](src/service/rpc.rs) 处理请求，[通用服务](../../tools/rtcode/src/server/mod.rs) 负责标准输入输出和 TCP 传输。快照中的校验和 SDO 预览使用同一份构建视图。[工程列表](src/service/workspace.rs) 每次读取文件并按内容复用解析结果。缓存最多保留 8 MiB 文件内容，超出预算的工程仍会显示。

## 参数从工程到设备

1. [硬件与模板](../../catalog/) 提供工程默认配置。[FOC 生成器](src/generator/foc/mod.rs) 计算固件配置。
2. [运行参数](src/generator/foc/runtime_parameters.rs) 输出固件参数表。[SDO 字典](src/profiles/sdo.rs) 将存储键映射到对外索引。
3. [预览](src/profiles/link/preview.rs) 和 [RTLink 对象](src/profiles/link/sdo.rs) 生成上位机参数。RTLink 的 [校准流程](src/profiles/link/workflows.rs) 复用生成 SDO 表时的 FOC 计算结果。
4. [文件输出](src/profiles/link/output.rs) 负责写入配置。[本机会话通知](src/profiles/link/notify.rs) 在连接成功后才构造对应的内存配置，两种工具都在线时共用工程视图。
5. 设备端的 [SDO 参数服务](../../codebase/firmware/sdo/service/parameter_service.c) 处理参数请求。[主机集成测试](../../tests/sil/firmware/README.md) 覆盖保存、重启恢复和临时调试。
