use rtcore::{ControlMode, DevicePort, RuntimeSettings};
use rtlink::jlink::JlinkDevice;
use std::time::{Duration, Instant};

fn monitor(device: &mut JlinkDevice, seconds: u64) -> Result<(), String> {
    device.connect(&RuntimeSettings::default())?;
    let started = Instant::now();
    let mut printed = Instant::now();
    let mut samples = 0_u64;
    let mut gaps = 0_u64;
    let mut last_sequence = 0;
    while started.elapsed() < Duration::from_secs(seconds) {
        let sample = device.poll(0.01);
        if let Some(error) = device.take_error() {
            return Err(format!(
                "{:.3} s, {samples} samples, {gaps} gaps: {error}",
                started.elapsed().as_secs_f64()
            ));
        }
        let report = device.observe().ok_or("No device report")?;
        if report.calibrating || report.statusword & 0x6f == 0x27 {
            return Err("Unexpected enabled output or active calibration".into());
        }
        if let Some(sample) = sample {
            samples += 1;
            if last_sequence != 0 && sample.device_sequence.wrapping_sub(last_sequence) > 1000 {
                return Err("MCU feedback sequence restarted or stopped updating".into());
            }
            last_sequence = sample.device_sequence;
            if printed.elapsed() >= Duration::from_secs(1) {
                println!(
                    "{:.1} s: samples={samples} gaps={gaps} sequence={} voltage={:.2} speed={:.4} current={:.4} faults=0x{:08x} status=0x{:04x}",
                    started.elapsed().as_secs_f64(),
                    sample.device_sequence,
                    sample.bus_v,
                    sample.speed_rpm,
                    sample.iq_a,
                    report.faults,
                    report.statusword
                );
                printed = Instant::now();
            }
        } else {
            gaps += 1;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    println!("Completed; {samples} samples, {gaps} incomplete snapshots");
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("Usage: jlink_monitor <serial> <speed_khz> <seconds>".into());
    }
    let serial = args[0].parse::<u32>().map_err(|e| e.to_string())?;
    let speed = args[1].parse::<u32>().map_err(|e| e.to_string())?;
    let seconds = args[2].parse::<u64>().map_err(|e| e.to_string())?;
    if !(100..=50_000).contains(&speed) || !(1..=3600).contains(&seconds) {
        return Err("Speed or duration is outside the supported range".into());
    }
    let mut device = JlinkDevice::new();
    device.set_connection(Some(serial), speed);
    let result = monitor(&mut device, seconds);
    device.set_output(false, ControlMode::Current, 0.0);
    let _ = device.poll(0.01);
    device.disconnect();
    result
}
