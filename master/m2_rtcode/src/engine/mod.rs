pub mod incremental;
pub mod process;
pub mod workers;

pub mod hex {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";

    fn push_byte(output: &mut Vec<u8>, value: u8) {
        output.push(DIGITS[usize::from(value >> 4)]);
        output.push(DIGITS[usize::from(value & 15)]);
    }

    fn record(output: &mut Vec<u8>, kind: u8, address: u16, data: &[u8]) {
        let [high, low] = address.to_be_bytes();
        output.push(b':');
        let mut checksum = 0u8;
        for byte in [data.len() as u8, high, low, kind]
            .into_iter()
            .chain(data.iter().copied())
        {
            push_byte(output, byte);
            checksum = checksum.wrapping_sub(byte);
        }
        push_byte(output, checksum);
        output.extend_from_slice(b"\r\n");
    }

    pub fn encode_hex(images: &[(u32, Vec<u8>)]) -> Result<Vec<u8>, String> {
        let mut sorted: Vec<_> = images.iter().collect();
        sorted.sort_unstable_by_key(|(address, _)| *address);
        if sorted.is_empty() {
            return Err("HEX 至少需要一个镜像".into());
        }
        let mut end = 0u64;
        let mut capacity = 13u64;
        for &(address, ref data) in sorted.iter().copied() {
            let start = u64::from(address);
            let length = data.len() as u64;
            if data.is_empty() || start < end || length > 0x1_0000_0000 - start {
                return Err("HEX 镜像地址无效或发生重叠".into());
            }
            end = start + length;
            let banks = ((end - 1) >> 16) - (start >> 16) + 1;
            capacity += 2 * length + (length.div_ceil(16) + 1) * 13 + banks * 17;
        }
        let mut output = Vec::new();
        output
            .try_reserve_exact(usize::try_from(capacity).map_err(|_| "HEX 镜像过大")?)
            .map_err(|_| "HEX 输出缓冲区分配失败")?;
        let mut upper = None;
        for (address, data) in sorted {
            let mut offset = 0;
            while offset < data.len() {
                let current = u64::from(*address) + offset as u64;
                let high = (current >> 16) as u16;
                let low = current as u16;
                if upper != Some(high) {
                    record(&mut output, 4, 0, &high.to_be_bytes());
                    upper = Some(high);
                }
                let count = 16.min(data.len() - offset).min(0x10000 - usize::from(low));
                record(&mut output, 0, low, &data[offset..offset + count]);
                offset += count;
            }
        }
        record(&mut output, 1, 0, &[]);
        Ok(output)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn intel_hex_keeps_bank_boundaries_checksums_and_line_endings() {
            let data = [(0x10002, vec![4]), (0xffff, vec![1, 2, 3])];
            assert_eq!(
                encode_hex(&data).unwrap(),
                b":020000040000FA\r\n:01FFFF000100\r\n:020000040001F9\r\n:020000000203F9\r\n:0100020004F9\r\n:00000001FF\r\n"
            );
            assert!(encode_hex(&[(u32::MAX, vec![0])]).is_ok());
            assert!(encode_hex(&[(u32::MAX, vec![0, 1])]).is_err());
            assert!(encode_hex(&[(1, vec![2, 3]), (2, vec![4])]).is_err());
        }

        #[test]
        fn one_megabyte_reuses_one_output_buffer() {
            let mut out = Vec::with_capacity(65536 * 45);
            let base = out.as_ptr();
            for _ in 0..65536 {
                record(&mut out, 0, 0, &[0xff; 16]);
            }
            assert_eq!(out.as_ptr(), base);
            assert_eq!(out.len(), 65536 * 45);
            assert!(
                out.as_chunks::<45>()
                    .0
                    .iter()
                    .all(|r| r.ends_with(b"00\r\n"))
            );
        }
    }
}
