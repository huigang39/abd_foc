use std::ffi::{c_char, c_int};
#[repr(C)]
pub struct Adapter {
    pub name: [c_char; 128],
    pub description: [c_char; 128],
}
#[repr(C)]
pub struct Slave {
    pub vendor: u32,
    pub product: u32,
    pub revision: u32,
    pub serial: u32,
    pub input_bits: u32,
    pub output_bits: u32,
    pub position: u16,
    pub alias: u16,
    pub state: u16,
    pub al_code: u16,
    pub mailbox_protocols: u16,
    pub reserved: u16,
    pub name: [c_char; 128],
}
unsafe extern "C" {
    pub fn abd_ethercat_available() -> c_int;
    pub fn abd_ethercat_adapters(items: *mut Adapter, capacity: c_int) -> c_int;
    pub fn abd_ethercat_open(interface: *const c_char) -> c_int;
    pub fn abd_ethercat_probe(interface: *const c_char, states: *mut u16, capacity: c_int)
    -> c_int;
    pub fn abd_ethercat_close();
    pub fn abd_ethercat_health(expected_state: u16) -> c_int;
    pub fn abd_ethercat_slave(position: u16, slave: *mut Slave) -> c_int;
    pub fn abd_ethercat_alias_begin(slave: u16, owner: *mut u8) -> c_int;
    pub fn abd_ethercat_alias_error(data: *mut c_char, capacity: c_int);
    pub fn abd_ethercat_alias_end(slave: u16, owner: u8) -> c_int;
    pub fn abd_ethercat_alias_header(slave: u16, data: *mut u8) -> c_int;
    pub fn abd_ethercat_alias_word(slave: u16, word: u16, value: u16) -> c_int;
    pub fn abd_ethercat_alias_active(slave: u16, value: *mut u16) -> c_int;
    pub fn abd_ethercat_state(slave: u16, state: u16) -> c_int;
    pub fn abd_ethercat_map() -> c_int;
    pub fn abd_ethercat_unmap() -> c_int;
    pub fn abd_ethercat_start() -> c_int;
    pub fn abd_ethercat_dc(slave: u16, period_ns: u32, enable: c_int) -> c_int;
    pub fn abd_ethercat_exchange(timeout_us: c_int, retry: c_int) -> c_int;
    pub fn abd_ethercat_transport_details(data: *mut c_char, capacity: c_int);
    pub fn abd_ethercat_inputs(slave: u16, data: *mut u8, capacity: c_int) -> c_int;
    pub fn abd_ethercat_outputs(slave: u16, data: *const u8, size: c_int) -> c_int;
    pub fn abd_ethercat_sdo_read(
        slave: u16,
        index: u16,
        sub: u8,
        data: *mut u8,
        capacity: c_int,
    ) -> c_int;
    pub fn abd_ethercat_sdo_write(
        slave: u16,
        index: u16,
        sub: u8,
        data: *const u8,
        size: c_int,
    ) -> c_int;
    pub fn abd_ethercat_error(data: *mut c_char, capacity: c_int);
    pub fn abd_ethercat_boot(slave: u16) -> c_int;
    pub fn abd_ethercat_foe_capacity(slave: u16) -> c_int;
    pub fn abd_ethercat_foe_drain(slave: u16) -> c_int;
    pub fn abd_ethercat_foe_send(
        slave: u16,
        opcode: u8,
        number: u32,
        data: *const u8,
        size: c_int,
    ) -> c_int;
    pub fn abd_ethercat_foe_receive(slave: u16, data: *mut u8, capacity: c_int) -> c_int;
}
