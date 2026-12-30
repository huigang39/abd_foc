use crate::transport::ethercat::{DataType, DeviceDescription, Entry, Layout, foe, native};
mod cycle {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ExchangeStats {
        pub frames: u64,
        pub incomplete: u64,
        pub recovered: u64,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum AttemptMode {
        Send = 0,
        Retransmit = 1,
        WaitInFlight = 2,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct TimeoutPlan {
        pub send_us: i32,
        pub inflight_us: i32,
        pub retry1_us: i32,
        pub retry2_us: i32,
    }

    fn fatal_transfer_error(actual: i32) -> Option<String> {
        (actual < -1).then(|| match actual {
            -2 => "EtherCAT PDO 映射尚未建立".into(),
            -4 => "网卡收包失败, 已断开连接".into(),
            -7 => "检测到其他 EtherCAT 通信, 已停止收发".into(),
            _ => "EtherCAT 发包失败, 已断开连接".into(),
        })
    }

    pub(super) fn exchange(
        expected: i32,
        plan: TimeoutPlan,
        stats: &mut ExchangeStats,
        mut transfer: impl FnMut(AttemptMode, i32) -> i32,
    ) -> Result<(), (String, bool)> {
        let mut actual = transfer(AttemptMode::Send, plan.send_us);
        stats.frames += 1;
        if actual == expected && expected > 0 {
            return Ok(());
        }
        if let Some(err) = fatal_transfer_error(actual) {
            stats.incomplete += 1;
            return Err((err, true));
        }

        if actual == -1 && plan.inflight_us > 0 {
            actual = transfer(AttemptMode::WaitInFlight, plan.inflight_us);
            if actual == expected && expected > 0 {
                stats.recovered += 1;
                return Ok(());
            }
            if let Some(err) = fatal_transfer_error(actual) {
                stats.incomplete += 1;
                return Err((err, true));
            }
        }

        stats.incomplete += 1;

        for retry_us in [plan.retry1_us, plan.retry2_us] {
            actual = transfer(AttemptMode::Retransmit, retry_us);
            stats.frames += 1;
            if actual == expected && expected > 0 {
                stats.recovered += 1;
                return Ok(());
            }
            stats.incomplete += 1;
            if let Some(err) = fatal_transfer_error(actual) {
                return Err((err, true));
            }
        }

        Err((
            format!(
                "EtherCAT 连续收包失败, 已断开连接\n\n详情:\n连续 3 次未收到完整 PDO; WKC {actual}/{expected}; 累计未完成收发 {}",
                stats.incomplete
            ),
            false,
        ))
    }
}
pub use cycle::ExchangeStats;
use std::{
    cell::Cell,
    ffi::{CStr, CString, c_char},
    marker::PhantomData,
    sync::atomic::{AtomicBool, Ordering},
};

static LEASE: AtomicBool = AtomicBool::new(false);
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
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
    unsafe { native::ethercat_available() != 0 }
}
pub fn backend_label() -> String {
    let mut data = [0 as c_char; 128];
    unsafe { native::ethercat_backend(data.as_mut_ptr(), data.len() as i32) };
    unsafe { CStr::from_ptr(data.as_ptr()) }
        .to_string_lossy()
        .trim()
        .to_owned()
}
pub fn probe(interface: &str) -> Result<Vec<u16>, String> {
    let (_lease, interface) = Master::acquire(interface)?;
    let mut states = [0u16; 200];
    let result = unsafe {
        native::ethercat_probe(interface.as_ptr(), states.as_mut_ptr(), states.len() as i32)
    };
    if result <= 0 {
        return Err(open_error(result));
    }
    Ok(states[..result as usize].to_vec())
}
fn open_error(result: i32) -> String {
    detail(match result {
        -2 => "无法打开网卡. 请检查 Npcap 和网卡访问权限.",
        -3 => "未收到从站应答, 请确认所选网卡和链路状态.",
        -5 => "链路正在运行, 请先停止其他主站.",
        -6 => "从站数量超过当前支持范围.",
        -7 => FOREIGN_TRAFFIC,
        _ => "无法读取 EtherCAT 链路, 请检查详情.",
    })
}
const FOREIGN_TRAFFIC: &str =
    "检测到其他 EtherCAT 通信. 请停止同一网卡上的其他主站或转发程序后重新扫描.";
fn detail(summary: &str) -> String {
    let mut data = [0 as c_char; 512];
    unsafe { native::ethercat_error(data.as_mut_ptr(), data.len() as i32) };
    let error = unsafe { CStr::from_ptr(data.as_ptr()) }.to_string_lossy();
    let summary = if error.starts_with("External EtherCAT frame:") {
        FOREIGN_TRAFFIC
    } else {
        summary
    };
    if error.is_empty() {
        summary.into()
    } else {
        format!("{summary}\n\n详情:\n{error}")
    }
}
pub struct Master {
    pub slaves: Vec<Slave>,
    expected_wkc: i32,
    mapped: bool,
    running: bool,
    exchange_stats: ExchangeStats,
    transient_op_miss_streak: u8,
    last_error_healthy_op: bool,
    _not_sync: PhantomData<Cell<()>>,
}
impl Master {
    fn acquire(interface: &str) -> Result<(Self, CString), String> {
        if !available() {
            return Err("请安装 Npcap 后重启程序".into());
        }
        if interface.trim().is_empty() {
            return Err("请选择有线网卡".into());
        }
        let max_name = if cfg!(target_os = "windows") { 127 } else { 15 };
        if interface.len() > max_name {
            return Err("网卡名称过长".into());
        }
        let interface = CString::new(interface).map_err(|_| "网卡名称无效")?;
        LEASE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "EtherCAT 已被另一个操作占用, 请先断开连接")?;
        let master = Self {
            slaves: vec![],
            expected_wkc: 0,
            mapped: false,
            running: false,
            exchange_stats: ExchangeStats::default(),
            transient_op_miss_streak: 0,
            last_error_healthy_op: false,
            _not_sync: PhantomData,
        };
        Ok((master, interface))
    }
    pub fn open(interface: &str) -> Result<Self, String> {
        let (mut master, interface) = Self::acquire(interface)?;
        let result = unsafe { native::ethercat_open(interface.as_ptr()) };
        if result <= 0 {
            return Err(open_error(result));
        }
        for position in 1..=result as u16 {
            master.slaves.push(master.read_slave(position)?);
        }
        master.check_health()?;
        Ok(master)
    }
    pub fn check_health(&mut self) -> Result<(), String> {
        let result = unsafe { native::ethercat_health(if self.running { 8 } else { 2 }) };
        if result > 0 {
            return Ok(());
        }
        Err(detail(match result {
            -7 => FOREIGN_TRAFFIC,
            -8 => "从站地址已变化. 请检查其他主站或设备重启后重新扫描",
            -9 => "从站无应答. 请检查网卡, 网线和设备供电后重新扫描",
            -10 => "从站状态异常. 请查看 AL 状态详情, 排除故障后重新扫描",
            -11 => "从站数量或应答数量已变化. 请检查接线和其他主站后重新扫描",
            _ => "网卡访问异常. 请检查网卡和 Npcap 后重新扫描",
        }))
    }
    fn position(&self, slave: u16) -> Result<(), String> {
        if self.slaves.iter().any(|s| s.position == slave) {
            Ok(())
        } else {
            Err("请选择有效从站".into())
        }
    }
    pub fn read_slave(&self, position: u16) -> Result<Slave, String> {
        let mut row: native::Slave = unsafe { std::mem::zeroed() };
        if unsafe { native::ethercat_slave(position, &mut row) } == 0 {
            return Err("读取从站信息失败".into());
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
    pub fn station_alias(
        &mut self,
        expected: &Slave,
        value: Option<u16>,
    ) -> Result<super::StationAlias, String> {
        if self.running {
            return Err("请先停止周期通信, 再配置从站别名".into());
        }
        if !self.slaves.iter().any(|slave| slave.same_device(expected)) {
            return Err("从站信息已变化, 请重新扫描".into());
        }
        super::station_alias::native_access(expected, value)
    }
    const LIVE_SDO_TIMEOUT_US: i32 = 150_000;

    pub fn sdo_read(&mut self, slave: u16, index: u16, sub: u8) -> Result<Vec<u8>, String> {
        self.position(slave)?;
        if self.running {
            return Err("请先停止周期通信, 再读写 SDO".into());
        }
        self.sdo_read_raw(slave, index, sub, 0)
    }
    pub fn sdo_read_live(&mut self, slave: u16, index: u16, sub: u8) -> Result<Vec<u8>, String> {
        self.position(slave)?;
        self.sdo_read_raw(slave, index, sub, Self::LIVE_SDO_TIMEOUT_US)
    }
    fn sdo_read_raw(
        &mut self,
        slave: u16,
        index: u16,
        sub: u8,
        timeout_us: i32,
    ) -> Result<Vec<u8>, String> {
        let mut bytes = vec![0; 4096];
        let size = unsafe {
            native::ethercat_sdo_read_timeout(
                slave,
                index,
                sub,
                bytes.as_mut_ptr(),
                bytes.len() as i32,
                timeout_us,
            )
        };
        if size < 0 {
            return Err(detail(&format!("读取 {index:04X}:{sub:02X} 失败")));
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
            return Err("请先停止周期通信, 再读写 SDO".into());
        }
        self.sdo_write_raw(slave, index, sub, bytes, 0)
    }
    pub fn sdo_write_live(
        &mut self,
        slave: u16,
        index: u16,
        sub: u8,
        bytes: &[u8],
    ) -> Result<(), String> {
        self.position(slave)?;
        self.sdo_write_raw(slave, index, sub, bytes, Self::LIVE_SDO_TIMEOUT_US)
    }
    fn sdo_write_raw(
        &mut self,
        slave: u16,
        index: u16,
        sub: u8,
        bytes: &[u8],
        timeout_us: i32,
    ) -> Result<(), String> {
        if bytes.is_empty() || bytes.len() > 4096 {
            return Err("SDO 数据长度无效".into());
        }
        if unsafe {
            native::ethercat_sdo_write_timeout(
                slave,
                index,
                sub,
                bytes.as_ptr(),
                bytes.len() as i32,
                timeout_us,
            )
        } == 0
        {
            return Err(detail(&format!("写入 {index:04X}:{sub:02X} 失败")));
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
            .ok_or("请选择从站")?;
        if !description
            .identity
            .matches(identity.vendor, identity.product, identity.revision)
        {
            return Err("ESI 型号或版本与设备不匹配".into());
        }
        if !identity.coe() {
            return description.layout(output);
        }
        let assignment = if output { 0x1c12 } else { 0x1c13 };
        let count = self.sdo_read(slave, assignment, 0)?;
        let count = usize::from(*count.first().ok_or("PDO 分配表为空")?);
        if count > 32 {
            return Err("PDO 分配表超过支持范围".into());
        }
        let mut layout = Layout::default();
        for i in 1..=count {
            let data = self.sdo_read(slave, assignment, i as u8)?;
            let pdo =
                u16::from_le_bytes(data.get(..2).ok_or("PDO 分配表不完整")?.try_into().unwrap());
            let count = self.sdo_read(slave, pdo, 0)?;
            let count = *count.first().ok_or("PDO 映射表为空")?;
            for sub in 1..=count {
                let data = self.sdo_read(slave, pdo, sub)?;
                let map = u32::from_le_bytes(
                    data.get(..4).ok_or("PDO 映射表不完整")?.try_into().unwrap(),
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
    pub fn unmap(&mut self) -> Result<(), String> {
        if self.running {
            return Err("请先停止周期通信".into());
        }
        if self.mapped {
            let ok = unsafe { native::ethercat_unmap() } != 0;
            self.mapped = false;
            self.expected_wkc = 0;
            if !ok {
                return Err(detail("无法重建 PDO 映射, 请重新扫描"));
            }
        }
        Ok(())
    }
    pub fn map(&mut self) -> Result<(), String> {
        self.unmap()?;
        self.expected_wkc = unsafe { native::ethercat_map() };
        if self.expected_wkc <= 0 {
            return Err(detail("无法建立 PDO 映射"));
        }
        self.mapped = true;
        for i in 0..self.slaves.len() {
            self.slaves[i] = self.read_slave(self.slaves[i].position)?;
        }
        Ok(())
    }
    pub fn start(&mut self) -> Result<(), String> {
        if !self.mapped {
            return Err("请先建立 PDO 映射".into());
        }
        if unsafe { native::ethercat_start() } == 0 {
            return Err(detail("从站未进入 OP, 请检查 PDO 映射和同步设置"));
        }
        self.running = true;
        self.exchange_stats = ExchangeStats::default();
        self.transient_op_miss_streak = 0;
        self.last_error_healthy_op = false;
        Ok(())
    }
    pub fn safe_op(&mut self) -> Result<(), String> {
        if !self.mapped || unsafe { native::ethercat_state(0, 4) } == 0 {
            return Err(detail("设备未进入 SAFEOP, 请检查 PDO 和同步设置"));
        }
        Ok(())
    }
    pub fn set_watchdog(&mut self, slave: u16, timeout_ms: u32) -> Result<(), String> {
        self.position(slave)?;
        let clamped = timeout_ms.clamp(20, 6_000);
        if unsafe { native::ethercat_watchdog(slave, clamped) } == 0 {
            return Err(detail("配置从站过程数据看门狗失败"));
        }
        Ok(())
    }
    pub fn dc(&mut self, slave: u16, period_us: u32, enabled: bool) -> Result<(), String> {
        self.position(slave)?;
        let ns = period_us.checked_mul(1000).ok_or("DC 周期无效")?;
        if unsafe { native::ethercat_dc(slave, ns, i32::from(enabled)) } == 0 {
            return Err("设备不支持 DC Sync0, 或同步配置失败".into());
        }
        Ok(())
    }
    pub fn enter_preop(&mut self) -> Result<(), String> {
        if self.mapped && self.running {
            let _ = unsafe { native::ethercat_exchange(2_000, 0) };
        }
        self.running = false;
        if unsafe { native::ethercat_state(0, 2) } == 0 {
            return Err(detail("从站未退回 PRE-OP, 请检查设备状态"));
        }
        Ok(())
    }
    pub fn stop(&mut self) -> Result<(), String> {
        let mut exchange_error = None;
        if self.mapped && self.running {
            let sizes: Vec<_> = self
                .slaves
                .iter()
                .map(|s| (s.position, s.output_bits.div_ceil(8)))
                .collect();
            for (position, size) in sizes {
                self.write_outputs(position, &vec![0; size])?;
            }
            exchange_error = self.exchange().err();
        }
        self.running = false;
        if unsafe { native::ethercat_state(0, 2) } == 0 {
            return Err(exchange_error.unwrap_or_else(|| detail("从站未退出运行, 请检查设备状态")));
        }
        Ok(())
    }
    pub fn exchange(&mut self) -> Result<(), String> {
        self.exchange_with_timeout(if cfg!(target_os = "windows") {
            10_000
        } else {
            2_500
        })
    }
    pub fn exchange_cycle(&mut self, cycle_us: u32) -> Result<(), String> {
        let send_us = if cfg!(target_os = "windows") {
            cycle_us.clamp(4_000, 10_000) as i32
        } else {
            cycle_us.clamp(2_000, 5_000) as i32
        };
        self.exchange_with_timeout(send_us)
    }
    pub fn exchange_periodic(&mut self, cycle_us: u32) -> Result<bool, String> {
        match self.exchange_cycle(cycle_us) {
            Ok(()) => Ok(true),
            Err(err) => {
                if self.running && self.last_error_healthy_op && self.transient_op_miss_streak < 2 {
                    self.transient_op_miss_streak += 1;
                    Ok(false)
                } else {
                    self.transient_op_miss_streak = 0;
                    Err(err)
                }
            }
        }
    }
    fn exchange_with_timeout(&mut self, timeout_us: i32) -> Result<(), String> {
        let plan = if cfg!(target_os = "windows") {
            cycle::TimeoutPlan {
                send_us: timeout_us.max(1_000),
                inflight_us: 16_000,
                retry1_us: 20_000,
                retry2_us: 25_000,
            }
        } else {
            cycle::TimeoutPlan {
                send_us: timeout_us.max(500),
                inflight_us: 6_000,
                retry1_us: 10_000,
                retry2_us: 15_000,
            }
        };
        match cycle::exchange(
            self.expected_wkc,
            plan,
            &mut self.exchange_stats,
            |mode, wait_us| unsafe { native::ethercat_exchange(wait_us, mode as i32) },
        ) {
            Ok(()) => {
                self.transient_op_miss_streak = 0;
                self.last_error_healthy_op = false;
                Ok(())
            }
            Err((error, fatal_transport)) => {
                let health_err = self.check_health().err();
                self.last_error_healthy_op = !fatal_transport && health_err.is_none();
                let error = health_err.unwrap_or(error);
                let mut data = [0 as c_char; 512];
                unsafe { native::ethercat_transport_details(data.as_mut_ptr(), data.len() as i32) };
                let details = unsafe { CStr::from_ptr(data.as_ptr()) }.to_string_lossy();
                Err(if details.is_empty() {
                    error
                } else if error.contains("详情:") || error.contains("详情\u{ff1a}") {
                    format!("{error}\n{details}")
                } else {
                    format!("{error}\n\n详情:\n{details}")
                })
            }
        }
    }
    pub fn exchange_stats(&self) -> ExchangeStats {
        self.exchange_stats
    }
    pub fn inputs(&self, slave: u16) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        self.inputs_into(slave, &mut bytes)?;
        Ok(bytes)
    }
    pub fn inputs_into(&self, slave: u16, bytes: &mut Vec<u8>) -> Result<usize, String> {
        self.position(slave)?;
        let length = self
            .slaves
            .iter()
            .find(|s| s.position == slave)
            .ok_or("请选择有效从站")?
            .input_bits
            .div_ceil(8);
        if length > 8192 {
            return Err("PDO 输入长度超过支持范围".into());
        }
        bytes.resize(length, 0);
        let size =
            unsafe { native::ethercat_inputs(slave, bytes.as_mut_ptr(), bytes.len() as i32) };
        if size < 0 {
            return Err("读取 PDO 失败".into());
        }
        let actual = (size as usize).min(length);
        bytes.truncate(actual);
        Ok(actual)
    }
    pub fn inputs_slice<'a>(
        &self,
        slave: u16,
        scratch: &'a mut [u8],
    ) -> Result<Option<&'a [u8]>, String> {
        self.position(slave)?;
        let length = self
            .slaves
            .iter()
            .find(|s| s.position == slave)
            .ok_or("请选择有效从站")?
            .input_bits
            .div_ceil(8);
        if length > 8192 {
            return Err("PDO 输入长度超过支持范围".into());
        }
        if length > scratch.len() {
            return Ok(None);
        }
        let size = unsafe { native::ethercat_inputs(slave, scratch.as_mut_ptr(), length as i32) };
        if size < 0 {
            return Err("读取 PDO 失败".into());
        }
        let actual = (size as usize).min(length);
        Ok(Some(&scratch[..actual]))
    }
    pub fn write_outputs(&mut self, slave: u16, bytes: &[u8]) -> Result<(), String> {
        self.position(slave)?;
        if bytes.len() > 8192
            || unsafe { native::ethercat_outputs(slave, bytes.as_ptr(), bytes.len() as i32) } == 0
        {
            return Err("PDO 输出长度与设备不匹配".into());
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
            return Err("请停止周期通信, 并选择支持 FoE 的从站".into());
        }
        options.validate()?;
        if options.bootstrap && unsafe { native::ethercat_boot(slave) } == 0 {
            return Err(detail("设备无法进入 BOOT, 请核对其升级方式"));
        }
        if !options.bootstrap && unsafe { native::ethercat_state(slave, 2) } == 0 {
            return Err(detail("设备无法进入 PREOP"));
        }
        let mut transport = FoeMailbox { slave };
        let result = foe::download(&mut transport, firmware, options, report);
        let restored = unsafe { native::ethercat_state(slave, 1) } != 0;
        match (result, restored) {
            (Ok(()), false) => Err("文件已传输, 但设备未返回 INIT. 请检查设备状态".into()),
            (r, _) => r,
        }
    }
}
impl Drop for Master {
    fn drop(&mut self) {
        unsafe { native::ethercat_close() };
        LEASE.store(false, Ordering::Release);
    }
}
struct FoeMailbox {
    slave: u16,
}
impl foe::Transport for FoeMailbox {
    fn capacity(&self) -> usize {
        unsafe { native::ethercat_foe_capacity(self.slave) }.max(0) as usize
    }
    fn prepare(&mut self) -> Result<(), String> {
        if unsafe { native::ethercat_foe_drain(self.slave) } == 0 {
            return Err("设备邮箱仍有未处理应答, 请停止其他主站后重试".into());
        }
        Ok(())
    }
    fn send(&mut self, p: &foe::Packet) -> Result<(), String> {
        if unsafe {
            native::ethercat_foe_send(
                self.slave,
                p.opcode,
                p.number,
                p.data.as_ptr(),
                p.data.len() as i32,
            )
        } == 0
        {
            return Err(detail("FoE 数据发送失败"));
        }
        Ok(())
    }
    fn receive(&mut self) -> Result<Option<foe::Packet>, String> {
        let mut data = [0; 1486];
        let n = unsafe {
            native::ethercat_foe_receive(self.slave, data.as_mut_ptr(), data.len() as i32)
        };
        if n < 0 {
            return Err("FoE 邮箱应答长度无效".into());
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

#[cfg(test)]
mod tests {
    use super::cycle::{AttemptMode, ExchangeStats, TimeoutPlan, exchange};

    const PLAN: TimeoutPlan = TimeoutPlan {
        send_us: 4_000,
        inflight_us: 16_000,
        retry1_us: 20_000,
        retry2_us: 25_000,
    };

    #[test]
    fn inflight_wait_recovers_delayed_frame_without_duplicate_send() {
        let mut stats = ExchangeStats::default();
        let mut calls = Vec::new();
        let res = exchange(3, PLAN, &mut stats, |mode, wait_us| {
            calls.push((mode, wait_us));
            match calls.len() {
                1 => -1,
                _ => 3,
            }
        });
        assert_eq!(res, Ok(()));
        assert_eq!(
            calls,
            vec![
                (AttemptMode::Send, 4_000),
                (AttemptMode::WaitInFlight, 16_000)
            ]
        );
        assert_eq!(
            stats,
            ExchangeStats {
                frames: 1,
                incomplete: 0,
                recovered: 1,
            }
        );
    }

    #[test]
    fn wire_loss_retransmits_after_inflight_drain_expires() {
        let mut stats = ExchangeStats::default();
        let mut calls = Vec::new();
        let res = exchange(3, PLAN, &mut stats, |mode, wait_us| {
            calls.push((mode, wait_us));
            match calls.len() {
                1 | 2 => -1,
                _ => 3,
            }
        });
        assert_eq!(res, Ok(()));
        assert_eq!(
            calls,
            vec![
                (AttemptMode::Send, 4_000),
                (AttemptMode::WaitInFlight, 16_000),
                (AttemptMode::Retransmit, 20_000),
            ]
        );
        assert_eq!(
            stats,
            ExchangeStats {
                frames: 2,
                incomplete: 1,
                recovered: 1,
            }
        );
    }

    #[test]
    fn partial_wkc_retransmits_immediately_without_inflight_wait() {
        let mut stats = ExchangeStats::default();
        let mut calls = Vec::new();
        let res = exchange(3, PLAN, &mut stats, |mode, wait_us| {
            calls.push((mode, wait_us));
            match calls.len() {
                1 => 1,
                _ => 3,
            }
        });
        assert_eq!(res, Ok(()));
        assert_eq!(
            calls,
            vec![
                (AttemptMode::Send, 4_000),
                (AttemptMode::Retransmit, 20_000),
            ]
        );
        assert_eq!(
            stats,
            ExchangeStats {
                frames: 2,
                incomplete: 1,
                recovered: 1,
            }
        );
    }

    #[test]
    fn fatal_transport_error_aborts_without_retries() {
        let mut stats = ExchangeStats::default();
        let mut calls = Vec::new();
        let res = exchange(3, PLAN, &mut stats, |mode, wait_us| {
            calls.push((mode, wait_us));
            -7
        });
        assert_eq!(
            res,
            Err(("检测到其他 EtherCAT 通信, 已停止收发".to_owned(), true))
        );
        assert_eq!(calls, vec![(AttemptMode::Send, 4_000)]);
        assert_eq!(stats.incomplete, 1);
    }

    #[test]
    fn three_failed_transmissions_report_non_fatal_wkc_timeout() {
        let mut stats = ExchangeStats::default();
        let mut calls = Vec::new();
        let res = exchange(3, PLAN, &mut stats, |mode, wait_us| {
            calls.push((mode, wait_us));
            -1
        });
        let (msg, fatal) = res.expect_err("must fail after 3 transmissions");
        assert!(!fatal);
        assert!(msg.contains("连续 3 次未收到完整 PDO; WKC -1/3; 累计未完成收发 3"));
        assert_eq!(calls.len(), 4);
        assert_eq!(stats.frames, 3);
        assert_eq!(stats.incomplete, 3);
    }
}
