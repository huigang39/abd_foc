#![recursion_limit = "256"]

pub mod commands;
pub mod daemon;

use actuator_motion::friction::curve as friction_curve;
use rt_shared::device_sn;
use rtlink_transport::{
    DebugInterface, TransportKind, canfd, ethercat, jlink, profile, session, session_share,
};

#[cfg(test)]
mod profile_tests;
#[cfg(test)]
#[path = "../../../tests/sil/support/project_profiles.rs"]
mod project_profiles;
