use object::{Object, ObjectSection, ObjectSymbol};

pub(crate) fn verify_uninitialized(
    image: &object::File<'_>,
    symbols: &[&str],
) -> Result<(), String> {
    for name in symbols {
        let symbol = image
            .symbols()
            .find(|symbol| !symbol.is_undefined() && symbol.name().ok() == Some(*name))
            .ok_or_else(|| format!("固件缺少保留内存变量：{name}"))?;
        let index = symbol
            .section_index()
            .ok_or_else(|| format!("保留变量没有内存段：{name}"))?;
        let section = image
            .section_by_index(index)
            .map_err(|error| error.to_string())?;
        if section.kind() != object::SectionKind::UninitializedData
            || section.file_range().is_some_and(|(_, bytes)| bytes != 0)
            || symbol.size() == 0
        {
            return Err(format!(
                "{name} 必须放在不含初始化数据的保留内存段，避免启动时覆盖共享状态。"
            ));
        }
    }
    Ok(())
}

pub(crate) fn flash_image(elf: &[u8], base: u32, max: u64) -> Result<Vec<u8>, String> {
    let word = |offset: usize| -> Result<u32, String> {
        let bytes = elf.get(offset..offset + 4).ok_or("ELF 程序头越界。")?;
        Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
    };
    if elf.get(..6) != Some(&[0x7f, b'E', b'L', b'F', 1, 1]) {
        return Err("需要 ELF32 小端固件。".into());
    }
    let header = word(28)? as usize;
    let size = (word(40)? >> 16) as usize;
    let count = (word(44)? & 65535) as usize;
    if size < 32 || count == 0 {
        return Err("ELF 缺少有效加载段。".into());
    }
    let mut image = Vec::new();
    let mut ranges = Vec::new();
    for i in 0..count {
        let at = header + i * size;
        if word(at)? != 1 {
            continue;
        }
        let offset = word(at + 4)? as usize;
        let load = word(at + 12)?;
        let bytes = word(at + 16)? as usize;
        if bytes == 0 {
            continue;
        }
        let start = load.checked_sub(base).ok_or("ELF 初始化数据不在 Flash。")? as usize;
        let end = start.checked_add(bytes).ok_or("ELF 大小溢出。")?;
        if end as u64 > max {
            return Err("固件超过选定 Flash 分区。".into());
        }
        if ranges.iter().any(|&(a, b)| start < b && end > a) {
            return Err("ELF 加载段重叠。".into());
        }
        let data = elf
            .get(offset..offset + bytes)
            .ok_or("ELF 加载数据越界。")?;
        ranges.push((start, end));
        image.resize(image.len().max(end), 0xff);
        image[start..end].copy_from_slice(data);
    }
    if image.is_empty() {
        return Err("ELF 没有可烧录数据。".into());
    }
    Ok(image)
}


