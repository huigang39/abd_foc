use rtcore::{MemoryVariable, VariableReading};
use std::sync::Arc;

pub(super) fn read(
    variables: &[Arc<MemoryVariable>],
    mut read: impl FnMut(u32, &mut [u8]) -> Result<(), String>,
) -> Arc<[VariableReading]> {
    let mut sorted = variables.to_vec();
    sorted.sort_by_key(|v| v.address);
    let mut readings = Vec::with_capacity(sorted.len());
    let mut start = 0;
    while start < sorted.len() {
        let address = sorted[start].address;
        let mut end = start + 1;
        let mut limit = u64::from(address) + sorted[start].scalar.size() as u64;
        // Combine adjacent or overlapping objects, never read an unknown gap.
        while end < sorted.len() && u64::from(sorted[end].address) <= limit {
            let next = u64::from(sorted[end].address) + sorted[end].scalar.size() as u64;
            if next - u64::from(address) > 256 {
                break;
            }
            limit = limit.max(next);
            end += 1;
        }
        let mut bytes = vec![0; (limit - u64::from(address)) as usize];
        let valid = read(address, &mut bytes).is_ok();
        for variable in &sorted[start..end] {
            let offset = (variable.address - address) as usize;
            let value = if valid {
                variable
                    .scalar
                    .decode(&bytes[offset..], variable.little_endian)
                    .unwrap_or(f64::NAN)
            } else {
                f64::NAN
            };
            readings.push(VariableReading {
                variable: variable.clone(),
                value,
            });
        }
        start = end;
    }
    readings.into()
}
#[cfg(test)]
mod tests {
    use super::*;
    use rtcore::ScalarType;
    #[test]
    fn adjacent_reads_are_combined_without_reading_gaps_or_inventing_failed_values() {
        let variable = |id, address, scalar| {
            Arc::new(MemoryVariable {
                id,
                name: format!("v{id}"),
                address,
                scalar,
                little_endian: true,
            })
        };
        let watches = vec![
            variable(1, 0x24000000, ScalarType::F32),
            variable(2, 0x24000004, ScalarType::I16),
            variable(3, 0x24000010, ScalarType::U32),
        ];
        let mut calls = Vec::new();
        let readings = read(&watches, |address, bytes| {
            calls.push((address, bytes.len()));
            if address == 0x24000010 {
                return Err("read failed".into());
            }
            bytes[..4].copy_from_slice(&12.5_f32.to_le_bytes());
            bytes[4..].copy_from_slice(&(-7_i16).to_le_bytes());
            Ok(())
        });
        assert_eq!(calls, vec![(0x24000000, 6), (0x24000010, 4)]);
        assert_eq!(readings[0].value, 12.5);
        assert_eq!(readings[1].value, -7.0);
        assert!(readings[2].value.is_nan());
    }
}
