mod client;
mod commands;
use serde_json::{Value, json};
use std::{process::ExitCode, time::Duration};

fn schema() -> Value {
    crate::ui::terminal::complete_schema(json!({
        "tool":"rtstudio","version":crate::ui::APP_VERSION,
        "description":"固件配置, 设备调试与实时波形工作台",
        "commands":[
            {"name":"gui","description":"打开桌面工作台, 省略命令时默认启动","args":["[--mode configure|operate|scope]","[--project <file>]","[--workbench <file>]","[--profile <file>]","[--preset <id>]","[--panel <id>]"]},
            {"name":"start","description":"启动工作台并等待就绪, 已运行时复用当前窗口"},
            {"name":"quit","description":"关闭空闲且已保存的工作台"},
            {"name":"inspect","description":"读取运行中的工作台, 当前工程与任务进度"},
            {"name":"list","description":"列出可用目标及其 ID","args":["[views|projects|workspaces|pages|panels|presets|channels]"]},
            {"name":"open","description":"按工程名称, 目录或文件路径打开工程, 未运行时启动工作台","args":["<name|path>","[--discard]"]},
            {"name":"project","description":"控制当前工程, --wait 等待构建完成, --discard 放弃未保存的修改","args":["<operation>"],"subcommands":[
                {"name":"open <name|path>","description":"打开工程, 可指定 --discard"},
                {"name":"new [--discard]","description":"新建工程"},
                {"name":"save","description":"保存当前工程及配套文件"},
                {"name":"generate [--wait]","description":"生成工程源码"},
                {"name":"build [--wait]","description":"编译固件"}]},
            {"name":"navigate","aliases":["go"],"description":"按 ID 或中文名称跳转, 自动切换工作区","args":["<id|name> 或 [--workspace <id>] [--page <id>|--panel <id>|--preset <id>]"]},
            {"name":"page","description":"切换工程页面","args":["<id|name>"]},
            {"name":"panel","description":"打开并聚焦调试面板","args":["<id|name>"]},
            {"name":"workspace","description":"切换工作区","args":["<configure|operate|test|database|assistant>"]},
            {"name":"preset","description":"应用工作区布局","args":["<id>"]},
            {"name":"scope","description":"控制示波器, 默认操作主面板","args":["<operation> [--panel op::scope:2]"],"subcommands":[
                {"name":"status / new","description":"查看示波器状态或新建面板"},
                {"name":"pause / resume / clear","description":"冻结, 继续, 清空当前视图"},
                {"name":"labels on|off","description":"右侧数值标签"},
                {"name":"turn motor|output single|multi","description":"切换电机轴或输出轴位置的单圈/多圈显示, 原始采样不变"},
                {"name":"fft on|off","description":"频谱显示"},
                {"name":"points <N>","description":"设置 FFT 点数, 64 至 16384 之间的 2 的幂"},
                {"name":"free / follow / all","description":"自由缩放平移 XY 轴, 跟随最新数据或查看全览"},
                {"name":"window <seconds>","description":"设置时间窗口, 单位为秒"},
                {"name":"scale <mode>","description":"dual, single 或 normalized"},
                {"name":"channels <id...>","description":"选择绘图通道, none 清空选择"},
                {"name":"trigger <mode>","description":"auto|normal|single [通道] [阈值] [rising|falling]"}]},
            {"name":"get","description":"读取工程字段或工作台数据路径","args":["</path|$code/...|$link/...|$scope/...|$ui/...>"]},
            {"name":"set","description":"修改当前工程字段, 默认解析 JSON, 需要永久保存时执行 project save","args":["</path> [--string] <value>"]},
            {"name":"theme","description":"切换外观","args":["light|dark|system|schedule"]},
            {"name":"modal","description":"切换状态页或通知详情","args":["status on|off 或 notification <id|off>"]},
            {"name":"sdo","description":"打开 SDO 面板并搜索或切换分组","args":["search <text> 或 group <name>"]},
            {"name":"pdo","description":"打开 PDO 面板并切换分组","args":["group <name>"]},
            {"name":"action","description":"向界面发送工作台动作, 支持 batch, 返回已发送状态","args":["<JSON> 或 --file <path>"]},
            {"name":"invoke","description":"通过工作台调用进程内引擎服务, 等待并返回执行结果","args":["<rtcode|rtlink|rtscope> <method> [JSON]"]},
            {"name":"schema","description":"查看命令和参数","aliases":["help","--help","-h"]}
        ],
        "globalFlags":[
            {"flag":"--json","description":"输出 JSON"},
            {"flag":"--compact","description":"输出单行 JSON"},
            {"flag":"--no-color","description":"不使用颜色"},
            {"flag":"--output-file <path>","description":"将结果保存为 UTF-8 文本或 JSON 文件"}
        ],
        "examples":["rtstudio open <project>","rtstudio page build","rtstudio panel scope","rtstudio scope labels off","rtstudio project build --wait","rtstudio inspect --compact","rtstudio list channels","rtstudio scope window 0.5","rtstudio scope channels output_position_rad output_velocity_rad_s","rtstudio get /name","rtstudio navigate --workspace operate --panel op::sdo","rtstudio action --file actions.json","rtstudio gui --mode operate"]
    }))
}

pub fn is_gui(opts: &crate::ui::terminal::Arguments) -> bool {
    !opts.help
        && (matches!(
            opts.command(),
            "" | "gui"
                | "--mode"
                | "--workbench"
                | "--project"
                | "--profile"
                | "--preset"
                | "--panel"
                | "--open-menu"
                | "--smoke-seconds"
                | "--preview-scope"
                | "--scope"
                | "--operate"
        ) || opts.command().ends_with(".rtstudio.json")
            || opts.command().ends_with(".rtcode.json")
            || opts.command().split_once('=').is_some_and(|(k, _)| {
                matches!(
                    k,
                    "--mode"
                        | "--workbench"
                        | "--project"
                        | "--profile"
                        | "--preset"
                        | "--panel"
                        | "--open-menu"
                        | "--smoke-seconds"
                )
            }))
}

pub fn run(opts: &crate::ui::terminal::Arguments) -> ExitCode {
    #[cfg(all(windows, not(debug_assertions)))]
    unsafe {
        #[link(name = "Kernel32")]
        unsafe extern "system" {
            fn AttachConsole(pid: u32) -> i32;
            fn GetStdHandle(n: u32) -> isize;
        }
        if matches!(GetStdHandle(-11i32 as u32), 0 | -1) {
            AttachConsole(u32::MAX);
        }
    }
    let result = opts
        .reference(schema())
        .and_then(|reference| match reference {
            Some(doc) => Ok(doc),
            None => client::run(&opts.args),
        });
    opts.finish(result, |doc, _| {
        if let Some(err) = doc["error"].as_str() {
            return format!("rtstudio  {err}");
        }
        if let Some(items) = doc["items"].as_array() {
            if items.is_empty() {
                return "暂无可用项目".into();
            }
            return items
                .iter()
                .map(|item| {
                    format!(
                        "{:14} {:28} {} {}",
                        item["group"]
                            .as_str()
                            .or_else(|| doc["group"].as_str())
                            .unwrap_or(""),
                        item["id"].as_str().unwrap_or(""),
                        item["title"].as_str().unwrap_or(""),
                        item["unit"].as_str().unwrap_or("")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        if let Some(v) = doc
            .get("value")
            .or_else(|| doc.get("scope"))
            .or_else(|| doc.get("result"))
        {
            return v
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| serde_json::to_string_pretty(v).unwrap_or_default());
        }
        if let Some(msg) = doc["message"].as_str().filter(|m| !m.is_empty()) {
            return msg.to_owned();
        }
        if doc.get("activeWorkspace").is_none() {
            return doc.to_string();
        }
        let mut line = format!(
            "rtstudio  {}  ·  {}  ·  {}",
            doc["projectName"].as_str().unwrap_or("加载中"),
            doc["activeWorkspace"].as_str().unwrap_or(""),
            doc["activeJob"].as_str().unwrap_or("空闲")
        );
        if let Some(p) = doc["jobProgress"]["percent"].as_u64() {
            line.push_str(&format!(
                "  {p}%  {}",
                doc["jobProgress"]["detail"].as_str().unwrap_or("")
            ));
        }
        line
    })
}
