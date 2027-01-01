use super::*;

pub(super) fn handle(
    state: &mut RtlinkDaemonState,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    match method {
        "sysid.set_params" => {
            if state.sysid_running() {
                return Err("扫频进行中无法修改辨识参数".into());
            }
            if let Some(patch) = params.as_object() {
                state.sysid.config.update_from_json(patch);
                state.sysid.revision = state.sysid.revision.wrapping_add(1);
            }
            state.record_sysid_prefs(params["fast"] == true);
            state.revision += 1;
            if params["fast"] == true {
                Ok(state.build_fast_state())
            } else {
                Ok(state.build_full_state())
            }
        }
        "sysid.capture_offset" => {
            if state.sysid_running() {
                return Err("扫频进行中无法修改偏置".into());
            }
            state.capture_sysid_offset()
        }
        "sysid.start" => {
            state.begin_sysid()?;
            let cfg = &state.sysid.config;
            let count = cfg.frequency_grid().len();
            state.push_log(
                "info",
                LogSource::SysId,
                format!(
                    "已启动系统辨识 ({} · {:.2}~{:.2} Hz · {} 个频点 · 单点 {:.2}s · 输入 {} → 输出 {})",
                    cfg.preset.label(),
                    cfg.start_hz,
                    cfg.end_hz,
                    count,
                    cfg.dwell_s,
                    cfg.input_signal,
                    cfg.output_signal
                ),
            );
            Ok(state.build_full_state())
        }
        "sysid.stop" => {
            if state.sysid_running() {
                state.stop_sysid(Some("已手动停止系统辨识扫频".into()));
                state.push_log("warn", LogSource::SysId, "已停止系统辨识扫频");
                state.revision += 1;
            }
            Ok(state.build_full_state())
        }
        "sysid.clear" => {
            if state.sysid_running() {
                return Err("请先停止扫频再清空结果".into());
            }
            state.sysid.clear();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sysid.pin_reference" => {
            let (date, clock) = format_local_wall_clock();
            let ts = format!("{date} {clock}");
            let label = params["label"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    format!(
                        "{} ({})",
                        state.sysid.config.preset.label(),
                        &clock[..8.min(clock.len())]
                    )
                });
            state.sysid.pin_reference(label.clone(), ts)?;
            state.push_log("info", LogSource::SysId, format!("已固定对比曲线: {label}"));
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sysid.clear_reference" => {
            state.sysid.clear_reference();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sysid.export_csv" => {
            let (csv, point_count) = {
                let points = if let Some(r) = &state.sysid.runner {
                    &r.points
                } else {
                    &state.sysid.points
                };
                if points.is_empty() {
                    return Err("暂无可导出的辨识数据".into());
                }
                (
                    rt_shared::sysid::export_csv(points, &state.sysid.config),
                    points.len(),
                )
            };
            let dir = state.device_root().join("exports");
            fs::create_dir_all(&dir).map_err(|e| format!("创建导出目录失败: {e}"))?;
            let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
            let file = dir.join(format!(
                "sysid_{}_{stamp}.csv",
                state.sysid.config.preset.as_str()
            ));
            fs::write(&file, csv.as_bytes()).map_err(|e| format!("写入 CSV 失败: {e}"))?;
            let path_str = file.display().to_string();
            state.sysid.last_csv_path = Some(path_str.clone());
            state.sysid.revision = state.sysid.revision.wrapping_add(1);
            state.push_log(
                "info",
                LogSource::SysId,
                format!("已导出频响 CSV ({point_count} 点): {path_str}"),
            );
            state.revision += 1;
            Ok(json!({
                "ok": true,
                "path": path_str,
                "points": point_count,
                "message": format!("已导出至 {path_str}"),
                "state": state.build_full_state()
            }))
        }
        _ => Err(format!("不支持的系统辨识操作: {method}")),
    }
}
