pub use rt_shared::terminal::format::{Palette, display_width, render_table};
use rt_shared::terminal::format::{
    fmt_bytes, fmt_num, render_generic, render_kv, section_title, truncate_cell,
};
use serde_json::Value;

fn render_error(p: Palette, value: &Value) -> String {
    use crate::tool::tr;
    let err = value["error"]
        .as_str()
        .unwrap_or(tr("Operation failed", "操作失败"));
    let mut out = format!("{} {}\n", p.red(tr("[ERROR]", "[错误]")), p.bold(err));
    if let Some(details) = value.get("details") {
        if let Some(segments) = details["segments"].as_array() {
            out.push('\n');
            let rows: Vec<Vec<String>> = segments
                .iter()
                .map(|seg| {
                    let ok = seg["matched"].as_bool().unwrap_or(false);
                    vec![
                        seg["address"].as_str().unwrap_or("-").to_owned(),
                        fmt_bytes(seg["bytes"].as_u64().unwrap_or(0)),
                        if ok {
                            p.green(tr("MATCH", "一致"))
                        } else {
                            p.red(tr("MISMATCH", "不一致"))
                        },
                        seg["firstMismatchAddress"]
                            .as_str()
                            .map(|addr| {
                                if crate::tool::is_zh() {
                                    format!(
                                        "{} (期望 {}, 实际 {})",
                                        addr,
                                        seg["expectedByte"].as_str().unwrap_or("?"),
                                        seg["actualByte"].as_str().unwrap_or("?")
                                    )
                                } else {
                                    format!(
                                        "{} (expected {}, actual {})",
                                        addr,
                                        seg["expectedByte"].as_str().unwrap_or("?"),
                                        seg["actualByte"].as_str().unwrap_or("?")
                                    )
                                }
                            })
                            .unwrap_or_else(|| "-".into()),
                    ]
                })
                .collect();
            out.push_str(&render_table(
                p,
                &[
                    tr("Address", "段起始地址"),
                    tr("Size", "大小"),
                    tr("Verify", "校验结果"),
                    tr("First Diff", "首处差异"),
                ],
                &rows,
                &[false, true, false, false],
            ));
        } else {
            out.push('\n');
            out.push_str(&render_generic(p, details, key_priority));
        }
    }
    out.trim_end().to_owned()
}

fn render_schema(p: Palette, value: &Value) -> String {
    use crate::tool::tr;
    let tool = value["tool"].as_str().unwrap_or("rtlink");
    let version = value["version"].as_str().unwrap_or("");
    let desc = value["description"].as_str().unwrap_or("");
    let mut out = format!("{}\n  {}\n", p.cyan(&format!("{tool} v{version}")), desc);

    if let Some(flags) = value["globalFlags"].as_array()
        && !flags.is_empty()
    {
        out.push('\n');
        out.push_str(&section_title(p, tr("Global Options", "全局选项")));
        out.push('\n');
        let pairs: Vec<(&str, String)> = flags
            .iter()
            .filter_map(|f| {
                Some((
                    f["flag"].as_str()?,
                    f["description"].as_str().unwrap_or("").to_owned(),
                ))
            })
            .collect();
        out.push_str(&render_kv(p, &pairs));
        out.push('\n');
    }

    if let Some(conn) = value["connectionFlags"].as_object() {
        out.push('\n');
        out.push_str(&section_title(p, tr("Connection Options", "连接参数")));
        out.push('\n');
        for (transport, list) in conn {
            if let Some(arr) = list.as_array() {
                out.push_str(&format!("  [{}]\n", p.blue(transport)));
                let pairs: Vec<(&str, String)> = arr
                    .iter()
                    .filter_map(|f| {
                        Some((
                            f["flag"].as_str()?,
                            f["description"].as_str().unwrap_or("").to_owned(),
                        ))
                    })
                    .collect();
                for line in render_kv(p, &pairs).lines() {
                    out.push_str("  ");
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }

    if let Some(commands) = value["commands"].as_array() {
        out.push('\n');
        out.push_str(&section_title(p, tr("Commands", "可用命令")));
        out.push('\n');
        let mut rows = Vec::new();
        for cmd in commands {
            let name = cmd["name"].as_str().unwrap_or("");
            let args = cmd["args"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let title = if args.is_empty() {
                p.bold(name)
            } else {
                format!("{} {}", p.bold(name), p.dim(&truncate_cell(&args, 42)))
            };
            rows.push(vec![
                title,
                truncate_cell(cmd["description"].as_str().unwrap_or(""), 72),
            ]);
            if let Some(subs) = cmd["subcommands"].as_array() {
                for sub in subs {
                    let sub_name = sub["name"].as_str().unwrap_or("");
                    let sub_args = sub["args"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_default();
                    let label = if sub_args.is_empty() {
                        format!("  {name} {}", p.blue(sub_name))
                    } else {
                        format!(
                            "  {name} {} {}",
                            p.blue(sub_name),
                            p.dim(&truncate_cell(&sub_args, 36))
                        )
                    };
                    rows.push(vec![
                        label,
                        truncate_cell(sub["description"].as_str().unwrap_or(""), 72),
                    ]);
                }
            }
        }
        out.push_str(&render_table(
            p,
            &[tr("Command", "命令"), tr("Description", "说明")],
            &rows,
            &[false, false],
        ));
        out.push('\n');
    }

    if let Some(examples) = value["examples"].as_array()
        && !examples.is_empty()
    {
        out.push('\n');
        out.push_str(&section_title(p, tr("Examples", "示例")));
        out.push('\n');
        for ex in examples.iter().filter_map(Value::as_str) {
            out.push_str(&format!("  $ {}\n", p.blue(ex)));
        }
    }
    out.trim_end().to_owned()
}

fn render_pdo_snapshot(p: Palette, value: &Value) -> String {
    use crate::tool::tr;
    let profile = value["profile"].as_str().unwrap_or("adhoc");
    let count = fmt_num(&value["count"], 0);
    let title = if crate::tool::is_zh() {
        format!("TxPDO 过程数据快照 ({profile}, {count} 项)")
    } else {
        format!("TxPDO Snapshot ({profile}, {count} items)")
    };
    let mut out = format!("{}\n", section_title(p, &title));
    if let Some(items) = value["txpdo"].as_array() {
        let rows: Vec<Vec<String>> = items
            .iter()
            .map(|item| {
                let unit = item["unit"].as_str().unwrap_or("");
                let val = fmt_num(&item["value"], 4);
                let val_with_unit = if unit.is_empty() || val == "-" {
                    val
                } else {
                    format!("{val} {unit}")
                };
                let note = item["enumLabel"]
                    .as_str()
                    .map(|s| p.cyan(s))
                    .unwrap_or_else(|| item["type"].as_str().unwrap_or("-").to_owned());
                vec![
                    item["id"].as_str().unwrap_or("-").to_owned(),
                    item["group"].as_str().unwrap_or("-").to_owned(),
                    item["name"].as_str().unwrap_or("-").to_owned(),
                    item["binding"].as_str().unwrap_or("-").to_owned(),
                    p.bold(&val_with_unit),
                    note,
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                "ID",
                tr("Group", "分组"),
                tr("Name", "名称"),
                tr("Binding", "绑定"),
                tr("Value", "当前值"),
                tr("Type/State", "状态/类型"),
            ],
            &rows,
            &[false, false, false, false, true, false],
        ));
    }
    out
}

fn render_pdo_map(p: Palette, value: &Value) -> String {
    use crate::tool::tr;
    let profile = value["profile"].as_str().unwrap_or("default");
    let title = if crate::tool::is_zh() {
        format!(
            "PDO 映射定义 ({profile}, 默认 {} Hz, 模式 {})",
            fmt_num(&value["defaultHz"], 0),
            value["mode"].as_str().unwrap_or("hss")
        )
    } else {
        format!(
            "PDO Mapping ({profile}, default {} Hz, mode {})",
            fmt_num(&value["defaultHz"], 0),
            value["mode"].as_str().unwrap_or("hss")
        )
    };
    let mut out = format!("{}\n", section_title(p, &title));
    let fmt_list = |items: &[Value]| -> String {
        let rows: Vec<Vec<String>> = items
            .iter()
            .map(|item| {
                vec![
                    item["id"].as_str().unwrap_or("-").to_owned(),
                    item["group"].as_str().unwrap_or("-").to_owned(),
                    item["name"].as_str().unwrap_or("-").to_owned(),
                    item["type"].as_str().unwrap_or("-").to_owned(),
                    item["debugger"].as_str().unwrap_or("-").to_owned(),
                    item["bus"].as_str().unwrap_or("-").to_owned(),
                    fmt_num(&item["hz"], 0),
                ]
            })
            .collect();
        render_table(
            p,
            &[
                "ID",
                tr("Group", "分组"),
                tr("Name", "名称"),
                tr("Type", "类型"),
                tr("Debugger Binding", "调试器绑定"),
                tr("Bus Index", "总线索引"),
                "Hz",
            ],
            &rows,
            &[false, false, false, false, false, false, true],
        )
    };
    if let Some(tx) = value["txpdo"].as_array() {
        out.push('\n');
        out.push_str(&section_title(
            p,
            tr("TxPDO (Device -> Host)", "TxPDO (设备 -> 主机)"),
        ));
        out.push('\n');
        out.push_str(&fmt_list(tx));
    }
    if let Some(rx) = value["rxpdo"].as_array()
        && !rx.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&section_title(
            p,
            tr("RxPDO (Host -> Device)", "RxPDO (主机 -> 设备)"),
        ));
        out.push('\n');
        out.push_str(&fmt_list(rx));
    }
    out
}

fn render_sdo_objects(p: Palette, value: &Value) -> String {
    use crate::tool::tr;
    let profile = value["profile"].as_str().unwrap_or("adhoc");
    let title = if crate::tool::is_zh() {
        format!("SDO 对象字典 ({profile})")
    } else {
        format!("SDO Dictionary ({profile})")
    };
    let mut out = format!("{}\n", section_title(p, &title));
    let mut meta = Vec::new();
    if let Some(status) = value["status"].as_str() {
        let label = match status {
            "applied" => p.green(tr("Applied to target device", "已写入目标设备")),
            "exported" => p.green(tr("Exported SDO preset file", "已导出 SDO 预设文件")),
            other => p.cyan(other),
        };
        meta.push((tr("Status", "状态"), label));
    }
    if let Some(output) = value["output"].as_str() {
        meta.push((tr("Output File", "输出文件"), output.to_owned()));
    }
    if !value["count"].is_null() {
        meta.push((tr("Count", "对象数量"), fmt_num(&value["count"], 0)));
    } else if !value["appliedCount"].is_null() {
        meta.push((
            tr("Applied", "写入数量"),
            fmt_num(&value["appliedCount"], 0),
        ));
    }
    if !meta.is_empty() {
        out.push_str(&render_kv(p, &meta));
    }

    let list = value["sdo"]
        .as_array()
        .or_else(|| value["applied"].as_array());
    if let Some(params) = list {
        if !meta.is_empty() {
            out.push_str("\n\n");
        }
        let rows: Vec<Vec<String>> = params
            .iter()
            .map(|item| {
                let unit = item["unit"].as_str().unwrap_or("");
                let val = fmt_num(&item["value"], 4);
                let val_str = if unit.is_empty() || val == "-" {
                    val
                } else {
                    format!("{val} {unit}")
                };
                let val_display = if let Some(lbl) = item["enumLabel"].as_str() {
                    format!("{val_str} ({lbl})")
                } else {
                    val_str
                };
                let range = if item["min"].is_null() && item["max"].is_null() {
                    "-".into()
                } else {
                    format!(
                        "[{}, {}]",
                        fmt_num(&item["min"], 3),
                        fmt_num(&item["max"], 3)
                    )
                };
                let rw = if item["writable"].as_bool().unwrap_or(true) {
                    p.green(tr("RW", "读写"))
                } else {
                    p.dim(tr("RO", "只读"))
                };
                vec![
                    item["id"].as_str().unwrap_or("-").to_owned(),
                    item["group"].as_str().unwrap_or("-").to_owned(),
                    item["name"].as_str().unwrap_or("-").to_owned(),
                    item["binding"].as_str().unwrap_or("-").to_owned(),
                    p.bold(&val_display),
                    item["type"].as_str().unwrap_or("-").to_owned(),
                    truncate_cell(&range, 24),
                    rw,
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                "ID",
                tr("Group", "分组"),
                tr("Name", "名称"),
                tr("Binding", "绑定"),
                tr("Value", "当前值"),
                tr("Type", "类型"),
                tr("Range", "范围"),
                tr("Access", "权限"),
            ],
            &rows,
            &[false, false, false, false, true, false, false, false],
        ));
    }
    out
}

fn render_communication_capture(p: Palette, value: &Value) -> String {
    use crate::tool::tr;
    let mode_label = value["communicationMode"]
        .as_str()
        .unwrap_or(tr("capture", "采样"));
    let title = if crate::tool::is_zh() {
        format!("实时采样 ({mode_label})")
    } else {
        format!("Live Capture ({mode_label})")
    };
    let mut out = format!("{}\n", section_title(p, &title));
    let mut pairs = vec![
        (
            tr("Target", "目标设备"),
            format!(
                "{} ({}, probe {})",
                value["device"].as_str().unwrap_or("-"),
                value["interface"].as_str().unwrap_or("SWD"),
                fmt_num(&value["probe"], 0)
            ),
        ),
        (
            tr("Frames & Rate", "帧数与速率"),
            if crate::tool::is_zh() {
                format!(
                    "{} 帧 @ {:.1} Hz ({} B)",
                    fmt_num(&value["frames"], 0),
                    value["actualHz"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["receivedBytes"], 0)
                )
            } else {
                format!(
                    "{} frames @ {:.1} Hz ({} B)",
                    fmt_num(&value["frames"], 0),
                    value["actualHz"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["receivedBytes"], 0)
                )
            },
        ),
    ];
    if let Some(ch_name) = value["rttChannelName"].as_str() {
        pairs.push((tr("RTT Channel", "RTT 通道"), ch_name.to_owned()));
    }
    if let Some(csv) = value["csv"].as_str() {
        pairs.push((tr("CSV Output", "CSV 输出"), csv.to_owned()));
    }
    out.push_str(&render_kv(p, &pairs));
    if let Some(channels) = value["channels"].as_object()
        && !channels.is_empty()
    {
        out.push_str("\n\n");
        let rows: Vec<Vec<String>> = channels
            .iter()
            .map(|(name, st)| {
                vec![
                    name.clone(),
                    fmt_num(&st["count"], 0),
                    fmt_num(&st["latest"], 4),
                    fmt_num(&st["mean"], 4),
                    fmt_num(&st["max"], 4),
                    fmt_num(&st["min"], 4),
                    fmt_num(&st["rms"], 4),
                    fmt_num(&st["peakToPeak"], 4),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                tr("Channel", "通道"),
                tr("Count", "点数"),
                tr("Latest", "最新"),
                tr("Mean", "平均值"),
                tr("Max", "最大值"),
                tr("Min", "最小值"),
                tr("RMS", "有效值"),
                tr("Peak-to-Peak", "峰峰值"),
            ],
            &rows,
            &[false, true, true, true, true, true, true, true],
        ));
    }
    out
}

fn render_stream_completed(p: Palette, value: &Value) -> String {
    use crate::tool::tr;
    let mut out = format!(
        "{}\n",
        section_title(
            p,
            tr(
                "PDO Cyclic Process Data Exchange (rtlink pdo)",
                "PDO 周期过程数据交换 (rtlink pdo)"
            )
        )
    );
    let mut pairs = vec![
        (
            tr("Duration & Rows", "时长与行数"),
            if crate::tool::is_zh() {
                format!(
                    "{:.3} s / {} 行 ({})",
                    value["elapsedS"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["timelineRows"], 0),
                    if value["holdValues"].as_bool().unwrap_or(false) {
                        "保持填充"
                    } else {
                        "稀疏对齐"
                    }
                )
            } else {
                format!(
                    "{:.3} s / {} rows ({})",
                    value["elapsedS"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["timelineRows"], 0),
                    if value["holdValues"].as_bool().unwrap_or(false) {
                        "sample-and-hold"
                    } else {
                        "sparse"
                    }
                )
            },
        ),
        (
            tr("PDO Channels", "PDO 通道"),
            if crate::tool::is_zh() {
                format!(
                    "TxPDO {} 个 + RxPDO {} 个",
                    fmt_num(&value["rxChannels"], 0),
                    fmt_num(&value["txChannels"], 0)
                )
            } else {
                format!(
                    "TxPDO {} + RxPDO {}",
                    fmt_num(&value["rxChannels"], 0),
                    fmt_num(&value["txChannels"], 0)
                )
            },
        ),
    ];
    if let Some(csv) = value["csv"].as_str() {
        pairs.push((tr("CSV Output", "CSV 输出"), csv.to_owned()));
    }
    if let Some(udp) = value["udp"].as_str() {
        pairs.push((tr("UDP Target", "UDP 转发"), udp.to_owned()));
    }
    out.push_str(&render_kv(p, &pairs));
    if let Some(channels) = value["channels"].as_object()
        && !channels.is_empty()
    {
        out.push_str("\n\n");
        let rows: Vec<Vec<String>> = channels
            .iter()
            .map(|(name, st)| {
                let req = st["requestedHz"]
                    .as_f64()
                    .map(|v| format!("{v:.1}"))
                    .unwrap_or_else(|| "target".into());
                vec![
                    name.clone(),
                    if st["direction"].as_str() == Some("tx") {
                        "RxPDO".to_owned()
                    } else {
                        "TxPDO".to_owned()
                    },
                    st["mode"].as_str().unwrap_or("-").to_owned(),
                    req,
                    fmt_num(&st["actualHz"], 1),
                    fmt_num(&st["count"], 0),
                    fmt_num(&st["latest"], 4),
                    fmt_num(&st["mean"], 4),
                    fmt_num(&st["max"], 4),
                    fmt_num(&st["min"], 4),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                tr("Channel", "通道"),
                tr("Direction", "方向"),
                tr("Mode", "模式"),
                tr("Target Hz", "目标 Hz"),
                tr("Actual Hz", "实测 Hz"),
                tr("Frames", "帧数"),
                tr("Latest", "最新"),
                tr("Mean", "平均值"),
                tr("Max", "最大值"),
                tr("Min", "最小值"),
            ],
            &rows,
            &[
                false, false, false, true, true, true, true, true, true, true,
            ],
        ));
    }
    out
}

fn render_capabilities(p: Palette, value: &Value) -> String {
    use crate::tool::tr;
    let mut out = format!(
        "{}\n",
        section_title(p, tr("Transport Capabilities", "通信驱动能力"))
    );
    if let Some(arr) = value["transports"].as_array() {
        let rows: Vec<Vec<String>> = arr
            .iter()
            .map(|item| {
                let avail = item["available"].as_bool().unwrap_or(false);
                let reason = item["reason"].as_str().unwrap_or("");
                vec![
                    p.bold(item["name"].as_str().unwrap_or("-")),
                    if avail {
                        p.green(tr("yes", "可用"))
                    } else {
                        p.dim(tr("no", "不可用"))
                    },
                    if reason.is_empty() {
                        "-".into()
                    } else {
                        reason.to_owned()
                    },
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                tr("Name", "名称"),
                tr("Available", "状态"),
                tr("Note", "说明"),
            ],
            &rows,
            &[false, false, false],
        ));
    }
    let mut meta = Vec::new();
    if let Some(version) = value["jlinkVersion"].as_str() {
        meta.push((tr("J-Link Version", "J-Link 版本"), version.to_owned()));
    }
    if let Some(path) = value["jlinkLibrary"].as_str() {
        meta.push((tr("J-Link Library", "J-Link 运行库"), path.to_owned()));
    }
    if let Some(exe) = value["jlinkExecutable"].as_str() {
        meta.push((tr("J-Link CLI", "J-Link 工具"), exe.to_owned()));
    }
    if let Some(modes) = value["jlinkCommunicationModes"].as_array() {
        let joined = modes
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        meta.push((tr("J-Link Modes", "J-Link 采样模式"), joined));
    }
    if !meta.is_empty() {
        out.push_str("\n\n");
        out.push_str(&render_kv(p, &meta));
    }
    out
}

fn key_priority(key: &str) -> usize {
    match key {
        "name" => 0,
        "id" => 1,
        "position" => 2,
        "probe" => 3,
        "device" => 4,
        "owner" => 5,
        "channel" => 6,
        "index" => 7,
        "subindex" => 8,
        "address" => 9,
        "endAddress" => 10,
        "type" => 11,
        "bytes" => 12,
        "available" => 13,
        "matched" => 14,
        "stateName" => 15,
        "description" => 90,
        "reason" => 95,
        _ => 50,
    }
}

pub fn render_cli_output(tool: &str, value: &Value, palette: Palette) -> String {
    if value["ok"] == Value::Bool(false) && value.get("error").is_some() {
        return render_error(palette, value);
    }
    if value.get("commands").is_some_and(Value::is_array) && value.get("tool").is_some() {
        return render_schema(palette, value);
    }
    if value.get("version").is_some()
        && value.get("tool").is_some()
        && value.as_object().is_some_and(|m| m.len() == 2)
    {
        return format!(
            "{} v{}",
            palette.cyan(value["tool"].as_str().unwrap_or(tool)),
            value["version"].as_str().unwrap_or("")
        );
    }
    if value.get("transports").is_some_and(Value::is_array)
        && value.get("jlinkCommunicationModes").is_some()
    {
        return render_capabilities(palette, value);
    }
    if value.get("txpdo").is_some_and(Value::is_array)
        && value.get("rxpdo").is_some_and(Value::is_array)
    {
        return render_pdo_map(palette, value);
    }
    if value.get("txpdo").is_some_and(Value::is_array) {
        return render_pdo_snapshot(palette, value);
    }
    if value.get("sdo").is_some_and(Value::is_array)
        || value.get("applied").is_some_and(Value::is_array)
        || (value.get("profile").is_some() && value["status"].as_str() == Some("exported"))
    {
        return render_sdo_objects(palette, value);
    }
    if value.get("status").and_then(Value::as_str) == Some("stream_completed") {
        return render_stream_completed(palette, value);
    }
    if value.get("communicationMode").is_some_and(Value::is_string)
        && value.get("channels").is_some_and(Value::is_object)
    {
        return render_communication_capture(palette, value);
    }
    let mut header = format!("{}\n", section_title(palette, tool));
    header.push_str(&render_generic(palette, value, key_priority));
    header.trim_end().to_owned()
}
