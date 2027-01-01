use super::{segment_view, step_index};
use serde_json::Value;

pub fn stage_description(wf: &Value, full: &Value) -> String {
    if let Some(status) = segment_view(wf).and_then(|v| v.status) {
        return status.to_owned();
    }
    let spec = &wf["progressView"];
    let id = wf["id"].as_str().unwrap_or_default();
    let stage = wf["stage"].as_u64().unwrap_or_default();
    let pct = wf["progressPct"].as_f64().unwrap_or_default();
    let ceiling = if id == "friction_id" {
        full["sdoEntries"]
            .as_array()
            .and_then(|entries| entries.iter().find(|v| v["id"] == "sdo.9302"))
            .and_then(|v| v["activeValue"].as_f64().or_else(|| v["value"].as_f64()))
    } else {
        None
    };
    if id == "friction_id"
        && let Some(choice) = wf["activeVariant"].as_str().filter(|v| !v.is_empty())
    {
        let (target, local) = if choice == "all" {
            let tenths = (pct * 10.).round().max(0.) as usize;
            let point = ((tenths * 3 + 2) / 1000).min(2);
            let local = (pct * 3. - point as f64 * 100.).clamp(0., 100.);
            (30 + 20 * point, local)
        } else {
            (choice.parse().unwrap_or_default(), pct)
        };
        if let Some(text) = stage_detail(id, spec, stage, local, ceiling) {
            let measured = full["txpdoValues"]["motor_temp_c"]
                .as_f64()
                .filter(|v| v.is_finite())
                .map(|t| format!("绕组 {t:.1} °C / "))
                .unwrap_or_default();
            return format!("{measured}{target} °C · {text}");
        }
    }
    if let Some(text) = stage_detail(id, spec, stage, pct, ceiling) {
        return text;
    }
    if stage == 0 && wf["feedbackSeen"] == false {
        return "等待设备响应".into();
    }
    spec["labels"]
        .as_array()
        .and_then(|labels| labels.get(step_index(spec, stage)))
        .and_then(Value::as_str)
        .unwrap_or("进行中")
        .to_owned()
}

fn stage_detail(
    id: &str,
    spec: &Value,
    stage: u64,
    pct: f64,
    ceiling: Option<f64>,
) -> Option<String> {
    let direction = |index: usize| {
        if index.is_multiple_of(2) {
            "正向"
        } else {
            "反向"
        }
    };
    let index = |total: usize| (pct * total as f64 / 100.).round() as usize;
    match id {
        "friction_id" => {
            let velocitys = spec["levelsRadS"].as_array()?;
            let n = velocitys
                .iter()
                .filter_map(Value::as_f64)
                .take_while(|velocity| *velocity <= ceiling.unwrap_or(5.) + 1e-6)
                .count();
            if n < 3 {
                return None;
            }
            let preload = spec["preloadTrials"].as_u64().unwrap_or(0) as usize;
            let tick = index(7 + preload + n * 4);
            if tick < preload && matches!(stage, 83 | 84) {
                return Some(format!("{}预动作 · 释放初始预载", direction(tick)));
            }
            let k = tick.saturating_sub(preload);
            match stage {
                83 if k == 6 => Some("静摩擦启动测试完成, 等待静止".into()),
                83 | 84 => Some(format!(
                    "{}静摩擦启动 · 第 {}/3 次 · {}",
                    direction(k),
                    k / 2 + 1,
                    if stage == 83 {
                        "等待静止"
                    } else {
                        "升流与回弹检测"
                    }
                )),
                81 | 82 if k >= 6 && k < 6 + 4 * n => {
                    let sample = k - 6;
                    let level = sample / 2 % n;
                    let action = if stage == 81 {
                        "调速稳速"
                    } else {
                        "采集电流"
                    };
                    Some(format!(
                        "第 {}/2 轮 · 第 {}/{} 档 · {} {:.2} rad/s · {action}",
                        sample / (2 * n) + 1,
                        level + 1,
                        n,
                        direction(sample),
                        velocitys[level].as_f64()?
                    ))
                }
                96 => Some("确认静止和温度反馈".into()),
                97 => Some("旋转预热".into()),
                98 => Some("等待绕组温度稳定".into()),
                99 => Some("补充预热后继续测量".into()),
                100 => Some("停止通电, 等待停稳".into()),
                101 => Some("等待功率级退出".into()),
                86 | 88 => {
                    let fraction = if stage == 86 { pct } else { pct - 45. };
                    let label = if stage == 86 { "正向" } else { "反向" };
                    if fraction <= 0. {
                        Some(format!("齿槽辨识 · {label}加速, 等待稳速"))
                    } else {
                        Some(format!(
                            "齿槽辨识 · {label}整周采集 · {:.0}%",
                            (fraction * 2.5).min(100.)
                        ))
                    }
                }
                87 => Some("齿槽辨识 · 减速至静止, 准备反转".into()),
                89 => Some("齿槽辨识 · 反向采集完成, 等待静止".into()),
                90 => Some("齿槽辨识 · 合成 512 点零均值齿槽补偿表".into()),
                93 => Some("平滑减速, 等待静止".into()),
                85 => Some("拟合稳态与动态摩擦 (LuGre) 参数".into()),
                _ => None,
            }
        }
        "harmonic_reducer_torque_ripple" => match stage {
            1 | 3 => {
                let fraction = if stage == 1 { pct } else { pct - 45. };
                let label = if stage == 1 { "正向" } else { "反向" };
                if fraction <= 0. {
                    Some(format!("{label}加速, 等待稳速"))
                } else {
                    Some(format!(
                        "{label}整圈采集 · {:.0}%",
                        (fraction * 2.5).min(100.)
                    ))
                }
            }
            2 => Some("减速至静止, 准备反转".into()),
            4 => Some("反向采集完成, 等待静止".into()),
            5 => Some("联合拟合各阶力矩分量".into()),
            _ => None,
        },
        "load_torque_zero" => {
            let warm = spec["warmupCycles"].as_f64()? as usize;
            let pairs = spec["pairs"].as_f64()? as usize;
            let leg = index(2 * (warm + pairs));
            if stage == 1 && warm > 0 {
                return Some(format!("应力释放 · 第 {}/{} 次", leg / 2 + 1, warm));
            }
            let k = leg.saturating_sub(2 * warm);
            let action = match stage {
                2 => "移至回程起点",
                3 => "返回起始位置",
                4 => "关闭 PWM, 等待停稳",
                5 => "采集静态力矩",
                _ => return None,
            };
            if k >= 2 * pairs {
                return Some(format!("重复性复测 · {action}"));
            }
            Some(format!(
                "第 {}/{} 组 · {}回位 · {action}",
                k / 2 + 1,
                pairs,
                direction(k)
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn friction_progress_tracks_signed_pairs_across_both_sweeps() {
        let spec = json!({"preloadTrials":2, "levelsRadS":[0.02,0.05,0.1,0.2,0.5,1,2,3.5,5]});
        let detail =
            |stage, pct, limit| stage_detail("friction_id", &spec, stage, pct, Some(limit));
        assert!(detail(84, 0., 5.).unwrap().contains("正向预动作"));
        assert!(
            detail(84, 15.5, 5.)
                .unwrap()
                .contains("反向静摩擦启动 · 第 3/3 次")
        );
        assert!(
            detail(82, 21.6, 2.)
                .unwrap()
                .contains("第 1/7 档 · 正向 0.02")
        );
        assert!(
            detail(81, 94.5, 2.)
                .unwrap()
                .contains("第 2/2 轮 · 第 7/7 档 · 反向 2.00")
        );
        assert!(
            detail(82, 95.5, 5.)
                .unwrap()
                .contains("第 9/9 档 · 反向 5.00")
        );
        assert_eq!(detail(94, 100., 5.), None);
        assert_eq!(detail(0, 0., 5.), None);

        let full = json!({"txpdoValues":{"motor_temp_c":31.4}});
        for (pct, expected) in [(0.0, "30 °C"), (33.3, "50 °C"), (66.6, "70 °C")] {
            let wf = json!({
                "id":"friction_id",
                "activeVariant":"all",
                "stage":84,
                "progressPct":pct,
                "progressView":spec
            });
            let text = stage_description(&wf, &full);
            assert!(
                text.contains(expected) && text.contains("正向预动作"),
                "{text}"
            );
        }
    }

    #[test]
    fn ripple_and_zero_use_their_own_firmware_stages() {
        let spec = json!({"warmupCycles":3,"pairs":3});
        let label = |id, stage, pct| stage_detail(id, &spec, stage, pct, None).unwrap();
        assert_eq!(
            label("harmonic_reducer_torque_ripple", 3, 65.),
            "反向整圈采集 · 50%"
        );
        assert_eq!(label("load_torque_zero", 1, 41.6), "应力释放 · 第 3/3 次");
        assert_eq!(
            label("load_torque_zero", 5, 91.6),
            "第 3/3 组 · 反向回位 · 采集静态力矩"
        );
        assert!(label("load_torque_zero", 2, 99.9).starts_with("重复性复测"));
    }
}
