#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExchangeStats {
    pub frames: u64,
    pub incomplete: u64,
    pub recovered: u64,
}

pub(super) fn exchange(
    expected: i32,
    stats: &mut ExchangeStats,
    mut transfer: impl FnMut() -> i32,
) -> Result<(), String> {
    let mut actual = -1;
    for attempt in 0..3 {
        actual = transfer();
        stats.frames += 1;
        if actual == expected && expected > 0 {
            stats.recovered += u64::from(attempt > 0);
            return Ok(());
        }
        stats.incomplete += 1;
        if actual < -1 {
            return Err(match actual {
                -2 => "EtherCAT PDO 映射尚未建立。".into(),
                -4 => "网卡收包失败，已断开连接。".into(),
                _ => "EtherCAT 发包失败，已断开连接。".into(),
            });
        }
    }
    Err(format!(
        "EtherCAT 连续收包失败，已断开连接。\n\n技术详情：\n连续 3 次未收到完整 PDO；WKC {actual}/{expected}；累计未完成收发 {}。",
        stats.incomplete
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_missing_and_partial_frames_until_a_complete_response() {
        let mut frames = [-1, 1, 3].into_iter();
        let mut stats = ExchangeStats::default();
        exchange(3, &mut stats, || frames.next().unwrap()).unwrap();
        assert_eq!(
            stats,
            ExchangeStats {
                frames: 3,
                incomplete: 2,
                recovered: 1
            }
        );
        exchange(3, &mut stats, || 3).unwrap();
        assert_eq!(stats.frames, 4);
        assert_eq!(stats.recovered, 1);
    }

    #[test]
    fn persistent_loss_is_bounded_and_send_errors_are_not_retried() {
        for actual in [-1, 0, 1, 2, 4] {
            let mut stats = ExchangeStats::default();
            let error = exchange(3, &mut stats, || actual).unwrap_err();
            assert!(error.contains(&format!("WKC {actual}/3")));
            assert_eq!(stats.frames, 3);
            assert_eq!(stats.incomplete, 3);
            assert_eq!(stats.recovered, 0);
        }
        for actual in [-2, -3, -4] {
            let mut stats = ExchangeStats::default();
            assert!(exchange(3, &mut stats, || actual).is_err());
            assert_eq!(stats.frames, 1);
        }
    }
}
