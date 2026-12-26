use super::*;
use rt_shared::model::status::{
    ChannelStatistics, CpuLoadDiagnostics, InterruptTiming, SubsystemAlert,
};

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
        faults: [1 << 22, 0, 0, 0, 0, 0],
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
    let mut data = json!({"connected":true, "statusSummary":{"state":"fault","faultBits":sample.faults[0],"faultWords":sample.faults}, "diagnostics":{"sample":sample, "stale":false}});
    decorate(&mut data);
    let payload = build(&data, &profile);
    assert_eq!(payload["buttonTone"], "danger");
    assert_eq!(payload["badgeLabel"], "实时统计");
    let cards = payload["cards"].as_array().unwrap();
    assert_eq!(cards[0]["id"], "faults");
    assert_eq!(cards[0]["items"][0]["text"], "Channel 0 Status Fault");
    assert_eq!(cards[1]["title"], "Main ISR");
    assert_eq!(cards[1]["frequency"], "15625 Hz");
    assert_eq!(cards[1]["meta"], "");
    assert_eq!(cards[1]["metrics"][0]["value"], "18.00 μs");
    assert_eq!(cards[2]["title"], "Sensor Model A");
    assert_eq!(cards[2]["frequency"], "20000 Hz");
    assert_eq!(cards[2]["meta"], "");
    assert_eq!(cards[3]["frequency"], "1000 Hz");
    assert_eq!(cards[3]["meta"], "");
    assert_eq!(cards[2]["footerText"], "Gap Warning");
    assert_eq!(cards[3]["title"], "Sensor Model B");
    let previous = data.clone();
    data["actualSampleHz"] = 800.into();
    assert!(!changed(&previous, &data));
    data["statusSummary"] = json!({"state":"calibrating","faultBits":0});
    decorate(&mut data);
    assert!(changed(&previous, &data));
    let masked = build(&data, &profile);
    assert_eq!(masked["cards"][0]["items"], json!([]));
    assert_eq!(masked["cards"][1]["badgeLabel"], "校准中");
    data["diagnostics"]["stale"] = true.into();
    assert_eq!(
        build(&data, &profile)["cards"][2]["badgeLabel"],
        "统计未更新"
    );
    data["connected"] = false.into();
    let disconnected = build(&data, &profile);
    assert_eq!(disconnected["cards"][1]["metrics"][0]["value"], "-");
    assert_eq!(disconnected["cards"][2]["badgeLabel"], "未连接");
    assert_eq!(disconnected["alert"], "");
}

#[test]
fn timing_card_computes_single_and_dual_core_cpu_load_metrics() {
    let single_profile = json!({
        "timing": { "title": "FOC", "frequencyHz": 20000, "budgetUs": 40.0, "sameCore": true }
    });
    let timing = InterruptTiming {
        latest_us: 15.0,
        window_max_us: 20.0,
        maximum_us: 22.0,
        average_ns: 15_000,
        period_us: 50,
        budget_us: 40.0,
        samples: 20_000,
        overruns: 0,
    };
    let legacy_sample = DiagnosticFrame {
        timing: Some(timing.clone()),
        ..Default::default()
    };
    let legacy_data = json!({
        "connected": true,
        "statusSummary": { "state": "ready", "faultBits": 0, "shortLabel": "就绪", "tone": "success" },
        "diagnostics": { "sample": legacy_sample, "stale": false }
    });
    let legacy_card = &build(&legacy_data, &single_profile)["cards"][1];
    assert_eq!(legacy_card["metrics"][6]["label"], "中断平均负载");
    assert_eq!(legacy_card["metrics"][6]["value"], "30.0%");
    assert_eq!(legacy_card["metrics"][7]["label"], "中断峰值负载");
    assert_eq!(legacy_card["metrics"][7]["value"], "40.0%");
    assert_eq!(legacy_card["metrics"][8]["label"], "总 CPU 负载");
    assert_eq!(legacy_card["metrics"][8]["value"], "-");

    let cpu = CpuLoadDiagnostics {
        background_busy_bp: 5000,
        background_peak_us: 42,
        background_skipped: 3,
        communication_skipped: 1,
        communication_hz: 10_000,
    };
    let full_sample = DiagnosticFrame {
        timing: Some(timing),
        cpu: Some(cpu),
        ..Default::default()
    };
    let full_data = json!({
        "connected": true,
        "statusSummary": { "state": "ready", "faultBits": 0, "shortLabel": "就绪", "tone": "success" },
        "diagnostics": { "sample": full_sample, "stale": false }
    });
    let single_card = &build(&full_data, &single_profile)["cards"][1];
    assert_eq!(single_card["frequency"], "20000 Hz");
    assert_eq!(single_card["meta"], "");
    assert_eq!(single_card["metrics"][8]["label"], "总 CPU 负载");
    assert_eq!(single_card["metrics"][8]["value"], "65.0%");
    assert_eq!(single_card["metrics"][9]["label"], "后台任务负载");
    assert_eq!(single_card["metrics"][9]["value"], "35.0%");
    assert_eq!(single_card["metrics"][10]["value"], "42 μs");
    assert_eq!(single_card["metrics"][11]["value"], "3");
    assert_eq!(single_card["metrics"][11]["problem"], true);

    let dual_profile = json!({
        "timing": { "title": "FOC", "frequencyHz": 20000, "budgetUs": 40.0, "sameCore": false }
    });
    let dual_card = &build(&full_data, &dual_profile)["cards"][1];
    assert_eq!(dual_card["metrics"][8]["label"], "应用核负载");
    assert_eq!(dual_card["metrics"][8]["value"], "50.0%");
    assert_eq!(dual_card["metrics"][9]["value"], "50.0%");
}

#[test]
fn decorates_serial_sensor_status_and_builds_sensor_faults() {
    let profile = json!({
        "modalTitle": "传感器状态",
        "faults": [
            { "slot": 0, "category": "通信", "title": "传感器响应超时" },
            { "slot": 1, "category": "量程", "title": "力矩超过设定量程上限" }
        ],
        "drivers": []
    });
    let mut data = json!({
        "connected": true,
        "transport": "serial",
        "statusSummary": {
            "state": "streaming",
            "faultBits": 0,
            "warningBits": 0,
            "faultWords": [0, 0, 0, 0, 0, 0],
            "warningWords": [0, 0, 0, 0, 0, 0],
            "errorCode": 0
        },
        "diagnostics": { "sample": Value::Null, "stale": false }
    });
    decorate(&mut data);
    assert_eq!(data["statusSummary"]["shortLabel"], "采集中");
    assert_eq!(data["statusSummary"]["label"], "采集中 · Serial");
    assert_eq!(data["statusSummary"]["tone"], "success");

    data["statusSummary"]["state"] = json!("warning");
    data["statusSummary"]["warningBits"] = json!(1);
    data["statusSummary"]["warningWords"] = json!([1, 0, 0, 0, 0, 0]);
    decorate(&mut data);
    let view = build(&data, &profile);
    assert_eq!(view["buttonTone"], "warning");
    let cards = view["cards"].as_array().unwrap();
    assert!(cards.iter().any(|card| {
        card["id"] == "faults"
            && card["title"] == "故障"
            && card["badgeLabel"] == "警告"
            && card["items"].as_array().is_some_and(|items| {
                items[0]["text"] == "通信 · 传感器响应超时" && items[0]["tone"] == "warning"
            })
    }));
}

#[test]
fn communication_card_renders_right_below_foc_with_status_codes_and_counters() {
    let profile = json!({
        "timing": { "title": "FOC", "frequencyHz": 20000, "budgetUs": 40.0, "sameCore": true },
        "faults": [{ "bit": 1u32 << 3, "word": 2, "title": "指令超时或无效" }]
    });
    let sample = DiagnosticFrame {
        cpu: Some(CpuLoadDiagnostics {
            background_busy_bp: 2230,
            background_peak_us: 350,
            background_skipped: 0,
            communication_skipped: 2,
            communication_hz: 1000,
        }),
        ..Default::default()
    };
    let data = json!({
        "connected": true,
        "statusSummary": { "state": "ready", "faultBits": 0, "shortLabel": "就绪", "tone": "success" },
        "diagnostics": { "sample": sample, "stale": false },
        "communication": {
            "transport": "jlink",
            "transportLabel": "J-Link",
            "modeLabel": "HSS",
            "speedLabel": "11941 kHz",
            "realtimeMode": "high_performance",
            "realtimeCore": 2,
            "actualHz": 1000,
            "statusCode": 4,
            "echoFlags": 1,
            "owned": false,
            "foreignOwner": false,
            "reclaiming": false,
            "commit": 45702,
            "acceptedCommit": 45702,
            "timeoutCount": 1,
            "invalidCount": 0,
            "reclaimCount": 1,
            "lastFaultStatus": 4
        }
    });
    let view = build(&data, &profile);
    let cards = view["cards"].as_array().unwrap();
    assert_eq!(cards[0]["id"], "faults");
    assert_eq!(cards[1]["id"], "timing");
    assert_eq!(cards[1]["frequency"], "20000 Hz");
    assert_eq!(cards[2]["id"], "communication");
    assert_eq!(cards[2]["title"], "通信");
    assert_eq!(cards[2]["frequency"], "1000 Hz");
    assert_eq!(cards[2]["meta"], "J-Link · HSS · 11941 kHz");
    assert_eq!(cards[2]["badgeLabel"], "指令异常");
    assert_eq!(cards[2]["badgeTone"], "danger");
    assert_eq!(cards[2]["metrics"].as_array().unwrap().len(), 8);
    assert_eq!(cards[2]["metrics"][0]["label"], "状态码");
    assert_eq!(cards[2]["metrics"][0]["value"], "4 · 指令超时");
    assert_eq!(cards[2]["metrics"][0]["problem"], true);
    assert_eq!(cards[2]["metrics"][2]["label"], "提交计数");
    assert_eq!(cards[2]["metrics"][2]["value"], "45.7 K");
    assert_eq!(cards[2]["metrics"][2]["problem"], false);
    assert_eq!(cards[2]["metrics"][3]["label"], "确认计数");
    assert_eq!(cards[2]["metrics"][3]["value"], "45.7 K");
    assert_eq!(cards[2]["metrics"][3]["problem"], false);
    assert_eq!(cards[2]["metrics"][4]["label"], "调度模式");
    assert_eq!(cards[2]["metrics"][4]["value"], "性能 · 核 #2");
    assert_eq!(cards[2]["metrics"][5]["label"], "通信丢拍");
    assert_eq!(cards[2]["metrics"][5]["value"], "2");
    assert_eq!(cards[2]["metrics"][5]["problem"], true);
    assert_eq!(cards[2]["metrics"][6]["label"], "超时 / 无效");
    assert_eq!(cards[2]["metrics"][6]["value"], "1 / 0");
    assert_eq!(cards[2]["metrics"][7]["label"], "自动重握");
    assert_eq!(cards[2]["metrics"][7]["value"], "1");
    assert_eq!(cards[2]["footerLabel"], "最近异常状态码");
    assert_eq!(cards[2]["footerText"], "4 · 指令超时");

    let mut disconnected = data.clone();
    disconnected["connected"] = false.into();
    let offline_comm = &build(&disconnected, &profile)["cards"][2];
    assert_eq!(offline_comm["frequency"], "");
    assert_eq!(offline_comm["metrics"][2]["value"], "-");
    assert_eq!(offline_comm["metrics"][3]["value"], "-");
}
