pub mod calibration;
pub mod canfd;
pub mod cli;
pub mod cli_format;
pub mod commissioning;
pub mod control_modes;
pub mod diagnostics;
pub mod driver_diagnostics;
pub mod ethercat;
pub mod flash;
pub mod jlink;
pub mod memory;
pub mod parameters;
pub mod paths;
pub mod recording;
pub mod runtime;
pub mod session_share;
pub mod sound;
pub mod targets;
pub use targets as platforms;
pub mod temperature;

pub use calibration::{CalibrationBackup, CalibrationStore};
pub use commissioning::{
    COMMISSIONING_CAPABILITIES_V1, CommissioningAction, CommissioningCapabilities,
};
pub use control_modes::{ControlMode, ControlModes};
pub use memory::{MemoryVariable, ScalarType, VariableReading};
pub use parameters::{
    BackupField, BackupFlashRegion, BackupFlashUsage, BackupHistory, BackupRecord, BackupSlot,
    Parameter, ParameterAction, ParameterFlashUsage, ParameterKey, ParameterSnapshot,
    ParameterValue,
};
pub use recording::{SessionEvent, SessionSink};
pub use runtime::{
    DEFAULT_SAMPLE_RATE_HZ, DevicePort, DeviceReport, EventLevel, FAULT_ELECTRICAL_OFFSET,
    MotionFeedforward, RuntimeSettings, Sample, SampleSink, SamplingStatus,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransportKind {
    Jlink,
    Ethercat,
    CanFd,
}

impl TransportKind {
    pub fn capability(self) -> AdapterCapability {
        match self {
            Self::Jlink => jlink::capability(),
            Self::Ethercat => ethercat::capability(),
            Self::CanFd => canfd::capability(),
        }
    }
}

pub struct AdapterCapability {
    pub kind: TransportKind,
    pub name: &'static str,
    pub available: bool,
    pub reason: &'static str,
}

pub fn capabilities() -> [AdapterCapability; 3] {
    [
        TransportKind::Jlink,
        TransportKind::Ethercat,
        TransportKind::CanFd,
    ]
    .map(TransportKind::capability)
}
