use crate::ethercat::{DeviceDescription, Layout, Master, Slave, foe};

pub(super) trait Bus: Send {
    fn slaves(&self) -> &[Slave];
    fn check_health(&mut self) -> Result<(), String>;
    fn layout(
        &mut self,
        slave: u16,
        output: bool,
        description: &DeviceDescription,
    ) -> Result<Layout, String>;
    fn map(&mut self) -> Result<(), String>;
    fn dc(&mut self, slave: u16, period_us: u32, enabled: bool) -> Result<(), String>;
    fn safe_op(&mut self) -> Result<(), String>;
    fn start(&mut self) -> Result<(), String>;
    fn stop(&mut self) -> Result<(), String>;
    fn write_outputs(&mut self, slave: u16, bytes: &[u8]) -> Result<(), String>;
    fn exchange(&mut self) -> Result<(), String>;
    fn exchange_cycle(&mut self, _cycle_us: u32) -> Result<(), String> {
        self.exchange()
    }
    fn exchange_stats(&self) -> super::super::master::ExchangeStats {
        Default::default()
    }
    fn inputs(&self, slave: u16) -> Result<Vec<u8>, String>;
    fn sdo_read(&mut self, slave: u16, index: u16, sub: u8) -> Result<Vec<u8>, String>;
    fn sdo_write(&mut self, slave: u16, index: u16, sub: u8, bytes: &[u8]) -> Result<(), String>;
    fn station_alias(
        &mut self,
        expected: &Slave,
        value: Option<u16>,
    ) -> Result<crate::ethercat::StationAlias, String>;
    fn download(
        &mut self,
        slave: u16,
        firmware: &foe::Firmware,
        options: &foe::Options,
        report: impl FnMut(foe::Progress) -> bool,
    ) -> Result<(), String>;
}
impl Bus for Master {
    fn slaves(&self) -> &[Slave] {
        &self.slaves
    }
    fn check_health(&mut self) -> Result<(), String> {
        Master::check_health(self)
    }
    fn layout(
        &mut self,
        slave: u16,
        output: bool,
        description: &DeviceDescription,
    ) -> Result<Layout, String> {
        Master::layout(self, slave, output, description)
    }
    fn map(&mut self) -> Result<(), String> {
        Master::map(self)
    }
    fn dc(&mut self, slave: u16, period_us: u32, enabled: bool) -> Result<(), String> {
        Master::dc(self, slave, period_us, enabled)
    }
    fn safe_op(&mut self) -> Result<(), String> {
        Master::safe_op(self)
    }
    fn start(&mut self) -> Result<(), String> {
        Master::start(self)
    }
    fn stop(&mut self) -> Result<(), String> {
        Master::stop(self)
    }
    fn write_outputs(&mut self, slave: u16, bytes: &[u8]) -> Result<(), String> {
        Master::write_outputs(self, slave, bytes)
    }
    fn exchange(&mut self) -> Result<(), String> {
        Master::exchange(self)
    }
    fn exchange_cycle(&mut self, cycle_us: u32) -> Result<(), String> {
        Master::exchange_cycle(self, cycle_us)
    }
    fn exchange_stats(&self) -> super::super::master::ExchangeStats {
        Master::exchange_stats(self)
    }
    fn inputs(&self, slave: u16) -> Result<Vec<u8>, String> {
        Master::inputs(self, slave)
    }
    fn sdo_read(&mut self, slave: u16, index: u16, sub: u8) -> Result<Vec<u8>, String> {
        Master::sdo_read(self, slave, index, sub)
    }
    fn sdo_write(&mut self, slave: u16, index: u16, sub: u8, bytes: &[u8]) -> Result<(), String> {
        Master::sdo_write(self, slave, index, sub, bytes)
    }
    fn station_alias(
        &mut self,
        expected: &Slave,
        value: Option<u16>,
    ) -> Result<crate::ethercat::StationAlias, String> {
        Master::station_alias(self, expected, value)
    }
    fn download(
        &mut self,
        slave: u16,
        firmware: &foe::Firmware,
        options: &foe::Options,
        report: impl FnMut(foe::Progress) -> bool,
    ) -> Result<(), String> {
        if let Some(target) = self.slaves.iter().find(|s| s.position == slave) {
            crate::ethercat::update::preflight(target, firmware, options)?;
        }
        Master::download(self, slave, firmware, options, report)
    }
}
