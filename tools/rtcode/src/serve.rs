use crate::{
    config_validation::{self, Severity},
    configuration, deployment, firmware_policy, model, model_validation, paths, platforms,
    rtlink_profile,
    simulation::solver::{SIM_CHANNELS, SimConfig, SimEngine, SimFrame, build_scene_vector_canvas},
    toolchains,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub struct ServeState {
    pub root: PathBuf,
    pub project_path: Option<PathBuf>,
    pub wrapped: bool,
    pub raw_outer: Option<Value>,
    pub configuration: Value,
    pub saved_fingerprint: String,
    pub active_mode: String,
    pub active_page: String,
    pub toolchains_cache: Vec<Value>,
    pub last_build_status: Option<String>,
    pub last_profile_path: Option<PathBuf>,
    pub sim_config: SimConfig,
    pub sim_frames: Vec<SimFrame>,
}

impl ServeState {
    pub fn new(root: PathBuf, initial_project: Option<&Path>) -> Result<Self, String> {
        let mut state = Self {
            root: root.clone(),
            project_path: None,
            wrapped: false,
            raw_outer: None,
            configuration: crate::Project::reference_new().configuration_document(),
            saved_fingerprint: String::new(),
            active_mode: "configure".into(),
            active_page: "overview".into(),
            toolchains_cache: toolchains::cached(&root)
                .or_else(|| toolchains::discover(&root).ok())
                .unwrap_or_default(),
            last_build_status: None,
            last_profile_path: None,
            sim_config: SimConfig::default(),
            sim_frames: Vec::new(),
        };
        if let Some(path) = initial_project {
            state.open_project(path)?;
        } else {
            // Auto-open YITA_100P if present in workspace so out-of-box startup shows a rich valid project
            let default_proj = root.join("projects/YITA_100P/YITA_100P.json");
            if default_proj.is_file() {
                let _ = state.open_project(&default_proj);
            } else {
                state.normalize_current();
                state.saved_fingerprint = state.current_fingerprint();
            }
        }
        state.run_quick_sim();
        Ok(state)
    }

    fn normalize_current(&mut self) {
        configuration::migrate_module_ids(&mut self.configuration);
        firmware_policy::initialize(&mut self.configuration);
        crate::speed_feedback::migrate(&mut self.configuration);
    }

    pub fn current_fingerprint(&self) -> String {
        let bytes = serde_json::to_vec(&self.configuration).unwrap_or_default();
        crate::compiler::sha256(&bytes)
    }

    pub fn is_dirty(&self) -> bool {
        self.current_fingerprint() != self.saved_fingerprint
    }

    pub fn open_project(&mut self, path: &Path) -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|e| format!("读取工程失败: {e}"))?;
        let parsed: Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("解析工程 JSON 失败: {e}"))?;
        let wrapped = parsed.get("configuration").is_some_and(Value::is_object);
        let cfg = if wrapped {
            parsed["configuration"].clone()
        } else {
            parsed.clone()
        };
        self.project_path = Some(path.to_path_buf());
        self.wrapped = wrapped;
        self.raw_outer = wrapped.then_some(parsed);
        self.configuration = cfg;
        self.normalize_current();
        self.saved_fingerprint = self.current_fingerprint();
        self.sim_config = SimConfig::from_project(&crate::build_view(&self.configuration));
        self.run_quick_sim();
        Ok(())
    }

    pub fn new_project(&mut self) {
        self.project_path = None;
        self.wrapped = false;
        self.raw_outer = None;
        self.configuration = crate::Project::reference_new().configuration_document();
        self.normalize_current();
        self.saved_fingerprint = self.current_fingerprint();
        self.sim_config = SimConfig::from_project(&crate::build_view(&self.configuration));
        self.run_quick_sim();
    }

    pub fn save_project(&mut self, path_override: Option<&Path>) -> Result<PathBuf, String> {
        let target = match path_override.map(Path::to_path_buf).or_else(|| self.project_path.clone())
        {
            Some(p) => p,
            None => {
                let name = self.configuration["name"].as_str().unwrap_or("NewProject");
                let dir = self.root.join("projects").join(name);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                dir.join(format!("{name}.json"))
            }
        };
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let payload = if self.wrapped {
            let mut outer = self.raw_outer.clone().unwrap_or_else(|| json!({}));
            outer["configuration"] = self.configuration.clone();
            outer
        } else {
            self.configuration.clone()
        };
        let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| e.to_string())?;
        std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        self.project_path = Some(target.clone());
        self.saved_fingerprint = self.current_fingerprint();
        Ok(target)
    }

    pub fn run_quick_sim(&mut self) {
        if let Ok(mut engine) = SimEngine::new(self.sim_config.clone()) {
            let mut frames = Vec::with_capacity(512);
            frames.push(engine.frame());
            while !engine.finished() && frames.len() < 1200 {
                match engine.advance() {
                    Ok(f) => frames.push(f),
                    Err(_) => break,
                }
            }
            self.sim_frames = frames;
        }
    }

    fn collect_validation(&self) -> (BTreeMap<String, Vec<String>>, BTreeMap<String, usize>, usize) {
        let mut field_errors: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut page_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut total_errors = 0usize;

        let view = crate::build_view(&self.configuration);
        for err in model_validation::validate_project(&view) {
            if err["level"].as_str() == Some("error") {
                total_errors += 1;
                let mod_id = err["moduleId"].as_str().unwrap_or("");
                let param = err["paramKey"].as_str().unwrap_or("");
                let msg = err["message"].as_str().unwrap_or("参数校验未通过").to_owned();
                let page = module_to_page(mod_id);
                *page_counts.entry(page.to_owned()).or_insert(0) += 1;
                if !mod_id.is_empty() && !param.is_empty() {
                    field_errors
                        .entry(format!("{mod_id}.{param}"))
                        .or_default()
                        .push(msg);
                } else {
                    field_errors
                        .entry(format!("page:{page}"))
                        .or_default()
                        .push(msg);
                }
            }
        }
        if let Ok(parsed) = configuration::Configuration::parse(self.configuration.clone()) {
            let proj = crate::Project::from_configuration(parsed);
            for issue in config_validation::validate(&proj) {
                if issue.severity == Severity::Error {
                    let page = match format!("{:?}", issue.section).as_str() {
                        "Overview" => "overview",
                        "Target" | "Power" => "board",
                        "Motor" | "Feedback" => "actuator",
                        "Control" => "algorithm",
                        "Fault" | "Communication" => "application",
                        "Build" | "Debug" => "build",
                        _ => "overview",
                    };
                    if page_counts.get(page).copied().unwrap_or(0) == 0 {
                        total_errors += 1;
                        *page_counts.entry(page.to_owned()).or_insert(0) += 1;
                    }
                    field_errors
                        .entry(format!("field:{}", issue.field))
                        .or_default()
                        .push(issue.message);
                }
            }
        }
        (field_errors, page_counts, total_errors)
    }

    pub fn build_ui_snapshot(&self) -> Value {
        let name = self.configuration["name"].as_str().unwrap_or("未命名项目");
        let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("-");
        let dirty = self.is_dirty();
        let (field_errors, page_counts, total_errors) = self.collect_validation();

        let status_tone = if dirty {
            "unsaved"
        } else if total_errors > 0 {
            "warning"
        } else {
            "ready"
        };
        let status_head = if dirty {
            "修改未保存"
        } else if total_errors > 0 {
            "存在待修正项"
        } else {
            "校验通过"
        };
        let summary = if let Some(st) = &self.last_build_status {
            format!("{name} · {mcu} · {st}")
        } else if total_errors > 0 {
            format!("{name} · {mcu} · {total_errors} 项校验错误")
        } else {
            format!("{name} · {mcu}")
        };

        let nav_items = vec![
            nav_item("overview", "项目概览", "folder", &page_counts),
            nav_item("actuator", "执行器", "gauge", &page_counts),
            nav_item("board", "驱动板", "cpu", &page_counts),
            nav_item("hardware", "硬件层", "sliders", &page_counts),
            nav_item("algorithm", "算法层", "activity", &page_counts),
            nav_item("application", "应用层", "layers", &page_counts),
            nav_item("build", "构建与烧录", "hammer", &page_counts),
        ];

        let detail_cards = self.build_page_cards(&self.active_page, &field_errors);
        let sim_dock = self.build_sim_dock();

        json!({
            "protocol": "rtui/v1",
            "provider": "rtcode",
            "windowTitle": name,
            "projectName": name,
            "projectPath": self.project_path.as_ref().map(|p| p.display().to_string()),
            "dirty": dirty,
            "activeMode": self.active_mode,
            "toolbar": {
                "menus": [
                    {
                        "id": "project",
                        "label": "工程",
                        "items": [
                            {"id": "project.new", "label": "新建配置", "shortcut": "Ctrl+N"},
                            {"id": "project.open_dialog", "label": "打开配置...", "shortcut": "Ctrl+O"},
                            {"id": "project.save", "label": "保存配置", "shortcut": "Ctrl+S"},
                            {"id": "project.reload_schemas", "label": "重新加载 Schema"}
                        ]
                    }
                ],
                "actions": [
                    {"kind": "button", "id": "project.save", "label": "保存", "tone": if dirty { "primary" } else { "outline" }},
                    {"kind": "button", "id": "build.compile", "label": "编译固件", "tone": "primary"}
                ]
            },
            "statusBar": {
                "tone": status_tone,
                "head": status_head,
                "summary": summary
            },
            "unsavedExitModal": {
                "id": "modal.unsaved_exit",
                "title": "未保存的配置修改",
                "message": format!("项目「{name}」包含未保存的配置修改，退出前是否保存？"),
                "actions": [
                    {"id": "exit.save_and_quit", "label": "保存并退出", "tone": "primary"},
                    {"id": "exit.discard_and_quit", "label": "不保存", "tone": "danger"},
                    {"id": "exit.cancel", "label": "取消", "tone": "outline"}
                ]
            },
            "modes": [
                {
                    "id": "configure",
                    "label": "配置",
                    "icon": "settings",
                    "provider": "rtcode",
                    "layout": "nav_detail",
                    "navTree": {
                        "kind": "nav_tree",
                        "activeId": self.active_page,
                        "items": nav_items
                    },
                    "content": detail_cards
                },
                {
                    "id": "simulate",
                    "label": "仿真",
                    "icon": "play",
                    "provider": "rtcode",
                    "layout": "dock",
                    "dock": sim_dock
                }
            ]
        })
    }

    fn build_page_cards(
        &self,
        page: &str,
        field_errors: &BTreeMap<String, Vec<String>>,
    ) -> Vec<Value> {
        let mut cards = Vec::new();
        if let Some(errs) = field_errors.get(&format!("page:{page}")) {
            cards.push(json!({
                "kind": "card",
                "id": format!("err.{page}"),
                "title": "当前页面待处理校验项",
                "tone": "danger",
                "children": errs.iter().map(|m| json!({"kind": "notice", "tone": "danger", "text": m})).collect::<Vec<_>>()
            }));
        }

        match page {
            "overview" => {
                let presets = self.discover_workspace_projects();
                let current_name = self.configuration["name"].as_str().unwrap_or("");
                let mcus = available_mcu_options();
                let current_mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
                let version_str = self.configuration["version"]
                    .as_str()
                    .or_else(|| self.configuration["target"]["boardVersion"].as_str())
                    .unwrap_or("1.0.0");

                cards.push(json!({
                    "kind": "card",
                    "id": "card.overview.identity",
                    "title": "项目概览",
                    "children": [
                        {
                            "kind": "field_grid",
                            "columns": 1,
                            "rows": [
                                {
                                    "label": "当前配置",
                                    "control": {
                                        "kind": "select",
                                        "id": "preset.project",
                                        "value": current_name,
                                        "searchable": true,
                                        "maxWidth": 312,
                                        "placeholder": "-",
                                        "options": presets
                                    },
                                    "trailingAction": {
                                        "kind": "button",
                                        "id": "project.open_dialog",
                                        "label": "配置文件",
                                        "tone": "outline"
                                    }
                                },
                                {
                                    "label": "名称",
                                    "control": {
                                        "kind": "text_input",
                                        "id": "cfg:/name",
                                        "value": current_name,
                                        "maxWidth": 312
                                    }
                                },
                                {
                                    "label": "MCU 型号",
                                    "control": {
                                        "kind": "select",
                                        "id": "cfg.mcu",
                                        "value": current_mcu,
                                        "searchable": true,
                                        "maxWidth": 312,
                                        "placeholder": "-",
                                        "options": mcus
                                    }
                                },
                                {
                                    "label": "版本",
                                    "control": {
                                        "kind": "text_input",
                                        "id": "cfg:/target/boardVersion",
                                        "value": version_str,
                                        "maxWidth": 312
                                    }
                                }
                            ]
                        }
                    ]
                }));

                // Architecture summary card (3 layers: 硬件层 / 算法层 / 应用层)
                cards.push(self.build_layer_summary_card());
            }
            "actuator" => {
                cards.push(self.build_actuator_card());
            }
            "board" => {
                cards.push(self.build_board_card());
                cards.push(self.build_clock_card());
                cards.push(self.build_flash_sectors_card());
            }
            "hardware" => {
                cards.extend(self.build_schema_layer_cards("hw", field_errors));
            }
            "algorithm" => {
                cards.extend(self.build_schema_layer_cards("algo", field_errors));
            }
            "application" => {
                cards.extend(self.build_schema_layer_cards("app", field_errors));
            }
            "build" => {
                cards.push(self.build_compile_card());
                cards.push(self.build_external_assets_card());
                cards.push(self.build_flash_sectors_card());
            }
            _ => {}
        }
        cards
    }

    fn build_layer_summary_card(&self) -> Value {
        let catalog = configuration::catalog();
        let mut counts = [("hw", "硬件层", 0usize), ("algo", "算法层", 0usize), ("app", "应用层", 0usize)];
        if let Some(modules) = catalog["modules"].as_array() {
            for m in modules {
                let id = m["id"].as_str().unwrap_or("");
                let layer = m["layer"].as_str().unwrap_or("");
                let enabled = self.configuration["instances"][id]["enabled"]
                    .as_bool()
                    .unwrap_or(m["required"].as_bool().unwrap_or(false));
                if enabled {
                    for entry in &mut counts {
                        if entry.0 == layer {
                            entry.2 += 1;
                        }
                    }
                }
            }
        }
        json!({
            "kind": "card",
            "id": "card.overview.layers",
            "title": "分层架构状态",
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 2,
                    "rows": counts.iter().map(|(_, title, cnt)| json!({
                        "label": title,
                        "control": {
                            "kind": "badge",
                            "text": format!("已启用 {cnt} 个模块"),
                            "tone": "info"
                        }
                    })).collect::<Vec<_>>()
                }
            ]
        })
    }

    fn build_actuator_card(&self) -> Value {
        let presets = configuration::load_presets("actuators");
        let preset_opts: Vec<Value> = presets
            .iter()
            .filter_map(|item| {
                let asset = if item["asset"].is_object() { &item["asset"] } else { item };
                let id = asset["id"].as_str()?;
                let name = asset["name"].as_str().unwrap_or(id);
                Some(json!({"value": id, "label": name}))
            })
            .collect();

        let view_buf = crate::build_view(&self.configuration);
        let act = model::active_equipment(&view_buf, "actuators");
        let active_id = act["id"].as_str().unwrap_or("");
        let act_idx = self.active_equipment_index("actuators");
        let ptr_prefix = format!("/catalog/actuators/{act_idx}");

        json!({
            "kind": "card",
            "id": "card.actuator",
            "title": "电机与减速器参数",
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 2,
                    "rows": [
                        {
                            "label": "执行器预设",
                            "control": {
                                "kind": "select",
                                "id": "preset.actuator",
                                "value": active_id,
                                "searchable": true,
                                "maxWidth": 312,
                                "placeholder": "-",
                                "options": preset_opts
                            }
                        },
                        {
                            "label": "名称",
                            "control": {
                                "kind": "text_input",
                                "id": format!("cfg:{ptr_prefix}/name"),
                                "value": act["name"].as_str().unwrap_or("")
                            }
                        },
                        num_row("极对数", &format!("cfg:{ptr_prefix}/motor/polePairs"), &act["motor"]["polePairs"], "", Some(1.0), Some(100.0)),
                        num_row("相电阻", &format!("cfg:{ptr_prefix}/motor/resistanceOhm"), &act["motor"]["resistanceOhm"], "Ω", Some(0.0001), Some(1000.0)),
                        num_row("d 轴电感", &format!("cfg:{ptr_prefix}/motor/inductanceDH"), &act["motor"]["inductanceDH"], "H", Some(1e-7), Some(1.0)),
                        num_row("q 轴电感", &format!("cfg:{ptr_prefix}/motor/inductanceQH"), &act["motor"]["inductanceQH"], "H", Some(1e-7), Some(1.0)),
                        num_row("永磁磁链", &format!("cfg:{ptr_prefix}/motor/fluxLinkageWb"), &act["motor"]["fluxLinkageWb"], "Wb", Some(1e-6), Some(10.0)),
                        num_row("额定电流", &format!("cfg:{ptr_prefix}/motor/ratedCurrentA"), &act["motor"]["ratedCurrentA"], "A", Some(0.1), Some(500.0)),
                        num_row("峰值电流", &format!("cfg:{ptr_prefix}/motor/peakCurrentA"), &act["motor"]["peakCurrentA"], "A", Some(0.1), Some(1000.0)),
                        num_row("减速比", &format!("cfg:{ptr_prefix}/reducer/ratio"), &act["reducer"]["ratio"], "", Some(1.0), Some(1000.0))
                    ]
                }
            ]
        })
    }

    fn build_board_card(&self) -> Value {
        let boards = configuration::load_presets("boards");
        let board_opts: Vec<Value> = boards
            .iter()
            .filter_map(|b| {
                let id = b["id"].as_str()?;
                let name = b["name"].as_str().unwrap_or(id);
                let mcu = b["driver"]["mcu"].as_str().unwrap_or("");
                Some(json!({"value": id, "label": name, "note": mcu}))
            })
            .collect();

        let view_buf = crate::build_view(&self.configuration);
        let drv = model::active_equipment(&view_buf, "drivers");
        let drv_idx = self.active_equipment_index("drivers");
        let ptr_prefix = format!("/catalog/drivers/{drv_idx}");
        let board_name = drv["name"]
            .as_str()
            .filter(|s| !s.is_empty() && *s != "自定义板卡")
            .or_else(|| self.configuration["name"].as_str())
            .unwrap_or("驱动板");
        let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");

        json!({
            "kind": "card",
            "id": "card.board",
            "title": format!("驱动板 · {board_name}"),
            "headerActions": [
                {
                    "kind": "button",
                    "id": "nav.operate.connection",
                    "label": "连接设置",
                    "tone": "outline"
                }
            ],
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 2,
                    "rows": [
                        {
                            "label": "板卡预设",
                            "control": {
                                "kind": "select",
                                "id": "preset.board",
                                "value": drv["id"].as_str().unwrap_or(""),
                                "searchable": true,
                                "maxWidth": 312,
                                "placeholder": "-",
                                "options": board_opts
                            }
                        },
                        {
                            "label": "板卡名称",
                            "control": {
                                "kind": "text_input",
                                "id": format!("cfg:{ptr_prefix}/name"),
                                "value": board_name
                            }
                        },
                        {
                            "label": "MCU 型号",
                            "control": {
                                "kind": "select",
                                "id": "cfg.mcu",
                                "value": mcu,
                                "searchable": true,
                                "maxWidth": 312,
                                "placeholder": "-",
                                "options": available_mcu_options()
                            }
                        },
                        num_row("额定母线电压", &format!("cfg:{ptr_prefix}/nominalVoltageV"), &drv["nominalVoltageV"], "V", Some(5.0), Some(1000.0)),
                        num_row("最大相电流", &format!("cfg:{ptr_prefix}/maxCurrentA"), &drv["maxCurrentA"], "A", Some(0.5), Some(1000.0)),
                        num_row("电流采样满量程", &format!("cfg:{ptr_prefix}/adcFullScaleCurrentA"), &drv["adcFullScaleCurrentA"], "A", Some(0.5), Some(2000.0))
                    ]
                }
            ]
        })
    }

    fn build_clock_card(&self) -> Value {
        let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
        let mcu_def = configuration::mcu_definition(mcu);
        let mut rows = Vec::new();
        if let Some(cores) = mcu_def["cores"].as_array() {
            let single = cores.len() <= 1;
            for core in cores {
                let cid = core["id"].as_str().unwrap_or("cpu0");
                let core_title = core["name"].as_str().unwrap_or(cid);
                if let Some(fields) = mcu_def["coreFields"][cid].as_array() {
                    for f in fields {
                        let key = f["key"].as_str().unwrap_or("");
                        let raw_lbl = configuration::label(&f["label"]);
                        let lbl = if single && raw_lbl.contains("主频") {
                            "主频".to_owned()
                        } else if single {
                            raw_lbl.replace("RISC-V ", "")
                        } else {
                            format!("{core_title} {raw_lbl}")
                        };
                        let val = &self.configuration["instances"]["hw-platform"]["parameters"]
                            ["coreConfigs"][cid][key];
                        let unit = f["unit"].as_str().unwrap_or("");
                        rows.push(num_row(
                            &lbl,
                            &format!(
                                "cfg:/instances/hw-platform/parameters/coreConfigs/{cid}/{key}"
                            ),
                            val,
                            unit,
                            f["min"].as_f64(),
                            f["max"].as_f64(),
                        ));
                    }
                }
            }
        }
        json!({
            "kind": "card",
            "id": "card.clocks",
            "title": "时钟与主频配置",
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 2,
                    "rows": rows
                }
            ]
        })
    }

    fn build_flash_sectors_card(&self) -> Value {
        let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
        let mcu_def = configuration::mcu_definition(mcu);
        let sector_range_mode =
            mcu_def["memory"]["flashRules"]["firmwareSelection"].as_str() == Some("sector_range");
        let sector_options = build_flash_sector_options(&mcu_def);

        let placement_mode = self.configuration["memory"]["placementMode"]
            .as_str()
            .unwrap_or("unified");

        let mut rows = Vec::new();
        if sector_range_mode {
            rows.push(json!({
                "label": "固件分区方式",
                "control": {
                    "kind": "select",
                    "id": "flash.placement_mode",
                    "value": placement_mode,
                    "searchable": false,
                    "maxWidth": 312,
                    "options": [
                        {"value": "unified", "label": "合并单镜像", "note": "整段连续扇区"},
                        {"value": "layers", "label": "三层独立链接", "note": "硬件层 / 算法层 / 应用层"}
                    ]
                }
            }));
        }

        let regions: Vec<(&str, &str)> = if sector_range_mode && placement_mode == "layers" {
            vec![
                ("hardware", "硬件层"),
                ("algorithm", "算法层"),
                ("application", "应用层"),
                ("parameters", "参数存储"),
            ]
        } else {
            vec![("firmware", "固件镜像"), ("parameters", "参数存储")]
        };

        for (region_key, region_title) in regions {
            let placement = &self.configuration["memory"]["placements"][region_key];
            let bank_id = placement["bankId"]
                .as_str()
                .or_else(|| {
                    mcu_def["memory"]["layout"]["banks"]
                        .as_array()?
                        .first()?["id"]
                        .as_str()
                })
                .unwrap_or("xpi0");
            let sids: Vec<String> = placement["sectorIds"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let first_val = sids
                .first()
                .map(|s| format!("{bank_id}:{s}"))
                .unwrap_or_default();
            let last_val = sids
                .last()
                .map(|s| format!("{bank_id}:{s}"))
                .unwrap_or_else(|| first_val.clone());

            if sector_range_mode && region_key != "parameters" {
                rows.push(json!({
                    "label": format!("{region_title} · 起始扇区"),
                    "control": {
                        "kind": "select",
                        "id": format!("flash.start:{region_key}"),
                        "value": first_val,
                        "searchable": true,
                        "placeholder": "-",
                        "options": sector_options
                    }
                }));
                rows.push(json!({
                    "label": format!("{region_title} · 结束扇区"),
                    "control": {
                        "kind": "select",
                        "id": format!("flash.end:{region_key}"),
                        "value": last_val,
                        "searchable": true,
                        "placeholder": "-",
                        "options": sector_options
                    }
                }));
            } else {
                rows.push(json!({
                    "label": format!("{region_title} · 扇区"),
                    "control": {
                        "kind": "select",
                        "id": format!("flash.single:{region_key}"),
                        "value": first_val,
                        "searchable": true,
                        "placeholder": "-",
                        "options": sector_options
                    }
                }));
            }
        }

        json!({
            "kind": "card",
            "id": "card.flash_layout",
            "title": "Flash 扇区与存储分配",
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 1,
                    "rows": rows
                }
            ]
        })
    }

    fn build_schema_layer_cards(
        &self,
        layer: &str,
        field_errors: &BTreeMap<String, Vec<String>>,
    ) -> Vec<Value> {
        let catalog = configuration::catalog();
        let mut modules: Vec<&Value> = catalog["modules"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["layer"].as_str() == Some(layer))
            .collect();
        modules.sort_by_key(|m| m["order"].as_i64().unwrap_or(99));

        let mut cards = Vec::new();
        let mut addable_modules = Vec::new();

        for module in modules {
            let mod_id = module["id"].as_str().unwrap_or("");
            let title = configuration::label(&module["title"]);
            let required = module["required"].as_bool().unwrap_or(false);
            let enabled = self.configuration["instances"][mod_id]["enabled"]
                .as_bool()
                .unwrap_or(required);

            if !required && !enabled {
                addable_modules.push(json!({
                    "id": format!("module.enable:{mod_id}"),
                    "label": title
                }));
            }

            let mut header_actions = Vec::new();
            if mod_id == "app-communication" {
                header_actions.push(json!({
                    "kind": "button",
                    "id": "nav.operate.connection",
                    "label": "设置",
                    "tone": "outline"
                }));
            }
            if !required {
                // Headless switch on the right without "启用" text!
                header_actions.push(json!({
                    "kind": "switch",
                    "id": format!("module.toggle:{mod_id}"),
                    "checked": enabled
                }));
            }

            let mut rows = Vec::new();
            if enabled {
                if let Some(params) = module["params"].as_array() {
                    for param in params {
                        if param["hidden"] == true {
                            continue;
                        }
                        let key = param["key"].as_str().unwrap_or("");
                        if key.is_empty() {
                            continue;
                        }
                        let label = configuration::label(&param["label"]);
                        let desc = param["description"].as_str().unwrap_or("");
                        let cur_val = self.configuration["instances"][mod_id]["parameters"]
                            .get(key)
                            .or_else(|| param.get("defaultValue"))
                            .cloned()
                            .unwrap_or(Value::Null);
                        let err = field_errors
                            .get(&format!("{mod_id}.{key}"))
                            .and_then(|v| v.first())
                            .cloned();

                        if let Some(control) = build_param_control(mod_id, key, param, &cur_val) {
                            rows.push(json!({
                                "label": label,
                                "tooltip": desc,
                                "error": err,
                                "control": control
                            }));
                        }
                    }
                }
            }

            cards.push(json!({
                "kind": "card",
                "id": format!("card.{mod_id}"),
                "title": title,
                "subtitle": module["summary"].as_str().unwrap_or(""),
                "collapsed": !enabled,
                "headerActions": header_actions,
                "children": if rows.is_empty() {
                    vec![]
                } else {
                    vec![json!({
                        "kind": "field_grid",
                        "columns": 2,
                        "rows": rows
                    })]
                }
            }));
        }

        // Upward "+ 添加..." menu at bottom of layer (disabled & gray when empty!)
        cards.push(json!({
            "kind": "upward_menu",
            "id": format!("layer.add.{layer}"),
            "label": "+ 添加模块",
            "disabled": addable_modules.is_empty(),
            "items": addable_modules
        }));

        cards
    }

    fn build_compile_card(&self) -> Value {
        let view = crate::build_view(&self.configuration);
        let tc_options: Vec<Value> = self
            .toolchains_cache
            .iter()
            .filter(|tc| toolchains::matches_target(tc, &view))
            .map(|tc| {
                let id = tc["id"].as_str().unwrap_or("");
                let label = tc["displayName"]
                    .as_str()
                    .or_else(|| tc["name"].as_str())
                    .unwrap_or(id);
                let ver = tc["version"].as_str().unwrap_or("");
                json!({
                    "value": id,
                    "label": label,
                    "note": ver
                })
            })
            .collect();

        let cur_tc = self.configuration["build"]["toolchainId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                tc_options
                    .first()
                    .and_then(|o| o["value"].as_str())
            })
            .unwrap_or("");
        let opt_level = self.configuration["build"]["optimization"]
            .as_str()
            .unwrap_or("O2");

        json!({
            "kind": "card",
            "id": "card.build.compile",
            "title": "编译固件",
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 1,
                    "rows": [
                        {
                            "label": "编译器",
                            "control": {
                                "kind": "select",
                                "id": "cfg:/build/toolchainId",
                                "value": cur_tc,
                                "searchable": true,
                                "maxWidth": 312,
                                "placeholder": "-",
                                "options": tc_options
                            },
                            "trailingAction": {
                                "kind": "button",
                                "id": "build.rescan_toolchains",
                                "label": "重新扫描",
                                "tone": "outline"
                            }
                        },
                        {
                            "label": "优化策略",
                            "control": {
                                "kind": "select",
                                "id": "cfg:/build/optimization",
                                "value": opt_level,
                                "searchable": false,
                                "maxWidth": 312,
                                "options": [
                                    {"value": "O2", "label": "-O2", "note": "推荐均衡优化"},
                                    {"value": "O3", "label": "-O3", "note": "最高计算吞吐"},
                                    {"value": "Os", "label": "-Os", "note": "最小代码体积"},
                                    {"value": "Og", "label": "-Og", "note": "单步调试友好"}
                                ]
                            }
                        }
                    ]
                },
                {
                    "kind": "action_row",
                    "actions": [
                        {"kind": "button", "id": "build.generate", "label": "仅生成 C 源码", "tone": "outline"},
                        {"kind": "button", "id": "build.compile", "label": "生成并编译固件", "tone": "primary"},
                        {"kind": "button", "id": "build.emit_profile", "label": "导出 rtlink 描述包", "tone": "outline"}
                    ]
                }
            ]
        })
    }

    fn build_external_assets_card(&self) -> Value {
        let cb = paths::resolve_codebase(&self.root);
        let platform_id = platforms::for_project(&crate::build_view(&self.configuration))
            .map(|p| p.id.as_str())
            .unwrap_or("hpm5e");
        let sdk = paths::configured_sdk(platform_id)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "自动探测 / 默认环境".into());

        json!({
            "kind": "card",
            "id": "card.build.assets",
            "title": "独立固件代码库与平台 SDK",
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 1,
                    "rows": [
                        {
                            "label": "固件代码库 (codebase)",
                            "control": {
                                "kind": "text_input",
                                "id": "paths.codebase",
                                "value": cb.display().to_string(),
                                "readonly": true
                            },
                            "trailingAction": {
                                "kind": "button",
                                "id": "paths.pick_codebase",
                                "label": "导入代码库",
                                "tone": "outline"
                            }
                        },
                        {
                            "label": format!("平台 SDK ({platform_id})"),
                            "control": {
                                "kind": "text_input",
                                "id": "paths.sdk",
                                "value": sdk,
                                "readonly": true
                            },
                            "trailingAction": {
                                "kind": "button",
                                "id": format!("paths.pick_sdk:{platform_id}"),
                                "label": "导入 SDK",
                                "tone": "outline"
                            }
                        }
                    ]
                }
            ]
        })
    }

    fn build_sim_dock(&self) -> Value {
        let latest = self
            .sim_frames
            .last()
            .cloned()
            .unwrap_or(SimFrame {
                time: 0.0,
                values: [0.0; SIM_CHANNELS.len()],
            });
        let scene_canvas = build_scene_vector_canvas(&self.sim_config, &latest);

        // Decimate sim_frames to <= 400 points per series
        let step = (self.sim_frames.len() / 400).max(1);
        let mk_pts = |ch_idx: usize| -> Vec<[f64; 2]> {
            self.sim_frames
                .iter()
                .step_by(step)
                .map(|f| [f.time, f.values[ch_idx]])
                .collect()
        };

        let chart = json!({
            "kind": "chart_canvas",
            "id": "sim.chart",
            "activeTab": "sim-main",
            "tabs": [
                {
                    "id": "sim-main",
                    "title": "机电响应波形",
                    "xLabel": "时间 (s)",
                    "yLabel": "幅值",
                    "series": [
                        {"id": "output_speed_rpm", "label": "输出速度 (rpm)", "color": "#6366F1", "points": mk_pts(1)},
                        {"id": "speed_target_rpm", "label": "速度指令 (rpm)", "color": "#94A3B8", "dashed": true, "points": mk_pts(16)},
                        {"id": "iq_a", "label": "q 轴电流 Iq (A)", "color": "#10B981", "points": mk_pts(6)},
                        {"id": "em_torque", "label": "电磁转矩 (N·m)", "color": "#F59E0B", "points": mk_pts(8)}
                    ]
                },
                {
                    "id": "sim-phase",
                    "title": "三相相电流",
                    "xLabel": "时间 (s)",
                    "yLabel": "电流 (A)",
                    "series": [
                        {"id": "ia", "label": "Ia (A)", "color": "#EF4444", "points": mk_pts(11)},
                        {"id": "ib", "label": "Ib (A)", "color": "#22C55E", "points": mk_pts(12)},
                        {"id": "ic", "label": "Ic (A)", "color": "#3B82F6", "points": mk_pts(13)}
                    ]
                }
            ]
        });

        let c = &self.sim_config;
        let sim_params_card = json!({
            "kind": "card",
            "id": "card.sim.params",
            "title": "离线机电仿真参数",
            "headerActions": [
                {"kind": "button", "id": "sim.sync_from_project", "label": "从工程同步", "tone": "outline"},
                {"kind": "button", "id": "sim.run", "label": "运行仿真", "tone": "primary"}
            ],
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 2,
                    "rows": [
                        num_row("给定幅值 (rpm/A)", "sim:amplitude", &json!(c.experiment.amplitude), "", Some(-5000.0), Some(5000.0)),
                        num_row("仿真时长", "sim:duration", &json!(c.experiment.duration), "s", Some(0.05), Some(30.0)),
                        num_row("负载力矩", "sim:load_nm", &json!(c.experiment.load_nm), "N·m", Some(-200.0), Some(200.0)),
                        num_row("母线电压", "sim:bus_voltage", &json!(c.inverter.bus_voltage), "V", Some(5.0), Some(800.0)),
                        num_row("速度环 Kp", "sim:speed_kp", &json!(c.control.speed_kp), "", Some(0.0), Some(100.0)),
                        num_row("速度环 Ki", "sim:speed_ki", &json!(c.control.speed_ki), "", Some(0.0), Some(5000.0))
                    ]
                }
            ]
        });

        json!({
            "kind": "dock_layout",
            "panes": [
                {
                    "id": "sim-scene",
                    "title": "电机截面与传动拓扑",
                    "children": [scene_canvas]
                },
                {
                    "id": "sim-scope",
                    "title": "仿真示波器",
                    "children": [chart]
                },
                {
                    "id": "sim-controls",
                    "title": "仿真设定",
                    "children": [sim_params_card]
                }
            ]
        })
    }

    fn active_equipment_index(&self, kind: &str) -> usize {
        let active_key = if kind == "actuators" { "actuatorId" } else { "driverId" };
        let active_id = self.configuration["assembly"][active_key]
            .as_str()
            .unwrap_or("");
        self.configuration["catalog"][kind]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .position(|item| item["id"].as_str() == Some(active_id))
            })
            .unwrap_or(0)
    }

    fn discover_workspace_projects(&self) -> Vec<Value> {
        let mut opts = Vec::new();
        let proj_dir = self.root.join("projects");
        if let Ok(entries) = std::fs::read_dir(&proj_dir) {
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            dirs.sort();
            for d in dirs {
                if d.is_dir()
                    && let Some(stem) = d.file_name().and_then(|s| s.to_str())
                {
                    let candidate = d.join(format!("{stem}.json"));
                    if candidate.is_file() {
                        let mcu = std::fs::read(&candidate)
                            .ok()
                            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                            .and_then(|v| {
                                v.pointer("/target/mcu")
                                    .or_else(|| v.pointer("/configuration/target/mcu"))
                                    .and_then(Value::as_str)
                                    .map(str::to_owned)
                            })
                            .unwrap_or_default();
                        opts.push(json!({
                            "value": stem,
                            "label": stem,
                            "note": mcu
                        }));
                    }
                }
            }
        }
        opts
    }

    pub fn handle_ui_event(&mut self, params: &Value) -> Result<Value, String> {
        let id = params["id"].as_str().unwrap_or("");
        let value = params.get("value").cloned().unwrap_or(Value::Null);
        let mut effect = Value::Null;

        if let Some(mode) = id.strip_prefix("mode:") {
            self.active_mode = mode.to_owned();
        } else if let Some(page) = id.strip_prefix("nav:") {
            self.active_page = page.to_owned();
        } else if id == "nav.operate.connection" {
            effect = json!({
                "navigate": { "mode": "operate", "pane": "connection" }
            });
        } else if id == "project.new" {
            self.new_project();
        } else if id == "project.save" || id == "exit.save_and_quit" {
            let saved = self.save_project(None)?;
            self.last_build_status = Some(format!("已保存 {}", saved.display()));
            if id == "exit.save_and_quit" {
                effect = json!({ "quit": true });
            }
        } else if id == "exit.discard_and_quit" {
            effect = json!({ "quit": true });
        } else if id == "project.open_dialog" {
            if let Some(p) = value.as_str().filter(|s| !s.is_empty()) {
                self.open_project(Path::new(p))?;
            } else {
                effect = json!({
                    "fileDialog": {
                        "kind": "open_file",
                        "title": "打开项目配置文件",
                        "filters": [["JSON 配置文件", ["json"]]],
                        "replyEventId": "project.open_dialog"
                    }
                });
            }
        } else if id == "project.reload_schemas" {
            crate::reload_schemas();
            self.last_build_status = Some("已热重载 configuration/*.json".into());
        } else if id == "preset.project" {
            if let Some(stem) = value.as_str() {
                let candidate = self.root.join("projects").join(stem).join(format!("{stem}.json"));
                if candidate.is_file() {
                    self.open_project(&candidate)?;
                }
            }
        } else if id == "cfg.mcu" {
            if let Some(mcu) = value.as_str() {
                self.configuration["target"]["mcu"] = json!(mcu);
                let def = configuration::mcu_definition(mcu);
                if def["memory"]["layout"].is_object() {
                    self.configuration["memory"]["layout"] = def["memory"]["layout"].clone();
                }
                self.normalize_current();
            }
        } else if id == "preset.actuator" {
            if let Some(target_id) = value.as_str() {
                let presets = configuration::load_presets("actuators");
                if let Some(found) = presets.into_iter().find(|p| {
                    let a = if p["asset"].is_object() { &p["asset"] } else { p };
                    a["id"].as_str() == Some(target_id)
                }) {
                    let asset = if found["asset"].is_object() {
                        found["asset"].clone()
                    } else {
                        found
                    };
                    let idx = self.active_equipment_index("actuators");
                    if let Some(arr) = self.configuration["catalog"]["actuators"].as_array_mut() {
                        if idx < arr.len() {
                            arr[idx] = asset;
                        } else {
                            arr.push(asset);
                        }
                    }
                    self.configuration["assembly"]["actuatorId"] = json!(target_id);
                }
            }
        } else if id == "preset.board" {
            if let Some(target_id) = value.as_str() {
                let presets = configuration::load_presets("boards");
                if let Some(found) = presets
                    .into_iter()
                    .find(|b| b["id"].as_str() == Some(target_id))
                {
                    let mut drv = found["driver"].clone();
                    drv["id"] = json!(target_id);
                    drv["name"] = found["name"].clone();
                    if let Some(mcu) = drv["mcu"].as_str().map(str::to_owned) {
                        self.configuration["target"]["mcu"] = json!(mcu);
                    }
                    let idx = self.active_equipment_index("drivers");
                    if let Some(arr) = self.configuration["catalog"]["drivers"].as_array_mut() {
                        if idx < arr.len() {
                            arr[idx] = drv;
                        } else {
                            arr.push(drv);
                        }
                    }
                    self.configuration["assembly"]["driverId"] = json!(target_id);
                    self.normalize_current();
                }
            }
        } else if let Some(mod_id) = id.strip_prefix("module.toggle:") {
            let next = value.as_bool().unwrap_or_else(|| {
                !self.configuration["instances"][mod_id]["enabled"]
                    .as_bool()
                    .unwrap_or(false)
            });
            self.configuration["instances"][mod_id]["enabled"] = json!(next);
        } else if let Some(mod_id) = id.strip_prefix("module.enable:") {
            self.configuration["instances"][mod_id]["enabled"] = json!(true);
        } else if id == "flash.placement_mode" {
            if let Some(mode) = value.as_str() {
                self.configuration["memory"]["placementMode"] = json!(mode);
                let _ = deployment::inspect(&self.configuration);
            }
        } else if let Some(region) = id.strip_prefix("flash.single:") {
            if let Some((bank, sec)) = value.as_str().and_then(|s| s.split_once(':')) {
                self.configuration["memory"]["placements"][region]["bankId"] = json!(bank);
                self.configuration["memory"]["placements"][region]["sectorIds"] = json!([sec]);
            }
        } else if let Some(region) = id.strip_prefix("flash.start:") {
            if let Some((bank, start_sec)) = value.as_str().and_then(|s| s.split_once(':')) {
                self.update_sector_range(region, bank, Some(start_sec), None);
            }
        } else if let Some(region) = id.strip_prefix("flash.end:") {
            if let Some((bank, end_sec)) = value.as_str().and_then(|s| s.split_once(':')) {
                self.update_sector_range(region, bank, None, Some(end_sec));
            }
        } else if let Some(ptr) = id.strip_prefix("cfg:") {
            set_json_pointer(&mut self.configuration, ptr, value);
            self.normalize_current();
        } else if id == "build.rescan_toolchains" {
            self.toolchains_cache = toolchains::refresh(&self.root)?;
            self.last_build_status =
                Some(format!("扫描到 {} 套工具链", self.toolchains_cache.len()));
        } else if id == "paths.pick_codebase" {
            if let Some(dir) = value.as_str().filter(|s| !s.is_empty()) {
                paths::set_configured_codebase(Some(PathBuf::from(dir)))?;
                crate::reload_schemas();
                self.last_build_status = Some("已更新外部固件代码库路径".into());
            } else {
                effect = json!({
                    "fileDialog": {
                        "kind": "pick_folder",
                        "title": "选择固件代码库 (codebase) 目录",
                        "replyEventId": "paths.pick_codebase"
                    }
                });
            }
        } else if let Some(platform_id) = id.strip_prefix("paths.pick_sdk:") {
            if let Some(dir) = value.as_str().filter(|s| !s.is_empty()) {
                paths::set_configured_sdk(platform_id, Some(PathBuf::from(dir)))?;
                self.last_build_status = Some(format!("已导入 {platform_id} 平台 SDK"));
            } else {
                effect = json!({
                    "fileDialog": {
                        "kind": "pick_folder",
                        "title": format!("选择 {platform_id} 平台 SDK 目录"),
                        "replyEventId": id
                    }
                });
            }
        } else if id == "build.emit_profile" || id == "build.generate" || id == "build.compile" {
            let name = self.configuration["name"].as_str().unwrap_or("project");
            let out_dir = paths::project_output(name, self.project_path.as_deref());
            let view = crate::build_view(&self.configuration);
            let prof_path = rtlink_profile::write_rtlink_profile(&out_dir, &view, None)?;
            self.last_profile_path = Some(prof_path.clone());

            if id == "build.emit_profile" {
                self.last_build_status =
                    Some(format!("已生成描述包 {}", prof_path.display()));
                effect = json!({
                    "loadProfile": prof_path.display().to_string(),
                    "notify": { "tone": "success", "title": "已导出 rtlink 运行描述包", "detail": prof_path.display().to_string() }
                });
            } else {
                let parsed = configuration::Configuration::parse(self.configuration.clone())?;
                let proj = crate::Project::from_configuration(parsed);
                let result = if id == "build.generate" {
                    crate::generate(&proj, &out_dir)
                } else {
                    crate::build(&proj, &out_dir)
                };
                match result {
                    Ok(_) => {
                        let label = if id == "build.generate" {
                            "C 固件源码生成完成"
                        } else {
                            "固件编译成功"
                        };
                        self.last_build_status = Some(format!("{label} ({})", out_dir.display()));
                        effect = json!({
                            "loadProfile": prof_path.display().to_string(),
                            "notify": { "tone": "success", "title": label, "detail": out_dir.display().to_string() }
                        });
                    }
                    Err(err) => {
                        self.last_build_status = Some("构建未通过".into());
                        effect = json!({
                            "notify": { "tone": "danger", "title": "构建未通过", "detail": err }
                        });
                    }
                }
            }
        } else if id == "sim.sync_from_project" {
            self.sim_config = SimConfig::from_project(&crate::build_view(&self.configuration));
            self.run_quick_sim();
        } else if id == "sim.run" {
            self.run_quick_sim();
        } else if let Some(sim_key) = id.strip_prefix("sim:") {
            if let Some(num) = value
                .as_f64()
                .or_else(|| value.as_str().and_then(|s| s.parse::<f64>().ok()))
            {
                match sim_key {
                    "amplitude" => self.sim_config.experiment.amplitude = num,
                    "duration" => self.sim_config.experiment.duration = num.clamp(0.05, 30.0),
                    "load_nm" => self.sim_config.experiment.load_nm = num,
                    "bus_voltage" => self.sim_config.inverter.bus_voltage = num.clamp(5.0, 800.0),
                    "speed_kp" => self.sim_config.control.speed_kp = num.max(0.0),
                    "speed_ki" => self.sim_config.control.speed_ki = num.max(0.0),
                    _ => {}
                }
                self.run_quick_sim();
            }
        }

        let mut snap = self.build_ui_snapshot();
        if !effect.is_null() {
            snap["effect"] = effect;
        }
        Ok(snap)
    }

    fn update_sector_range(
        &mut self,
        region: &str,
        bank_id: &str,
        new_start: Option<&str>,
        new_end: Option<&str>,
    ) {
        let mcu = self.configuration["target"]["mcu"].as_str().unwrap_or("");
        let mcu_def = configuration::mcu_definition(mcu);
        let Some(banks) = mcu_def["memory"]["layout"]["banks"].as_array() else {
            return;
        };
        let Some(bank) = banks.iter().find(|b| b["id"].as_str() == Some(bank_id)) else {
            return;
        };
        let Some(sectors) = bank["sectors"].as_array() else {
            return;
        };
        let all_ids: Vec<&str> = sectors
            .iter()
            .filter_map(|s| s["id"].as_str())
            .collect();
        if all_ids.is_empty() {
            return;
        }

        let cur_sids: Vec<String> = self.configuration["memory"]["placements"][region]["sectorIds"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let cur_start = new_start
            .or_else(|| cur_sids.first().map(String::as_str))
            .unwrap_or(all_ids[0]);
        let cur_end = new_end
            .or_else(|| cur_sids.last().map(String::as_str))
            .unwrap_or(cur_start);

        let i0 = all_ids.iter().position(|s| *s == cur_start).unwrap_or(0);
        let i1 = all_ids.iter().position(|s| *s == cur_end).unwrap_or(i0);
        let (lo, hi) = if i0 <= i1 { (i0, i1) } else { (i1, i0) };
        let range: Vec<Value> = all_ids[lo..=hi].iter().map(|s| json!(s)).collect();
        self.configuration["memory"]["placements"][region]["bankId"] = json!(bank_id);
        self.configuration["memory"]["placements"][region]["sectorIds"] = Value::Array(range);
    }
}

fn module_to_page(module_id: &str) -> &'static str {
    match module_id {
        "hw-platform" | "hw-peripherals" | "hw-drivers" => "hardware",
        s if s.starts_with("algo-") => "algorithm",
        s if s.starts_with("app-") => "application",
        _ => "overview",
    }
}

fn nav_item(id: &str, title: &str, icon: &str, counts: &BTreeMap<String, usize>) -> Value {
    let badge = counts.get(id).copied().unwrap_or(0);
    json!({
        "id": format!("nav:{id}"),
        "pageId": id,
        "title": title,
        "icon": icon,
        "badge": if badge > 0 { json!(badge) } else { Value::Null }
    })
}

fn available_mcu_options() -> Vec<Value> {
    let mut opts = Vec::new();
    for raw in platforms::bundled::MCUS {
        if let Ok(v) = serde_json::from_str::<Value>(raw)
            && let Some(mcu) = v["mcu"].as_str()
        {
            let vendor = v["vendor"].as_str().unwrap_or("");
            opts.push(json!({"value": mcu, "label": mcu, "note": vendor}));
        }
    }
    opts
}

fn build_flash_sector_options(mcu_def: &Value) -> Vec<Value> {
    let mut opts = Vec::new();
    if let Some(banks) = mcu_def["memory"]["layout"]["banks"].as_array() {
        for bank in banks {
            let bank_id = bank["id"].as_str().unwrap_or("flash");
            let bank_name = configuration::label(&bank["name"]);
            if let Some(sectors) = bank["sectors"].as_array() {
                for (idx, sec) in sectors.iter().enumerate() {
                    let sid = sec["id"].as_str().unwrap_or("");
                    let sec_title = sec["name"]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("扇区 {idx}"));
                    let addr = sec["address"]
                        .as_u64()
                        .map(|a| format!("0x{a:08X}"))
                        .or_else(|| sec["address"].as_str().map(str::to_owned))
                        .unwrap_or_default();
                    // Ordered: FLASH (Bank) -> 扇区 -> 地址
                    opts.push(json!({
                        "value": format!("{bank_id}:{sid}"),
                        "label": format!("{bank_name} · {sec_title}"),
                        "note": addr
                    }));
                }
            }
        }
    }
    opts
}

fn num_row(
    label: &str,
    id: &str,
    val: &Value,
    unit: &str,
    min: Option<f64>,
    max: Option<f64>,
) -> Value {
    json!({
        "label": label,
        "control": {
            "kind": "number_input",
            "id": id,
            "value": val,
            "unit": unit,
            "min": min,
            "max": max
        }
    })
}

fn build_param_control(mod_id: &str, key: &str, param: &Value, cur_val: &Value) -> Option<Value> {
    let ptr = format!("cfg:/instances/{mod_id}/parameters/{key}");
    match param["type"].as_str().unwrap_or("number") {
        "boolean" => Some(json!({
            "kind": "switch",
            "id": ptr,
            "checked": cur_val.as_bool().unwrap_or(false)
        })),
        "number" | "integer" => Some(json!({
            "kind": "number_input",
            "id": ptr,
            "value": cur_val,
            "unit": param["unit"].as_str().unwrap_or(""),
            "min": param.get("min").cloned().unwrap_or(Value::Null),
            "max": param.get("max").cloned().unwrap_or(Value::Null)
        })),
        "string" => Some(json!({
            "kind": "text_input",
            "id": ptr,
            "value": cur_val.as_str().unwrap_or("")
        })),
        "select" => {
            let mut options = Vec::new();
            if let Some(arr) = param["options"].as_array() {
                for opt in arr {
                    let raw_val = &opt["value"];
                    let raw_lbl = configuration::label(&opt["label"]);
                    // Never show "尚未确定" or "unselected" in dropdown options; unselected renders as "-"!
                    if raw_val.as_str() == Some("unselected") || raw_lbl == "尚未确定" {
                        continue;
                    }
                    let (short_lbl, zh_note) = split_label_and_note(&raw_lbl);
                    options.push(json!({
                        "value": raw_val,
                        "label": short_lbl,
                        "note": zh_note
                    }));
                }
            }
            let display_val = if cur_val.as_str() == Some("unselected") {
                Value::Null
            } else {
                cur_val.clone()
            };
            Some(json!({
                "kind": "select",
                "id": ptr,
                "value": display_val,
                "searchable": true,
                "placeholder": "-",
                "options": options
            }))
        }
        "multiselect" | "array" => {
            if let Some(arr) = param["options"].as_array() {
                let mut options = Vec::new();
                for opt in arr {
                    let raw_lbl = configuration::label(&opt["label"]);
                    let (short_lbl, zh_note) = split_label_and_note(&raw_lbl);
                    options.push(json!({
                        "value": opt["value"],
                        "label": short_lbl,
                        "note": zh_note
                    }));
                }
                Some(json!({
                    "kind": "multi_select",
                    "id": ptr,
                    "values": cur_val.as_array().cloned().unwrap_or_default(),
                    "searchable": true,
                    "placeholder": "-",
                    "options": options
                }))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn split_label_and_note(raw: &str) -> (String, String) {
    for sep in [" · ", " - ", " — "] {
        if let Some((left, right)) = raw.split_once(sep) {
            return (left.trim().to_owned(), right.trim().to_owned());
        }
    }
    (raw.to_owned(), String::new())
}

fn set_json_pointer(root: &mut Value, pointer: &str, new_val: Value) {
    let trimmed = pointer.trim_start_matches('/');
    if trimmed.is_empty() {
        return;
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    let mut cur = root;
    for (idx, seg) in parts.iter().enumerate() {
        let is_last = idx + 1 == parts.len();
        if cur.is_array() {
            let Ok(i) = seg.parse::<usize>() else {
                return;
            };
            let arr = cur.as_array_mut().unwrap();
            if i >= arr.len() {
                return;
            }
            if is_last {
                arr[i] = coerce_like(&arr[i], new_val);
                return;
            }
            cur = &mut arr[i];
        } else {
            if !cur.is_object() {
                *cur = json!({});
            }
            let obj = cur.as_object_mut().unwrap();
            if is_last {
                let next = match obj.get(*seg) {
                    Some(existing) => coerce_like(existing, new_val),
                    None => new_val,
                };
                obj.insert((*seg).to_owned(), next);
                return;
            }
            cur = obj.entry((*seg).to_owned()).or_insert_with(|| json!({}));
        }
    }
}

fn coerce_like(existing: &Value, incoming: Value) -> Value {
    if existing.is_number()
        && let Some(s) = incoming.as_str()
    {
        if existing.is_i64() || existing.is_u64() {
            if let Ok(i) = s.trim().parse::<i64>() {
                return json!(i);
            }
        }
        if let Ok(f) = s.trim().parse::<f64>() {
            return json!(f);
        }
    }
    incoming
}

pub fn handle_rpc_request(state: &mut ServeState, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req["method"].as_str().unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);

    let result: Result<Value, String> = match method {
        "ping" | "server.info" => Ok(json!({
            "tool": "rtcode",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": "rtui/v1"
        })),
        "ui.snapshot" => Ok(state.build_ui_snapshot()),
        "ui.event" => state.handle_ui_event(params),
        "project.open" => match params["path"].as_str() {
            Some(p) => state
                .open_project(Path::new(p))
                .map(|()| state.build_ui_snapshot()),
            None => Err("缺少 path 参数".into()),
        },
        "project.new" => {
            state.new_project();
            Ok(state.build_ui_snapshot())
        }
        "project.save" => {
            let p = params["path"].as_str().map(Path::new);
            state.save_project(p).map(|saved| {
                json!({
                    "savedPath": saved,
                    "snapshot": state.build_ui_snapshot()
                })
            })
        }
        "project.profile" => {
            let view = crate::build_view(&state.configuration);
            Ok(rtlink_profile::build_rtlink_profile(&view, None))
        }
        "sim.run" => {
            state.run_quick_sim();
            Ok(state.build_ui_snapshot())
        }
        _ => Err(format!("未知 RPC 方法: {method}")),
    };

    match result {
        Ok(val) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": val
        }),
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": err }
        }),
    }
}

pub fn run_stdio(root: PathBuf, project: Option<&Path>) -> Result<(), String> {
    let mut state = ServeState::new(root, project)?;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                if req["method"].as_str() == Some("server.shutdown") {
                    let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
                    let _ = writeln!(stdout, "{ack}");
                    let _ = stdout.flush();
                    break;
                }
                handle_rpc_request(&mut state, &req)
            }
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("JSON 解析失败: {e}") }
            }),
        };
        let encoded = serde_json::to_string(&resp).map_err(|e| e.to_string())?;
        writeln!(stdout, "{encoded}").map_err(|e| e.to_string())?;
        stdout.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn run_tcp(root: PathBuf, project: Option<&Path>, port: u16) -> Result<Value, String> {
    let state = Arc::new(Mutex::new(ServeState::new(root, project)?));
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("绑定端口失败: {e}"))?;
    let actual_port = listener.local_addr().map_err(|e| e.to_string())?.port();
    eprintln!("rtcode serve listening on 127.0.0.1:{actual_port}");
    println!(
        "{}",
        json!({"tool": "rtcode", "ready": true, "port": actual_port, "protocol": "rtui/v1"})
    );
    let _ = std::io::stdout().flush();

    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            continue;
        };
        let shared = Arc::clone(&state);
        std::thread::spawn(move || handle_tcp_client(stream, shared));
    }
    Ok(json!({"status": "stopped"}))
}

fn handle_tcp_client(stream: TcpStream, state: Arc<Mutex<ServeState>>) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                if let Ok(mut guard) = state.lock() {
                    handle_rpc_request(&mut guard, &req)
                } else {
                    json!({"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32603, "message": "state poisoned"}})
                }
            }
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": e.to_string() }
            }),
        };
        if let Ok(s) = serde_json::to_string(&resp) {
            if writeln!(writer, "{s}").is_err() || writer.flush().is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_emits_clean_rtui_v1_snapshot_and_handles_events() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let proj = root.join("projects/YITA_100P/YITA_100P.json");
        let mut state = ServeState::new(root, Some(&proj)).expect("init serve state");
        let snap = state.build_ui_snapshot();
        assert_eq!(snap["protocol"], "rtui/v1");
        assert_eq!(snap["windowTitle"], "YITA_100P");
        assert_eq!(snap["dirty"], false);
        assert_eq!(snap["statusBar"]["tone"], "ready");

        // Mutating name marks dirty -> statusBar.tone == "unsaved"
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "ui.event",
            "params": { "id": "cfg:/name", "event": "change", "value": "YITA_100P_MOD" }
        });
        let resp = handle_rpc_request(&mut state, &req);
        assert_eq!(resp["result"]["dirty"], true);
        assert_eq!(resp["result"]["statusBar"]["tone"], "unsaved");

        // Emitting rtlink-profile/v2
        let prof_resp = handle_rpc_request(
            &mut state,
            &json!({"jsonrpc": "2.0", "id": 2, "method": "project.profile"}),
        );
        assert_eq!(prof_resp["result"]["schema"], "rtlink-profile/v2");
        assert!(prof_resp["result"]["workflows"].as_array().unwrap().len() >= 5);
    }
}
