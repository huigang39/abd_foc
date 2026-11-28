use rtlink::ethercat::{
    self, Esi,
    session::{Command, Controller, Snapshot},
};
use std::time::{Duration, Instant};

fn wait(controller: &Controller, ready: impl Fn(&Snapshot) -> bool) -> Result<Snapshot, String> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let state = controller.snapshot();
        if !state.busy && state.error {
            return Err(state.message);
        }
        if !state.busy && ready(&state) {
            return Ok(state);
        }
        if Instant::now() >= deadline {
            return Err("EtherCAT operation timed out".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("Usage: ethercat_monitor <adapter name> <seconds> <cycle_us>".into());
    }
    let seconds = args[1].parse::<u64>().map_err(|e| e.to_string())?;
    let cycle_us = args[2].parse::<u32>().map_err(|e| e.to_string())?;
    if !(1..=3600).contains(&seconds) || !(250..=100_000).contains(&cycle_us) {
        return Err("Duration or cycle is outside the supported range".into());
    }
    let adapters: Vec<_> = ethercat::adapters()?
        .into_iter()
        .filter(|a| a.name == args[0] || a.description == args[0])
        .collect();
    if adapters.len() != 1 {
        return Err("Select exactly one adapter by its full name".into());
    }
    let controller = Controller::new();
    controller.send(Command::Scan(adapters[0].name.clone()))?;
    let scanned = wait(&controller, |s| s.connected)?;
    if scanned.slaves.len() != 1 {
        return Err("This monitor requires a single ABD-FOC slave".into());
    }
    let slave = &scanned.slaves[0];
    let description = Esi::parse(&codeforge::generator::ethercat::esi())?
        .devices
        .into_iter()
        .find(|d| {
            d.identity
                .matches(slave.vendor, slave.product, slave.revision)
        })
        .ok_or("This monitor only supports the built-in ABD-FOC profile")?;
    println!("{}; output disabled; cycle {cycle_us} us", slave.name);
    controller.send(Command::Start {
        slave: slave.position,
        description,
        cycle_us,
        dc: false,
    })?;
    let started = Instant::now();
    wait(&controller, |s| s.running && s.cycles > 0)?;
    let mut next = Instant::now();
    let mut samples = 0_u64;
    let mut sequence = 0;
    let mut updates = 0_u64;
    loop {
        let state = controller.snapshot();
        for sample in controller.drain_samples() {
            samples += 1;
            if sample.device_sequence != sequence {
                updates += 1;
                sequence = sample.device_sequence;
            }
        }
        if !state.running {
            return Err(format!(
                "{:.3} s, {samples} samples: {}",
                started.elapsed().as_secs_f64(),
                state.message
            ));
        }
        let report = ethercat::device::report(&state);
        if report.statusword & 0x6f == 0x27 || report.calibrating {
            return Err("Unexpected enabled output or active calibration".into());
        }
        if Instant::now() >= next {
            println!(
                "{:.1} s: cycles={} samples={samples} updates={updates} incomplete={} recovered={} voltage={:.2} speed={:.4} faults=0x{:08x} status=0x{:04x}",
                started.elapsed().as_secs_f64(),
                state.cycles,
                state.exchange_stats.incomplete,
                state.exchange_stats.recovered,
                state.telemetry.bus_v,
                state.telemetry.speed_rpm,
                report.faults,
                report.statusword
            );
            next = Instant::now() + Duration::from_secs(1);
        }
        if started.elapsed() >= Duration::from_secs(seconds) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    controller.send(Command::Disconnect)?;
    wait(&controller, |s| !s.connected && !s.running)?;
    println!("Completed; disconnected; {samples} samples, {updates} MCU updates");
    Ok(())
}
