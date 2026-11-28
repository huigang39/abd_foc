use rtlink::jlink::ffi::Jlink;
use std::time::Instant;

fn main() -> Result<(), String> {
    let serial = std::env::args()
        .nth(1)
        .map(|value| value.parse::<u32>())
        .transpose()
        .map_err(|error| error.to_string())?;
    let link = Jlink::open(serial, 4000)?;
    let mut header = [0u8; 16];
    link.read(0x38000100, &mut header)?;
    let word = |data: &[u8], at| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let size = word(&header, 8) as usize;
    println!(
        "magic={:08X} version={} bytes={size}",
        word(&header, 0),
        word(&header, 4)
    );
    if word(&header, 0) != 0x4A4C4E4B || !matches!(size, 224 | 256) {
        return Err("目标固件通信格式不兼容。".into());
    }
    for start in [0, 100] {
        let mut valid = 0;
        let mut elapsed = 0.0;
        let mut max_ms = 0.0f64;
        let mut advances = 0u32;
        for _ in 0..100 {
            let at = Instant::now();
            let mut buffer = [0u8; 256];
            link.read(0x38000100 + start as u32, &mut buffer[start..size])?;
            let mut after = [0u8; 4];
            link.read(0x38000164, &mut after)?;
            let before = word(&buffer, 100);
            let after = word(&after, 0);
            valid += usize::from(before & 1 == 0 && before == after);
            advances = advances.saturating_add(after.wrapping_sub(before) / 2);
            let ms = at.elapsed().as_secs_f64() * 1000.0;
            elapsed += ms;
            max_ms = max_ms.max(ms);
        }
        println!(
            "offset={start} coherent={valid}/100 mean_ms={:.3} max_ms={max_ms:.3} updates={advances}",
            elapsed / 100.0
        );
    }
    Ok(())
}
