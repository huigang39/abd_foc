use rtlink::tool as link_cli;
use serde_json::Value;
use std::process::ExitCode;

fn schema() -> Value {
    let schema = link_cli::cli::schema();
    #[cfg(feature = "workbench")]
    let schema = {
        let mut doc = schema;
        doc["commands"]
            .as_array_mut()
            .unwrap()
            .extend(rtlink::commands::schema());
        doc
    };
    schema
}

fn run(args: &[String], progress: Option<&(dyn Fn(&str) + Send + Sync)>) -> Result<Value, String> {
    #[cfg(feature = "workbench")]
    if let Some(command) = args.first()
        && let Some(result) = rtlink::commands::run(command, args)
    {
        return result;
    }
    link_cli::cli::run(args, progress)
}

fn format_us(value: f64) -> String {
    if !value.is_finite() || value <= 0.0 {
        "-".to_owned()
    } else if value >= 1_000_000.0 {
        format!("{:.2} s", value / 1_000_000.0)
    } else if value >= 1_000.0 {
        format!("{:.2} ms", value / 1_000.0)
    } else {
        format!("{value:.2} μs")
    }
}

fn render_firmware_diagnostics(doc: &Value, p: link_cli::cli_format::Palette) -> String {
    use rt_shared::terminal::{format::section_title, is_zh, tr, tr_format};
    let mut out = String::new();
    let source = doc["source"].as_str().unwrap_or("-");
    let connected = doc["connected"].as_bool().unwrap_or(false);
    out.push_str(&format!(
        "{} ({}, {})\n",
        section_title(p, tr("Firmware Diagnostics", "固件诊断统计")),
        source,
        if connected {
            p.green(tr("online", "在线"))
        } else {
            p.yellow(tr("offline", "离线"))
        }
    ));

    if let Some(prof) = doc.get("profiling") {
        out.push('\n');
        if let Some(modules) = prof["modules"].as_array() {
            let hz = prof["counterHz"].as_u64().unwrap_or(0);
            let hz_txt = if hz > 0 {
                format!("{:.1} MHz", hz as f64 / 1_000_000.0)
            } else {
                "-".to_owned()
            };
            let generation = prof["generation"].as_u64().unwrap_or(0);
            let heading = tr_format!(
                "Module Timing ({} modules, counter {}, gen {})",
                "模块耗时测量 ({} 个模块, 计数器 {}, 世代 {})",
                modules.len(),
                hz_txt,
                generation
            );
            out.push_str(&format!("{}\n", section_title(p, &heading)));
            let rows: Vec<Vec<String>> = modules
                .iter()
                .map(|m| {
                    let overruns = m["overruns"].as_u64().unwrap_or(0);
                    let domain = if m["domain"] == "isr" {
                        "20 kHz ISR"
                    } else {
                        tr("Background", "后台")
                    };
                    let budget = m["budgetUs"].as_u64().unwrap_or(0);
                    let label = m["label"].as_str().unwrap_or("-");
                    let key = m["key"].as_str().unwrap_or("-");
                    let mod_cell = if is_zh() || label == key {
                        format!("{label} ({key})")
                    } else {
                        key.to_owned()
                    };
                    vec![
                        mod_cell,
                        domain.to_owned(),
                        m["calls"].as_u64().unwrap_or(0).to_string(),
                        format_us(m["latestUs"].as_f64().unwrap_or(0.0)),
                        format_us(m["minUs"].as_f64().unwrap_or(0.0)),
                        format_us(m["maxUs"].as_f64().unwrap_or(0.0)),
                        format_us(m["avgUs"].as_f64().unwrap_or(0.0)),
                        format_us(m["totalUs"].as_f64().unwrap_or(0.0)),
                        if budget > 0 {
                            format!("{budget} μs")
                        } else {
                            "-".to_owned()
                        },
                        if overruns > 0 {
                            p.red(&overruns.to_string())
                        } else {
                            "0".to_owned()
                        },
                    ]
                })
                .collect();
            out.push_str(&link_cli::cli_format::render_table(
                p,
                &[
                    tr("Module", "模块"),
                    tr("Domain", "域"),
                    tr("Calls", "调用"),
                    tr("Latest", "最近"),
                    tr("Min", "最小"),
                    tr("Max", "最大"),
                    tr("Avg", "平均"),
                    tr("Total", "累计"),
                    tr("Budget", "预算"),
                    tr("Overruns", "超期"),
                ],
                &rows,
                &[false, false, true, true, true, true, true, true, true, true],
            ));
            out.push('\n');
        } else {
            out.push_str(&format!(
                "{}: {}\n",
                p.cyan(tr("Module Timing", "模块耗时测量")),
                tr("not enabled in firmware or no data", "固件未启用或暂无数据")
            ));
        }
    }

    if let Some(ev_log) = doc.get("eventLog") {
        out.push('\n');
        if let Some(events) = ev_log["events"].as_array() {
            let cap = ev_log["capacity"].as_u64().unwrap_or(64);
            let isr_count = ev_log["isrCount"].as_u64().unwrap_or(0);
            let fg_count = ev_log["fgCount"].as_u64().unwrap_or(0);
            let isr_drop = ev_log["isrDropped"].as_u64().unwrap_or(0);
            let fg_drop = ev_log["fgDropped"].as_u64().unwrap_or(0);
            let heading = tr_format!(
                "Firmware Runtime Events (ISR {}/{}, dropped {}; FG {}/{}, dropped {})",
                "固件运行事件 (中断 {}/{}, 丢弃 {}; 前台 {}/{}, 丢弃 {})",
                isr_count,
                cap,
                isr_drop,
                fg_count,
                cap,
                fg_drop
            );
            out.push_str(&format!("{}\n", section_title(p, &heading)));
            if events.is_empty() {
                out.push_str(&format!(
                    "  {}\n",
                    p.dim(tr("(no events recorded)", "(暂无事件记录)"))
                ));
            } else {
                let rows: Vec<Vec<String>> = events
                    .iter()
                    .map(|ev| {
                        let ts_ms = ev["timestampUs"].as_u64().unwrap_or(0) as f64 / 1000.0;
                        let dom = if ev["domain"] == "isr" {
                            tr("ISR", "中断")
                        } else {
                            tr("FG", "前台")
                        };
                        let lvl = match ev["level"].as_str().unwrap_or("info") {
                            "error" => p.red(tr("ERROR", "错误")),
                            "warn" => p.yellow(tr("WARN", "告警")),
                            _ => p.dim(tr("INFO", "信息")),
                        };
                        vec![
                            format!("#{}", ev["sequence"].as_u64().unwrap_or(0)),
                            format!("{ts_ms:.3} ms"),
                            dom.to_owned(),
                            lvl,
                            ev["label"].as_str().unwrap_or("-").to_owned(),
                            ev["summary"].as_str().unwrap_or("-").to_owned(),
                        ]
                    })
                    .collect();
                out.push_str(&link_cli::cli_format::render_table(
                    p,
                    &[
                        tr("Seq", "序号"),
                        tr("Time", "时间"),
                        tr("Domain", "来源"),
                        tr("Level", "级别"),
                        tr("Event", "事件"),
                        tr("Detail", "详情"),
                    ],
                    &rows,
                    &[true, true, false, false, false, false],
                ));
                out.push('\n');
            }
        } else {
            out.push_str(&format!(
                "{}: {}\n",
                p.cyan(tr("Firmware Runtime Events", "固件运行事件")),
                tr("not enabled in firmware or no data", "固件未启用或暂无数据")
            ));
        }
    }

    out.trim_end().to_owned()
}

fn main() -> ExitCode {
    #[cfg(feature = "workbench")]
    if let Some(code) = rt_shared::updates::route("rtlink", false) {
        return code;
    }
    let raw: Vec<_> = std::env::args().skip(1).collect();
    if raw.first().map(String::as_str) == Some("__jlink-daemon") {
        if link_cli::cli::run_daemon(&raw[1..]).is_err() {
            std::process::exit(1);
        }
        return ExitCode::SUCCESS;
    }
    if raw.first().map(String::as_str) == Some("__ethercat-daemon") {
        if link_cli::cli::run_ethercat_daemon(&raw[1..]).is_err() {
            std::process::exit(1);
        }
        return ExitCode::SUCCESS;
    }
    let opts = link_cli::terminal::parse("rtlink", &raw);
    if opts.command() != "daemon" {
        link_cli::jlink::gate::set_enabled(true);
    }
    if opts.command() == "connect" && opts.confirm_core_halt {
        link_cli::jlink::gate::acknowledge();
    }
    let result = if opts.help || matches!(opts.command(), "schema" | "version" | "") {
        let schema = link_cli::terminal::complete_schema(schema());
        opts.reference(schema.clone()).map(|v| v.unwrap_or(schema))
    } else {
        let args = opts.args.clone();
        run(
            &args,
            Some(&|msg| {
                if !opts.quiet {
                    eprintln!("{}", link_cli::diagnostics::ascii_punctuation(msg));
                }
            }),
        )
        .map_err(|e| link_cli::diagnostics::ascii_punctuation(&e))
    };
    opts.finish(result, |doc, plain| {
        let palette = link_cli::cli_format::Palette::auto(plain);
        if doc["kind"] == "firmware_diagnostics" {
            return render_firmware_diagnostics(doc, palette);
        }
        link_cli::cli_format::render_cli_output("rtlink", doc, palette)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_matches_enabled_commands() {
        let schema = schema();
        let entries = schema["commands"].as_array().unwrap();
        let count = |name: &str| entries.iter().filter(|entry| entry["name"] == name).count();
        assert_eq!(count("connect"), 1);
        for command in ["records", "diagnostics", "daemon", "sound"] {
            assert_eq!(count(command), usize::from(cfg!(feature = "workbench")));
        }
    }
}
