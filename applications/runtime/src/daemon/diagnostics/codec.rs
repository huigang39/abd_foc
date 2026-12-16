use actuator_model::status::{
    ChannelStatistics, DiagnosticFrame, InterruptTiming, SubsystemAlert,
};

const DIAG_MAGIC: u32 = 0x3147_4444;

pub(super) fn decode(boot: u32, bytes: &[u8]) -> Result<DiagnosticFrame, &'static str> {
    if !matches!(bytes.len(), 80 | 116 | 132 | 144 | 148) {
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
    let timing = if bytes.len() >= 116 && word(27) > 0 {
        let scale = match word(20) {
            0x314d_4954 => Some(1.0),
            0x324d_4954 if bytes.len() >= 148 && word(36) > 0 => {
                Some(1_000_000.0 / f64::from(word(36)))
            }
            _ => None,
        };
        scale.map(|sc| InterruptTiming {
            latest_us: f64::from(word(21)) * sc,
            window_max_us: f64::from(word(22)) * sc,
            maximum_us: f64::from(word(23)) * sc,
            average_ns: if word(20) == 0x314d_4954 {
                word(24)
            } else {
                (f64::from(word(24)) * sc * 1_000.0).round() as u32
            },
            period_us: word(25),
            budget_us: f64::from(word(26)) * sc,
            samples: word(27),
            overruns: word(28),
        })
    } else {
        None
    };
    let alert = (bytes.len() >= 144 && word(33) == 0x3153_4e53).then(|| SubsystemAlert {
        stage: word(34),
        code: word(35),
    });
    Ok(DiagnosticFrame {
        boot,
        faults: word(2),
        warnings: word(3),
        channels,
        timing,
        alert,
        storage: Default::default(),
    })
}
