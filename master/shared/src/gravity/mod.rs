mod compensation;
mod identification;
mod model;
mod pendulum;
mod runtime;

pub use compensation::GravityCompRunner;
pub use identification::{
    FULL_TURN_BINS, GravityIdMode, GravityIdRunner, IdStepOutcome, MAX_FEEDBACK_GAP_S,
    POSITION_WINDOW_RAD, STOP_VELOCITY_RAD_S,
};
pub use model::{GravityModel, fit_single_pendulum};
pub use pendulum::Pendulum;
pub use runtime::{GravityRuntime, GravityStep};

#[cfg(test)]
mod tests;
