pub mod analysis;
pub mod cli;
mod controls;
pub mod daemon;
pub mod gui_bridge;
mod input;
pub mod render;
mod tui;

pub use rt_shared::diagnostics::ascii_punctuation_block as ascii_punctuation;
pub use rt_shared::terminal::{is_zh, tr};
pub use rt_shared::{spectrum_math, terminal, terminal_ui, tr_format};
