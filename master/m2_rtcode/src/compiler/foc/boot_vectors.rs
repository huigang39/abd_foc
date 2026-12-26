use object::{Object, ObjectSection};
use regex::Regex;
use std::sync::LazyLock;

static ARM_VECTORS_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^__Vectors\b").expect("valid regex"));
static ARM_VECTORS_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^__Vectors_End\b").expect("valid regex"));
static ARM_VECTORS_SIZE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^__Vectors_Size[ \t]+EQU[^\n]*").expect("valid regex"));
static GCC_VECTORS_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^g_pfnVectors:").expect("valid regex"));
static GCC_VECTORS_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^[ \t]*\.size[ \t]+g_pfnVectors,").expect("valid regex"));

pub(super) fn mirror(source: &str, arm: bool) -> Result<String, String> {
    let (start, end, header, footer): (&Regex, &Regex, &str, &str) = if arm {
        (
            &ARM_VECTORS_START,
            &ARM_VECTORS_END,
            "\n                AREA    BOOT_VECTOR, DATA, READONLY\n                EXPORT  __BootVectors\n__BootVectors",
            "\n",
        )
    } else {
        (
            &GCC_VECTORS_START,
            &GCC_VECTORS_END,
            "\n  .pushsection .boot_vector,\"a\",%progbits\n  .global __BootVectors\n__BootVectors:",
            "\n  .popsection\n",
        )
    };
    let unique = |re: &Regex| {
        let mut markers = re.find_iter(source);
        markers.next().filter(|_| markers.next().is_none())
    };
    let begin = unique(start)
        .ok_or("启动模板缺少唯一的 CM7 向量表起点")?
        .end();
    let limit = unique(end)
        .ok_or("启动模板缺少唯一的 CM7 向量表终点")?
        .start();
    let table = source
        .get(begin..limit)
        .filter(|s| s.contains("Reset_Handler"))
        .ok_or("CM7 向量表缺少复位入口")?;
    let insertion = if arm {
        unique(&ARM_VECTORS_SIZE).ok_or("缺少向量表长度定义")?.end()
    } else {
        limit
    };
    let mut output = source.to_owned();
    output.insert_str(insertion, &format!("{header}{table}{footer}"));
    Ok(output)
}

pub(super) fn verify(
    elf: &object::File<'_>,
    image: &[u8],
    base: u32,
    vector: u64,
    arm: bool,
) -> Result<(), String> {
    let name = if arm {
        "ER_BOOT_VECTOR"
    } else {
        ".boot_vector"
    };
    let section = elf
        .section_by_name(name)
        .ok_or("缺少外部引导向量表, 请全量编译")?;
    let table = section.data().map_err(|e| e.to_string())?;
    let offset = vector
        .checked_sub(u64::from(base))
        .ok_or("引导向量表地址无效")? as usize;
    if section.address() != vector
        || !(64..=crate::generator::flash::VECTOR_SLOT_BYTES).contains(&section.size())
        || image.get(..table.len()) != Some(table)
        || image.get(offset..offset + table.len()) != Some(table)
    {
        return Err(format!(
            "0x{vector:08X} 的外部引导向量表与 CM7 主向量表不一致"
        ));
    }
    let high = vector + crate::generator::flash::VECTOR_SLOT_BYTES;
    let upper = elf
        .section_by_name(if arm { "ER_APPHI" } else { ".text_apphi" })
        .ok_or("缺少启动向量后的应用层代码段, 请检查应用层包版本")?;
    let start = (high - u64::from(base)) as usize;
    let bytes = upper.data().map_err(|e| e.to_string())?;
    if upper.address() != high
        || bytes.is_empty()
        || image.get(start..start + bytes.len()) != Some(bytes)
    {
        return Err("启动向量后的应用层代码与镜像不一致".into());
    }
    Ok(())
}
