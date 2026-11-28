pub(super) fn checksum(parts: &[&[u8]]) -> u32 {
    let mut crc = u32::MAX;
    for byte in parts.iter().flat_map(|part| part.iter()) {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0u32.wrapping_sub(crc & 1) & 0xedb8_8320);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_crc_and_split_input_match() {
        assert_eq!(checksum(&[b"123456789"]), 0xcbf4_3926);
        assert_eq!(checksum(&[b"1234", b"56789"]), 0xcbf4_3926);
        let bytes: Vec<_> = (0..=255u8).collect();
        assert_eq!(checksum(&[&bytes[12..28], &bytes[32..100]]), 0xcbb2_37f6);
        assert_eq!(checksum(&[&bytes[104..120], &bytes[124..]]), 0xf387_90ea);
    }
}
