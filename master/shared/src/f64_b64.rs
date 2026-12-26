const ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

const DEC: [u8; 256] = {
    let mut table = [0xFFu8; 256];
    let mut i = 0usize;
    while i < 64 {
        table[ENC[i] as usize] = i as u8;
        i += 1;
    }
    table
};

#[inline]
fn encode_bytes_b64(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let out_len = bytes.len().div_ceil(3) * 4;
    let mut out = Vec::with_capacity(out_len);
    let (triples, rem) = bytes.as_chunks::<3>();
    for &[b0, b1, b2] in triples {
        let n = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.extend_from_slice(&[
            ENC[((n >> 18) & 0x3F) as usize],
            ENC[((n >> 12) & 0x3F) as usize],
            ENC[((n >> 6) & 0x3F) as usize],
            ENC[(n & 0x3F) as usize],
        ]);
    }
    match rem {
        &[b0] => {
            let n = u32::from(b0) << 16;
            out.extend_from_slice(&[
                ENC[((n >> 18) & 0x3F) as usize],
                ENC[((n >> 12) & 0x3F) as usize],
                b'=',
                b'=',
            ]);
        }
        &[b0, b1] => {
            let n = (u32::from(b0) << 16) | (u32::from(b1) << 8);
            out.extend_from_slice(&[
                ENC[((n >> 18) & 0x3F) as usize],
                ENC[((n >> 12) & 0x3F) as usize],
                ENC[((n >> 6) & 0x3F) as usize],
                b'=',
            ]);
        }
        _ => {}
    }
    unsafe { String::from_utf8_unchecked(out) }
}

pub fn encode_f64s(values: &[f64]) -> String {
    if values.is_empty() {
        return String::new();
    }
    #[cfg(target_endian = "little")]
    {
        let bytes = unsafe {
            std::slice::from_raw_parts(
                values.as_ptr().cast::<u8>(),
                values.len() * std::mem::size_of::<f64>(),
            )
        };
        encode_bytes_b64(bytes)
    }
    #[cfg(not(target_endian = "little"))]
    {
        let mut bytes = Vec::with_capacity(values.len() * 8);
        for &v in values {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        encode_bytes_b64(&bytes)
    }
}

pub fn decode_f64s(encoded: &str) -> Result<Vec<f64>, String> {
    let raw = encoded.as_bytes();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    if !raw.len().is_multiple_of(4) {
        return Err("Base64 长度无效".into());
    }
    let chunk_count = raw.len() / 4;
    let pad = if raw[raw.len() - 2] == b'=' && raw[raw.len() - 1] == b'=' {
        2usize
    } else if raw[raw.len() - 1] == b'=' {
        1usize
    } else {
        0usize
    };
    let byte_len = chunk_count * 3 - pad;
    if !byte_len.is_multiple_of(8) {
        return Err("解码后的浮点数组字节数未按 8 字节对齐".into());
    }

    let mut bytes = Vec::<u8>::with_capacity(chunk_count * 3);
    let (chunks, _) = raw.as_chunks::<4>();
    let full_chunks = if pad > 0 {
        &chunks[..chunk_count - 1]
    } else {
        chunks
    };
    for &[c0, c1, c2, c3] in full_chunks {
        let v0 = DEC[c0 as usize];
        let v1 = DEC[c1 as usize];
        let v2 = DEC[c2 as usize];
        let v3 = DEC[c3 as usize];
        if (v0 | v1 | v2 | v3) & 0xC0 != 0 {
            if c0 == b'=' || c1 == b'=' || c2 == b'=' || c3 == b'=' {
                return Err("Base64 填充只能出现在末尾".into());
            }
            return Err("Base64 包含非法字符".into());
        }
        let n =
            (u32::from(v0) << 18) | (u32::from(v1) << 12) | (u32::from(v2) << 6) | u32::from(v3);
        bytes.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]);
    }

    if pad > 0 {
        let &[c0, c1, c2, c3] = &chunks[chunk_count - 1];
        if c0 == b'=' || c1 == b'=' || (pad == 1 && c2 == b'=') {
            return Err("Base64 填充位置无效".into());
        }
        let v0 = DEC[c0 as usize];
        let v1 = DEC[c1 as usize];
        if (v0 | v1) & 0xC0 != 0 {
            return Err("Base64 包含非法字符".into());
        }
        if pad == 2 {
            if c3 != b'=' {
                return Err("Base64 填充位置无效".into());
            }
            let n = (u32::from(v0) << 18) | (u32::from(v1) << 12);
            bytes.push((n >> 16) as u8);
        } else {
            let v2 = DEC[c2 as usize];
            if v2 & 0xC0 != 0 {
                return Err("Base64 包含非法字符".into());
            }
            let n = (u32::from(v0) << 18) | (u32::from(v1) << 12) | (u32::from(v2) << 6);
            bytes.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8]);
        }
    }

    let count = byte_len / 8;
    #[cfg(target_endian = "little")]
    unsafe {
        let mut out = Vec::<f64>::with_capacity(count);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out.as_mut_ptr().cast::<u8>(), byte_len);
        out.set_len(count);
        Ok(out)
    }
    #[cfg(not(target_endian = "little"))]
    {
        let mut out = Vec::with_capacity(count);
        let (words, _) = bytes.as_chunks::<8>();
        for &word in words {
            out.push(f64::from_le_bytes(word));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_preserves_values_and_nan() {
        for len in [0, 1, 2, 3, 6, 17] {
            let input: Vec<f64> = (0..len)
                .map(|i| match i {
                    3 => f64::NAN,
                    _ => (i as f64 - 4.25) * std::f64::consts::PI,
                })
                .collect();
            let encoded = encode_f64s(&input);
            let decoded = decode_f64s(&encoded).unwrap();
            assert_eq!(decoded.len(), input.len());
            for (a, b) in input.iter().zip(decoded.iter()) {
                if a.is_nan() {
                    assert!(b.is_nan());
                } else {
                    assert_eq!(a.to_bits(), b.to_bits());
                }
            }
        }
        assert!(decode_f64s("ABC").is_err());
        assert!(decode_f64s("AA==AAAA").is_err());
        assert!(decode_f64s("A=AA").is_err());
        assert!(decode_f64s("$$$=").is_err());
    }
}
