use super::{OFF_COMMIT, REQUEST_BLOCK};

#[derive(Default)]
pub(super) struct History {
    requests: std::collections::VecDeque<(u32, [u8; REQUEST_BLOCK])>,
}

const HISTORY_CAPACITY: usize = 4096;

impl History {
    pub(super) fn remember(&mut self, sequence: u32, request: [u8; REQUEST_BLOCK]) {
        if self.requests.len() == HISTORY_CAPACITY {
            self.requests.pop_front();
        }
        self.requests.push_back((sequence, request));
    }

    pub(super) fn get(&self, session: u32, sequence: u32) -> Option<&[u8; REQUEST_BLOCK]> {
        self.requests
            .iter()
            .rev()
            .find_map(|(sent_sequence, request)| {
                (*sent_sequence == sequence
                    && u32::from_le_bytes(request[..4].try_into().unwrap()) == session)
                    .then_some(request)
            })
    }
}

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
    Err(crate::diagnostics::message(
        "J-Link 指令写入失败",
        "请检查调试连接或降低通信速度",
        format!("连续 3 次写入未完成; 提交序号 {commit}\n{failure}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delayed_echo_resolves_its_own_request() {
        let mut history = History::default();
        let mut request = [0; REQUEST_BLOCK];
        request[..4].copy_from_slice(&17u32.to_le_bytes());
        request[32..36].copy_from_slice(&1.25f32.to_le_bytes());
        history.remember(8, request);
        request[32..36].copy_from_slice(&2.5f32.to_le_bytes());
        history.remember(10, request);
        let delayed = history.get(17, 8).unwrap();
        assert_eq!(
            f32::from_le_bytes(delayed[32..36].try_into().unwrap()),
            1.25
        );
        assert!(history.get(18, 8).is_none());
        assert!(history.get(17, 12).is_none());
        let end = 12 + (HISTORY_CAPACITY as u32) * 2;
        for sequence in (12..end).step_by(2) {
            history.remember(sequence, request);
        }
        assert!(history.get(17, 8).is_none());
        assert!(history.get(17, end - 2).is_some());
    }
}
