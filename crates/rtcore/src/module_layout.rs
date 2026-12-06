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
            Self::Parameters => "配参",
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
            "配参"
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
        purpose: "电机与减速器参数、机械角与电角度换算、减速比换算及电磁转矩估算。",
    },
    Page {
        id: "board",
        group: Group::Hardware,
        title_key: "selection.driver",
        modules: &[
            "bsp-platform",
            "bsp-peripherals",
            "bsp-drivers",
            "bsp-protection",
        ],
        purpose: "启动服务、外设、器件驱动及硬件故障处理。",
    },
    Page {
        id: "alg-current",
        group: Group::Algorithm,
        title_key: "algorithm.current_loop",
        modules: &["alg-current", "alg-feedback"],
        purpose: "电角度源、角度延迟补偿、电流环分频、采样帧和 d/q 电流调节。",
    },
    Page {
        id: "alg-modulation",
        group: Group::Algorithm,
        title_key: "algorithm.modulation",
        modules: &["alg-modulation"],
        purpose: "按所选 SVPWM / SPWM 将电压给定转换为占空比。",
    },
    Page {
        id: "alg-observer",
        group: Group::Algorithm,
        title_key: "algorithm.observer",
        modules: &["alg-observer"],
        purpose: "电气状态观测；编码器测速配置与实现归速度环。",
    },
    Page {
        id: "alg-filter",
        group: Group::Algorithm,
        title_key: "algorithm.filter",
        modules: &["alg-filter"],
        purpose: "力矩传感器低通滤波及随转速变化的陷波处理。",
    },
    Page {
        id: "alg-compensator",
        group: Group::Algorithm,
        title_key: "algorithm.compensation",
        modules: &["alg-compensator"],
        purpose: "摩擦与负载力矩倍频补偿，使用校准辨识结果和配置增益。角度延迟补偿归电流环。",
    },
    Page {
        id: "app-scheduler",
        group: Group::Application,
        title_key: "application.scheduler",
        modules: &["app-scheduler"],
        purpose: "启动装配、采样中断与后台任务调度，以及控制链配置和状态的装配类型。",
    },
    Page {
        id: "app-state",
        group: Group::Application,
        title_key: "application.state_machine",
        modules: &["app-state", "alg-lifecycle"],
        purpose: "CiA 402 状态、使能切换、输出许可和给定发布；内部生命周期位于 lifecycle 子目录。",
    },
    Page {
        id: "app-control",
        group: Group::Application,
        title_key: "application.control_loops",
        modules: &["app-control"],
        purpose: "位置、速度、PD 与力矩环的嵌套调度，Kt/Ks/Kv 力矩闭环及 DOB，生成电流给定。",
    },
    Page {
        id: "app-communication",
        group: Group::Application,
        title_key: "application.protocol",
        modules: &["app-communication"],
        purpose: "J-Link / EtherCAT 指令处理、协议状态及反馈发布。",
    },
    Page {
        id: "app-calibration",
        group: Group::Application,
        title_key: "operation.calibration",
        modules: &["app-calibration"],
        purpose: "电角度零位校准、结果恢复和进度。",
    },
    Page {
        id: "app-fault",
        group: Group::Application,
        title_key: "application.fault",
        modules: &["app-fault"],
        purpose: "故障检测、温度保护、锁存、恢复与故障失能入口。",
    },
    Page {
        id: "app-params",
        group: Group::Parameters,
        title_key: "",
        modules: &["app-params"],
        purpose: "在线参数校验、应用及存储服务接口。",
    },
];

pub fn page_for_module(id: &str) -> Option<&'static Page> {
    let id = if id == "driver" { "board" } else { id };
    PAGES.iter().find(|page| page.owns(id))
}

pub fn page_for_parameter(module: &str, key: &str) -> Option<&'static Page> {
    page_for_module(match (module, key) {
        ("bsp-peripherals", "currentLoopDivider") => "alg-current",
        _ => module,
    })
}

pub fn page_for_child(module: &str, kind: &str) -> Option<&'static Page> {
    page_for_module(match (module, kind) {
        ("alg-compensator", "angle_delay") => "alg-current",
        ("alg-compensator", "current_calibration") => "board",
        _ => module,
    })
}


