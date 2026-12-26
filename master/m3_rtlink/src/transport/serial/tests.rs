use super::*;

#[test]
fn memory_serial_stream_reads_and_records_writes() {
    let mut stream = MemorySerialStream::default();
    stream.write_all(&[0x55, 0xAA]).unwrap();
    assert_eq!(stream.tx_log, vec![vec![0x55, 0xAA]]);
    stream.push_rx(&[1, 2, 3, 4]);
    let mut buf = [0u8; 2];
    assert_eq!(stream.read_available(&mut buf).unwrap(), 2);
    assert_eq!(buf, [1, 2]);
    stream.clear_buffers().unwrap();
    assert_eq!(stream.read_available(&mut buf).unwrap(), 0);
}

#[test]
fn serial_config_defaults_match_ld_torque_sensor() {
    let cfg = SerialConfig::default();
    assert_eq!(cfg.baud_rate, 256_000);
    assert_eq!(cfg.data_bits, 8);
    assert_eq!(cfg.parity, SerialParity::None);
    assert_eq!(cfg.stop_bits, SerialStopBits::One);
    assert_eq!(SerialParity::parse("even"), SerialParity::Even);
    assert_eq!(SerialStopBits::parse("2").as_u8(), 2);
}

#[test]
fn serial_capability_is_reported() {
    let cap = capability();
    assert_eq!(cap.kind, crate::transport::TransportKind::Serial);
    assert_eq!(cap.name, "serial");
    assert!(cap.available);
}
