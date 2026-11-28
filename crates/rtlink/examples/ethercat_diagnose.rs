use rtlink::ethercat;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() == 2 && args[0] == "--check-neo" {
        let firmware = ethercat::foe::Firmware::read(std::path::Path::new(&args[1]))?;
        let slave = ethercat::Slave {
            vendor: 0x4649_4946,
            product: 0x4143_4341,
            mailbox_protocols: 8,
            ..Default::default()
        };
        let options = ethercat::foe::Options {
            remote_name: "ota.bin".into(),
            ..Default::default()
        };
        let info = ethercat::update::preflight(&slave, &firmware, &options)?;
        println!(
            "{}\n{}\nSize: {}\nSHA-256: {}",
            info.description,
            info.details,
            firmware.bytes.len(),
            firmware.sha256
        );
        return Ok(());
    }
    let adapters = ethercat::adapters()?;
    if args.len() == 2 && matches!(args[0].as_str(), "--probe" | "--scan" | "--version") {
        let matches: Vec<_> = adapters
            .iter()
            .filter(|a| a.name == args[1] || a.description == args[1])
            .collect();
        if matches.len() != 1 {
            return Err("请选择列表中的完整网卡名称；同名网卡请用设备路径。".into());
        }
        let adapter = matches[0];
        if args[0] == "--probe" {
            println!("Read-only EtherCAT probe: {}", adapter.description);
            for (i, state) in ethercat::master::probe(&adapter.name)?.iter().enumerate() {
                println!("Slave {}: AL state 0x{state:04X}", i + 1);
            }
        } else {
            println!(
                "Scan into PREOP; return to INIT on exit: {}",
                adapter.description
            );
            let mut master = ethercat::Master::open(&adapter.name)?;
            for slave in master.slaves.clone() {
                println!(
                    "Slave {}: {} vendor={:08X} product={:08X} revision={} state={:04X} AL={:04X} CoE={} FoE={}",
                    slave.position,
                    slave.name,
                    slave.vendor,
                    slave.product,
                    slave.revision,
                    slave.state,
                    slave.al_code,
                    slave.coe(),
                    slave.foe()
                );
                if args[0] == "--version" && slave.coe() {
                    let version = ethercat::update::SoftwareVersion::from_sdo(master.sdo_read(
                        slave.position,
                        0x100a,
                        0,
                    ));
                    println!("  Software version (0x100A:0): {version:?}");
                }
            }
        }
    } else {
        for adapter in adapters {
            println!("{}\n  {}", adapter.description, adapter.name);
        }
    }
    Ok(())
}
