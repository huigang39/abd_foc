use crate::ethercat::{DataType, DeviceDescription, Entry, Layout, foe, native};
mod cycle;
pub use cycle::ExchangeStats;
use std::{
    cell::Cell,
    ffi::{CStr, CString, c_char},
    marker::PhantomData,
    sync::atomic::{AtomicBool, Ordering},
};

static LEASE: AtomicBool = AtomicBool::new(false);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    pub description: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Slave {
    pub position: u16,
    pub alias: u16,
    pub vendor: u32,
    pub product: u32,
    pub revision: u32,
    pub serial: u32,
    pub state: u16,
    pub al_code: u16,
    pub input_bits: usize,
    pub output_bits: usize,
    pub mailbox_protocols: u16,
    pub name: String,
}
impl Slave {
    pub fn coe(&self) -> bool {
        self.mailbox_protocols & 4 != 0
    }
    pub fn foe(&self) -> bool {
        self.mailbox_protocols & 8 != 0
    }
    pub fn same_device(&self, other: &Self) -> bool {
        self.position == other.position
            && self.alias == other.alias
            && self.vendor == other.vendor
            && self.product == other.product
            && self.revision == other.revision
            && self.serial == other.serial
    }
}
pub fn available() -> bool {
    unsafe { native::foc_ec_available() != 0 }
}
pub fn adapters() -> Result<Vec<Adapter>, String> {
    if !available() {
        return Err("请安装 Npcap 后重启程序。".into());
    }
    let mut rows: Vec<native::Adapter> = (0..64).map(|_| unsafe { std::mem::zeroed() }).collect();
    let count = unsafe { native::foc_ec_adapters(rows.as_mut_ptr(), rows.len() as i32) };
    Ok(rows
        .iter()
        .take(count.max(0) as usize)
        .map(|row| Adapter {
            name: unsafe { CStr::from_ptr(row.name.as_ptr()) }
                .to_string_lossy()
                .into_owned(),
            description: unsafe { CStr::from_ptr(row.description.as_ptr()) }
                .to_string_lossy()
                .into_owned(),
        })
        .collect())
}
pub fn probe(interface: &str) -> Result<Vec<u16>, String> {
    let (_lease, interface) = Master::acquire(interface)?;
    let mut states = [0u16; 200];
    let result = unsafe {
        native::foc_ec_probe(interface.as_ptr(), states.as_mut_ptr(), states.len() as i32)
    };
    if result <= 0 {
        return Err(open_error(result));
    }
    Ok(states[..result as usize].to_vec())
}
fn open_error(result: i32) -> String {
    detail(match result {
        -2 => "无法打开网卡。请检查 Npcap 和网卡访问权限。",
        -3 => "未收到从站应答，请确认所选网卡和链路状态。",
        -5 => "链路正在运行，请先停止其他主站。",
        -6 => "从站数量超过当前支持范围。",
        _ => "无法读取 EtherCAT 链路，请检查技术详情。",
    })
}
fn detail(summary: &str) -> String {
    let mut data = [0 as c_char; 512];
    unsafe { native::foc_ec_error(data.as_mut_ptr(), data.len() as i32) };
    let error = unsafe { CStr::from_ptr(data.as_ptr()) }.to_string_lossy();
    if error.is_empty() {
        summary.into()
    } else {
        format!("{summary}\n\n技术详情：\n{error}")
    }
}
pub struct Master {
    pub slaves: Vec<Slave>,
    expected_wkc: i32,
    mapped: bool,
    running: bool,
    exchange_stats: ExchangeStats,
    _not_sync: PhantomData<Cell<()>>,
}
impl Master {
    fn acquire(interface: &str) -> Result<(Self, CString), String> {
        if !available() {
            return Err("请安装 Npcap 后重启程序。".into());
        }
        if interface.trim().is_empty() {
            return Err("请选择有线网卡。".into());
        }
        let max_name = if cfg!(target_os = "windows") { 127 } else { 15 };
        if interface.len() > max_name {
            return Err("网卡名称过长。".into());
        }
        let interface = CString::new(interface).map_err(|_| "网卡名称无效。")?;
        LEASE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "EtherCAT 已被另一个操作占用，请先断开连接。")?;
        let master = Self {
            slaves: vec![],
            expected_wkc: 0,
            mapped: false,
            running: false,
            exchange_stats: ExchangeStats::default(),
            _not_sync: PhantomData,
        };
        Ok((master, interface))
    }
    pub fn open(interface: &str) -> Result<Self, String> {
        let (mut master, interface) = Self::acquire(interface)?;
        let result = unsafe { native::foc_ec_open(interface.as_ptr()) };
        if result <= 0 {
            return Err(open_error(result));
        }
        for position in 1..=result as u16 {
            master.slaves.push(master.read_slave(position)?);
        }
        Ok(master)
    }
    fn position(&self, slave: u16) -> Result<(), String> {
        if self.slaves.iter().any(|s| s.position == slave) {
            Ok(())
        } else {
            Err("请选择有效从站。".into())
        }
    }
    pub fn read_slave(&self, position: u16) -> Result<Slave, String> {
        let mut row: native::Slave = unsafe { std::mem::zeroed() };
        if unsafe { native::foc_ec_slave(position, &mut row) } == 0 {
            return Err("读取从站信息失败。".into());
        }
        Ok(Slave {
            position: row.position,
            alias: row.alias,
            vendor: row.vendor,
            product: row.product,
            revision: row.revision,
            serial: row.serial,
            state: row.state,
            al_code: row.al_code,
            input_bits: row.input_bits as usize,
            output_bits: row.output_bits as usize,
            mailbox_protocols: row.mailbox_protocols,
            name: unsafe { CStr::from_ptr(row.name.as_ptr()) }
                .to_string_lossy()
                .into_owned(),
        })
    }
    pub fn sdo_read(&mut self, slave: u16, index: u16, sub: u8) -> Result<Vec<u8>, String> {
        self.position(slave)?;
        if self.running {
            return Err("请先停止周期通信，再读写 SDO。".into());
        }
        let mut bytes = vec![0; 4096];
        let size = unsafe {
            native::foc_ec_sdo_read(slave, index, sub, bytes.as_mut_ptr(), bytes.len() as i32)
        };
        if size < 0 {
            return Err(detail(&format!("读取 {index:04X}:{sub:02X} 失败。")));
        }
        bytes.truncate(size as usize);
        Ok(bytes)
    }
    pub fn sdo_write(
        &mut self,
        slave: u16,
        index: u16,
        sub: u8,
        bytes: &[u8],
    ) -> Result<(), String> {
        self.position(slave)?;
        if self.running {
            return Err("请先停止周期通信，再读写 SDO。".into());
        }
        if bytes.is_empty() || bytes.len() > 4096 {
            return Err("SDO 数据长度无效。".into());
        }
        if unsafe {
            native::foc_ec_sdo_write(slave, index, sub, bytes.as_ptr(), bytes.len() as i32)
        } == 0
        {
            return Err(detail(&format!("写入 {index:04X}:{sub:02X} 失败。")));
        }
        Ok(())
    }
    pub fn layout(
        &mut self,
        slave: u16,
        output: bool,
        description: &DeviceDescription,
    ) -> Result<Layout, String> {
        let identity = self
            .slaves
            .iter()
            .find(|s| s.position == slave)
            .ok_or("请选择从站。")?;
        if !description
            .identity
            .matches(identity.vendor, identity.product, identity.revision)
        {
            return Err("ESI 型号或版本与设备不匹配。".into());
        }
        if !identity.coe() {
            return description.layout(output);
        }
        let assignment = if output { 0x1c12 } else { 0x1c13 };
        let count = self.sdo_read(slave, assignment, 0)?;
        let count = usize::from(*count.first().ok_or("PDO 分配表为空。")?);
        if count > 32 {
            return Err("PDO 分配表超过支持范围。".into());
        }
        let mut layout = Layout::default();
        for i in 1..=count {
            let data = self.sdo_read(slave, assignment, i as u8)?;
            let pdo = u16::from_le_bytes(
                data.get(..2)
                    .ok_or("PDO 分配表不完整。")?
                    .try_into()
                    .unwrap(),
            );
            let count = self.sdo_read(slave, pdo, 0)?;
            let count = *count.first().ok_or("PDO 映射表为空。")?;
            for sub in 1..=count {
                let data = self.sdo_read(slave, pdo, sub)?;
                let map = u32::from_le_bytes(
                    data.get(..4)
                        .ok_or("PDO 映射表不完整。")?
                        .try_into()
                        .unwrap(),
                );
                let index = (map >> 16) as u16;
                let subindex = (map >> 8) as u8;
                let bits = (map & 255) as usize;
                let entry = description
                    .entry(output, index, subindex, bits)
                    .cloned()
                    .unwrap_or(Entry {
                        index,
                        subindex,
                        name: format!("{index:04X}:{subindex:02X}"),
                        bit_offset: 0,
                        bit_length: bits,
                        data_type: DataType::Bytes,
                    });
                layout.append(entry)?;
            }
        }
        Ok(layout)
    }
    pub fn map(&mut self) -> Result<(), String> {
        if self.running {
            return Err("请先停止周期通信。".into());
        }
        if self.mapped {
            if unsafe { native::foc_ec_unmap() } == 0 {
                return Err("无法重建 PDO 映射，请重新扫描。".into());
            }
            self.mapped = false;
        }
        self.expected_wkc = unsafe { native::foc_ec_map() };
        if self.expected_wkc <= 0 {
            return Err(detail("无法建立 PDO 映射。"));
        }
        self.mapped = true;
        for i in 0..self.slaves.len() {
            self.slaves[i] = self.read_slave(self.slaves[i].position)?;
        }
        Ok(())
    }
    pub fn start(&mut self) -> Result<(), String> {
        if !self.mapped {
            return Err("请先建立 PDO 映射。".into());
        }
        if unsafe { native::foc_ec_start() } == 0 {
            return Err(detail("从站未进入 OP，请检查 PDO 映射和同步设置。"));
        }
        self.running = true;
        self.exchange_stats = ExchangeStats::default();
        Ok(())
    }
    pub fn safe_op(&mut self) -> Result<(), String> {
        if !self.mapped || unsafe { native::foc_ec_state(0, 4) } == 0 {
            return Err(detail("设备未进入 SAFEOP，请检查 PDO 和同步设置。"));
        }
        Ok(())
    }
    pub fn dc(&mut self, slave: u16, period_us: u32, enabled: bool) -> Result<(), String> {
        self.position(slave)?;
        let ns = period_us.checked_mul(1000).ok_or("DC 周期无效。")?;
        if unsafe { native::foc_ec_dc(slave, ns, i32::from(enabled)) } == 0 {
            return Err("设备不支持 DC Sync0，或同步配置失败。".into());
        }
        Ok(())
    }
    pub fn stop(&mut self) -> Result<(), String> {
        if self.mapped {
            let sizes: Vec<_> = self
                .slaves
                .iter()
                .map(|s| (s.position, s.output_bits.div_ceil(8)))
                .collect();
            for (position, size) in sizes {
                self.write_outputs(position, &vec![0; size])?;
            }
            let _ = self.exchange();
        }
        self.running = false;
        if unsafe { native::foc_ec_state(0, 2) } == 0 {
            return Err(detail("从站未退出运行，请检查设备状态。"));
        }
        Ok(())
    }
    pub fn exchange(&mut self) -> Result<(), String> {
        cycle::exchange(self.expected_wkc, &mut self.exchange_stats, || unsafe {
            native::foc_ec_exchange(if cfg!(target_os = "windows") {
                10_000
            } else {
                2000
            })
        })
        .map_err(|error| {
            let mut data = [0 as c_char; 512];
            unsafe { native::foc_ec_transport_details(data.as_mut_ptr(), data.len() as i32) };
            let details = unsafe { CStr::from_ptr(data.as_ptr()) }.to_string_lossy();
            if details.is_empty() {
                error
            } else if error.contains("技术详情：") {
                format!("{error}\n{details}")
            } else {
                format!("{error}\n\n技术详情：\n{details}")
            }
        })
    }
    pub fn exchange_stats(&self) -> ExchangeStats {
        self.exchange_stats
    }
    pub fn inputs(&self, slave: u16) -> Result<Vec<u8>, String> {
        self.position(slave)?;
        let length = self
            .slaves
            .iter()
            .find(|s| s.position == slave)
            .unwrap()
            .input_bits
            .div_ceil(8);
        if length > 8192 {
            return Err("PDO 输入长度超过支持范围。".into());
        }
        let mut bytes = vec![0; length];
        let size = unsafe { native::foc_ec_inputs(slave, bytes.as_mut_ptr(), bytes.len() as i32) };
        if size < 0 {
            return Err("读取 PDO 失败。".into());
        }
        bytes.truncate(size as usize);
        Ok(bytes)
    }
    pub fn write_outputs(&mut self, slave: u16, bytes: &[u8]) -> Result<(), String> {
        self.position(slave)?;
        if bytes.len() > 8192
            || unsafe { native::foc_ec_outputs(slave, bytes.as_ptr(), bytes.len() as i32) } == 0
        {
            return Err("PDO 输出长度与设备不匹配。".into());
        }
        Ok(())
    }
    pub fn download(
        &mut self,
        slave: u16,
        firmware: &foe::Firmware,
        options: &foe::Options,
        report: impl FnMut(foe::Progress) -> bool,
    ) -> Result<(), String> {
        self.position(slave)?;
        if self.running || !self.slaves.iter().any(|s| s.position == slave && s.foe()) {
            return Err("请停止周期通信，并选择支持 FoE 的从站。".into());
        }
        options.validate()?;
        let target = self
            .slaves
            .iter()
            .find(|s| s.position == slave)
            .ok_or("请选择有效从站。")?;
        crate::ethercat::update::preflight(target, firmware, options)?;
        if options.bootstrap && unsafe { native::foc_ec_boot(slave) } == 0 {
            return Err(detail("设备无法进入 BOOT，请核对其升级方式。"));
        }
        if !options.bootstrap && unsafe { native::foc_ec_state(slave, 2) } == 0 {
            return Err(detail("设备无法进入 PREOP。"));
        }
        let mut transport = FoeMailbox { slave };
        let result = foe::download(&mut transport, firmware, options, report);
        let restored = unsafe { native::foc_ec_state(slave, 1) } != 0;
        match (result, restored) {
            (Ok(()), false) => Err("文件已传输，但设备未返回 INIT。请检查设备状态。".into()),
            (r, _) => r,
        }
    }
}
impl Drop for Master {
    fn drop(&mut self) {
        unsafe { native::foc_ec_close() };
        LEASE.store(false, Ordering::Release);
    }
}
struct FoeMailbox {
    slave: u16,
}
impl foe::Transport for FoeMailbox {
    fn capacity(&self) -> usize {
        unsafe { native::foc_ec_foe_capacity(self.slave) }.max(0) as usize
    }
    fn prepare(&mut self) -> Result<(), String> {
        if unsafe { native::foc_ec_foe_drain(self.slave) } == 0 {
            return Err("设备邮箱仍有未处理应答，请停止其他主站后重试。".into());
        }
        Ok(())
    }
    fn send(&mut self, p: &foe::Packet) -> Result<(), String> {
        if unsafe {
            native::foc_ec_foe_send(
                self.slave,
                p.opcode,
                p.number,
                p.data.as_ptr(),
                p.data.len() as i32,
            )
        } == 0
        {
            return Err(detail("FoE 数据发送失败。"));
        }
        Ok(())
    }
    fn receive(&mut self) -> Result<Option<foe::Packet>, String> {
        let mut data = [0; 1486];
        let n =
            unsafe { native::foc_ec_foe_receive(self.slave, data.as_mut_ptr(), data.len() as i32) };
        if n < 0 {
            return Err("FoE 邮箱应答长度无效。".into());
        }
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(foe::Packet {
            opcode: data[0],
            number: u32::from_le_bytes(data[2..6].try_into().unwrap()),
            data: data[6..n as usize].to_vec(),
        }))
    }
}
