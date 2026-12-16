# RTStudio 桌面端

通用窗口、控件和数据绑定在本目录的 `rtstudio-ui` 库中。执行器相关的桌面程序由 [applications/workbench](../../applications/workbench) 组装，入口是 [main.rs](../../applications/workbench/src/main.rs)。[registration.rs](../../applications/workbench/src/registration.rs) 注册专用面板，并加载 [工作台模板](../../catalog/templates/joint-module.rtstudio.json)。

## 按功能找代码

| 需要修改的功能 | 入口 |
| --- | --- |
| 配套工具发现、启动和通信 | [cli_client](src/cli_client/mod.rs)、[shell/startup.rs](src/shell/startup.rs) |
| 工程打开、修改与保存 | [state/project.rs](src/state/project.rs) |
| 模板块、参数分组和编辑控件 | [renderer/mod.rs](src/renderer/mod.rs) 中的 `render_block`、[catalog.rs](src/renderer/catalog.rs)、[parameters.rs](src/renderer/parameters.rs) |
| 路径、别名和显示条件 | [data_bind.rs](src/data_bind.rs) 的 `DataContext`。数值表达式由 [formula.rs](src/data_bind/formula.rs) 解析 |
| SDO、PDO 和日志 | [renderer/sdo](src/renderer/sdo/mod.rs)、[pdo.rs](src/renderer/pdo.rs)、[logs.rs](src/renderer/logs.rs) |
| 示波器采样、触发和绘制 | [shell/telemetry.rs](src/shell/telemetry.rs)、[state/samples.rs](src/state/samples.rs)、[renderer/scope](src/renderer/scope/mod.rs)、[canvas_plot/scope](src/canvas_plot/scope/mod.rs) |
| PWM 与电流环时序图 | [执行器面板](../../applications/workbench/src/panels/timing) 下的 `config.rs` 读取参数，`waveform.rs` 计算波形，`canvas.rs` 绘图 |

## 刷新路径

渲染时在 `with_tracked_data` 回调内使用 `dc.resolve_ref(path)` 读取单值，使用 `dc.rows(path)` 遍历表格。需要跨快照保存数据时再取所有权。设备日志会随高速遥测重复到达，日志面板只在内容变化时重建列表。

示波器用 [envelope.rs](src/state/samples/envelope.rs) 管理每 128 个样本的峰值。单圈显示和原始数据各有自己的峰值。[trigger.rs](src/state/samples/trigger.rs) 用这些峰值排除不可能触发的区间。最终触发时刻仍由相邻采样点插值得出。回归测试覆盖了块间跨越、缺值、滚动淘汰和时间窗口边界。

## 在仓库根目录验证

```sh
cargo test --locked -p rtstudio-ui -p rtstudio
cargo test --locked -p rtstudio-ui --lib benchmark_scope -- --ignored --nocapture --test-threads=1
```

第二条命令在同一进程内比较两种实现，并检查输出一致。触发基准模拟 20 kHz、10 秒历史、5 秒显示窗内等待上升沿的情形。统计基准从 64 个通道挑出 4 个，计入文本准备时间。两项都不计入窗口绘制、设备通信和系统合成耗时。
