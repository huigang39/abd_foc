use crate::transport::{MemoryVariable, VariableReading};
use std::sync::Arc;

struct Block {
    address: u32,
    size: usize,
    variables: std::ops::Range<usize>,
}

#[derive(Default)]
pub struct Plan {
    variables: Vec<Arc<MemoryVariable>>,
    blocks: Vec<Block>,
}

impl Plan {
    pub fn configure(&mut self, mut variables: Vec<Arc<MemoryVariable>>) {
        variables.truncate(crate::transport::memory::MAX_WATCH_VARIABLES);
        variables.sort_by_key(|v| v.address);
        self.variables = variables;
        self.blocks.clear();
        let sorted = &self.variables;
        let mut start = 0;
        while start < sorted.len() {
            let address = sorted[start].address;
            let mut end = start + 1;
            let mut limit = u64::from(address) + sorted[start].scalar.size() as u64;

            while end < sorted.len() && u64::from(sorted[end].address) <= limit {
                let next = u64::from(sorted[end].address) + sorted[end].scalar.size() as u64;
                if next - u64::from(address) > 256 {
                    break;
                }
                limit = limit.max(next);
                end += 1;
            }
            self.blocks.push(Block {
                address,
                size: (limit - u64::from(address)) as usize,
                variables: start..end,
            });
            start = end;
        }
    }

    pub fn read(
        &self,
        mut read: impl FnMut(u32, &mut [u8]) -> Result<(), String>,
    ) -> Arc<[VariableReading]> {
        let mut readings = Vec::with_capacity(self.variables.len());
        let mut bytes = [0u8; 256];
        for block in &self.blocks {
            let valid = read(block.address, &mut bytes[..block.size]).is_ok();
            for variable in &self.variables[block.variables.clone()] {
                let offset = (variable.address - block.address) as usize;
                let value = if valid {
                    variable
                        .scalar
                        .decode(&bytes[offset..block.size], variable.little_endian)
                        .unwrap_or(f64::NAN)
                } else {
                    f64::NAN
                };
                readings.push(VariableReading {
                    variable: variable.clone(),
                    value,
                });
            }
        }
        readings.into()
    }
}
