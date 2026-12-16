use super::*;

impl RtlinkDaemonState {
    pub(in crate::daemon) fn serialize_workflows(&self) -> Vec<Value> {
        let mut out = Vec::with_capacity(self.profile.workflows.len());
        for (idx, wf) in self.profile.workflows.iter().enumerate() {
            let wf_id = wf["id"].as_str().unwrap_or("");
            let phase = self
                .workflow_states
                .get(wf_id)
                .copied()
                .unwrap_or(WorkflowPhase::Idle);
            let ch_key = wf["completedChannel"]
                .as_str()
                .unwrap_or("txpdo.completed_calibrations")
                .trim_start_matches("txpdo.");
            let cal_bits = if self.connected {
                self.txpdo_values
                    .get(ch_key)
                    .copied()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map_or(0u32, |v| v.round() as u32)
            } else {
                0u32
            };
            let hw_calibrated = self.connected
                && wf["completedMask"]
                    .as_u64()
                    .and_then(|m| u32::try_from(m).ok())
                    .filter(|&m| m != 0)
                    .is_some_and(|mask| (cal_bits & mask) == mask);
            let active_var = self
                .workflow_active_variant
                .get(wf_id)
                .cloned()
                .unwrap_or_default();
            let mut active_var_label = String::new();
            let variants_out: Vec<Value> = wf["variants"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| {
                    let vid = v["id"].as_str().unwrap_or("");
                    let vlbl = v["label"].as_str().unwrap_or(vid);
                    if !active_var.is_empty() && vid == active_var {
                        active_var_label = vlbl.to_owned();
                    }
                    let v_done = self.connected
                        && v["completedMask"]
                            .as_u64()
                            .and_then(|m| u32::try_from(m).ok())
                            .filter(|&m| m != 0)
                            .is_some_and(|mask| (cal_bits & mask) == mask);
                    json!({
                        "id": vid,
                        "label": vlbl,
                        "calibrated": v_done
                    })
                })
                .collect();
            let calibrated = self.connected
                && !matches!(
                    phase,
                    WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm
                )
                && if variants_out.is_empty() {
                    hw_calibrated
                        || (wf["completedMask"].is_null()
                            && matches!(phase, WorkflowPhase::Committed))
                } else {
                    variants_out
                        .iter()
                        .all(|variant| variant["calibrated"] == true)
                };
            let (phase_str, progress_tenths, elapsed_seconds) = match phase {
                WorkflowPhase::Idle | WorkflowPhase::Committed => {
                    if calibrated {
                        ("committed", 1000, None)
                    } else {
                        ("idle", 0, None)
                    }
                }
                WorkflowPhase::Running {
                    started,
                    progress_tenths,
                    ..
                } => (
                    "running",
                    progress_tenths,
                    Some(started.elapsed().as_secs()),
                ),
                WorkflowPhase::PendingConfirm => ("pending_confirm", 1000, None),
            };
            let feedback_seen = matches!(
                phase,
                WorkflowPhase::Running {
                    feedback_seen: true,
                    ..
                }
            );
            let stage = if feedback_seen {
                self.txpdo_values
                    .get(workflow::state_channel(wf))
                    .copied()
                    .unwrap_or_default() as u8
            } else {
                0
            };
            let title = wf["title"].as_str().unwrap_or(wf_id);
            let action_lbl = wf["actionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("开始");
            let default_re_lbl = format!("重新{action_lbl}");
            let re_action_lbl = wf["reActionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_re_lbl);
            let default_done_lbl = format!("已{action_lbl}");
            let completed_lbl = wf["completedLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_done_lbl);
            let requires_confirm = workflow::requires_confirmation(wf);
            let scatter_len = self.workflow_scatter.get(wf_id).map_or(0, Vec::len);
            let mut row = json!({
                "step": idx + 1,
                "id": wf_id,
                "title": title,
                "subtitle": wf["subtitle"].as_str().unwrap_or(""),
                "actionLabel": action_lbl,
                "openScopeTab": wf["onStart"]["openScopeTab"],
                "progressView": wf["progressView"],
                "reActionLabel": re_action_lbl,
                "completedLabel": completed_lbl,
                "phase": phase_str,
                "calibrated": calibrated,
                "activeVariant": active_var,
                "activeVariantLabel": active_var_label,
                "progressPct": f64::from(progress_tenths) / 10.,
                "elapsedSeconds": elapsed_seconds,
                "feedbackSeen": feedback_seen,
                "stage": stage,
                "scatterCount": scatter_len,
                "requiresConfirm": requires_confirm,
                "confirmLabel": requires_confirm.then(|| wf["onConfirm"]["label"].as_str().unwrap_or("写入")),
                "discardLabel": wf["onDiscard"]["label"].as_str().unwrap_or("放弃")
            });
            row["variants"] = Value::Array(variants_out);
            out.push(row);
        }
        out
    }
}
