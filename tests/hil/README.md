# HIL 实机测试（需要硬件与人工介入）

本目录存放面向真实执行器与驱动板的硬件在环（HIL）验收测试。与 `tests/sil/` 下的全自动软件测试不同，HIL 测试涉及真实上电、电机使能运动、标定确认、物理断电重启与急停保护，**必须由工程师在安全台架下人工监督执行**。

## 推荐方式：RTStudio「测试」工作区

打开 RTStudio，连接目标板卡后点击左侧栏 **「测试」**，按 8 个层级逐项验收（清单定义于 [`catalog/hardware_tests.json`](../../catalog/hardware_tests.json)，并按当前工程配置自动显示力矩传感器及启用的控制模式；所有辅助工具面板均可在本页直接弹出 Dock，无需跳转页面）：

1. **硬件**：固件烧录、电流电压温度采样、编码器、力矩传感器（配置力矩传感器时显示）
2. **通信**：PDO、SDO（均支持 J-Link / EtherCAT / CAN-FD 三种通信方式切换、独立测试并分别记录结果）
3. **校准**（按校准页顺序）：编码器标定、电角度零位校准、摩擦辨识、负载力矩倍频辨识、力矩传感器标零
4. **控制**：各控制模式单独测试（PP / PV / PT / CSP / CSV / CST / PD / HM / ASC / IF / VF）
5. **性能**：额定负载、峰值输出、动态响应
6. **安全**：状态机、急停与故障恢复
7. **存储**：软重启保存、掉电保存
8. **上位机**：示波器、重力补偿、电机发声 (MIDI)

每项测试均在右侧配有独立「通过标准」卡片，可直接修改自动项阈值与判定说明；未执行的「选测」项不阻断总报告判定为 `PASS`，完成后可一键导出 Markdown + JSON 验收报告。

## 可选方式：命令行台架冒烟脚本

```bash
# 连接真实板卡执行台架冒烟（支持 jlink / canfd / ethercat）
python tests/hil/hil_smoke.py --board neo --probe <JLINK_SN> --firmware build/cm7.bin --report-dir target/hil-reports

# 使用内置虚拟执行器干跑自检脚本本身（无需真机）
python tests/run.py --layer hil-dryrun
```
