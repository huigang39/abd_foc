#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExchangeStats {
    pub frames: u64,
    pub incomplete: u64,
    pub recovered: u64,
}

pub(super) fn exchange(
    expected: i32,
    stats: &mut ExchangeStats,
    mut transfer: impl FnMut(bool) -> i32,
) -> Result<(), String> {
    let mut actual = -1;
    for attempt in 0..3 {
        actual = transfer(attempt > 0);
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
                -7 => "检测到其他 EtherCAT 通信，已停止收发。".into(),
                _ => "EtherCAT 发包失败，已断开连接。".into(),
            });
        }
    }
    Err(format!(
        "EtherCAT 连续收包失败，已断开连接。\n\n详情：\n连续 3 次未收到完整 PDO；WKC {actual}/{expected}；累计未完成收发 {}。",
        stats.incomplete
    ))
}


