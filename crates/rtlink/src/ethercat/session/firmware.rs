use super::backend::Bus;
use crate::ethercat::{
    Slave,
    update::{Receipt, SoftwareVersion},
};

pub(super) fn read_version(bus: &mut impl Bus, slave: &Slave) -> SoftwareVersion {
    if !slave.coe() {
        return SoftwareVersion::Unavailable("设备不支持 CoE 版本读取。".into());
    }
    SoftwareVersion::from_sdo(bus.sdo_read(slave.position, 0x100a, 0))
}

pub(super) fn check_version<B: Bus>(
    receipt: &mut Receipt,
    open: &mut impl FnMut(&str) -> Result<B, String>,
) -> Result<(), String> {
    let mut bus = open(&receipt.interface)?;
    let slave = bus
        .slaves()
        .iter()
        .find(|s| receipt.matches_device(s))
        .cloned()
        .ok_or("未找到上次传输的设备，请检查网卡和从站顺序。")?;
    receipt.version_after = Some(read_version(&mut bus, &slave));
    Ok(())
}
