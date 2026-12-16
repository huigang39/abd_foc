use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::io::{self, Read, Write};

pub(super) const CODEC: &str = "f64-xor-le-zlib-v1";
pub(super) const ROWS: usize = 512;

// Group channels and byte planes so steady values and repeated high bits compress together.
// XOR preserves every bit, including the sign of zero and the payload of a NaN.
pub(super) fn encode(values: &[f64], width: usize) -> io::Result<Vec<u8>> {
    let rows = values.len() / width;
    let mut bytes = vec![0; values.len() * 8];
    for col in 0..width {
        let mut prev = 0;
        for row in 0..rows {
            let current = values[row * width + col].to_bits();
            for (i, byte) in (current ^ prev).to_le_bytes().into_iter().enumerate() {
                bytes[(col * 8 + i) * rows + row] = byte;
            }
            prev = current;
        }
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&bytes)?;
    encoder.finish()
}

pub(super) fn decode(payload: &[u8], rows: usize, width: usize) -> io::Result<Vec<f64>> {
    if !(1..=ROWS).contains(&rows) || !(1..=4096).contains(&width) {
        return Err(io::Error::other("采样块维度异常"));
    }
    let size = rows * width * 8;
    let mut bytes = Vec::with_capacity(size);
    ZlibDecoder::new(payload)
        .take(size as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() != size {
        return Err(io::Error::other("采样块长度异常"));
    }
    let mut result = vec![0.; rows * width];
    for col in 0..width {
        let mut prev = 0;
        for row in 0..rows {
            let b = std::array::from_fn(|i| bytes[(col * 8 + i) * rows + row]);
            prev ^= u64::from_le_bytes(b);
            result[row * width + col] = f64::from_bits(prev);
        }
    }
    Ok(result)
}

#[test]
fn lossless_and_compact() {
    let values: Vec<_> = (0..ROWS)
        .flat_map(|i| {
            [
                i as f64 * 0.001,
                -0.,
                f64::from_bits(0x7ff8000000000001),
                u32::MAX as f64,
                0.,
                f64::INFINITY,
            ]
        })
        .collect();
    let encoded = encode(&values, 6).unwrap();
    assert!(encoded.len() < values.len() * 2);
    let decoded = decode(&encoded, ROWS, 6).unwrap();
    assert!(
        decoded
            .iter()
            .zip(values)
            .all(|(a, b)| a.to_bits() == b.to_bits())
    );
    assert!(decode(&encoded, ROWS - 1, 6).is_err());
}
