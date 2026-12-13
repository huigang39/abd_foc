use serde_json::{Value, json};

pub const TEMPERATURE_TASK: &str = "temperature";
pub const TEMPERATURE_MIN_HZ: f64 = 1.0;
pub const TEMPERATURE_MAX_HZ: f64 = 1000.0;
pub const SOUND_TASK: &str = "sound";
pub const BACKGROUND_TASKS: &[&str] = &["communication", "diagnostics", "calibration", "control", SOUND_TASK];
pub const BACKGROUND_MAX_HZ: f64 = 1_000_000.0;

pub fn background_frequency_hz(project: &Value, id: &str) -> Result<f64, String> {
    let title = match id {
        "communication" => crate::terminal::tr("Communication", "通信"),
        "diagnostics" => crate::terminal::tr("Fault detection", "故障检测"),
        "calibration" => crate::terminal::tr("Calibration", "校准"),
        "control" => crate::terminal::tr("Control loop", "控制环"),
        "sound" => "MIDI",
        _ => return Err(crate::terminal::tr("Unsupported task", "不支持此任务").into()),
    };
    let tasks = project["design"]["schedule"]["tasks"]
        .as_array()
        .ok_or(crate::terminal::tr("Configure scheduler tasks", "请配置调度器任务"))?;
    let mut selected = tasks.iter().filter(|task| task["id"] == id);
    if id == SOUND_TASK && !tasks.iter().any(|task| task["id"] == SOUND_TASK) { return Ok(1000.0); }
    let task = selected
        .next()
        .ok_or_else(|| crate::terminal::tr_format!("Configure the {title} task", "请配置{title}任务"))?;
    if selected.next().is_some() {
        return Err(crate::terminal::tr_format!("Duplicate {title} task", "{title}任务不能重复"));
    }

    let value = if id == "control" && task["frequencyHz"].is_null() {
        project
            .pointer("/instances/app-control/parameters/outerHz")
            .or_else(|| project.pointer("/instances/app-motion/parameters/outerHz"))
            .unwrap_or(&Value::Null)
    } else {
        &task["frequencyHz"]
    };
    if id == SOUND_TASK {
        return value.as_f64().filter(|hz| hz.is_finite() && (100.0..=2000.0).contains(hz))
            .ok_or_else(|| crate::terminal::tr("MIDI task rate must be between 100 and 2000 Hz", "MIDI 任务频率应为 100~2000 Hz").into());
    }
    value
        .as_f64()
        .filter(|hz| hz.is_finite() && (1.0..=BACKGROUND_MAX_HZ).contains(hz))
        .ok_or_else(|| crate::terminal::tr_format!("{title} rate must be between 1 and {BACKGROUND_MAX_HZ} Hz", "{title}频率应为 1~{BACKGROUND_MAX_HZ} Hz"))
}

pub fn background_periods_us(project: &Value) -> Result<Vec<u32>, String> {
    BACKGROUND_TASKS
        .iter()
        .map(|id| background_frequency_hz(project, id).map(|hz| (1_000_000.0 / hz).ceil() as u32))
        .collect()
}

pub fn sound_task() -> Value {
    json!({"id":SOUND_TASK,"name":"MIDI","trigger":"periodic",
        "frequencyHz":1000,"priority":7,"budgetUs":null,"entries":[]})
}

pub fn task_priority_key(task: &Value) -> i64 {
    if task["id"] == "current" {
        0
    } else {
        task["priority"].as_i64().unwrap_or(i64::MAX)
    }
}

pub fn sort_tasks(tasks: &mut [Value]) {
    tasks.sort_by_key(task_priority_key);
}

pub fn initialize(project: &mut Value) {
    let legacy_control = project
        .pointer("/instances/app-control/parameters/outerHz")
        .or_else(|| project.pointer("/instances/app-motion/parameters/outerHz"))
        .cloned();
    if let Some(tasks) = project
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
    {
        tasks.retain(|task| {
            task["id"] != "maintenance" || task["entries"] != json!(["records.step"])
        });
        for task in tasks {
            if task["id"] == "control" && task["frequencyHz"].is_null() {
                task["frequencyHz"] = legacy_control.clone().unwrap_or(Value::Null);
            }
            let name = match (task["id"].as_str(), task["name"].as_str()) {
                (Some("communication"), Some("通信任务")) => "通信",
                (Some("calibration"), Some("校准任务")) => "校准",
                (Some("diagnostics"), Some("故障诊断任务" | "故障")) => "故障检测",
                (Some("sound"), Some("发声" | "发声任务")) => "MIDI",
                _ => continue,
            };
            task["name"] = json!(name);
        }
    }
    let diagnostics_frequency = project
        .pointer("/instances/app-control/parameters/outerHz")
        .or_else(|| project.pointer("/instances/app-motion/parameters/outerHz"))
        .cloned();
    if matches!(
        project["build"]["firmwareTarget"].as_str(),
        Some("foc-v1" | "minimum-foc-v1")
    ) && let Some(tasks) = project
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
    {
        for task in tasks
            .iter_mut()
            .filter(|task| task["id"] == "diagnostics" && task["frequencyHz"].is_null())
        {
            task["frequencyHz"] = diagnostics_frequency.clone().unwrap_or(json!(1000));
        }
    }
    let policy = &project["firmwarePolicy"];
    let frequency = policy
        .get("temperatureFrequencyHz")
        .cloned()
        .or_else(|| {
            policy.get("temperaturePeriodUs").map(|period| {
                period
                    .as_f64()
                    .filter(|n| n.is_finite() && *n > 0.0)
                    .map(|n| json!(1_000_000.0 / n))
                    .unwrap_or(Value::Null)
            })
        })
        .unwrap_or(json!(50));
    if matches!(
        project["build"]["firmwareTarget"].as_str(),
        Some("foc-v1" | "minimum-foc-v1")
    ) && let Some(tasks) = project
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
        && !tasks.iter().any(|task| task["id"] == TEMPERATURE_TASK)
    {
        tasks.push(
            json!({"id":TEMPERATURE_TASK,"name":"温度采样","trigger":"periodic",
            "frequencyHz":frequency,"priority":6,"budgetUs":null,"entries":[]}),
        );
    }
    if let Some(policy) = project["firmwarePolicy"].as_object_mut() {
        policy.remove("temperatureFrequencyHz");
        policy.remove("temperaturePeriodUs");
    }
    if project["design"]["schedule"]["tasks"]
        .as_array()
        .is_some_and(|tasks| tasks.iter().any(|t| t["id"] == "control"))
    {
        for id in ["app-control", "app-motion"] {
            if let Some(parameters) = project
                .pointer_mut(&format!("/instances/{id}/parameters"))
                .and_then(Value::as_object_mut)
            {
                parameters.remove("outerHz");
            }
        }
    }
    if let Some(tasks) = project
        .pointer_mut("/design/schedule/tasks")
        .and_then(Value::as_array_mut)
    {
        sort_tasks(tasks);
    }
}

pub fn temperature_frequency_hz(project: &Value) -> Result<f64, String> {
    let tasks = project["design"]["schedule"]["tasks"]
        .as_array()
        .ok_or("请配置调度器任务")?;
    let mut temperature = tasks.iter().filter(|task| task["id"] == TEMPERATURE_TASK);
    let task = temperature.next().ok_or("请配置温度采样任务")?;
    if temperature.next().is_some() {
        return Err("温度采样任务不能重复".into());
    }
    task["frequencyHz"]
        .as_f64()
        .filter(|hz| hz.is_finite() && (TEMPERATURE_MIN_HZ..=TEMPERATURE_MAX_HZ).contains(hz))
        .ok_or_else(|| "温度采样频率应为 1~1000 Hz".into())
}

pub fn temperature_period_us(project: &Value) -> Result<u32, String> {
    Ok((1_000_000.0 / temperature_frequency_hz(project)?).ceil() as u32)
}

pub mod module_layout {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Group {
        Hardware,
        Algorithm,
        Application,
        Parameters,
    }

    impl Group {
        pub fn title(self) -> &'static str {
            match self {
                Self::Hardware => crate::tr!("project.selection"),
                Self::Algorithm => crate::tr!("project.algorithm"),
                Self::Application => crate::tr!("project.application"),
                Self::Parameters => "SDO",
            }
        }
    }

    pub struct Page {
        pub id: &'static str,
        pub group: Group,
        title_key: &'static str,
        pub modules: &'static [&'static str],
        pub purpose: &'static str,
    }

    impl Page {
        pub fn title(&self) -> &'static str {
            if self.id == "app-params" {
                "SDO"
            } else {
                crate::i18n::text(self.title_key)
            }
        }

        pub fn owns(&self, module: &str) -> bool {
            self.id == module || self.modules.contains(&module)
        }

        pub fn directory(&self) -> &'static str {
            match self.id {
                "actuator" => return "hardware/actuator",
                "board" => return "hardware/board",
                _ => {}
            }
            crate::configuration::module(self.modules[0])["firmware"]["sourceRoots"][0]
                .as_str()
                .expect("every UI page has a source directory")
        }
    }

    pub const PAGES: &[Page] = &[
        Page {
            id: "actuator",
            group: Group::Hardware,
            title_key: "selection.actuator",
            modules: &[],
            purpose: "电机与减速器参数, 机械角与电角度换算, 减速比换算及电磁转矩估算",
        },
        Page {
            id: "board",
            group: Group::Hardware,
            title_key: "selection.driver",
            modules: &["hw-platform", "hw-peripherals", "hw-drivers"],
            purpose: "启动服务, 外设, 器件驱动及硬件故障处理",
        },
        Page {
            id: "algo-current",
            group: Group::Algorithm,
            title_key: "algorithm.current_loop",
            modules: &["algo-current"],
            purpose: "电角度源, 角度延迟补偿, 电流环分频, 采样帧和 d/q 电流调节",
        },
        Page {
            id: "app-control",
            group: Group::Algorithm,
            title_key: "application.control_loops",
            modules: &["app-control"],
            purpose: "位置, 速度, PD 与力矩环的嵌套调度, Kt/Ks/Kv 力矩闭环及 DOB, 生成电流给定",
        },
        Page {
            id: "algo-modulation",
            group: Group::Algorithm,
            title_key: "algorithm.modulation",
            modules: &["algo-modulation"],
            purpose: "按所选 SVPWM / SPWM 将电压给定转换为占空比",
        },
        Page {
            id: "algo-observer",
            group: Group::Algorithm,
            title_key: "algorithm.observer",
            modules: &["algo-observer"],
            purpose: "电气状态观测; 编码器测速配置与实现归速度环",
        },
        Page {
            id: "algo-filter",
            group: Group::Algorithm,
            title_key: "algorithm.filter",
            modules: &["algo-filter"],
            purpose: "力矩传感器低通滤波及随转速变化的陷波处理",
        },
        Page {
            id: "algo-compensator",
            group: Group::Algorithm,
            title_key: "algorithm.compensation",
            modules: &["algo-compensator"],
            purpose: "摩擦与负载力矩倍频补偿, 使用校准辨识结果和配置增益. 角度延迟补偿归电流环",
        },
        Page {
            id: "app-calibration",
            group: Group::Algorithm,
            title_key: "operation.calibration",
            modules: &["app-calibration"],
            purpose: "编码器标定、电角度零位校准和辨识流程",
        },
        Page {
            id: "app-scheduler",
            group: Group::Application,
            title_key: "application.scheduler",
            modules: &["app-scheduler"],
            purpose: "启动装配, 采样中断与后台任务调度, 以及控制链配置和状态的装配类型",
        },
        Page {
            id: "app-state",
            group: Group::Application,
            title_key: "application.state_machine",
            modules: &["app-state"],
            purpose: "CiA 402 状态, 使能切换, 输出许可和给定发布; 内部生命周期位于 lifecycle 子目录",
        },
        Page {
            id: "app-communication",
            group: Group::Application,
            title_key: "application.protocol",
            modules: &["app-communication"],
            purpose: "J-Link、EtherCAT 和 CAN-FD 指令处理与反馈发布",
        },
        Page {
            id: "app-fault",
            group: Group::Application,
            title_key: "application.fault",
            modules: &["app-fault"],
            purpose: "故障检测, 温度保护, 锁存, 恢复与故障失能入口",
        },
        Page {
            id: "app-params",
            group: Group::Parameters,
            title_key: "",
            modules: &["app-params"],
            purpose: "在线参数校验, 应用及存储服务接口",
        },
    ];

    pub fn page_for_module(id: &str) -> Option<&'static Page> {
        let id = if id == "driver" { "board" } else { id };
        PAGES.iter().find(|page| page.owns(id))
    }

    pub fn page_for_parameter(module: &str, key: &str) -> Option<&'static Page> {
        page_for_module(match (module, key) {
            ("hw-peripherals", "currentLoopDivider") => "algo-current",
            _ => module,
        })
    }

    pub fn page_for_child(module: &str, kind: &str) -> Option<&'static Page> {
        page_for_module(match (module, kind) {
            ("algo-compensator", "angle_delay") => "algo-current",
            ("algo-compensator", "current_calibration") => "board",
            _ => module,
        })
    }


}
