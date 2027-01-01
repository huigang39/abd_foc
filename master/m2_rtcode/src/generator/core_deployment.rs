use super::{array, text};
use serde_json::{Value, json};
use std::path::Path;

const CORE_NAMES: [&str; 2] = ["cm7", "cm4"];
const SHARED_CAPACITY: u32 = 16384;

#[derive(Debug)]
pub struct CoreDeployment {
    pub hardware: usize,
    pub algorithm: usize,
    pub application: usize,
    pub coordinator: usize,
    pub communication: Option<usize>,
    pub roles: [u32; 2],
    pub shared_address: u32,
    pub shared_bytes: u32,
    pub cm4_ram: u32,
    pub image_address: [u32; 2],
}

fn core(value: &Value) -> Result<usize, String> {
    CORE_NAMES
        .iter()
        .position(|name| value == name)
        .ok_or_else(|| "请选择 CM7 或 CM4 运行核".into())
}

fn integer(value: &Value, label: &str) -> Result<u32, String> {
    value
        .as_u64()
        .and_then(|n| n.try_into().ok())
        .ok_or_else(|| format!("{label}必须是 32 位非负整数"))
}

impl CoreDeployment {
    pub fn requested(project: &Value) -> bool {
        crate::configuration::canonical_mcu(text(&project["target"]["mcu"])) == "STM32H745"
            && !super::foc_policy::shared_memory_enabled(project)
            && !crate::deployment::inspect(project).has_external_core()
            && std::iter::once(&project["execution"]["bootCore"])
                .chain(
                    ["hw-peripherals", "algo-current", "app-scheduler"]
                        .iter()
                        .map(|id| &project["execution"]["assignments"][*id]),
                )
                .any(|value| value == "cm4")
    }

    pub fn for_project(project: &Value) -> Result<Option<Self>, String> {
        if Self::requested(project) && project["memory"]["placementMode"] == "layers" {
            return Err("跨核控制请选择按内核分配 Flash 扇区".into());
        }
        Self::requested(project)
            .then(|| Self::parse(project))
            .transpose()
    }

    pub fn name(index: usize) -> &'static str {
        CORE_NAMES[index]
    }

    pub fn file_cores<'a>(&self, file: &Value, assignment: &'a str) -> Vec<&'a str> {
        match text(&file["distributedExecution"]) {
            "participants" => CORE_NAMES.to_vec(),
            "application" => vec![CORE_NAMES[self.application]],
            "communication" => vec![CORE_NAMES[self.communication.unwrap_or(self.application)]],
            _ => vec![assignment],
        }
    }

    pub fn parse(project: &Value) -> Result<Self, String> {
        if crate::configuration::canonical_mcu(text(&project["target"]["mcu"])) != "STM32H745" {
            return Err("双核控制入口需要 STM32H745 平台".into());
        }
        if super::foc_policy::shared_memory_enabled(project)
            || crate::deployment::inspect(project).has_external_core()
        {
            return Err("存在外部保留内核时不能启用跨核控制入口".into());
        }
        let assignments = &project["execution"]["assignments"];
        let hardware = core(&assignments["hw-peripherals"])?;
        let algorithm = core(&assignments["algo-current"])?;
        let application = core(&assignments["app-scheduler"])?;
        for module in array(&crate::configuration::catalog()["modules"]) {
            let id = text(&module["id"]);
            if id == "app-communication" {
                continue;
            }
            let owner = match text(&module["layer"]) {
                "hw" => hardware,
                "algo" => algorithm,
                "app" => application,
                _ => continue,
            };
            if core(&assignments[id])? != owner {
                return Err(format!(
                    "{} 层内部的 {id} 需要与该层使用相同运行核",
                    text(&module["layer"])
                ));
            }
        }
        let coordinator = core(&project["execution"]["bootCore"])?;
        let communication = if super::foc_policy::ethercat_enabled(project) {
            Some(core(&assignments["app-communication"])?)
        } else {
            None
        };
        let ipc = &project["execution"]["ipc"];
        if ipc["transport"] != "shared_memory" || ipc["cachePolicy"] != "noncacheable" {
            return Err("双核控制入口需要非缓存共享内存".into());
        }
        if !matches!(text(&ipc["notification"]), "hsem" | "polling")
            || hardware != algorithm && ipc["notification"] != "hsem"
        {
            return Err("跨核电流采样需要 HSEM 中断通知".into());
        }
        let shared_address = integer(&ipc["sharedAddress"], "共享 RAM 地址")?;
        let bytes = ipc["sharedSizeKiB"].as_f64().ok_or("请填写共享 RAM 容量")? * 1024.0;
        if !bytes.is_finite()
            || bytes.fract() != 0.0
            || !(f64::from(SHARED_CAPACITY)..=65536.0).contains(&bytes)
        {
            return Err("控制通道至少需要 16 KiB 共享 RAM".into());
        }
        let shared_bytes = bytes as u32;
        let end = shared_address
            .checked_add(shared_bytes)
            .ok_or("共享 RAM 地址溢出")?;
        if shared_address % 32 != 0
            || !shared_bytes.is_multiple_of(32)
            || ![
                (0x30000000, 0x30020000),
                (0x30020000, 0x30040000),
                (0x30040000, 0x30048000),
                (0x38000000, 0x38010000),
            ]
            .iter()
            .any(|(start, limit)| shared_address >= *start && end <= *limit)
        {
            return Err("共享区必须按 32 字节对齐并位于同一块共享 SRAM 内".into());
        }
        let cm4_ram = if shared_address < 0x30020000 && end > 0x30000000 {
            0x30020000
        } else {
            0x30000000
        };
        let flash = super::flash::resolve(project)?;
        let image_address = [
            integer(&flash["cm7"]["address"], "CM7 镜像地址")?,
            integer(&flash["cm4"]["address"], "CM4 镜像地址")?,
        ];
        let mut roles = [0; 2];
        roles[hardware] |= 1;
        roles[algorithm] |= 2;
        roles[application] |= 4;
        if let Some(communication) = communication {
            roles[communication] |= 8;
        }
        Ok(Self {
            hardware,
            algorithm,
            application,
            coordinator,
            communication,
            roles,
            shared_address,
            shared_bytes,
            cm4_ram,
            image_address,
        })
    }

    pub fn report(&self) -> Value {
        json!({"format":"abd-core-deployment/1","artifactKind":"core-entry-sources",
            "firmwareReady":false,"hardwareVerified":false,"participants":3,
            "coordinator":CORE_NAMES[self.coordinator],"roles":self.roles,
            "hardware":CORE_NAMES[self.hardware],"algorithm":CORE_NAMES[self.algorithm],
            "application":CORE_NAMES[self.application],
            "communication":self.communication.map(|index|CORE_NAMES[index]),
            "shared":{"address":self.shared_address,"bytes":self.shared_bytes,"usedBytes":11404,
                      "cacheable":false,"section":".core_shared","zeroedByStartup":false},
            "cm4PrivateRam":{"address":self.cm4_ram,"bytes":131008,"identityAddress":self.cm4_ram+131008},
            "currentNotificationChannel":31,
            "pending":["complete firmware compilation","hardware validation"]})
    }

    pub fn source(&self, index: usize, configuration: &Value) -> Result<String, String> {
        if index >= 2 {
            return Err("运行核编号无效".into());
        }
        let hardware = self.hardware == index;
        let algorithm = self.algorithm == index;
        let application = self.application == index;
        let communication = self.communication == Some(index) && !application;
        let remote_current = self.hardware != self.algorithm;
        let remote_algorithms = self.application != self.algorithm;
        let budget = integer(&configuration["control_budget_us"], "电流运算预算")?;
        let foc_budget = configuration["foc_budget_us"].as_u64().unwrap_or(0);
        let foc_max_overruns = configuration["foc_max_overruns"]
            .as_u64()
            .unwrap_or(3)
            .max(1);
        let enabled_mask = configuration["fault_enabled_mask"].as_u64().unwrap_or(0);
        let warning_mask = configuration["fault_warning_mask"].as_u64().unwrap_or(0)
            | ((!enabled_mask) & (1u64 << 17));
        let brake_mask = configuration["fault_brake_mask"].as_u64().unwrap_or(0);
        let sample_period = integer(&configuration["sample_period_us"], "采样周期")?;
        let periods = array(&configuration["task_period_us"])
            .iter()
            .map(|value| integer(value, "调度周期"))
            .collect::<Result<Vec<_>, _>>()?;
        if periods.len() != crate::schedule::BACKGROUND_TASKS.len() + 1
            || periods
                .iter()
                .any(|period| *period == 0 || *period >= 0x80000000)
            || budget == 0
            || budget >= 0x80000000
            || sample_period == 0
        {
            return Err("控制入口缺少有效调度频率".into());
        }
        let reference_timeout = (*periods.iter().min().unwrap())
            .max(sample_period)
            .checked_mul(4)
            .filter(|value| *value < 0x80000000)
            .ok_or("给定有效期溢出")?;
        let sample_timeout = sample_period
            .checked_mul(4)
            .filter(|value| *value < 0x80000000)
            .ok_or("采样有效期溢出")?;
        let algorithm_timeout = (periods[3] / 4).max(1);
        let mut source = String::from(
            "#include \"core_entry.h\"\n#include \"platform_startup.h\"\n#include \"platform_ram.h\"\n#include \"stm32h7xx_hal.h\"\n",
        );
        if self.communication.is_some() {
            source += "#include \"variable_monitor_runtime.h\"\n";
        }
        if hardware {
            source += "#include \"hardware_runtime.h\"\n";
        }
        if algorithm {
            source += "#include \"current_runtime.h\"\n";
        }
        if remote_current && (hardware || algorithm) {
            source += "#include \"core_interrupt.h\"\n";
        }
        if application {
            source += "#include \"application_runtime.h\"\n#include \"algorithm_exchange.h\"\n#include \"flash_storage.h\"\n";
        }
        if communication {
            source += "#include \"ethercat_task.h\"\n";
        }
        if algorithm && remote_algorithms {
            source +=
                "#include \"torque_processing.h\"\nstatic CoreCallService algorithm_service;\n";
        }
        if hardware && remote_current {
            source += "static void notify_current(void *context) { (void)context; (void)core_interrupt_notify(31); }\n";
        }
        if application {
            source += "static int flash_acquire(void *context) { (void)context; const int acquired = core_maintenance_acquire(&core_entry_maintenance, platform_time_us()); if (acquired == 1) application_runtime_prepare_storage(); return acquired; }\nstatic void flash_release(void *context) { (void)context; core_maintenance_release(&core_entry_maintenance); }\n";
        }
        source += "static void stop(void *context, CoreSessionError error) { (void)context; (void)error;\n";
        if hardware {
            source += "hardware_runtime_stop();\n";
        }
        if algorithm && remote_current {
            source += "core_interrupt_stop();\n";
        }
        if algorithm {
            source += "current_runtime_stop();\n";
        }
        source += "}\nstatic bool recover(uint32_t *frame) {\n";
        source += if application {
            "return frame ? flash_storage_fault(frame) : flash_storage_nmi(); }\n"
        } else {
            "(void)frame; return false; }\n"
        };
        source += "static bool quiesce(void *context) { (void)context; return true; }\n";
        source += "static bool reset(void *context, uint32_t session) { (void)context; current_transport_init(&core_shared.current, session); hardware_transport_init(&core_shared.hardware, session); core_call_transport_init(&core_shared.algorithms, session); core_maintenance_transport_init(&core_shared.maintenance, session); return true; }\n";
        source += "static bool initialize(void *context, uint32_t session) { (void)context; (void)session;\n";
        if application {
            source += &format!(
                "if (!algorithm_exchange_init({}, {algorithm_timeout}u, platform_time_us, 0, 0)) return false;\n",
                if remote_algorithms {
                    "&core_shared.algorithms"
                } else {
                    "0"
                }
            );
            source += "FlashStorage storage = flash_storage_open(0); storage.acquire = flash_acquire; storage.release = flash_release;\n";
            source += &format!(
                "if (!application_runtime_init(&core_shared.current, &core_shared.hardware, storage, session, {sample_timeout}u, {reference_timeout}u, platform_time_us, {}, {})) return false;\n",
                if hardware {
                    "hardware_runtime_temperature_poll"
                } else {
                    "0"
                },
                if hardware {
                    "hardware_runtime_communication_poll"
                } else {
                    "0"
                }
            );
            if algorithm || hardware {
                source += "const DriveConfig *boot_config = application_runtime_config();\n";
            }
        }
        if algorithm {
            if application {
                source += "const CurrentRuntimeOverrides current_overrides = { .adc_current_scale_a = {boot_config->adc_current_scale_a[0], boot_config->adc_current_scale_a[1], boot_config->adc_current_scale_a[2]}, .offset_samples = boot_config->offset_samples, .sample_period_us = boot_config->sample_period_us, .current_divider = boot_config->current_divider, .control_interval_limit_us = boot_config->control_interval_limit_us, .foc_max_overruns = boot_config->foc_max_overruns, .adc_offset_tolerance = boot_config->adc_offset_tolerance, .adc_rail = boot_config->adc_rail, .deadtime_fraction = boot_config->deadtime_fraction };\n";
                source += "if (!current_runtime_init(&core_shared.current, boot_config->control_budget_us, boot_config->control_budget_us, platform_time_us, &current_overrides)) return false;\n";
            } else {
                source += &format!(
                    "if (!current_runtime_init(&core_shared.current, {budget}u, {budget}u, platform_time_us, 0)) return false;\n"
                );
            }
            if remote_current {
                source +=
                    "if (!core_interrupt_start(31, current_runtime_notify, 0)) return false;\n";
            }
            if remote_algorithms {
                source += &format!(
                    "if (!core_call_service_init(&algorithm_service, &core_shared.algorithms, {algorithm_timeout}u, platform_time_us, torque_processing_execute, 0)) return false;\n"
                );
            }
        }
        if hardware {
            if application {
                source +=
                    &format!("uint32_t effective_reference_timeout_us = {reference_timeout}u;\n");
                source += "uint32_t min_bg = boot_config->task_period_us[0]; for (unsigned i = 1; i < TASK_COUNT; ++i) if (boot_config->task_period_us[i] && boot_config->task_period_us[i] < min_bg) min_bg = boot_config->task_period_us[i]; const uint64_t bg_t = (uint64_t)min_bg * 4u; const uint64_t sm_t = (uint64_t)boot_config->sample_period_us * 4u; const uint64_t ref_t = bg_t > sm_t ? bg_t : sm_t; if (min_bg && ref_t && ref_t < 0x80000000u) effective_reference_timeout_us = (uint32_t)ref_t;\n";
                source += "const HardwareRuntimeConfig hardware = { .control_budget_us = boot_config->control_budget_us, .encoder_model = boot_config->encoder_model, .encoder_baud = boot_config->encoder_baud, .encoder_motor_bits = boot_config->encoder_motor_bits, .encoder_output_bits = boot_config->encoder_output_bits, .torque_baud = boot_config->torque_sensor_baud, .torque_model = boot_config->torque_sensor_model, .motor_ntc_model = boot_config->motor_ntc_model, .board_ntc_model = boot_config->board_ntc_model, .motor_ntc_divider_ohm = boot_config->motor_ntc_divider_ohm, .board_bus_scale = boot_config->board_bus_scale, .board_terminal_scale = boot_config->board_terminal_scale, .board_hardware_profile = boot_config->board_hardware_profile, .pwm_hz = boot_config->board_pwm_hz, .deadtime_ns = boot_config->board_deadtime_ns, .adc_bits = boot_config->board_adc_bits, .adc_trigger_divider = boot_config->board_adc_trigger_divider, .pwm_timer = boot_config->board_pwm_timer, .board_pwm_pins = {boot_config->board_pwm_pins[0], boot_config->board_pwm_pins[1], boot_config->board_pwm_pins[2], boot_config->board_pwm_pins[3], boot_config->board_pwm_pins[4], boot_config->board_pwm_pins[5]}, .duty_min = boot_config->modulation.duty_min, .duty_max = boot_config->modulation.duty_max, .board_amp_gain = boot_config->board_amp_gain, .board_adc_pins = {boot_config->board_adc_pins[0], boot_config->board_adc_pins[1], boot_config->board_adc_pins[2], boot_config->board_adc_pins[3], boot_config->board_adc_pins[4], boot_config->board_adc_pins[5]}, .board_terminal_adc_pins = {boot_config->board_terminal_adc_pins[0], boot_config->board_terminal_adc_pins[1], boot_config->board_terminal_adc_pins[2]}, .gate_driver_override = boot_config->gate_driver_configurable, .gate_driver_model = boot_config->gate_driver_model, .gate_driver_enable_pin = boot_config->gate_driver_enable_pin, .gate_driver_enable_level = boot_config->gate_driver_enable_level, .gate_driver_spi_instance = boot_config->gate_driver_spi_instance, .gate_driver_spi_sck = boot_config->gate_driver_spi_sck, .gate_driver_spi_nss = boot_config->gate_driver_spi_nss, .gate_driver_spi_mosi = boot_config->gate_driver_spi_mosi, .gate_driver_spi_miso = boot_config->gate_driver_spi_miso, .gate_driver_source_high_ma = boot_config->gate_driver_source_high_ma, .gate_driver_sink_high_ma = boot_config->gate_driver_sink_high_ma, .gate_driver_source_low_ma = boot_config->gate_driver_source_low_ma, .gate_driver_sink_low_ma = boot_config->gate_driver_sink_low_ma, .gate_driver_deadtime_ns = boot_config->gate_driver_deadtime_ns, .gate_driver_vds_mv = boot_config->gate_driver_vds_mv, .gate_driver_deglitch_us = boot_config->gate_driver_deglitch_us, .encoder_uart_instance = boot_config->encoder_uart_instance, .encoder_uart_tx = boot_config->encoder_uart_tx, .encoder_uart_rx = boot_config->encoder_uart_rx, .encoder_uart_de = boot_config->encoder_uart_de, .torque_uart_instance = boot_config->torque_uart_instance, .torque_uart_tx = boot_config->torque_uart_tx, .torque_uart_rx = boot_config->torque_uart_rx, .torque_uart_de = boot_config->torque_uart_de, .motor_fresh_timeout_us = boot_config->motor_fresh_timeout_us, .output_fresh_timeout_us = boot_config->output_fresh_timeout_us, .checksum_failure_us = boot_config->checksum_failure_us, .torque_fresh_us = boot_config->torque_fresh_us, .torque_checksum_us = boot_config->torque_checksum_us, .encoder_query_us = boot_config->detection_limits.encoder_query_us, .encoder_tx_us = boot_config->detection_limits.encoder_tx_us, .encoder_single_us = boot_config->detection_limits.encoder_single_us, .encoder_both_us = boot_config->detection_limits.encoder_both_us, .reference_timeout_us = effective_reference_timeout_us, .foc_budget_us = boot_config->foc_budget_us, .foc_max_overruns = boot_config->foc_max_overruns, .fault_warning_mask = boot_config->fault_warning_mask | (~boot_config->fault_enabled_mask & FAULT_TIMING), .fault_brake_mask = boot_config->fault_brake_mask, .encoder_enabled = boot_config->angle_source == ANGLE_ENCODER || (boot_config->angle_source == ANGLE_SENSORLESS && boot_config->encoder_model != 0) };\n";
            } else {
                let encoder = match configuration["angle_source"].as_u64() {
                    Some(0) => false,
                    Some(1) => true,
                    _ => return Err("电角度来源无效".into()),
                };
                source += &format!(
                    "const HardwareRuntimeConfig hardware = {{ .control_budget_us={budget}u, .reference_timeout_us={reference_timeout}u, .foc_budget_us={foc_budget}u, .foc_max_overruns={foc_max_overruns}u, .fault_warning_mask={warning_mask}u, .fault_brake_mask={brake_mask}u, .encoder_enabled={} }};\n",
                    if encoder { "true" } else { "false" }
                );
            }
            source += &format!(
                "if (!hardware_runtime_init(&core_shared.current, &core_shared.hardware, &hardware, {}, 0)) return false;\n",
                if remote_current {
                    "notify_current"
                } else {
                    "current_runtime_notify"
                }
            );
            if !remote_current {
                source += "if (!hardware_runtime_set_current_executor(current_runtime_execute)) return false;\n";
                source += "if (!hardware_runtime_set_current_direct(current_runtime_execute_direct, current_runtime_sample())) return false;\n";
                if application {
                    source += "if (!hardware_runtime_enable_direct_feedback()) return false;\n";
                    source += "if (!application_runtime_set_feedback_reader(hardware_runtime_read_feedback)) return false;\n";
                }
            }
        }
        if communication {
            source += "ethercat_task_init();\n";
        }
        source += "return core_maintenance_init(&core_entry_maintenance, &core_shared.maintenance, project_core_entry.core, project_core_entry.application, 3, session, 100000, 5000000, &project_core_entry.maintenance); }\nstatic bool start(void *context) { (void)context; ";
        source += match (hardware, application) {
            (true, true) => {
                "if (!hardware_runtime_start()) return false; application_runtime_refresh_clock(); return true; }\n"
            }
            (true, false) => "return hardware_runtime_start(); }\n",
            (false, true) => "application_runtime_refresh_clock(); return true; }\n",
            (false, false) => "return true; }\n",
        };
        source += "static void poll(void *context) { (void)context;\n";
        if algorithm && remote_algorithms {
            source += "core_call_service_poll(&algorithm_service);\n";
        }
        if hardware {
            source += "hardware_runtime_poll();\n";
            if !application {
                source += "hardware_runtime_temperature_poll();\n";
            }
        }
        if application {
            source += "application_runtime_poll();\n";
        }
        if communication {
            source += "ethercat_task_poll();\n";
        }
        if self.communication.is_some() {
            source += &format!("variable_monitor_poll({index}, platform_time_us());\n");
        }
        source += "}\nstatic bool pause_maintenance(void *context) { stop(context, CORE_SESSION_OK); return true; }\nstatic bool prepare_resume(void *context) { (void)context;\n";
        if algorithm {
            source += "if (!current_runtime_resume()) return false;\n";
            if remote_current {
                source +=
                    "if (!core_interrupt_start(31, current_runtime_notify, 0)) return false;\n";
            }
        }
        if application {
            source += "application_runtime_resume();\n";
        }
        source += "return true; }\nstatic bool resume_maintenance(void *context) { (void)context; if (!core_session_resume(&core_entry_runtime.session, platform_time_us())) return false;\n";
        source += if hardware {
            "return hardware_runtime_start(); }\n"
        } else {
            "return true; }\n"
        };
        source += "static void maintain(void) { IWDG1->KR = 0xaaaau;\n";
        if application {
            source += "application_runtime_maintenance();\n";
        }
        source += "}\nstatic bool prepare(void) {\n";
        source += &format!(
            "HAL_RCCEx_EnableBootCore({});\n",
            if index == 0 {
                "RCC_BOOT_C2"
            } else {
                "RCC_BOOT_C1"
            }
        );
        if index == self.coordinator {
            source += "if (!platform_startup(true)) return false;\n";
        } else {
            source += "unsigned attempt = 0; while (!platform_startup(false)) if (++attempt >= 16000000u) return false;\n";
        }
        if hardware {
            source += "if (!hardware_runtime_prepare()) return false;\n";
        }
        source += "platform_ram_init(); return true; }\n";
        source += &format!(
            "const CoreEntryConfig project_core_entry = {{ .session={{.participants=3, .roles={{{}, {}}}, .startup_timeout_us=5000000, .heartbeat_period_us=1000, .heartbeat_timeout_us=10000}}, .operations={{.stop=stop,.quiesce=quiesce,.reset=reset,.initialize=initialize,.start=start,.poll=poll,.clock_us=platform_time_us}}, .maintenance={{.pause=pause_maintenance,.prepare_resume=prepare_resume,.resume=resume_maintenance,.park=platform_core_park}}, .maintain=maintain, .prepare=prepare, .recover=recover, .core={index}, .application={}, .image_address={}u, .coordinator={} }};\n",
            self.roles[0],
            self.roles[1],
            self.application,
            self.image_address[index],
            if index == self.coordinator {
                "true"
            } else {
                "false"
            }
        );
        Ok(source)
    }

    pub fn linker(&self, source: &str, extension: &str, index: usize) -> Result<String, String> {
        if index >= 2 {
            return Err("链接核编号无效".into());
        }
        let mut source = source.to_owned();
        if extension == "ld" {
            if index == 1 {
                source = source.replace(
                    "ORIGIN = 0x30000000, LENGTH = 128K",
                    &format!("ORIGIN = 0x{:08X}, LENGTH = 0x1FC00", self.cm4_ram),
                );
                source = source.replacen(
                    "\n}",
                    &format!(
                        "\n  MAILBOX (rw) : ORIGIN = 0x{:08X}, LENGTH = 256\n  SDO_MAILBOX (rw) : ORIGIN = 0x{:08X}, LENGTH = 512\n  IDENTITY (rw) : ORIGIN = 0x{:08X}, LENGTH = 64\n}}",
                        self.cm4_ram + 0x1FC00,
                        self.cm4_ram + 0x1FD00,
                        self.cm4_ram + 0x1FFC0
                    ),
                    1,
                );
                source = source.replace("  .heap (NOLOAD)","  .identity (NOLOAD) : { KEEP(*(.identity)) } > IDENTITY\n  .host_mailbox (NOLOAD) : { KEEP(*(.host_mailbox)) } > MAILBOX\n  .sdo_mailbox (NOLOAD) : { KEEP(*(.sdo_mailbox)) } > SDO_MAILBOX\n  .heap (NOLOAD)");
                source = source.replace(
                    "  /DISCARD/",
                    "  ASSERT(SIZEOF(.identity) == 64, \"identity ABI changed\")\n  /DISCARD/",
                );
            }
            for name in ["host_mailbox", "sdo_mailbox"] {
                source = source
                    .lines()
                    .filter(|line| !line.contains(&format!("ASSERT(SIZEOF(.{name})")))
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n";
            }
            source = source.replacen(
                "\n}",
                &format!(
                    "\n  CORE_SHARED (rw) : ORIGIN = 0x{:08X}, LENGTH = {}\n}}",
                    self.shared_address, self.shared_bytes
                ),
                1,
            );
            source = source.replace("  /DISCARD/",&format!("  .core_shared (NOLOAD) : {{ KEEP(*(.core_shared)) }} > CORE_SHARED\n  ASSERT(SIZEOF(.core_shared) == 11404, \"shared control ABI changed\")\n  ASSERT(SIZEOF(.host_mailbox) == {}, \"host owner mismatch\")\n  ASSERT(SIZEOF(.sdo_mailbox) == {}, \"sdo owner mismatch\")\n  /DISCARD/",if self.application==index {256}else{0},if self.application==index {512}else{0}));
            if index == 1 {
                for region in ["IDENTITY", "MAILBOX", "SDO_MAILBOX", "CORE_SHARED"] {
                    source =
                        source.replace(&format!("> {region}\n"), &format!("> {region} :NONE\n"));
                }
            }
        } else if extension == "sct" {
            if index == 1 {
                source = source.replace(
                    "RW_RAM 0x30000000 0x00020000",
                    &format!("RW_RAM 0x{:08X} 0x1FC00", self.cm4_ram),
                );
                source = source.replace(
                    "  RW_RAM",
                    &format!(
                        "  RW_MAILBOX 0x{:08X} UNINIT 0x100 {{ *(.bss.host_mailbox) }}\n  RW_SDO_MAILBOX 0x{:08X} UNINIT 0x200 {{ *(.bss.sdo_mailbox) }}\n  RW_IDENTITY 0x{:08X} UNINIT 0x40 {{ *(.bss.identity) }}\n  RW_RAM",
                        self.cm4_ram + 0x1FC00,
                        self.cm4_ram + 0x1FD00,
                        self.cm4_ram + 0x1FFC0
                    ),
                );
            }
            if self.application != index {
                source = source
                    .lines()
                    .filter(|line| !line.contains("RW_MAILBOX") && !line.contains("RW_SDO_MAILBOX"))
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n";
            }
            source = source.replace(
                "  RW_RAM",
                &format!(
                    "  RW_CORE_SHARED 0x{:08X} UNINIT {} {{ *(.bss.core_shared) }}\n  RW_RAM",
                    self.shared_address, self.shared_bytes
                ),
            );
        } else {
            return Err("未知链接脚本格式".into());
        }
        Ok(source)
    }

    pub fn write(
        &self,
        output: &Path,
        library: &Path,
        configuration: &Value,
    ) -> Result<(), String> {
        std::fs::create_dir_all(output).map_err(|e| e.to_string())?;
        for (input, filename) in [
            (
                "s4_application/scheduler/composition/main_distributed.inc",
                "core_main.c",
            ),
            (
                "s2_hardware/board/platform/stm32h7/composition/platform_reset_distributed.inc",
                "core_reset.c",
            ),
        ] {
            std::fs::copy(library.join("firmware").join(input), output.join(filename))
                .map_err(|e| e.to_string())?;
        }
        for (index, name) in CORE_NAMES.iter().enumerate() {
            std::fs::write(
                output.join(format!("core_entry_{name}.c")),
                self.source(index, configuration)?,
            )
            .map_err(|e| e.to_string())?;
            for extension in ["ld", "sct"] {
                let input = std::fs::read_to_string(library.join(format!(
                    "firmware/s2_hardware/board/platform/stm32h7/{name}.{extension}"
                )))
                .map_err(|e| e.to_string())?;
                std::fs::write(
                    output.join(format!("{name}.{extension}")),
                    self.linker(&input, extension, index)?,
                )
                .map_err(|e| e.to_string())?;
            }
        }
        std::fs::write(
            output.join("deployment.json"),
            serde_json::to_vec_pretty(&self.report()).unwrap(),
        )
        .map_err(|e| e.to_string())
    }
}
