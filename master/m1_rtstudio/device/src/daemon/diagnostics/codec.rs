use rt_shared::model::status::{
    ChannelStatistics, DiagnosticFrame, InterruptTiming, SoundDiagnostics, SubsystemAlert,
};

use super::DIAG_MAGIC;

pub(super) fn decode(boot: u32, bytes: &[u8]) -> Result<DiagnosticFrame, &'static str> {
    if bytes.len() != 148 && bytes.len() != 188 {
        return Err("诊断帧长度不匹配");
    }
    let word = |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
    if word(0) != DIAG_MAGIC {
        return Err("当前固件未提供实时诊断统计");
    }
    let mut channels = vec![ChannelStatistics::default(); 2];
    for (i, d) in channels.iter_mut().enumerate() {
        let base = 4 + i * 8;
        let flags = word(base + 6);
        if flags & !0xff7f != 0 {
            return Err("诊断帧版本不兼容");
        }
        *d = ChannelStatistics {
            model: (flags >> 8) as u8,
            valid_frames: word(base),
            checksum_failures: word(base + 1),
            timeout_events: word(base + 2),
            missing_responses: (flags & 8 != 0).then(|| word(base + 3)),
            uart_errors: word(base + 4),
            last_valid_age_us: (flags & 4 != 0).then(|| word(base + 5)),
            present: flags & 1 != 0,
            valid: flags & 2 != 0,
            device_status: word(base + 7) & 0xffff,
            status_supported: flags & 16 != 0,
            status_received: flags & 32 != 0,
            estimated_loss: flags & 64 != 0,
            sample_period_us: word(base + 7) >> 16,
        };
    }
    let timing = (word(20) == 0x314d_4954 && word(27) > 0 && word(36) > 0).then(|| {
        let sc = 1_000_000.0 / f64::from(word(36));
        InterruptTiming {
            latest_us: f64::from(word(21)) * sc,
            window_max_us: f64::from(word(22)) * sc,
            maximum_us: f64::from(word(23)) * sc,
            average_ns: (f64::from(word(24)) * sc * 1_000.0).round() as u32,
            period_us: word(25),
            budget_us: f64::from(word(26)) * sc,
            samples: word(27),
            overruns: word(28),
        }
    });
    let sound = (word(29) == 0x3144_4e53)
        .then(|| {
            let amplitude_a = f32::from_bits(word(30));
            let available_a = f32::from_bits(word(31));
            let current_limit_a = f32::from_bits(word(32));
            (amplitude_a.is_finite()
                && available_a.is_finite()
                && current_limit_a.is_finite()
                && current_limit_a > 0.0)
                .then_some(SoundDiagnostics {
                    amplitude_a,
                    available_a,
                    current_limit_a,
                })
        })
        .flatten();
    let alert = (word(33) == 0x3153_4e53).then(|| SubsystemAlert {
        stage: word(34),
        code: word(35),
    });
    let mut faults = [word(2), 0, 0, 0, 0, 0];
    let mut warnings = [word(3), 0, 0, 0, 0, 0];
    if bytes.len() == 188 {
        for i in 0..5 {
            faults[i + 1] = word(37 + i);
            warnings[i + 1] = word(42 + i);
        }
    }
    Ok(DiagnosticFrame {
        boot,
        faults,
        warnings,
        channels,
        timing,
        alert,
        sound,
        cpu: None,
        storage: Default::default(),
        profiling: None,
        event_log: None,
        gw_calibration: None,
    })
}
