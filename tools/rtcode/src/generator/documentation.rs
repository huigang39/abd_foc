use super::{array, schedule, text, write};
use serde_json::{Value, json};
use std::path::Path;

pub(crate) const FILE_NAME: &str = "firmware/CODE_STRUCTURE.md";

fn inline(value: &str) -> String {
    let mut result = String::new();
    for c in value.chars() {
        match c {
            '\r' | '\n' => result.push(' '),
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '#' => {
                result.push('\\');
                result.push(c);
            }
            _ => result.push(c),
        }
    }
    result
}

fn relative(root: &Path, file: &Value) -> String {
    Path::new(text(&file["path"]))
        .strip_prefix(root)
        .expect("generated files are inside the output directory")
        .to_string_lossy()
        .replace('\\', "/")
}

fn link(path: &str) -> String {
    let target = path.strip_prefix("firmware/").unwrap_or(path);
    let name = target.rsplit('/').next().unwrap_or(target);
    format!("[{}](<{}>)", inline(name), target)
}

fn entry_rank(file: &Value) -> u8 {
    let name = Path::new(text(&file["path"]))
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    match name {
        "main.c" | "runtime.c" | "neo.c" | "ytd_hpm5e.c" | "psc3_igan.c" | "encoder.c"
        | "board_protection.c" | "current_loop.c" | "feedback.c" | "lifecycle.c" | "cia402.c"
        | "fault.c" | "calibration.c" | "host.c" | "control.c" | "parameters.c" => 0,
        _ if file["kind"] == "c" => 1,
        _ if file["kind"] == "h" => 2,
        _ => 3,
    }
}

fn introduction(root: &Path, project: &Value, files: &[Value]) -> String {
    use crate::module_layout::{Group, PAGES};
    let mut doc = format!(
        "# 项目代码结构说明\n\n工程: {}; 目标芯片: {}\n\n本文随源码自动更新. 模块名称, 目录, 分组和顺序与 APP 配置页面共用同一份定义\n\n## 配置页面与源码\n\n每个配置页面对应 `firmware/` 下的一个目录, 集中放置该页的参数, 配置与运行实现. 执行器的电机, 减速器参数及换算归 `hardware/actuator/`; 驱动板归 `hardware/board/`; 电角度源, 电流环分频和角度延迟补偿归 `algorithms/current_loop/`; 生命周期与输出许可归 `application/state_machine/`\n\n每页的 `configuration.json` 记录本次选中配置及原工程字段路径; `config.inc` 保存该页参与编译的派生参数, 由 `application/scheduler/project_config.c` 汇总. 尚未接入实现的页面只保存配置, 不生成占位 C 代码. 文件是否生成与运行时功能是否启用是两件事, 具体使能条件仍由工程配置决定\n",
        inline(text(&project["name"])),
        inline(text(&project["target"]["mcu"]))
    );
    for group in [
        Group::Hardware,
        Group::Algorithm,
        Group::Application,
        Group::Parameters,
    ] {
        doc.push_str(&format!(
            "\n### {}\n\n| 配置模块 | 实现目录与职责 | 主要文件与配置 |\n| --- | --- | --- |\n",
            group.title()
        ));
        for page in PAGES.iter().filter(|p| p.group == group) {
            let mut directories =
                std::collections::BTreeSet::from([format!("`{}/`", page.directory())]);
            let mut entries = Vec::new();
            let mut implementation = false;
            let ids: std::collections::BTreeSet<_> =
                page.modules.iter().copied().chain([page.id]).collect();
            for id in ids {
                let owned: Vec<_> = files
                    .iter()
                    .filter(|file| {
                        file["moduleId"] == id
                            && matches!(text(&file["kind"]), "c" | "h" | "inc" | "json")
                    })
                    .collect();
                implementation |= owned.iter().any(|file| file["kind"] == "c");
                if let Some(entry) = owned
                    .iter()
                    .filter(|file| matches!(text(&file["kind"]), "c" | "h"))
                    .min_by_key(|file| entry_rank(file))
                {
                    entries.push(link(&relative(root, entry)));
                }
                for source_root in
                    array(&crate::configuration::module(id)["firmware"]["sourceRoots"])
                {
                    let directory = format!("firmware/{}/", text(source_root));
                    if owned
                        .iter()
                        .any(|file| relative(root, file).starts_with(&directory))
                    {
                        directories.insert(format!("`{}/`", text(source_root)));
                    }
                }
                for config in owned
                    .iter()
                    .filter(|file| matches!(text(&file["kind"]), "inc" | "json"))
                {
                    entries.push(format!(
                        "[{}](<{}>)",
                        if config["kind"] == "inc" {
                            "编译参数"
                        } else {
                            "页面配置"
                        },
                        relative(root, config)
                    ));
                }
                for config in owned
                    .iter()
                    .filter(|file| text(&file["path"]).ends_with("_project_config.c"))
                {
                    entries.push(link(&relative(root, config)));
                }
            }
            let state = if entries.is_empty() {
                " 本次未生成"
            } else if !implementation {
                " 本次仅生成接口或配置"
            } else {
                ""
            };
            doc.push_str(&format!(
                "| {} | {} {}{} | {} |\n",
                inline(page.title()),
                directories.into_iter().collect::<Vec<_>>().join(";"),
                page.purpose,
                state,
                if entries.is_empty() {
                    "—".into()
                } else {
                    entries.join(",")
                }
            ));
        }
    }
    if let Some(assembly) = files.iter().find(|file| {
        file["moduleId"] == "app-scheduler" && text(&file["path"]).ends_with("drive.h")
    }) {
        doc.push_str(&format!("\n控制链的配置, 采样, 给定与状态由调度器装配, 类型和初始化入口见 {}. 电流环, 状态机, 故障, 校准和速度环的运行接口分别声明在各自模块的头文件中\n", link(&relative(root, assembly))));
    }
    let common: Vec<_> = ["byte_order.c", "checksum.c"]
        .iter()
        .filter_map(|name| {
            files.iter().find(|file| {
                file["moduleId"] == "common"
                    && Path::new(text(&file["path"]))
                        .file_name()
                        .and_then(|s| s.to_str())
                        == Some(name)
            })
        })
        .map(|file| link(&relative(root, file)))
        .collect();
    if !common.is_empty() {
        doc.push_str(&format!(
            "\n通用数学与校验工具位于 `hardware/board/protocol/`: {}. 这里不存放控制链配置, 状态或运行接口\n",
            common.join(",")
        ));
    }
    doc
}

fn finish(root: &Path, doc: String) -> Result<Value, String> {
    let path = root.join(FILE_NAME);
    write(&path, doc)?;
    Ok(
        json!({"moduleId":"documentation","title":"项目代码结构说明","kind":"md","path":path,"primary":false}),
    )
}

pub(crate) fn foc(
    root: &Path,
    project: &Value,
    values: &Value,
    files: &[Value],
) -> Result<Value, String> {
    let mut doc = introduction(root, project, files);
    let has = |path: &str| files.iter().any(|file| relative(root, file) == path);
    let board = has("firmware/application/scheduler/main.c");
    let deployment = super::core_deployment::CoreDeployment::for_project(project)?;
    let config = &values["config"];
    doc.push_str("\n## 启动顺序\n\n");
    if let Some(plan) = &deployment {
        let name = super::core_deployment::CoreDeployment::name;
        doc.push_str(&format!("硬件层运行在 {}, 算法层运行在 {}, 应用层运行在 {}; 启动管理核为 {}. 两核各自从 `main.c` 进入, 由对应的 `core_entry_cm7.c` / `core_entry_cm4.c` 选择本核服务\n\n", inline(name(plan.hardware)), inline(name(plan.algorithm)), inline(name(plan.application)), inline(name(plan.coordinator))));
        doc.push_str("1. 启动管理核配置时钟与共享时基, 另一个核确认时钟就绪; 各核发布同一构建身份\n2. 两核完成停机, 共享通道重置和初始化握手; 硬件, 算法, 应用只初始化各自拥有的服务\n3. 全部参与核确认就绪后启动采样, 保持功率失能\n4. 主循环派发本核服务并检查对端心跳; 会话, 身份, 期限或心跳异常会停止控制\n5. 保存参数前两核先确认暂停, Flash 写入与对端等待在 RAM 执行; 恢复完成后保持失能, 等待新的使能指令\n");
    } else if board {
        doc.push_str(&format!(
            "控制运行在 {} 核, 入口见 {}\n\n",
            inline(&schedule::module_core(project, "app-scheduler")),
            link("firmware/application/scheduler/main.c")
        ));
        doc.push_str("1. `hardware_runtime_prepare` 初始化时钟, 引脚和采样/PWM 外设, 发布固件标识\n2. 初始化电流与硬件交接通道, 分配非零会话号; `current_runtime_init` 初始化电流工作服务\n3. `hardware_runtime_init` 初始化采样客户端, 编码器, 力矩传感器及校准服务; `application_runtime_init` 初始化应用状态, 通信, 参数和调度\n4. `hardware_runtime_start` 启动看门狗与采样/PWM 时序, 保持失能\n5. 主循环分别调用 `hardware_runtime_poll` 和 `application_runtime_poll`; 硬件层在控制帧完成后喂看门狗\n");
    } else {
        doc.push_str("本次为模块源码, 未生成板级启动入口. 集成时先初始化硬件, 分别调用 `drive_init`, `current_loop_init` 和调度器初始化; 将下述控制帧接入相电流 ADC 中断, 并在后台按周期调用任务\n");
    }
    doc.push_str("\n## 控制与后台执行顺序\n\n### 电流采样中断\n\n");
    if super::foc_policy::ethercat_enabled(project) {
        let communication_core = super::foc_policy::ethercat_core(project);
        doc.push_str(&format!("EtherCAT 按工程分配运行在 {} 核, 使用 `ethercat_task_init` / `ethercat_task_poll`; 与控制同核时由主循环轮询, 跨核时使用共享邮箱\n\n",inline(communication_core)));
    }
    if board {
        doc.push_str("`board_control_frame` 组装电流, 母线, 编码器和温度反馈, 由 `current_client_step` 提交采样请求. `current_service_poll` 检查会话, 周期与期限后调用 `current_loop_step`, 硬件端只接受本周期且未过期的结果. 同核配置直接通知工作服务; 跨核配置通过共享快照和 HSEM 中断通知算法核\n\n");
    }
    doc.push_str("`current_loop_step` 的主要顺序: 采样/时序及保护检查 → 上电电流零点采集 → 相电流换算 → 电流环分频 → 电角度计算 → `current_controller_step` 电流调节 → `modulation_step` 生成占空比. 失能或检查未通过时不进入正常驱动流程\n\n");
    if board {
        doc.push_str("返回后检查控制计算耗时, 再由 `board_apply` 写入 PWM 占空比和使能状态; 完成后通过 `current_client_commit` 发布硬件反馈. 应用不能提前确认参数生效, 超时与过期结果会关闭输出并等待清故障\n\n");
    }
    doc.push_str("### 后台任务\n\n");
    if !board {
        doc.push_str("板级集成应采用以下调用顺序:\n\n");
    }
    let speed = values["speedEnabled"] == true;
    if !speed {
        doc.push_str("本工程未启用速度环, 不生成速度控制器, 速度观测器及其调用\n\n");
    } else {
        let method = if values["capabilities"]["speed"]["method"] == "difference" {
            "角度差分+低通滤波"
        } else {
            "锁相环"
        };
        doc.push_str(&format!(
            "速度反馈在速度环内采用{method}计算; 实现位于 `application/control_loop/feedback/`, 只生成所选算法\n\n"
        ));
    }
    doc.push_str("先由 `scheduler_poll` 判断到期任务, 通过 `control_exchange_read` 接收已应用的硬件反馈, 再执行 `drive_state_capture` 更新状态. 诊断按请求序号交接峰值和事件, 等待确认期间继续累积. 多个任务同时到期时, 执行顺序为:\n\n");
    let mut steps = vec!["`fault_update_diagnostics`: 故障与状态检查"];
    steps.push(if speed {
        "`control_loop_step`: 处理轮廓轨迹, 回零, 位置/速度/PD 闭环或开环频率斜坡; 按所选模式生成给定"
    } else {
        "`control_loop_step`: 处理电流/力矩轮廓及开环频率斜坡; 按所选模式生成给定"
    });
    steps.extend([
        "读取通信指令, `drive_state_command` 处理使能, 模式与给定, 并处理在线参数请求",
        "`calibration_step`: 按校准配置及请求推进电角度零位校准",
        "`drive_state_setpoint` 生成给定, 经 `control_exchange_publish` 发布给硬件端, 供后续采样周期读取",
        "执行参数服务; 通信任务到期时发布反馈, J-Link 反馈按主机请求刷新",
    ]);
    for (index, step) in steps.iter().enumerate() {
        doc.push_str(&format!("{}. {step}\n", index + 1));
    }
    doc.push_str("\n各周期任务只在到期时执行. 温度采集由板级轮询按温度任务周期推进\n\n");
    let sample_us = config["sample_period_us"].as_u64().unwrap_or(0);
    let divider = config["current_divider"].as_u64().unwrap_or(1);
    doc.push_str(&format!(
        "| 周期项 | 当前配置 |\n| --- | --- |\n| 电流采样 | {sample_us} μs |\n| 电流环 | {} μs(每 {divider} 次采样计算一次) |\n",
        sample_us * divider
    ));
    for (index, name) in [
        (1, "故障检查"),
        (3, "控制任务基准"),
        (0, "通信"),
        (2, "校准"),
    ] {
        doc.push_str(&format!(
            "| {name} | {} μs |\n",
            config["task_period_us"][index]
        ));
    }
    doc.push_str(&format!(
        "| 温度采集 | {} μs |\n",
        values["policy"]["temperaturePeriodUs"]
    ));
    doc.push_str("\n以上为配置周期; 后台实际执行时间取决于主循环调度\n");
    if let Ok(rates) = crate::control_loops::rates(project) {
        doc.push_str("\n控制任务频率来自调度器; 力矩环相对此任务分频, 速度/PD 环相对力矩环分频, 位置环相对速度环分频. 未到执行时刻的环路保持上一次给定; 失能与故障不等待分频\n\n| 环路 | 分频系数 | 运行频率 |\n| --- | --- | --- |\n");
        for (id, name) in [
            ("torque", "力矩"),
            ("speed", "速度"),
            ("position", "位置"),
            ("pd", "PD"),
        ] {
            if crate::control_loops::selected(project, id) {
                doc.push_str(&format!(
                    "| {name} | {} | {:.3} Hz |\n",
                    config["loop_dividers"][id],
                    rates.get(id)
                ));
            }
        }
    }
    if has("firmware/application/communication/ethercat_application.c") {
        let core = super::foc_policy::ethercat_core(project).to_uppercase();
        doc.push_str(&format!(
            "\n### EtherCAT 与双核分工\n\n{core} 的 {} 运行 EtherCAT 协议栈, 通过邮箱将 PDO 指令交给控制流程, 并将控制反馈返回主站. J-Link 与 EtherCAT 共用驱动指令处理; 实际源码分配见编译清单\n",
            link("firmware/application/communication/ethercat_application.c")
        ));
    } else if has("firmware/hardware/board/platform/stm32h7/park.c") {
        doc.push_str(
            "\n本工程未生成 EtherCAT 协议栈; CM4 执行驻留程序, 控制与 J-Link 通信在 CM7\n",
        );
    }
    doc.push_str("\n## 配置与进一步阅读\n\n- [工程参数入口](firmware/application/scheduler/project_config.c): 引用各模块目录下的 `config.inc`. 修改工程配置后重新生成\n- [电流环配置](firmware/algorithms/current_loop/project_current_config.c): 仅包含电流内核所需的参数, 不依赖应用状态\n- [配置映射](build/reports/configuration-map.json): APP 页面, 内部模块, 实际生成文件和参数成员的对应关系\n- [运行参数](build/reports/runtime-config.json) 与 [执行计划](build/reports/execution-plan.json): 本次生成采用的参数和周期\n- [编译清单](build/reports/build-manifest.json): 各核源文件, 头文件目录和编译设置; 构建时再装配所需 SDK/启动文件\n\n源码生成不等于固件已编译或可烧录, 请以构建和平台装配结果为准\n");
    finish(root, doc)
}

pub(crate) fn legacy(root: &Path, project: &Value, files: &[Value]) -> Result<Value, String> {
    let mut doc = introduction(root, project, files);
    doc.push_str("\n## 初始化与执行顺序\n\n本次生成的是模块库, 不包含 MCU 启动, 板级外设初始化和跨核交接. 平台集成时先初始化硬件与模块状态, 再按模块契约连接输入/输出, 最后启用采样中断和后台调度\n\n下表来自当前工程执行计划, 箭头表示同一任务内的调用顺序; 不同任务由各自触发条件和调度优先级驱动\n\n| 任务 | 触发方式 | 周期 | 调用顺序 |\n| --- | --- | --- | --- |\n");
    for task in schedule::scheduled_tasks(project)? {
        let entries = array(&task["entries"])
            .iter()
            .map(|entry| inline(text(&entry["id"])))
            .collect::<Vec<_>>();
        if entries.is_empty() {
            continue;
        }
        let hz = task["frequencyHz"].as_f64().unwrap_or(0.0);
        let period = if hz > 0.0 {
            format!("{} μs", schedule::period_microseconds(hz))
        } else {
            "由触发源决定".into()
        };
        let trigger = match text(&task["trigger"]) {
            "current" => "电流采样中断",
            "control" => "控制周期",
            "diagnostics" => "故障检查周期",
            _ => "周期任务",
        };
        doc.push_str(&format!(
            "| {} | {trigger} | {period} | {} |\n",
            inline(text(&task["name"])),
            entries.join(" → ")
        ));
    }
    doc.push_str("\n## 配置与进一步阅读\n\n- [模块契约](module-contracts.json): 模块输入, 输出和状态结构\n- [执行计划](execution-plan.json): 任务, 内核及中断优先级\n- [运行配置](runtime-config.json) 与 [编译清单](build-manifest.json): 当前参数及参与编译的源文件\n\n完整固件还需通过平台装配与编译检查\n");
    finish(root, doc)
}


