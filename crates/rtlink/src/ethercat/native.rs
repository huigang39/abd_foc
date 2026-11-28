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
    pub fn foc_ec_available() -> c_int;
    pub fn foc_ec_adapters(items: *mut Adapter, capacity: c_int) -> c_int;
    pub fn foc_ec_open(interface: *const c_char) -> c_int;
    pub fn foc_ec_probe(interface: *const c_char, states: *mut u16, capacity: c_int) -> c_int;
    pub fn foc_ec_close();
    pub fn foc_ec_slave(position: u16, slave: *mut Slave) -> c_int;
    pub fn foc_ec_state(slave: u16, state: u16) -> c_int;
    pub fn foc_ec_map() -> c_int;
    pub fn foc_ec_unmap() -> c_int;
    pub fn foc_ec_start() -> c_int;
    pub fn foc_ec_dc(slave: u16, period_ns: u32, enable: c_int) -> c_int;
    pub fn foc_ec_exchange(timeout_us: c_int) -> c_int;
    pub fn foc_ec_transport_details(data: *mut c_char, capacity: c_int);
    pub fn foc_ec_inputs(slave: u16, data: *mut u8, capacity: c_int) -> c_int;
    pub fn foc_ec_outputs(slave: u16, data: *const u8, size: c_int) -> c_int;
    pub fn foc_ec_sdo_read(
        slave: u16,
        index: u16,
        sub: u8,
        data: *mut u8,
        capacity: c_int,
    ) -> c_int;
    pub fn foc_ec_sdo_write(slave: u16, index: u16, sub: u8, data: *const u8, size: c_int)
    -> c_int;
    pub fn foc_ec_error(data: *mut c_char, capacity: c_int);
    pub fn foc_ec_boot(slave: u16) -> c_int;
    pub fn foc_ec_foe_capacity(slave: u16) -> c_int;
    pub fn foc_ec_foe_drain(slave: u16) -> c_int;
    pub fn foc_ec_foe_send(
        slave: u16,
        opcode: u8,
        number: u32,
        data: *const u8,
        size: c_int,
    ) -> c_int;
    pub fn foc_ec_foe_receive(slave: u16, data: *mut u8, capacity: c_int) -> c_int;
}
