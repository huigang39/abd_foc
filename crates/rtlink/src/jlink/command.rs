

use super::{OFF_COMMIT, REQUEST_BLOCK};

pub(super) fn publish(
    base: u32,
    commit: &mut u32,
    block: &[u8; REQUEST_BLOCK],
    mut write: impl FnMut(u32, &[u8]) -> Result<(), String>,
    mut recover: impl FnMut(),
) -> Result<(), String> {
    *commit = commit.wrapping_add(2) & !1;
    if *commit == 0 {
        *commit = 2;
    }
    let published = commit.to_le_bytes();
    let mut writing = [0u8; REQUEST_BLOCK + 4];
    writing[..4].copy_from_slice(&(*commit | 1).to_le_bytes());
    writing[4..].copy_from_slice(block);
    let checksum = super::integrity::checksum(&[&published, &block[..12], &block[16..]]);
    writing[16..20].copy_from_slice(&checksum.to_le_bytes());
    let mut failure = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            recover();
        }
        let result = (|| {
            write(base + OFF_COMMIT as u32, &writing)?;
            write(base + OFF_COMMIT as u32, &published)
        })();
        match result {
            Ok(()) => {
                if attempt > 0 {
                    eprintln!("J-Link write recovered after {attempt} retries (commit {commit})");
                }
                return Ok(());
            }
            Err(error) => failure = error,
        }
    }
    Err(rtcore::diagnostics::message(
        "J-Link 指令写入失败。",
        "请检查调试连接或降低通信速度。",
        format!("连续 3 次写入未完成；提交序号 {commit}。\n{failure}"),
    ))
}


