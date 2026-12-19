use crate::daemon::{ELECTRICAL_OFFSET, RtlinkDaemonState, WorkflowPhase};
use serde_json::{Value, json};

impl RtlinkDaemonState {
    pub(in crate::daemon) fn compute_status_summary(&self) -> Value {
        let sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u32;
        let (diagnostic_faults, mut warnings) = if self.connected {
            self.diagnostics.active_masks()
        } else {
            (0, 0)
        };
        let raw_fault =
            self.txpdo_values.get("fault_bits").copied().unwrap_or(0.0) as u32 | diagnostic_faults;
        if sw & 0x0080 != 0 {
            if sw & 0x4000 != 0 {
                warnings |= 1 << 19;
            }
            if sw & 0x8000 != 0 {
                warnings |= 1 << 20;
            }
        }
        let running = self
            .workflow_states
            .values()
            .any(|p| matches!(p, WorkflowPhase::Running { .. }));
        let pending = self
            .workflow_states
            .values()
            .any(|p| matches!(p, WorkflowPhase::PendingConfirm));
        let aligning = self.feedback_calibrating()
            || self.profile.workflows.iter().any(|wf| {
                wf["alignment"] == true
                    && wf["id"].as_str().is_some_and(|id| {
                        matches!(
                            self.workflow_states.get(id),
                            Some(WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm)
                        )
                    })
            });
        let fault = if !self.connected {
            0
        } else if aligning {
            raw_fault & !ELECTRICAL_OFFSET
        } else {
            raw_fault
        };
        let offset_only =
            aligning && (raw_fault == ELECTRICAL_OFFSET || self.feedback_calibrating());
        let state = if !self.connected {
            "disconnected"
        } else if fault != 0 || (sw & 0x0008 != 0 && !offset_only) {
            "fault"
        } else if warnings != 0 || sw & 0x0080 != 0 {
            "warning"
        } else if running || self.feedback_calibrating() {
            "calibrating"
        } else if pending {
            "pendingConfirmation"
        } else if sw & 0x0004 != 0 {
            "enabled"
        } else {
            "disabled"
        };
        let error = if self.connected && !(offset_only && fault == 0) {
            self.txpdo_values
                .get("error_code")
                .copied()
                .unwrap_or_default() as u16
        } else {
            0
        };
        json!({"state": state, "faultBits": fault, "warningBits": warnings, "errorCode": error})
    }
}
