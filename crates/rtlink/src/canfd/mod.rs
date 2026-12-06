pub fn capability() -> crate::AdapterCapability {
    crate::AdapterCapability {
        kind: crate::TransportKind::CanFd,
        name: "CAN FD",
        available: false,
        reason: "周立功 CAN FD 待接入：型号和控制协议待定。",
    }
}
