use serde_json::{Value, json};

pub const TEMPERATURE_TASK: &str = "temperature";
pub const TEMPERATURE_MIN_HZ: f64 = 1.0;
pub const TEMPERATURE_MAX_HZ: f64 = 1000.0;
pub const SOUND_TASK: &str = "sound";
pub const BACKGROUND_TASKS: &[&str] = &[
    "communication",
    "diagnostics",
    "calibration",
    "control",
    SOUND_TASK,
];
pub const BACKGROUND_MAX_HZ: f64 = 1_000_000.0;

pub fn background_frequency_hz(project: &Value, id: &str) -> Result<f64, String> {
    let title = match id {
        "communication" => crate::terminal::tr("Communication", "通信"),
        "diagnostics" => crate::terminal::tr("Fault", "故障"),
        "calibration" => crate::terminal::tr("Calibration", "校准"),
        "control" => crate::terminal::tr("Control loop", "控制环"),
        "sound" => crate::terminal::tr("Motor sound", "电机发声"),
        _ => return Err(crate::terminal::tr("Unsupported task", "不支持此任务").into()),
    };
    let tasks = project["design"]["schedule"]["tasks"]
        .as_array()
        .ok_or(crate::terminal::tr(
            "Configure scheduler tasks",
            "请配置调度器任务",
        ))?;
    let mut selected = tasks.iter().filter(|task| task["id"] == id);
    if id == SOUND_TASK && !tasks.iter().any(|task| task["id"] == SOUND_TASK) {
        return Ok(1000.0);
    }
    let task = selected.next().ok_or_else(|| {
        crate::terminal::tr_format!("Configure the {title} task", "请配置{title}任务")
    })?;
    if selected.next().is_some() {
        return Err(crate::terminal::tr_format!(
            "Duplicate {title} task",
            "{title}任务不能重复"
        ));
    }

    let value = &task["frequencyHz"];
    if id == SOUND_TASK {
        return value
            .as_f64()
            .filter(|hz| hz.is_finite() && (100.0..=2000.0).contains(hz))
            .ok_or_else(|| {
                crate::terminal::tr(
                    "Motor sound task rate must be between 100 and 2000 Hz",
                    "电机发声任务频率应为 100~2000 Hz",
                )
                .into()
            });
    }
    value
        .as_f64()
        .filter(|hz| hz.is_finite() && (1.0..=BACKGROUND_MAX_HZ).contains(hz))
        .ok_or_else(|| {
            crate::terminal::tr_format!(
                "{title} rate must be between 1 and {BACKGROUND_MAX_HZ} Hz",
                "{title}频率应为 1~{BACKGROUND_MAX_HZ} Hz"
            )
        })
}

pub fn background_periods_us(project: &Value) -> Result<Vec<u32>, String> {
    BACKGROUND_TASKS
        .iter()
        .map(|id| background_frequency_hz(project, id).map(|hz| (1_000_000.0 / hz).ceil() as u32))
        .collect()
}

pub fn sound_task() -> Value {
    json!({"id":SOUND_TASK,"name":"电机发声","trigger":"periodic",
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
    if crate::generator::foc::is_target(project)
        && let Some(tasks) = project
            .pointer_mut("/design/schedule/tasks")
            .and_then(Value::as_array_mut)
    {
        for task in tasks
            .iter_mut()
            .filter(|task| task["id"] == "diagnostics" && task["frequencyHz"].is_null())
        {
            task["frequencyHz"] = json!(1000);
        }
        if !tasks.iter().any(|task| task["id"] == TEMPERATURE_TASK) {
            tasks.push(
                json!({"id":TEMPERATURE_TASK,"name":"温度采样","trigger":"periodic",
                "frequencyHz":50,"priority":6,"budgetUs":null,"entries":[]}),
            );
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
        Sdo,
    }

    impl Group {
        pub fn layer(self) -> &'static str {
            match self {
                Self::Hardware => "hw",
                Self::Algorithm => "algo",
                Self::Application | Self::Sdo => "app",
            }
        }

        pub fn title(self) -> &'static str {
            match self {
                Self::Hardware => crate::tr!("project.selection"),
                Self::Algorithm => crate::tr!("project.algorithm"),
                Self::Application => crate::tr!("project.application"),
                Self::Sdo => "SDO",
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
            if self.id == "app-sdo" {
                "SDO"
            } else {
                crate::i18n::text(self.title_key)
            }
        }

        pub fn owns(&self, module: &str) -> bool {
            self.id == module || self.modules.contains(&module)
        }

        pub(crate) fn owns_source(&self, path: &str, layer: &str) -> bool {
            let (root, expected_layer) = match self.group {
                Group::Hardware => ("s2_hardware", "hardware"),
                Group::Algorithm => ("s3_algorithms", "algorithm"),
                Group::Application => ("s4_application", "application"),
                Group::Sdo => ("s4_application", "application"),
            };
            let directory = self.directory();
            layer == expected_layer
                && directory.split('/').next() == Some(root)
                && path
                    .strip_prefix(directory)
                    .is_some_and(|rest| rest.starts_with('/'))
        }

        pub fn directory(&self) -> &'static str {
            match self.id {
                "actuator" => "s2_hardware/actuator",
                "board" => "s2_hardware/board",
                "algo-current" => "s3_algorithms/current_loop",
                "algo-control" => "s3_algorithms/control_loop",
                "algo-modulation" => "s3_algorithms/modulation",
                "algo-observer" => "s3_algorithms/observer",
                "algo-compensator" => "s3_algorithms/compensator",
                "algo-filter" => "s3_algorithms/filter",
                "algo-calibration" => "s3_algorithms/calibration",
                "app-scheduler" => "s4_application/scheduler",
                "app-state" => "s4_application/state_machine",
                "app-communication" => "s4_application/communication",
                "app-fault" => "s4_application/fault",
                "app-sdo" => "s4_application/sdo",
                _ => unreachable!("every UI page has a source directory"),
            }
        }
    }

    pub const PAGES: &[Page] = &[
        Page {
            id: "actuator",
            group: Group::Hardware,
            title_key: "selection.actuator",
            modules: &[],
            purpose: "电机与减速器参数, 机械角与电角度换算, 减速比换算及电磁力矩估算",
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
            id: "algo-control",
            group: Group::Algorithm,
            title_key: "application.control_loops",
            modules: &["algo-control"],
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
            id: "algo-compensator",
            group: Group::Algorithm,
            title_key: "algorithm.compensation",
            modules: &["algo-compensator"],
            purpose: "摩擦与谐波减速机力矩倍频补偿, 使用校准辨识结果和配置增益. 角度延迟补偿归电流环",
        },
        Page {
            id: "algo-filter",
            group: Group::Algorithm,
            title_key: "algorithm.filter",
            modules: &["algo-filter"],
            purpose: "力矩传感器低通滤波及随转速变化的陷波处理",
        },
        Page {
            id: "algo-calibration",
            group: Group::Algorithm,
            title_key: "operation.calibration",
            modules: &["algo-calibration"],
            purpose: "编码器校准, 电角度零位校准和辨识流程",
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
            purpose: "J-Link, EtherCAT 和 CAN-FD 指令处理与反馈发布",
        },
        Page {
            id: "app-fault",
            group: Group::Application,
            title_key: "application.fault",
            modules: &["app-fault"],
            purpose: "故障检测, 温度保护, 锁存, 恢复与故障失能入口",
        },
        Page {
            id: "app-sdo",
            group: Group::Sdo,
            title_key: "",
            modules: &["app-sdo"],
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

    #[cfg(test)]
    mod page_directory_tests {
        use super::*;

        #[test]
        fn page_directories_match_catalog_source_roots() {
            for page in PAGES {
                if !page.modules.is_empty() && page.id != "board" {
                    let mod_def = crate::configuration::module(page.modules[0]);
                    let expected = mod_def["firmware"]["sourceRoots"][0].as_str().unwrap();
                    assert_eq!(page.directory(), expected, "{}", page.id);
                }
            }
        }
    }
}
