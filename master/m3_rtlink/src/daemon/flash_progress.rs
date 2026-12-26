use super::*;
use crate::jlink::flash::{FlashProgressEvent, FlashProgressStage};
use std::sync::atomic::{AtomicU8, Ordering};

fn percent_for(action: &str, event: &FlashProgressEvent) -> Option<u8> {
    let (base, width) = if action == "device.erase_backup" {
        match event.stage {
            FlashProgressStage::Prepare => (5, 0),
            FlashProgressStage::Probe => (10, 0),
            FlashProgressStage::Disconnect => (15, 0),
            FlashProgressStage::Connect => (22, 0),
            FlashProgressStage::Compare => (28, 12),
            FlashProgressStage::Erase => (40, 45),
            FlashProgressStage::Reset => (86, 6),
            FlashProgressStage::Done => (94, 0),
            _ => return None,
        }
    } else {
        match event.stage {
            FlashProgressStage::Prepare => (2, 0),
            FlashProgressStage::Probe => (4, 0),
            FlashProgressStage::Connect => (7, 0),
            FlashProgressStage::Download => (12, 0),
            FlashProgressStage::Compare => (12, 5),
            FlashProgressStage::Erase => (17, 15),
            FlashProgressStage::Program => (32, 43),
            FlashProgressStage::Verify => (75, 10),
            FlashProgressStage::ReadbackVerify => (85, 8),
            FlashProgressStage::Cleanup => (93, 1),
            FlashProgressStage::Reset => (93, 1),
            FlashProgressStage::Parameters => (94, 5),
            FlashProgressStage::Done => (99, 0),
            FlashProgressStage::Disconnect => return None,
        }
    };
    let ratio = event
        .progress
        .and_then(|(a, b)| (a <= b && b > 0).then(|| a as f64 / b as f64))
        .unwrap_or(0.0);
    Some(base + (width as f64 * ratio) as u8)
}

pub(super) fn dispatch(
    shared: &Mutex<RtlinkDaemonState>,
    action: &str,
    params: &Value,
    progress: &(dyn Fn(u8, &str) + Send + Sync),
) -> Result<Value, String> {
    let highest = AtomicU8::new(0);
    let on_progress = |ev: &FlashProgressEvent| {
        let Some(pct) = percent_for(action, ev) else {
            return;
        };
        let mut prev = highest.load(Ordering::Relaxed);
        while pct >= prev {
            match highest.compare_exchange_weak(prev, pct, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => {
                    progress(pct, &ev.detail);
                    break;
                }
                Err(cur) => prev = cur,
            }
        }
    };
    match action {
        "device.erase_backup" => programming::erase_backup_shared(shared, params, &on_progress),
        _ => programming::flash_shared(shared, params, &on_progress),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reported_stages_advance_by_written_and_verified_amount() {
        let stages = [
            FlashProgressEvent::new(FlashProgressStage::Prepare, None, "检查"),
            FlashProgressEvent::new(FlashProgressStage::Connect, None, "调试器"),
            FlashProgressEvent::new(FlashProgressStage::Download, None, "写入"),
            FlashProgressEvent::new(FlashProgressStage::Erase, Some((95, 100)), "擦除"),
            FlashProgressEvent::new(FlashProgressStage::Program, Some((0, 100)), "写入"),
            FlashProgressEvent::new(FlashProgressStage::Program, Some((65, 100)), "写入"),
            FlashProgressEvent::new(FlashProgressStage::Verify, Some((70, 100)), "校验"),
            FlashProgressEvent::new(FlashProgressStage::ReadbackVerify, Some((50, 200)), "校验"),
            FlashProgressEvent::new(FlashProgressStage::Reset, Some((1, 1)), "启动"),
            FlashProgressEvent::new(FlashProgressStage::Parameters, Some((1, 4)), "应用"),
            FlashProgressEvent::new(FlashProgressStage::Parameters, Some((3, 4)), "回读"),
            FlashProgressEvent::new(FlashProgressStage::Done, Some((1, 1)), "完成"),
        ];
        let values = stages.map(|ev| percent_for("update.transfer", &ev).unwrap());
        assert!(values.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(values[5], 59);
        assert_eq!(values[7], 87);
        assert!(values[11] < 100);
        assert_eq!(
            percent_for(
                "update.transfer",
                &FlashProgressEvent::new(
                    FlashProgressStage::Cleanup,
                    Some((1, 2)),
                    "清理所选分区 (1/2)"
                )
            )
            .unwrap(),
            93
        );
        assert_eq!(
            percent_for(
                "update.transfer",
                &FlashProgressEvent::new(
                    FlashProgressStage::Cleanup,
                    Some((2, 2)),
                    "清理所选分区 (2/2)"
                )
            )
            .unwrap(),
            94
        );

        let erase_stages = [
            FlashProgressEvent::new(FlashProgressStage::Prepare, None, "核对备份分区范围"),
            FlashProgressEvent::new(FlashProgressStage::Probe, None, "检测 J-Link 调试器"),
            FlashProgressEvent::new(FlashProgressStage::Disconnect, None, "断开设备在线连接"),
            FlashProgressEvent::new(FlashProgressStage::Connect, None, "连接 J-Link 与设备"),
            FlashProgressEvent::new(
                FlashProgressStage::Compare,
                Some((50, 100)),
                "检查待擦除扇区",
            ),
            FlashProgressEvent::new(FlashProgressStage::Erase, Some((50, 100)), "擦除 Flash"),
            FlashProgressEvent::new(
                FlashProgressStage::Erase,
                Some((100, 100)),
                "Flash 擦除完成",
            ),
            FlashProgressEvent::new(FlashProgressStage::Reset, Some((1, 1)), "启动设备"),
            FlashProgressEvent::new(FlashProgressStage::Done, Some((1, 1)), "分区擦除完成"),
        ];
        let erase_values = erase_stages.map(|ev| percent_for("device.erase_backup", &ev).unwrap());
        assert!(erase_values.windows(2).all(|w| w[0] < w[1]));
        assert!(erase_values[8] < 100);
    }
}
