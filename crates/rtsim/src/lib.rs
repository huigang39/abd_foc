//! Deterministic single-axis electromechanical simulation, independent of UI time.
mod config;
mod controller;
mod engine;
pub mod firmware;
pub mod recording;
mod signals;
mod worker;
pub use config::*;
pub use engine::{Engine, Frame};
pub use signals::{CHANNELS, Channel};
pub use worker::{Command, Event, Worker};
#[cfg(test)]
mod tests;
