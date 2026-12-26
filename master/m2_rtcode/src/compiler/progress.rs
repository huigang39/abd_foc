use crate::terminal::tr_format;

pub fn sources(core: &str, built: usize, total: usize) -> String {
    if built == 0 {
        tr_format!(
            "[{core} 0/{total}] Start compilation",
            "[{core} 0/{total}] 开始编译源文件"
        )
    } else {
        tr_format!(
            "[{core} {built}/{total}] Compile sources",
            "[{core} {built}/{total}] 编译源文件"
        )
    }
}

pub fn incremental(core: &str, total: usize, rebuilt: usize, reused: usize) -> String {
    tr_format!(
        "[{core} {total}/{total}] Rebuilt {rebuilt}, reused {reused} cached objects",
        "[{core} {total}/{total}] 增量编译 {rebuilt} 个, 复用缓存 {reused} 个"
    )
}

pub fn linking(core: &str) -> String {
    tr_format!(
        "[{core} Link] Link firmware image",
        "[{core} 链接] 链接固件镜像"
    )
}

pub fn linked(core: &str, total: usize, bytes: usize) -> String {
    let size = super::format_size(bytes);
    tr_format!(
        "[{core} {total}/{total}] Firmware linked ({size})",
        "[{core} {total}/{total}] 固件链接完成 ({size})"
    )
}
