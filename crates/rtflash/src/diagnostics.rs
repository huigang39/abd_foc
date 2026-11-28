use std::path::Path;

pub(super) fn failure(text: &str, log: &Path) -> String {
    let lower = text.to_ascii_lowercase();
    let writing = lower
        .lines()
        .any(|line| line.trim_start().starts_with("j-link>loadfile"));
    let (summary, action) = if !writing
        && (lower.contains("failed to initialized dap")
            || lower.contains("cannot connect to target")
            || lower.contains("cannot connect to cpu"))
    {
        (
            "无法连接芯片，尚未开始烧录。",
            "请检查 SWDIO、SWCLK、GND、NRST 接线，并关闭占用探针的调试软件。",
        )
    } else if !writing
        && (lower.contains("cannot connect to j-link") || lower.contains("no emulators connected"))
    {
        (
            "无法连接 J-Link。",
            "请检查 USB 连接，刷新并重新选择调试器。",
        )
    } else if lower.contains("verify failed") || lower.contains("verification failed") {
        (
            "固件写入后校验失败。",
            "请降低 SWD 速度，并检查固件地址与芯片型号。",
        )
    } else if writing {
        (
            "烧录未完成。",
            "请检查芯片型号、固件地址与 Flash 保护状态，并查看详细日志。",
        )
    } else {
        ("J-Link 操作未完成。", "请展开技术详情查看具体原因。")
    };
    rtcore::diagnostics::message(summary, action, format!("日志：{}\n{text}", log.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dap_failure_is_reported_as_connection_failure_before_programming() {
        let text = "VTref=3.326V\nJ-Link>connect\nError: Failed to initialized DAP.\nCannot connect to target.";
        let error = failure(text, Path::new("flash.log"));
        assert!(error.starts_with("无法连接芯片，尚未开始烧录。"));
        assert!(error.contains("NRST"));
        assert!(error.contains("flash.log"));
    }
    #[test]
    fn errors_after_download_do_not_claim_flash_was_untouched() {
        let error = failure(
            "J-Link>loadfile image.hex\nCannot connect to target.",
            Path::new("flash.log"),
        );
        assert!(error.starts_with("烧录未完成。"));
        let error = failure(
            "J-Link>loadfile image.hex\nJ-Link>verifybin image.bin, 0x08000000\nVerify failed",
            Path::new("flash.log"),
        );
        assert!(error.starts_with("固件写入后校验失败。"));
    }
}
