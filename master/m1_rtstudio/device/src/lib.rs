#![recursion_limit = "256"]

pub mod commands;
pub mod daemon;

use rt_shared::device_sn;
use rt_shared::friction::curve as friction_curve;
pub use rtdevice_protocols::{ethernet, ts1000};
pub use rtlink::{
    DebugInterface, TransportKind, canfd, ethercat, jlink, profile, serial, session, session_share,
    transport,
};

#[cfg(test)]
mod profile_tests;
#[cfg(test)]
#[path = "../../../../test/t1_master/project_profiles.rs"]
mod project_profiles;
