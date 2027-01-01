use crate::daemon::{RtlinkDaemonState, WorkflowPhase};
use rt_shared::drive_error::{
    DEFAULT_INVERTER_TEMP_SLOT, DEFAULT_MOTOR_TEMP_SLOT, FAULT_WORD_COUNT, words_any,
    words_clear_slot, words_only_slot, words_set_slot,
};
use serde_json::{Value, json};

impl RtlinkDaemonState {
    pub(in crate::daemon) fn is_aligning_calibration(&self) -> bool {
        if self.tchl_active.is_some()
            || self.huayan_active.is_some()
            || self.yita_active.is_some()
            || self.fsa_active.is_some()
            || self.canopen_active.is_some()
        {
            return false;
        }
        self.feedback_calibrating()
            || self.profile.workflows.iter().any(|wf| {
                wf["alignment"] == true
                    && wf["id"].as_str().is_some_and(|id| {
                        matches!(
                            self.workflow_states.get(id),
                            Some(WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm)
                        )
                    })
            })
    }

    pub(in crate::daemon) fn compute_status_summary(&self) -> Value {
        if let Some(dev) = &self.external_device {
            return dev.status_summary();
        }
        if !self.connected && self.transport == "serial" {
            return crate::daemon::external_device::preview_for(&self.serial_settings)
                .status_summary;
        }
        let sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u32;
        let (raw_fault, mut warnings) = self.effective_fault_and_warning_masks();
        if self.tchl_active.is_none()
            && self.huayan_active.is_none()
            && self.yita_active.is_none()
            && self.fsa_active.is_none()
            && self.canopen_active.is_none()
            && sw & 0x0080 != 0
        {
            if sw & 0x4000 != 0 {
                let slot = self.fault_slot("motor_overtemperature", DEFAULT_MOTOR_TEMP_SLOT);
                words_set_slot(&mut warnings, slot);
            }
            if sw & 0x8000 != 0 {
                let slot = self.fault_slot("inverter_overtemperature", DEFAULT_INVERTER_TEMP_SLOT);
                words_set_slot(&mut warnings, slot);
            }
        }
        let electrical_offset = self.electrical_offset_slot();
        let running = self
            .workflow_states
            .values()
            .any(|p| matches!(p, WorkflowPhase::Running { .. }));
        let pending = self
            .workflow_states
            .values()
            .any(|p| matches!(p, WorkflowPhase::PendingConfirm));
        let aligning = self.is_aligning_calibration();
        let fault = if !self.connected {
            [0; FAULT_WORD_COUNT]
        } else if aligning {
            let mut filtered = raw_fault;
            words_clear_slot(&mut filtered, electrical_offset);
            filtered
        } else {
            raw_fault
        };
        let offset_only = aligning
            && (words_only_slot(&raw_fault, electrical_offset)
                || self.feedback_calibrating()
                || (self.connected
                    && !words_any(&raw_fault)
                    && words_only_slot(&self.diagnostics.active_masks().0, electrical_offset)));
        let has_fault = words_any(&fault);
        let has_warning = words_any(&warnings);
        let state = if !self.connected {
            "disconnected"
        } else if has_fault || (sw & 0x0008 != 0 && !offset_only) {
            "fault"
        } else if has_warning || sw & 0x0080 != 0 {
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
        let error = if self.connected && !(offset_only && !has_fault) {
            self.txpdo_values
                .get("error_code")
                .copied()
                .unwrap_or_default() as u16
        } else {
            0
        };
        json!({
            "state": state,
            "faultBits": fault[0],
            "warningBits": warnings[0],
            "faultWords": fault,
            "warningWords": warnings,
            "errorCode": error
        })
    }
}
