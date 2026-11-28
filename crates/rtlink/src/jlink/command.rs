#[cfg(test)]
use super::MAILBOX_ADDRESS;
use super::{OFF_COMMIT, OFF_REQUEST_BASE, REQUEST_BLOCK};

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
    let writing = (*commit | 1).to_le_bytes();
    let published = commit.to_le_bytes();
    let mut checked = *block;
    let checksum = super::integrity::checksum(&[&published, &block[..12], &block[16..]]);
    checked[12..16].copy_from_slice(&checksum.to_le_bytes());
    let mut failure = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            recover();
        }
        let result = (|| {
            write(base + OFF_COMMIT as u32, &writing)?;
            write(base + OFF_REQUEST_BASE as u32, &checked)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hpm_commands_use_the_ahb_mailbox() {
        let mut addresses = Vec::new();
        let mut commit = 0;
        publish(
            super::super::Target::Hpm5e3y.mailbox(),
            &mut commit,
            &[0; REQUEST_BLOCK],
            |address, _| {
                addresses.push(address);
                Ok(())
            },
            || {},
        )
        .unwrap();
        assert_eq!(addresses, vec![0xF020000C, 0xF0200010, 0xF020000C]);
        assert_eq!(commit, 2);
    }

    #[test]
    fn partial_request_is_never_published_and_retry_keeps_the_same_commit() {
        let mut memory = [0u8; 100];
        memory[OFF_COMMIT..OFF_REQUEST_BASE].copy_from_slice(&2u32.to_le_bytes());
        let block = [0x5a; REQUEST_BLOCK];
        let mut commit = 2;
        let mut failed = false;
        let mut accepted = Vec::new();
        let mut retries = 0;
        publish(
            MAILBOX_ADDRESS,
            &mut commit,
            &block,
            |address, bytes| {
                let offset = (address - MAILBOX_ADDRESS) as usize;
                if offset == OFF_REQUEST_BASE && !failed {
                    memory[offset..offset + 20].copy_from_slice(&bytes[..20]);
                    failed = true;
                    assert_eq!(
                        u32::from_le_bytes(memory[12..16].try_into().unwrap()) & 1,
                        1
                    );
                    return Err("partial request".into());
                }
                memory[offset..offset + bytes.len()].copy_from_slice(bytes);
                let visible = u32::from_le_bytes(memory[12..16].try_into().unwrap());
                if visible & 1 == 0 {
                    assert_eq!(&memory[16..28], &block[..12]);
                    assert_eq!(&memory[32..], &block[16..]);
                    assert_eq!(
                        u32::from_le_bytes(memory[28..32].try_into().unwrap()),
                        super::super::integrity::checksum(&[&memory[12..28], &memory[32..]])
                    );
                    accepted.push(visible);
                }
                Ok(())
            },
            || retries += 1,
        )
        .unwrap();
        assert_eq!(commit, 4);
        assert_eq!(accepted, [4]);
        assert_eq!(retries, 1);
    }

    #[test]
    fn uncertain_commit_is_not_replayed_with_a_new_sequence() {
        let mut commit = 4;
        let mut seen = Vec::new();
        let mut accepted = 0;
        publish(
            MAILBOX_ADDRESS,
            &mut commit,
            &[0; REQUEST_BLOCK],
            |address, bytes| {
                if address == MAILBOX_ADDRESS + OFF_COMMIT as u32 {
                    let value = u32::from_le_bytes(bytes.try_into().unwrap());
                    if value & 1 == 0 {
                        seen.push(value);
                        if accepted == 0 {
                            accepted = value;
                            return Err("reply lost after commit".into());
                        }
                        assert_eq!(value, accepted);
                    }
                }
                Ok(())
            },
            || {},
        )
        .unwrap();
        assert_eq!(seen, [6, 6]);
        assert_eq!(commit, 6);
    }

    #[test]
    fn persistent_failures_never_commit_a_partial_release() {
        let mut commit = 6;
        let mut attempts = 0;
        assert!(
            publish(
                MAILBOX_ADDRESS,
                &mut commit,
                &[0; REQUEST_BLOCK],
                |address, bytes| {
                    if address == MAILBOX_ADDRESS + OFF_REQUEST_BASE as u32 {
                        attempts += 1;
                        return Err("write failed".into());
                    }
                    assert_ne!(u32::from_le_bytes(bytes.try_into().unwrap()) & 1, 0);
                    Ok(())
                },
                || {}
            )
            .is_err()
        );
        assert_eq!(attempts, 3);
        assert_eq!(commit, 8);
        publish(
            MAILBOX_ADDRESS,
            &mut commit,
            &[0; REQUEST_BLOCK],
            |_, _| Ok(()),
            || {},
        )
        .unwrap();
        assert_eq!(commit, 10);
        commit = u32::MAX - 1;
        publish(
            MAILBOX_ADDRESS,
            &mut commit,
            &[0; REQUEST_BLOCK],
            |_, _| Ok(()),
            || {},
        )
        .unwrap();
        assert_eq!(commit, 2);
    }
}
