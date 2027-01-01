mod client;
mod commands;
use rt_shared::terminal::{
    format::{Palette, render_generic, render_kv, render_table, section_title},
    tr,
};
use serde_json::{Value, json};
use std::{process::ExitCode, time::Duration};

fn schema() -> Value {
    let mut doc = json!({
        "tool": "rtstudio",
        "version": crate::ui::APP_VERSION,
        "description": tr(
            "Desktop GUI workbench for firmware configuration, device debugging, and real-time waveform analysis",
            "固件配置, 设备调试与实时波形桌面工作台"
        ),
        "globalFlags": [
            {"flag": "--lang <en|zh>", "description": tr("CLI display language (default: en, env: RTSTUDIO_LANG)", "命令行显示语言 (默认: en, 环境变量: RTSTUDIO_LANG)")},
            {"flag": "--json", "description": tr("Print pretty-formatted raw JSON on stdout", "在标准输出打印格式化 JSON")},
            {"flag": "--compact", "description": tr("Print single-line JSON on stdout", "在标准输出打印单行紧凑 JSON")},
            {"flag": "--no-color", "description": tr("Disable ANSI terminal colors", "禁用终端 ANSI 颜色")},
            {"flag": "--output-file <path>", "description": tr("Write output to UTF-8 file (.json selects JSON)", "将结果保存为 UTF-8 文本或 JSON 文件 (.json 后缀自动输出 JSON)")},
            {"flag": "--quiet", "description": tr("Suppress progress logs on stderr", "静默模式, 不输出 stderr 进度日志")}
        ],
        "commands": [
            {"name": "schema", "aliases": ["help", "--help", "-h"], "description": tr("Show CLI command reference, flags, and examples", "显示命令行参数说明, 子命令列表与调用示例")},
            {"name": "gui", "description": tr("Launch Desktop GUI workbench (default when command is omitted)", "打开桌面工作台, 省略命令时默认启动"), "args": ["[--mode configure|operate|scope]", "[--project <file>]", "[--workbench <file>]", "[--profile <file>]", "[--preset <id>]", "[--panel <id>]"]},
            {"name": "start", "description": tr("Start workbench and wait until ready (reuses active window if running)", "启动工作台并等待就绪, 已运行时复用当前窗口")},
            {"name": "quit", "description": tr("Close an idle and saved workbench instance", "关闭空闲且已保存的工作台")},
            {"name": "inspect", "description": tr("Inspect running workbench state, active project, and task progress", "读取运行中的工作台, 当前工程与任务进度")},
            {"name": "list", "description": tr("List available targets and their IDs", "列出可用目标及其 ID"), "args": ["[views|projects|workspaces|pages|panels|presets|channels]"]},
            {"name": "open", "description": tr("Open project by name, directory, or file path (starts workbench if not running)", "按工程名称, 目录或文件路径打开工程, 未运行时启动工作台"), "args": ["<name|path>", "[--discard]"]},
            {"name": "project", "description": tr("Control active project (--wait waits for build, --discard drops unsaved edits)", "控制当前工程, --wait 等待构建完成, --discard 放弃未保存的修改"), "args": ["<operation>"], "subcommands": [
                {"name": "open <name|path>", "description": tr("Open project (pass --discard to drop unsaved changes)", "打开工程, 可指定 --discard")},
                {"name": "new [--discard]", "description": tr("Create new project", "新建工程")},
                {"name": "save", "description": tr("Save active project and companion profiles", "保存当前工程及配套文件")},
                {"name": "generate [--wait]", "description": tr("Generate firmware C sources", "生成工程源码")},
                {"name": "build [--wait]", "description": tr("Compile target firmware", "编译固件")}
            ]},
            {"name": "navigate", "aliases": ["go"], "description": tr("Navigate by ID or title and switch workspace automatically", "按 ID 或名称跳转, 自动切换工作区"), "args": [tr("<id|name> or [--workspace <id>] [--page <id>|--panel <id>|--preset <id>]", "<id|name> 或 [--workspace <id>] [--page <id>|--panel <id>|--preset <id>]")]},
            {"name": "page", "description": tr("Switch configuration page", "切换工程页面"), "args": ["<id|name>"]},
            {"name": "panel", "description": tr("Open and focus operate/debug panel", "打开并聚焦调试面板"), "args": ["<id|name>"]},
            {"name": "workspace", "description": tr("Switch top-level workspace", "切换工作区"), "args": ["<configure|operate|test|database|assistant>"]},
            {"name": "preset", "description": tr("Apply workspace layout preset", "应用工作区布局"), "args": ["<id>"]},
            {"name": "scope", "description": tr("Control oscilloscope panel (targets primary scope panel by default)", "控制示波器, 默认操作主面板"), "args": ["<operation> [--panel op::scope:2]"], "subcommands": [
                {"name": "status / new", "description": tr("Inspect scope state or open a new scope panel", "查看示波器状态或新建面板")},
                {"name": "pause / resume / clear", "description": tr("Freeze, resume, or clear current waveform view", "冻结, 继续, 清空当前视图")},
                {"name": "labels on|off", "description": tr("Toggle right-hand value labels", "右侧数值标签")},
                {"name": "turn motor|output single|multi", "description": tr("Switch motor/output position between single-turn and multi-turn display", "切换电机轴或输出轴位置的单圈/多圈显示, 原始采样不变")},
                {"name": "fft on|off", "description": tr("Toggle FFT spectrum view", "频谱显示")},
                {"name": "points <N>", "description": tr("Set FFT size (power of two from 64 to 16384)", "设置 FFT 点数, 64 至 16384 之间的 2 的幂")},
                {"name": "free / follow / all", "description": tr("Free XY pan/zoom, follow live tail, or fit full history", "自由缩放平移 XY 轴, 跟随最新数据或查看全览")},
                {"name": "window <seconds>", "description": tr("Set visible time window in seconds", "设置时间窗口, 单位为秒")},
                {"name": "scale <mode>", "description": tr("Y-axis scale mode: dual, single, or normalized", "纵轴模式: dual, single 或 normalized")},
                {"name": "channels <id...>", "description": tr("Select plotted channels (pass none to clear)", "选择绘图通道, none 清空选择")},
                {"name": "trigger <mode>", "description": tr("auto|normal|single [channel] [level] [rising|falling]", "auto|normal|single [通道] [阈值] [rising|falling]")}
            ]},
            {"name": "get", "description": tr("Read project field or workbench data binding path", "读取工程字段或工作台数据路径"), "args": ["</path|$code/...|$link/...|$scope/...|$ui/...>"]},
            {"name": "set", "description": tr("Modify active project field (parses JSON by default; run `project save` to persist)", "修改当前工程字段, 默认解析 JSON, 需要永久保存时执行 project save"), "args": ["</path> [--string] <value>"]},
            {"name": "theme", "description": tr("Switch UI appearance theme", "切换外观"), "args": ["light|dark|system|schedule"]},
            {"name": "modal", "description": tr("Toggle status modal or notification details", "切换状态页或通知详情"), "args": [tr("status on|off or notification <id|off>", "status on|off 或 notification <id|off>")]},
            {"name": "sdo", "description": tr("Open SDO panel and filter or select group", "打开 SDO 面板并搜索或切换分组"), "args": [tr("search <text> or group <name>", "search <text> 或 group <name>")]},
            {"name": "pdo", "description": tr("Open PDO panel and select group", "打开 PDO 面板并切换分组"), "args": ["group <name>"]},
            {"name": "action", "description": tr("Dispatch workbench UI action JSON (supports batch)", "向界面发送工作台动作, 支持 batch, 返回已发送状态"), "args": [tr("<JSON> or --file <path>", "<JSON> 或 --file <path>")]},
            {"name": "invoke", "description": tr("Invoke in-process engine service method and return result", "通过工作台调用进程内引擎服务, 等待并返回执行结果"), "args": ["<rtcode|rtlink|rtscope> <method> [JSON]"]},
            {"name": "update", "description": tr("Manage signed application releases and rollback", "管理已安装正式版的在线更新与版本回退"), "args": ["[status|check|pause|resume|rollback|cancel|stage <tag>|import <manifest>]"]}
        ],
        "examples": [
            "rtstudio open <project>",
            "rtstudio page build",
            "rtstudio panel scope",
            "rtstudio scope labels off",
            "rtstudio project build --wait",
            "rtstudio inspect --compact",
            "rtstudio list channels",
            "rtstudio scope window 0.5",
            "rtstudio scope channels output_position_rad output_velocity_rad_s",
            "rtstudio get /name",
            "rtstudio navigate --workspace operate --panel op::sdo",
            "rtstudio action --file actions.json",
            "rtstudio gui --mode operate"
        ]
    });
    doc["commands"]
        .as_array_mut()
        .unwrap()
        .extend(rtdevice::commands::schema());
    crate::ui::terminal::complete_schema(doc)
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

fn attach_windows_parent_console() {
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
}

fn render_output(doc: &Value, plain: bool) -> String {
    let p = Palette::auto(plain);
    if doc["ok"] == Value::Bool(false) && doc.get("error").is_some() {
        let err = doc["error"]
            .as_str()
            .unwrap_or(tr("Operation failed", "操作失败"));
        let mut out = format!("{} {}", p.red(tr("[ERROR]", "[错误]")), p.bold(err));
        if let Some(details) = doc.get("details") {
            out.push('\n');
            out.push_str(&render_generic(p, details, |_| 50));
        }
        return out;
    }
    if let Some(err) = doc["error"].as_str() {
        return format!("{} {}", p.red(tr("[ERROR]", "[错误]")), p.bold(err));
    }
    if let Some(items) = doc["items"].as_array() {
        let group_title = doc["group"].as_str().unwrap_or("items");
        let rows: Vec<Vec<String>> = items
            .iter()
            .map(|item| {
                vec![
                    item["group"]
                        .as_str()
                        .or_else(|| doc["group"].as_str())
                        .unwrap_or("-")
                        .to_owned(),
                    item["id"].as_str().unwrap_or("-").to_owned(),
                    item["title"].as_str().unwrap_or("").to_owned(),
                    item["unit"].as_str().unwrap_or("").to_owned(),
                ]
            })
            .collect();
        return format!(
            "{}\n{}",
            section_title(p, &format!("rtstudio ({group_title})")),
            render_table(
                p,
                &[
                    tr("Group", "分组"),
                    tr("ID", "ID"),
                    tr("Title", "名称"),
                    tr("Unit", "单位"),
                ],
                &rows,
                &[false, false, false, false],
            )
        );
    }
    if let Some(v) = doc
        .get("value")
        .or_else(|| doc.get("scope"))
        .or_else(|| doc.get("result"))
    {
        return v
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| render_generic(p, v, |_| 50));
    }
    if let Some(msg) = doc["message"].as_str().filter(|m| !m.is_empty()) {
        return msg.to_owned();
    }
    if doc.get("activeWorkspace").is_some() {
        let mut pairs = vec![
            (
                tr("Project", "当前工程"),
                doc["projectName"]
                    .as_str()
                    .unwrap_or(tr("(loading)", "(加载中)"))
                    .to_owned(),
            ),
            (
                tr("Workspace", "当前工作区"),
                doc["activeWorkspace"].as_str().unwrap_or("-").to_owned(),
            ),
            (
                tr("Active Task", "当前任务"),
                doc["activeJob"]
                    .as_str()
                    .unwrap_or(tr("idle", "空闲"))
                    .to_owned(),
            ),
        ];
        if let Some(pct) = doc["jobProgress"]["percent"].as_u64() {
            let detail = doc["jobProgress"]["detail"].as_str().unwrap_or("");
            pairs.push((
                tr("Progress", "任务进度"),
                if detail.is_empty() {
                    format!("{pct}%")
                } else {
                    format!("{pct}% ({detail})")
                },
            ));
        }
        return format!(
            "{}\n{}",
            section_title(
                p,
                tr("Workbench Status (rtstudio)", "工作台状态 (rtstudio)")
            ),
            render_kv(p, &pairs)
        );
    }
    format!(
        "{}\n{}",
        section_title(p, "rtstudio"),
        render_generic(p, doc, |_| 50)
    )
}

pub fn run_update(opts: &crate::ui::terminal::Arguments) -> ExitCode {
    attach_windows_parent_console();
    let result = (|| -> Result<Value, String> {
        let store = rt_shared::updates::Store::installed().ok_or_else(|| {
            tr(
                "Signed updates are not configured in the current installation directory",
                "当前目录未配置签名更新",
            )
            .to_owned()
        })?;
        let v: Vec<&str> = opts.args.iter().skip(1).map(String::as_str).collect();
        match v.as_slice() {
            [] | ["status"] => {}
            ["pause"] => store.pause(true)?,
            ["resume"] => store.pause(false)?,
            ["rollback"] => store.rollback()?,
            ["cancel"] => store.cancel()?,
            ["check"] => store.check(false)?,
            ["stage", tag] => {
                store.stage_tag(tag)?;
            }
            ["import", file] => {
                store.import(std::path::Path::new(file))?;
            }
            _ => {
                return Err(tr(
                    "Expected: rtstudio update [status | check | pause | resume | rollback | cancel | stage <version> | import <manifest>]",
                    "用法: rtstudio update [status | check | pause | resume | rollback | cancel | stage <版本> | import <清单>]",
                )
                .into());
            }
        }
        serde_json::to_value(store.status()?).map_err(|e| e.to_string())
    })()
    .map_err(|e| rt_shared::diagnostics::ascii_punctuation_block(&e));
    opts.finish(result, render_output)
}

pub fn run(opts: &crate::ui::terminal::Arguments) -> ExitCode {
    attach_windows_parent_console();
    let result = opts
        .reference(schema())
        .and_then(|reference| match reference {
            Some(doc) => Ok(doc),
            None => {
                if let Some(cmd) = opts.args.first()
                    && let Some(result) = rtdevice::commands::run(cmd, &opts.args)
                {
                    return result;
                }
                client::run(&opts.args)
            }
        })
        .map_err(|e| rt_shared::diagnostics::ascii_punctuation_block(&e));
    opts.finish(result, render_output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rt_shared::terminal::{Lang, help_text, set_lang};

    #[test]
    fn cli_schema_and_errors_follow_unified_bilingual_style() {
        set_lang(Lang::En);
        let en_help = help_text(&schema(), true);
        assert!(
            !en_help
                .chars()
                .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
            "{en_help}"
        );
        assert!(en_help.contains("--lang <en|zh>") && en_help.contains("--quiet"));
        let en_err = render_output(&json!({"ok": false, "error": "Missing command"}), true);
        assert_eq!(en_err, "[ERROR] Missing command");

        set_lang(Lang::Zh);
        let zh_help = help_text(&schema(), true);
        assert!(zh_help.contains("命令行显示语言") && zh_help.contains("打开桌面工作台"));
        let zh_err = render_output(&json!({"ok": false, "error": "缺少命令"}), true);
        assert_eq!(zh_err, "[错误] 缺少命令");
        set_lang(Lang::En);
    }
}
