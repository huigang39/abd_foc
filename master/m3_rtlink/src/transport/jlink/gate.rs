use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);
static ACKNOWLEDGED: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn acknowledge() {
    ACKNOWLEDGED.store(true, Ordering::Release);
}

pub fn is_ready() -> bool {
    !ENABLED.load(Ordering::Acquire) || ACKNOWLEDGED.load(Ordering::Acquire)
}

pub fn check_connect() -> Result<(), String> {
    if !ENABLED.load(Ordering::Acquire) {
        return Ok(());
    }
    eprintln!(
        "{}",
        crate::transport::tr(
            "\x1b[33m[WARN] Connecting to J-Link: the probe may halt the target core and interrupt real-time control. Confirm target hardware is in a safe state first.\x1b[0m",
            "\x1b[33m[警告] 即将连接 J-Link: 调试器可能暂停目标核 (halt), 正在运行的实时控制或采样可能中断. 请先确认目标设备已处于安全状态\x1b[0m"
        )
    );
    if ACKNOWLEDGED.load(Ordering::Acquire) {
        return Ok(());
    }
    Err(crate::transport::tr(
        "J-Link connection aborted: pass --confirm-core-halt to `rtlink connect` after confirming target hardware is in a safe state",
        "已取消连接 J-Link: 确认目标处于安全状态后, 请在 `rtlink connect` 命令中加入 --confirm-core-halt",
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_requires_acknowledgement_when_gate_is_enabled() {
        set_enabled(false);
        assert!(check_connect().is_ok());
        set_enabled(true);
        ACKNOWLEDGED.store(false, Ordering::Release);
        assert!(check_connect().is_err());
        acknowledge();
        assert!(check_connect().is_ok());
        ACKNOWLEDGED.store(false, Ordering::Release);
        set_enabled(false);
    }
}
