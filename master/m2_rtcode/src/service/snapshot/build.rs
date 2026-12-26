use super::*;

fn optimization_option_note(level: &str) -> &'static str {
    match level {
        "O0" => "关闭优化 · 完整调试",
        "Og" => "调试优先 · 轻度优化",
        "O1" => "基础优化 · 编译较快",
        "O2" => "均衡优化 · 默认推荐",
        "O3" => "性能优先 · 体积增大",
        "Os" => "体积优先 · 节省 Flash",
        "Oz" => "极限压缩 · 最小体积",
        _ => "",
    }
}

fn build_optimization_options(view: &Value, selected_toolchain: Option<&Value>) -> Vec<Value> {
    let levels = match selected_toolchain {
        Some(tc) => toolchains::optimization_levels(tc),
        None => {
            let compiler = view["build"]["compiler"].as_str().unwrap_or("");
            let version = view["build"]["version"].as_str().unwrap_or("");
            toolchains::optimization_levels_for(compiler, version)
        }
    };
    levels
        .into_iter()
        .map(|level| {
            json!({
                "value": level,
                "label": level,
                "note": optimization_option_note(level),
            })
        })
        .collect()
}

impl ProjectService {
    pub(super) fn matching_toolchains(&self, view: &Value) -> Vec<Value> {
        self.toolchains_cache
            .iter()
            .filter(|tc| toolchains::matches_target(tc, view))
            .map(|tc| {
                let id = tc["id"].as_str().unwrap_or("");
                let ver = tc["version"].as_str().unwrap_or("");
                let compiler_bin = tc["compiler"]
                    .as_str()
                    .and_then(|p| Path::new(p).file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                let fallback_lbl = if !compiler_bin.is_empty() {
                    compiler_bin.trim_end_matches(".exe").to_owned()
                } else {
                    id.to_owned()
                };
                let raw_label = tc["displayName"]
                    .as_str()
                    .or_else(|| tc["name"].as_str())
                    .filter(|s| !s.is_empty() && !s.starts_with("toolchain-"))
                    .map(str::to_owned)
                    .unwrap_or(fallback_lbl);
                let label = if !ver.is_empty() {
                    raw_label
                        .trim_end_matches(&format!("({ver})"))
                        .trim_end_matches(&format!(" ({ver})"))
                        .trim()
                        .to_owned()
                } else {
                    raw_label
                };
                json!({
                    "id": id,
                    "value": id,
                    "label": label,
                    "version": ver,
                    "note": ver,
                    "path": tc["compiler"].as_str().unwrap_or("")
                })
            })
            .collect()
    }

    pub(super) fn build_environment(
        &self,
        view: &Value,
        matched_toolchains: &[Value],
        selected_toolchain: Option<&Value>,
        platform_id: &str,
        flash_plan: &Value,
        out_dir: &str,
    ) -> Value {
        let sdk_path = paths::configured_sdk(platform_id)
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let sdk = crate::compiler::sdk::platform_sdk(&self.root, view);
        let sdk_display = sdk.as_ref().unwrap_or_else(|error| error);
        let codebase = paths::resolve_codebase(&self.root);
        let codebase_path = codebase.display().to_string();
        let library_error = if codebase.join("library.json").is_file() {
            self.library_check.error(&codebase)
        } else {
            Some("请导入源码库 ZIP 或选择包含 library.json 的目录".to_owned())
        };

        let dep = deployment::inspect(&self.configuration);
        let boot_mode = dep.boot.as_str();
        let boot_options = if dep.has_external_core() {
            vec![
                json!({"value": "external", "label": deployment::BootMode::External.label()}),
                json!({"value": "none", "label": deployment::BootMode::None.label()}),
            ]
        } else {
            vec![
                json!({"value": "none", "label": deployment::BootMode::None.label()}),
                json!({"value": "managed", "label": deployment::BootMode::Managed.label()}),
                json!({"value": "external", "label": deployment::BootMode::External.label()}),
            ]
        };
        let boot_jump = (dep.boot == deployment::BootMode::External)
            .then(|| deployment::external::jump_address(&self.configuration))
            .flatten()
            .map(|address| format!("0x{address:08X}"));
        let boot_summary = match dep.boot {
            deployment::BootMode::None | deployment::BootMode::Managed => String::new(),
            deployment::BootMode::External => match flash_plan["imageBase"].as_u64() {
                Some(base) => {
                    if let Some(vector) = flash_plan["bootVectorAddress"].as_u64() {
                        format!("镜像基址 0x{base:08X} · 引导向量表 0x{vector:08X}")
                    } else if flash_plan["expectedEntry"].is_number() {
                        let offset = crate::generator::hpm_board::APP_ENTRY_OFFSET;
                        format!("镜像基址 0x{base:08X} · 入口偏移 +0x{offset:X}")
                    } else if let Some(entry) = flash_plan["entry"].as_u64() {
                        format!("向量表 0x{base:08X} · 复位入口 0x{entry:08X}")
                    } else {
                        format!("应用向量表 0x{base:08X}")
                    }
                }
                None => "请检查引导区和固件起始扇区".into(),
            },
        };

        let codebase_ready = library_error.is_none();
        let sdk_ready = sdk.is_ok();
        let mut environment_error = library_error.clone().or_else(|| {
            sdk.as_ref()
                .err()
                .map(|error| format!("平台 SDK · {error}"))
        });
        let tc_ready = !matched_toolchains.is_empty();
        let tc_detail = matched_toolchains
            .first()
            .and_then(|t| t["label"].as_str())
            .unwrap_or("未检测到匹配编译器");
        let mut env_checks = vec![
            json!({"id": "codebase", "name": "源码库", "status": if codebase_ready { "就绪" } else { "待导入" }, "ready": codebase_ready, "detail": library_error.as_ref().unwrap_or(&codebase_path)}),
            json!({"id": "sdk", "name": "平台 SDK", "status": if sdk_ready { "就绪" } else { "待导入" }, "ready": sdk_ready, "detail": sdk_display}),
            json!({"name": "编译器", "status": if self.toolchains_pending { "扫描中" } else if tc_ready { "就绪" } else { "缺少" }, "ready": tc_ready, "detail": if self.toolchains_pending { "正在扫描本机编译器" } else { tc_detail }}),
            json!({"name": "构建系统", "status": "就绪", "ready": true, "detail": "内置固件构建器"}),
            json!({"name": "输出目录", "status": "就绪", "ready": true, "detail": out_dir}),
        ];
        if platform_id == "stm32h7" && crate::communication::enabled(view, "ethercat") {
            let ssc = crate::compiler::sdk::ssc_sdk(&self.root);
            let ready = ssc.is_ok();
            let detail = ssc
                .map(|path| path.display().to_string())
                .unwrap_or_else(|error| {
                    environment_error.get_or_insert_with(|| error.clone());
                    error
                });
            env_checks.insert(2, json!({"id":"ssc", "name":"EtherCAT SSC", "status": if ready { "就绪" } else { "待导入" }, "ready": ready, "detail": detail}));
        }

        let optimization_options = build_optimization_options(view, selected_toolchain);

        json!({
                "toolchainsPending": self.toolchains_pending,
                "toolchains": matched_toolchains,
                "toolchainOptions": matched_toolchains,
                "optimizationOptions": optimization_options,
                "codebasePath": codebase_path,
                "platformId": platform_id,
                "sdkPath": sdk_path,
                "sdkDisplayPath": sdk_display,
                "envChecks": env_checks,
                "environmentError": environment_error,
                "bootMode": boot_mode,
                "bootModeOptions": boot_options,
                "bootJumpAddress": boot_jump,
                "bootSummary": boot_summary
        })
    }
}
