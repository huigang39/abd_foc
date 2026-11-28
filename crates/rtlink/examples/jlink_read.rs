use rtlink::jlink::ffi::Jlink;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 4 {
        return Err("用法：jlink_read <探针序列号> <十六进制地址> <字节数> <输出文件>".into());
    }
    let serial = args[0].parse::<u32>().map_err(|e| e.to_string())?;
    let address =
        u32::from_str_radix(args[1].trim_start_matches("0x"), 16).map_err(|e| e.to_string())?;
    let size = args[2].parse::<usize>().map_err(|e| e.to_string())?;
    if size == 0 || size > 65536 || address.checked_add(size as u32).is_none() {
        return Err("读取范围无效，单次最多 65536 字节。".into());
    }
    let link = Jlink::open(Some(serial), 4000)?;
    let mut data = vec![0u8; size];
    link.read(address, &mut data)?;
    std::fs::write(&args[3], &data).map_err(|e| e.to_string())?;
    println!("Read {size} bytes at 0x{address:08X}");
    Ok(())
}
