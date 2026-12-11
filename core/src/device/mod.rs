pub mod ethercat;
pub mod jlink;
pub mod protocol;
pub mod session;
pub mod symbols;

pub mod memory {
    pub const MAX_WATCH_VARIABLES: usize = 32;
    pub use crate::device::symbols::MemoryImage;
    pub use rtlink::{MemoryVariable, ScalarType, VariableReading};
}
