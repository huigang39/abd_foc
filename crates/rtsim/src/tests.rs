use super::*;
use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
fn temp() -> PathBuf {
    std::env::temp_dir().join(format!(
        "abd-sim-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}
fn run(cfg: Config) -> Vec<Frame> {
    let mut e = Engine::new(cfg).unwrap();
    let mut frames = vec![e.frame()];
    while !e.finished() {
        frames.push(e.advance().unwrap());
    }
    frames
}
#[test]
fn zero_command_stays_at_rest_and_timestamps_do_not_depend_on_wall_time() {
    let mut cfg = Config::default();
    cfg.experiment.duration = 0.02;
    cfg.experiment.start_time = 0.001;
    cfg.experiment.amplitude = 0.0;
    cfg.experiment.load_nm = 0.0;
    let expected = cfg.dt() * cfg.experiment.sample_every as f64;
    let a = run(cfg.clone());
    let b = run(cfg);
    for (n, (a, b)) in a.iter().zip(&b).enumerate() {
        assert!((a.time - n as f64 * expected).abs() < 1e-12);
        assert_eq!(a.values[..21], b.values[..21]);
        assert!(a.values[..18].iter().all(|x| x.abs() < 1e-10));
    }
}
#[test]
fn firmware_speed_loop_tracks_and_rejects_a_load_step() {
    let cfg = Config::default();
    let frames = run(cfg);
    let end = frames.last().unwrap();
    assert!(
        (end.values[1] - 60.0).abs() < 1.0,
        "output speed {}",
        end.values[1]
    );
    assert!((end.values[3] - end.values[1] * 9.0).abs() < 1.0);
    assert!(end.values[8] > 0.0);
    assert!((end.values[10] - 1.0).abs() < 1e-9);
    for f in &frames {
        assert!((f.values[12] + f.values[13] + f.values[14]).abs() < 1e-9);
    }
}
#[test]
fn current_mode_uses_current_reference_and_step_refinement_converges() {
    let mut cfg = Config::default();
    cfg.control.mode = ControlMode::Current;
    cfg.experiment.amplitude = 2.0;
    cfg.experiment.duration = 0.03;
    cfg.experiment.start_time = 0.001;
    cfg.experiment.load_nm = 0.0;
    cfg.gear.load_inertia = 10.0;
    let first = run(cfg.clone());
    cfg.experiment.substeps *= 2;
    cfg.experiment.sample_every *= 2;
    let finer = run(cfg);
    let a = first.last().unwrap();
    let b = finer.last().unwrap();
    assert!((a.values[6] - 2.0).abs() < 0.1, "Iq {}", a.values[6]);
    assert!((a.values[6] - b.values[6]).abs() < 0.01);
    assert!((a.values[0] - b.values[0]).abs() < 0.001);
}
#[test]
fn switching_model_produces_pwm_and_ripple_and_converges_to_average() {
    let mut cfg = Config::default();
    cfg.control.mode = ControlMode::Current;
    cfg.control.pwm_delay_cycles = 0;
    cfg.experiment.start_time = 0.001;
    cfg.experiment.amplitude = 2.0;
    cfg.experiment.duration = 0.02;
    cfg.experiment.load_nm = 0.0;
    cfg.inverter.deadtime_ns = 0.0;
    cfg.gear.load_inertia = 10.0;
    let average = run(cfg.clone());
    cfg.inverter.fidelity = Fidelity::Switching;
    cfg.experiment.substeps = 64;
    cfg.experiment.sample_every = 2;
    let switching = run(cfg);
    let tail: Vec<_> = switching.iter().filter(|f| f.time > 0.015).collect();
    let mean = tail.iter().map(|f| f.values[6]).sum::<f64>() / tail.len() as f64;
    assert!(
        (mean - average.last().unwrap().values[6]).abs() < 0.25,
        "switching mean {mean}"
    );
    assert!(tail.iter().any(|f| f.values[21] == 1.0));
    assert!(tail.iter().any(|f| f.values[22] == 1.0));
    assert!(tail.iter().all(|f| f.values[21] + f.values[22] <= 1.0));
    let lo = tail
        .iter()
        .map(|f| f.values[6])
        .fold(f64::INFINITY, f64::min);
    let hi = tail
        .iter()
        .map(|f| f.values[6])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(hi - lo > 0.05, "missing ripple {lo} {hi}");
}
#[test]
fn invalid_models_are_rejected_before_worker_start() {
    let mut cfg = Config::default();
    cfg.motor.inertia = 0.0;
    assert!(cfg.validate().is_err());
    cfg = Config::default();
    cfg.gear.efficiency = f64::NAN;
    assert!(cfg.validate().is_err());
    cfg = Config::default();
    cfg.experiment.sample_every = 0;
    assert!(cfg.validate().is_err());
    cfg = Config::default();
    cfg.gear.stiffness = 1e9;
    assert!(cfg.validate().is_err());
    cfg = Config::default();
    cfg.inverter.fidelity = Fidelity::Switching;
    assert!(cfg.validate().is_err());
}
#[test]
fn capture_exports_selected_raw_channels_with_sub_microsecond_precision() {
    let dir = temp();
    let cfg = Config::default();
    let mut r = recording::Recorder::create(&dir, &cfg).unwrap();
    let frames = (0..3)
        .map(|n| Frame {
            time: n as f64 * 0.000000125,
            values: [n as f64; CHANNELS.len()],
        })
        .collect::<Vec<_>>();
    r.append(&frames).unwrap();
    r.flush().unwrap();
    let path = r.path.clone();
    drop(r);
    let capture = recording::Capture::open(&path).unwrap();
    assert_eq!(capture.config, cfg);
    assert_eq!(capture.count, 3);
    let csv = dir.join("out.csv");
    assert_eq!(
        recording::export_csv(&path, &csv, &[6, 21], None).unwrap(),
        3
    );
    let text = std::fs::read_to_string(csv).unwrap();
    assert!(text.starts_with("seconds,iq_a,gate_a_high\n"));
    assert!(text.contains("0.000000125000,1.000000000000"));
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn worker_pause_single_step_reset_and_drop_are_bounded() {
    let dir = temp();
    let worker = Worker::spawn(dir.clone()).unwrap();
    worker
        .send(Command::Reset {
            id: 1,
            config: Box::default(),
            run: false,
            speed: 1.0,
        })
        .unwrap();
    let wait = |predicate: &dyn Fn(&Event) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if worker.poll().iter().any(predicate) {
                return;
            }
            assert!(Instant::now() < deadline, "worker timeout");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait(&|e| {
        matches!(
            e,
            Event::State {
                id: 1,
                running: false,
                ..
            }
        )
    });
    worker.send(Command::Step).unwrap();
    wait(&|e| matches!(e,Event::Samples{id:1,frames} if frames[0].time>0.0));
    std::thread::sleep(Duration::from_millis(15));
    assert!(
        worker
            .poll()
            .iter()
            .all(|e| !matches!(e, Event::Samples { .. }))
    );
    worker.send(Command::Run(10.0)).unwrap();
    std::thread::sleep(Duration::from_millis(25));
    let start = Instant::now();
    drop(worker);
    assert!(start.elapsed() < Duration::from_secs(2));
    std::fs::remove_dir_all(dir).unwrap();
}
