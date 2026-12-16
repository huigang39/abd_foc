use serde_json::{Value, json};
pub fn schema() -> Value {
    use crate::tr;
    json!({
        "tool": "rtscope",
        "version": env!("CARGO_PKG_VERSION"),
        "description": tr(
            "Real-time waveform oscilloscope (rtstudio Desktop GUI, shared Daemon & TUI), FFT spectrum analyzer, and headless multi-panel SVG/PNG plotter CLI",
            "实时波形示波器 (rtstudio 上位机 GUI, 共享 Daemon 与 TUI 终端), FFT 频谱分析与多面板无头 SVG/PNG 绘图工具"
        ),
        "globalFlags": [
            {"flag": "--lang <en|zh>", "description": tr("CLI display language (default: en)", "命令行显示语言 (默认: en)")},
            {"flag": "--json", "description": tr("Print pretty-formatted raw JSON on stdout", "在标准输出打印格式化 JSON")},
            {"flag": "--compact", "description": tr("Print single-line JSON on stdout", "在标准输出打印单行紧凑 JSON")},
            {"flag": "--no-color", "description": tr("Disable ANSI terminal colors", "禁用终端 ANSI 颜色")},
            {"flag": "--output-file <path>", "description": tr("Write analysis output to UTF-8 file (JSON when path ends in .json)", "将分析结果写入 UTF-8 文件 (.json 后缀自动输出 JSON)")}
        ],
        "commands": [
            {
                "name": "schema",
                "aliases": ["help", "--help", "-h"],
                "description": tr("Show CLI command reference, flags, and examples", "显示命令行参数说明, 子命令列表与调用示例")
            },
            {
                "name": "inspect",
                "args": ["--input <data.csv|data.json>", "[--rate-hz <hz>]"],
                "description": tr("Inspect columns, sample count, duration, estimated sample rate, and per-channel summary statistics", "查看数据列, 采样点数, 时长, 估计采样率及各通道摘要统计")
            },
            {
                "name": "analyze",
                "args": [
                    "--input <data.csv|data.json>",
                    "[--signals <col1,col2...>]",
                    "[--from-s <t0>]",
                    "[--to-s <t1>]",
                    "[--reference <cmd_col> --measured <meas_col>]",
                    "[--fft]",
                    "[--top-peaks <n>]",
                    "[--rate-hz <hz>]"
                ],
                "description": tr("Compute time-windowed channel statistics, reference-vs-measured tracking metrics (RMSE, P95, gain, phase), and FFT dominant harmonic peaks", "计算时间窗内通道统计, 指令与反馈跟踪指标 (RMSE/P95/增益/相位) 及 FFT 主谐波峰值")
            },
            {
                "name": "plot",
                "args": [
                    "--input <data.csv|data.json>",
                    "--output <plot.png|plot.svg>",
                    "[--panel <col1,col2[:dashed|:dotted]...>...]",
                    "[--signals <col1,col2...>]",
                    "[--fft-panel <col1,col2...>...]",
                    "[--fft-db]",
                    "[--fft-max-hz <hz>]",
                    "[--from-s <t0>]",
                    "[--to-s <t1>]",
                    "[--cursor-s <t>]",
                    "[--title <text>]",
                    "[--subtitle <text>]",
                    "[--theme <dark|light>]",
                    "[--width <px>]",
                    "[--panel-height <px>]",
                    "[--scale <2.0>]",
                    "[--no-grid]",
                    "[--no-stats]",
                    "[--rate-hz <hz>]"
                ],
                "description": tr("Render publication-grade multi-panel time-domain & FFT spectrum waveforms to PNG or SVG", "渲染高分辨率多面板时域与 FFT 频谱图像到 PNG 或 SVG")
            },
            {
                "name": "gui",
                "args": [
                    "[--tail <path.csv>]",
                    "[--udp <port>]",
                    "[--stdin]",
                    "[--demo]",
                    "[--panel <col1,col2...>...]",
                    "[--widget <key:switch|slider|select|number:...>...]",
                    "[--controls <controls.json>]",
                    "[--profile <profile.json>]",
                    "[--device <chip>]",
                    "[--elf <firmware.elf>]",
                    "[--udp-tx <host:port>]",
                    "[--probe <serial>]",
                    "[--speed-khz <khz>]",
                    "[--transport <name>]",
                    "[--interface <name>]",
                    "[--slave <pos>]",
                    "[--rate-hz <hz>]",
                    "[--window-s <10>]",
                    "[--gui-port <port>]",
                    "[--title <text>]",
                    "[--no-open]"
                ],
                "description": tr("Launch rtstudio Desktop GUI oscilloscope (or stream real-time waveforms, telemetry, statistics, and custom controls into rtstudio)", "启动 rtstudio 原生桌面示波器 GUI (或将实时波形, 统计与自定义控件推流至 rtstudio)")
            },
            {
                "name": "daemon",
                "args": ["[--port <port>]", "[--window-s <10>]"],
                "description": tr("Run shared background rtscope JSON-RPC daemon handling ring buffering, FFT, profile-defined models, and pixel decimation", "运行共享后台 rtscope JSON-RPC 守护进程: 环形缓冲, FFT 频谱, 配置模型绘制与屏幕像素级包络抽稀")
            },
            {
                "name": "tui",
                "args": [
                    "[--tail <path.csv>]",
                    "[--udp <port>]",
                    "[--input <data.csv|data.json>]",
                    "[--demo]",
                    "[--panel <col1,col2...>...]",
                    "[--widget <key:switch|slider|select|number:...>...]",
                    "[--controls <controls.json>]",
                    "[--device <chip>]",
                    "[--elf <firmware.elf>]",
                    "[--profile <profile.json>]",
                    "[--udp-tx <host:port>]",
                    "[--window-s <10>]"
                ],
                "description": tr("Launch interactive terminal Braille oscilloscope with multi-panel waveforms, statistics/control pane, and live writeback via rtlink", "启动终端盲文点阵实时示波器, 支持多窗口并列波形, 折叠统计/控制栏与在线改值")
            },
            {
                "name": "fault",
                "args": [
                    tr("--message <text> | --clear", "--message <故障说明> | --clear"),
                    "[--gui]",
                    "[--host <127.0.0.1>]",
                    "[--port <8088>]"
                ],
                "description": tr("Notify a running scope service or RTStudio GUI (--gui) instance of a fault banner or clear it with --clear", "向运行中的示波器服务或 RTStudio 上位机 (--gui) 推送故障告警横幅, 或使用 --clear 清除")
            }
        ],
        "examples": [
            "rtscope inspect --input samples.csv",
            "rtscope analyze --input samples.csv --reference ch1_ref --measured ch2_fb --fft",
            "rtscope plot --input samples.csv --panel ch1_ref:dashed,ch2_fb --fft-panel ch2_fb --fft-max-hz 200 --title \"Control Loop Tracking\" --output report.png",
            "rtscope gui --demo --widget \"g_enable:switch:0,1:Enable\" --widget \"g_kp:slider:0:10:0.1:Kp\"",
            "rtscope tui --demo",
            "rtscope gui --tail samples.csv --panel ch1_ref,ch2_fb --window-s 10",
            tr(
                "rtscope gui --udp 9870 --elf build/fw.elf --widget \"g_enable:switch:0,1:Enable\" --widget \"g_pid.kp:slider:0:10:0.1:Kp\"",
                "rtscope gui --udp 9870 --elf build/fw.elf --widget \"g_enable:switch:0,1:使能\" --widget \"g_pid.kp:slider:0:10:0.1:Kp\""
            )
        ]
    })
}
