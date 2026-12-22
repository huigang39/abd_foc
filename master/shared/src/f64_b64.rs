const ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode_f64s(values: &[f64]) -> String {
    let byte_len = values.len() * 8;
    let mut out = Vec::with_capacity(byte_len.div_ceil(3) * 4);
    let mut carry = 0u32;
    let mut bits = 0u32;
    for &v in values {
        for b in v.to_le_bytes() {
            carry = (carry << 8) | u32::from(b);
            bits += 8;
            while bits >= 6 {
                bits -= 6;
                out.push(ENC[((carry >> bits) & 0x3f) as usize]);
            }
        }
    }
    if bits > 0 {
        out.push(ENC[((carry << (6 - bits)) & 0x3f) as usize]);
        while !out.len().is_multiple_of(4) {
            out.push(b'=');
        }
    }
    unsafe { String::from_utf8_unchecked(out) }
}

pub fn decode_f64s(encoded: &str) -> Result<Vec<f64>, String> {
    let raw = encoded.as_bytes();
    if !raw.len().is_multiple_of(4) {
        return Err("base64 长度无效".into());
    }
    let mut bytes = Vec::with_capacity(raw.len() / 4 * 3);
    let chunk_count = raw.len() / 4;
    let (chunks, _) = raw.as_chunks::<4>();
    for (chunk_idx, chunk) in chunks.iter().enumerate() {
        let mut vals = [0u8; 4];
        let mut pad = 0usize;
        for (i, &c) in chunk.iter().enumerate() {
            if c == b'=' {
                if chunk_idx + 1 < chunk_count {
                    return Err("base64 填充只能出现在末尾".into());
                }
                pad += 1;
                vals[i] = 0;
            } else if pad > 0 {
                return Err("base64 填充位置无效".into());
            } else {
                vals[i] = match c {
                    b'A'..=b'Z' => c - b'A',
                    b'a'..=b'z' => c - b'a' + 26,
                    b'0'..=b'9' => c - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    _ => return Err("base64 包含非法字符".into()),
                };
            }
        }
        if pad > 2 {
            return Err("base64 填充过多".into());
        }
        let n = (u32::from(vals[0]) << 18)
            | (u32::from(vals[1]) << 12)
            | (u32::from(vals[2]) << 6)
            | u32::from(vals[3]);
        bytes.push((n >> 16) as u8);
        if pad < 2 {
            bytes.push((n >> 8) as u8);
        }
        if pad == 0 {
            bytes.push(n as u8);
        }
    }
    if !bytes.len().is_multiple_of(8) {
        return Err("解码后的浮点数组字节数未按 8 字节对齐".into());
    }
    let mut out = Vec::with_capacity(bytes.len() / 8);
    let (words, _) = bytes.as_chunks::<8>();
    for &word in words {
        out.push(f64::from_le_bytes(word));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_preserves_values_and_nan() {
        let input = [
            0.0,
            -1.25,
            std::f64::consts::PI,
            f64::NAN,
            1e-9,
            -98765.4321,
        ];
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
}
