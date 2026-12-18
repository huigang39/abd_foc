use super::*;
use actuator_model::status::{ChannelStatistics, InterruptTiming, SubsystemAlert};

#[test]
fn builds_cards_from_profile_and_effective_status() {
    let profile = json!({
        "timing": { "title": "Main ISR", "frequencyHz": 15625, "budgetUs": 51.0 },
        "faults": [{ "bit": 1u32 << 22, "title": "Channel 0 Status Fault" }],
        "drivers": [
            {
                "slot": 0,
                "id": "encoder", "reportHz": 20000,
                "name": "Channel A",
                "models": { "1": "Sensor Model A" },
                "statusBits": {
                    "1": [{ "mask": 4, "text": "Gap Warning", "faultMask": 1u32 << 22 }]
                }
            },
            {
                "slot": 1,
                "name": "Channel B",
                "models": { "1": "Sensor Model B" }
            }
        ]
    });
    let sample = DiagnosticFrame {
        faults: 1 << 22,
        channels: vec![
            ChannelStatistics {
                model: 1,
                present: true,
                valid: true,
                status_received: true,
                status_supported: true,
                device_status: 4,
                ..Default::default()
            },
            ChannelStatistics {
                model: 1,
                present: true,
                valid: true,
                sample_period_us: 1000,
                ..Default::default()
            },
        ],
        timing: Some(InterruptTiming {
            latest_us: 18.,
            window_max_us: 22.,
            maximum_us: 25.,
            average_ns: 18400,
            period_us: 64,
            budget_us: 51.,
            samples: 15625,
            overruns: 0,
        }),
        alert: Some(SubsystemAlert { stage: 1, code: 9 }),
        ..Default::default()
    };
    let mut data = json!({"connected":true, "statusSummary":{"state":"fault","faultBits":sample.faults}, "diagnostics":{"sample":sample, "stale":false}});
    decorate(&mut data);
    let payload = build(&data, &profile);
    assert_eq!(payload["buttonTone"], "danger");
    assert_eq!(payload["badgeLabel"], "实时统计");
    let cards = payload["cards"].as_array().unwrap();
    assert_eq!(cards[0]["title"], "Main ISR");
    assert_eq!(cards[0]["metrics"][0]["value"], "18.00 μs");
    assert_eq!(cards[1]["items"][0]["text"], "Channel 0 Status Fault");
    assert_eq!(cards[2]["title"], "Sensor Model A");
    assert_eq!(cards[2]["meta"], "请求频率 20000 Hz");
    assert_eq!(cards[3]["meta"], "上报频率 1000 Hz");
    assert_eq!(cards[2]["footerText"], "Gap Warning");
    assert_eq!(cards[3]["title"], "Sensor Model B");
    let previous = data.clone();
    data["actualSampleHz"] = 800.into();
    assert!(!changed(&previous, &data));
    data["statusSummary"] = json!({"state":"calibrating","faultBits":0});
    decorate(&mut data);
    assert!(changed(&previous, &data));
    let masked = build(&data, &profile);
    assert_eq!(masked["cards"][0]["badgeLabel"], "校准中");
    assert_eq!(masked["cards"][1]["items"], json!([]));
    data["diagnostics"]["stale"] = true.into();
    assert_eq!(
        build(&data, &profile)["cards"][2]["badgeLabel"],
        "统计未更新"
    );
    data["connected"] = false.into();
    let disconnected = build(&data, &profile);
    assert_eq!(disconnected["cards"][0]["metrics"][0]["value"], "-");
    assert_eq!(disconnected["cards"][2]["badgeLabel"], "未连接");
    assert_eq!(disconnected["alert"], "");
}
