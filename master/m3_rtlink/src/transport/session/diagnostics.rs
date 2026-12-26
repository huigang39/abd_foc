use std::{io, path::Path};

pub use rt_shared::diagnostics::{DETAIL_SEPARATOR, ascii_punctuation, message, split};

pub fn io_error(action: &str, path: &Path, error: &io::Error) -> String {
    let hint = match error.kind() {
        io::ErrorKind::NotFound => "请确认文件或目录仍然存在",
        io::ErrorKind::PermissionDenied => "请检查读写权限, 或关闭占用该文件的程序后重试",
        _ => "请检查磁盘空间和路径权限后重试",
    };
    message(
        format!("{action}失败"),
        hint,
        format!("路径: {}\n系统错误: {error}", path.display()),
    )
}
