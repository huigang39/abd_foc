use rtlink::ethercat::{
    self, foe,
    session::{Command, Controller},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 5 || args[0] != "transfer" {
        return Err("Usage: neo_ota transfer <adapter> <OTA file> <SHA-256> <receipt.json>".into());
    }
    let adapters: Vec<_> = ethercat::adapters()?
        .into_iter()
        .filter(|a| a.name == args[1] || a.description == args[1])
        .collect();
    if adapters.len() != 1 {
        return Err("Select exactly one adapter.".into());
    }
    let interface = adapters[0].name.clone();
    let path = PathBuf::from(&args[2]);
    foe::Firmware::read(&path)?.verify(&args[3])?;
    let controller = Controller::new();
    controller.send(Command::Scan(interface.clone()))?;
    let deadline = Instant::now() + Duration::from_secs(20);
    let scanned = loop {
        let state = controller.snapshot();
        if !state.busy {
            break state;
        }
        if Instant::now() >= deadline {
            return Err("Scan timed out.".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if scanned.error {
        return Err(scanned.message);
    }
    if scanned.slaves.len() != 1 || !ethercat::update::is_neo(&scanned.slaves[0]) {
        return Err("This fixture requires one legacy FSA NEO slave.".into());
    }
    println!("Target: {:?}", scanned.slaves[0]);
    controller.send(Command::Update {
        interface,
        expected: scanned.slaves[0].clone(),
        topology: scanned.slaves,
        path,
        expected_sha256: args[3].clone(),
        options: foe::Options {
            remote_name: "ota.bin".into(),
            response_timeout: Duration::from_secs(30),
            ..Default::default()
        },
    })?;
    let deadline = Instant::now() + Duration::from_secs(600);
    let mut printed = Instant::now() - Duration::from_secs(1);
    let final_state = loop {
        let state = controller.snapshot();
        if printed.elapsed() >= Duration::from_secs(1) {
            if let Some(p) = &state.progress {
                println!("{:?}: {}/{}", p.stage, p.acknowledged, p.total);
            }
            printed = Instant::now();
        }
        if !state.busy {
            break state;
        }
        if Instant::now() >= deadline {
            controller.cancel();
            return Err("Transfer timeout; cancellation requested.".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if let Some(receipt) = &final_state.update {
        let data = serde_json::to_vec_pretty(receipt).map_err(|e| e.to_string())?;
        std::fs::write(&args[4], data).map_err(|e| e.to_string())?;
    }
    println!("{}", final_state.message);
    if final_state.error {
        return Err(final_state.message);
    }
    if !final_state
        .update
        .is_some_and(|r| r.transferred && r.acknowledged == r.total)
    {
        return Err("Final FoE acknowledgement was not recorded.".into());
    }
    Ok(())
}
