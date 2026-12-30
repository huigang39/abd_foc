use super::*;
use rt_shared::device_sn::UNASSIGNED;

pub(crate) fn shortcut(text: &str) -> Option<&'static str> {
    let compact = text
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();
    let mut s = compact.trim_end_matches(['。', '！', '!']);
    for prefix in ["请", "帮我", "我想", "给我"] {
        s = s.strip_prefix(prefix).unwrap_or(s);
    }
    for verb in ["看一下", "看下", "看看", "查看", "打开", "显示", "看"] {
        if let Some(rest) = s.strip_prefix(verb) {
            s = rest;
            break;
        }
    }
    let scope = ["历史数据", "历史录波", "历史波形", "历史测试数据"]
        .iter()
        .find_map(|noun| s.strip_suffix(noun))?;
    match scope
        .trim_end_matches('的')
        .trim_end_matches("设备")
        .trim_end_matches("关节")
    {
        "" => Some(""),
        "无sn" | "没有sn" | "没填sn" | "未填sn" | "未填写sn" | UNASSIGNED => {
            Some(UNASSIGNED)
        }
        _ => None,
    }
}

type Options = Vec<(String, String)>;
struct Browser<'a> {
    job: &'a Job,
    alive: &'a mut dyn FnMut() -> bool,
}

impl Browser<'_> {
    fn read(&mut self, query: Value) -> Result<Value, String> {
        self.job
            .events
            .send(Event::Status(if query["action"] == "plot" {
                "正在绘制历史波形".into()
            } else {
                "正在查找历史录波".into()
            }))
            .map_err(|_| "面板已关闭")?;
        Ok(exchange(self.job, Operation::History(query), self.alive)?["data"].take())
    }

    fn choose(&mut self, title: &str, question: &str, options: &Options) -> Result<String, String> {
        let items: Vec<_> = options
            .iter()
            .map(|(label, description)| json!({"label":label,"description":description}))
            .collect();
        let form = json!({"questions":[{"id":"choice","header":title,"question":question,"options":items}]});
        let answer = prompt::wait(self.job, &form, &mut *self.alive)?;
        answer["answers"]["choice"]["answers"][0]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "未取得选择".into())
    }

    fn recordings(&mut self, sn: &str) -> Result<Value, String> {
        let mut offset = 0;
        let title = if sn == UNASSIGNED {
            "无 SN".into()
        } else {
            format!("SN {sn}")
        };
        loop {
            let page = self.read(json!({"action":"sessions","sn":sn,"offset":offset}))?;
            let rows = page["sessions"].as_array().ok_or("未取得录波列表")?;
            let valid: Vec<_> = rows
                .iter()
                .filter(|r| {
                    r["samples"].as_u64().unwrap_or(0) >= 2
                        && r["durationS"].as_f64().unwrap_or(0.) > 0.
                })
                .collect();
            let next = page["nextOffset"].as_u64().filter(|&n| n > offset);
            for (group, records) in valid.chunks(3).enumerate() {
                let more = (group + 1) * 3 < valid.len() || next.is_some();
                if valid.len() == 1 && !more && offset == 0 {
                    return Ok(records[0].clone());
                }
                let mut options: Options = records
                    .iter()
                    .enumerate()
                    .map(|(i, row)| {
                        let time = row["startedAt"].as_str().unwrap_or("").replace('T', " ");
                        let duration = row["durationS"].as_f64().unwrap_or(0.) as u64;
                        (
                            format!(
                                "{}  ·  {}",
                                i + 1,
                                time.chars().take(19).collect::<String>()
                            ),
                            format!(
                                "{} 分 {} 秒 · {} 个采样点",
                                duration / 60,
                                duration % 60,
                                row["samples"]
                            ),
                        )
                    })
                    .collect();
                if more {
                    options.push(("更早的录波".into(), "继续选择更早的有效记录".into()));
                }
                options.push(("只看列表".into(), "列出录波时间和时长, 不打开波形".into()));
                let choice =
                    self.choose(&format!("{title} · 历史录波"), "想看哪次录波?", &options)?;
                match choice.as_str() {
                    "更早的录波" if more => continue,
                    "只看列表" => {
                        return Ok(
                            json!({"listOnly":true,"sn":sn,"sessions":valid,"nextOffset":next}),
                        );
                    }
                    _ => {
                        if let Some(i) = options.iter().position(|(name, _)| *name == choice) {
                            return Ok(records[i].clone());
                        }
                        return Ok(json!({"sn":sn,"userPreference":choice}));
                    }
                }
            }
            offset = next.ok_or("没有可绘制的历史录波, 每段至少需要两个不同时间的采样点")?;
        }
    }
}

fn channel_groups(names: &[Value]) -> Vec<(&'static str, Vec<&'static str>, String)> {
    let mut groups = vec![];
    let current_entry = if names.iter().any(|v| v == "phase_current_rms_a") {
        ("phase_current_rms_a", "相电流有效值")
    } else {
        ("iq_a", "q 轴电流")
    };
    for (name, preset) in [
        (
            "运动状态",
            [
                ("output_velocity_rad_s", "输出轴速度"),
                ("load_torque_nm", "负载力矩"),
                current_entry,
            ],
        ),
        (
            "供电与故障",
            [
                ("bus_voltage_v", "母线电压"),
                current_entry,
                ("fault_bits", "故障字"),
            ],
        ),
        (
            "电流跟踪",
            [
                ("rx_iq_a", "目标 q 轴电流"),
                ("iq_a", "实测 q 轴电流"),
                ("id_a", "d 轴电流"),
            ],
        ),
        (
            "位置与速度",
            [
                ("output_position_rad", "输出轴位置"),
                ("output_velocity_rad_s", "输出轴速度"),
                ("motor_position_rad", "电机轴位置"),
            ],
        ),
    ] {
        let (ids, labels): (Vec<_>, Vec<_>) = preset
            .into_iter()
            .filter(|(id, _)| names.iter().any(|v| v == id))
            .unzip();
        if !ids.is_empty()
            && ids
                .iter()
                .any(|id| *id != "iq_a" && *id != "phase_current_rms_a")
            && !groups.iter().any(|(_, v, _)| v == &ids)
        {
            groups.push((name, ids, labels.join(", ")));
        }
    }
    groups
}

pub(super) fn browse(
    job: &Job,
    args: &Value,
    alive: &mut dyn FnMut() -> bool,
) -> Result<Value, String> {
    let mut b = Browser { job, alive };
    let mut sn = args["sn"].as_str().unwrap_or("").to_owned();
    if sn.is_empty() {
        let devices = b.read(json!({"action":"devices"}))?;
        let names: Vec<_> = devices["devices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        sn = match names.as_slice() {
            [] => return Err("当前工程没有历史录波".into()),
            [one] => one.to_string(),
            _ => {
                let options: Options = names
                    .iter()
                    .take(6)
                    .map(|&name| {
                        (
                            if name == UNASSIGNED {
                                "无 SN".into()
                            } else {
                                format!("SN {name}")
                            },
                            String::new(),
                        )
                    })
                    .collect();
                let choice =
                    b.choose("历史录波", "想查看哪台设备? 也可以填写其他 SN.", &options)?;
                let Some(i) = options.iter().position(|(label, _)| *label == choice) else {
                    return Ok(json!({"userPreference":choice}));
                };
                names[i].to_string()
            }
        };
    }
    let session = match args["session"].as_i64().filter(|n| *n > 0) {
        Some(id) => id,
        None => {
            let record = b.recordings(&sn)?;
            let Some(id) = record["session"].as_i64() else {
                return Ok(record);
            };
            id
        }
    };
    let mut query = json!({"action":"plot","sn":sn,"session":session,"channels":args["channels"],
        "startS":args["startS"].as_f64().unwrap_or(0.),"endS":args["endS"].as_f64().unwrap_or(0.)});
    let tail = query["startS"] == 0. && query["endS"] == 0.;
    if tail {
        query["startS"] = (-10.).into();
    }
    if query["channels"].as_array().is_none_or(Vec::is_empty) {
        let available = b.read(json!({"action":"channels","sn":sn,"session":session}))?;
        let channels = available["channels"].as_array().ok_or("未取得录波通道")?;
        let groups = channel_groups(channels);
        let mut options: Options = groups
            .iter()
            .map(|(title, _, label)| (title.to_string(), label.clone()))
            .collect();
        if options.is_empty() {
            options.extend(
                channels
                    .iter()
                    .take(4)
                    .filter_map(Value::as_str)
                    .map(|id| (id.into(), String::new())),
            );
        }
        let title = if tail {
            "历史波形 · 末尾 10 秒 (不足时显示全段)"
        } else {
            "历史波形"
        };
        let choice = b.choose(title, "想看哪组波形? 也可自填通道和时间段.", &options)?;
        let Some(i) = options.iter().position(|(label, _)| *label == choice) else {
            return Ok(json!({"sn":sn,"session":session,"userPreference":choice}));
        };
        query["channels"] = groups
            .get(i)
            .map_or_else(|| json!([choice]), |(_, ids, _)| json!(ids));
    }
    b.read(query)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_browsing_gets_a_local_picker() {
        for text in [
            "看下无sn的历史数据",
            "请帮我看看无 SN 设备的历史波形",
            "请帮我看看无 SN 关节的历史波形",
            "未填写 SN 的历史录波",
        ] {
            assert_eq!(shortcut(text), Some(UNASSIGNED));
        }
        assert_eq!(shortcut("查看历史录波"), Some(""));
        for text in [
            "只列历史数据",
            "历史数据有多少?",
            "不要打开历史录波",
            "看下无sn的历史数据, 别画图",
            "看今天的历史波形",
            "最近 10 秒输出轴速度",
            "历史日志",
            "调试",
        ] {
            assert_eq!(shortcut(text), None, "{text}");
        }
    }

    #[test]
    fn guided_read_uses_only_selected_samples_and_honors_list_and_custom_answers() {
        for mode in ["plot", "list", "custom"] {
            let (events, rx) = mpsc::channel();
            let job = Job {
                events,
                cancel: Arc::new(AtomicBool::new(false)),
            };
            let worker = std::thread::spawn(move || {
                request(
                    &job,
                    "studio_history",
                    &json!({"action":"browse","sn":"_unassigned"}),
                    || true,
                )
            });
            let mut questions = 0;
            let mut calls = vec![];
            while let Ok(e) = rx.recv_timeout(Duration::from_secs(3)) {
                match e {
                    Event::Status(_) => {}
                    Event::Question(q) => {
                        questions += 1;
                        if questions == 1 {
                            let label = if mode == "list" {
                                "只看列表"
                            } else {
                                "2  ·  2026-12-16 19:00:00"
                            };
                            let options = q.choose_for_test(label);
                            assert_eq!(
                                options,
                                [
                                    "1  ·  2026-12-16 21:00:00",
                                    "2  ·  2026-12-16 19:00:00",
                                    "只看列表"
                                ]
                            );
                        } else {
                            let choices = q.choose_for_test(if mode == "custom" {
                                "前 3 秒母线电压"
                            } else {
                                "供电与故障"
                            });
                            assert_eq!(choices, ["供电与故障"]);
                        }
                    }
                    Event::Control(req) => {
                        let Operation::History(args) = req.operation else {
                            panic!("unexpected device request")
                        };
                        let name = args["action"].as_str().unwrap();
                        calls.push(name.to_owned());
                        assert_eq!(args["sn"], UNASSIGNED);
                        if name != "sessions" {
                            assert_eq!(args["session"], 42);
                        }
                        let data = match name {
                            "sessions" => json!({"sessions":[{"session":44,"samples":0},
                                {"session":43,"startedAt":"2026-12-16T21:00:00","samples":12,"durationS":3.0},
                                {"session":42,"startedAt":"2026-12-16T19:00:00","samples":36,"durationS":6.0}]}),
                            "channels" => json!({"channels":["bus_voltage_v","fault_bits"]}),
                            "plot" => {
                                assert_eq!(
                                    args["channels"],
                                    json!(["bus_voltage_v", "fault_bits"])
                                );
                                assert_eq!(args["startS"], -10.);
                                assert_eq!(args["endS"], 0.);
                                json!({"window":"history::1"})
                            }
                            _ => panic!("unknown request"),
                        };
                        req.reply.send(json!({"ok":true,"data":data})).unwrap();
                    }
                    _ => panic!("unexpected event"),
                }
            }
            let result: Value = serde_json::from_str(&worker.join().unwrap().unwrap()).unwrap();
            assert_eq!(questions, if mode == "list" { 1 } else { 2 });
            match mode {
                "list" => {
                    assert_eq!(calls, ["sessions"]);
                    assert_eq!(result["data"]["listOnly"], true);
                }
                "custom" => {
                    assert_eq!(calls, ["sessions", "channels"]);
                    assert_eq!(result["data"]["session"], 42);
                }
                _ => {
                    assert_eq!(calls, ["sessions", "channels", "plot"]);
                    assert_eq!(result["data"]["window"], "history::1");
                }
            }
        }
    }
}
