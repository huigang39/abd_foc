pub fn capability() -> crate::AdapterCapability {
    crate::AdapterCapability {
        kind: crate::TransportKind::CanFd,
        name: "CAN-FD",
        available: false,
        reason: crate::tr(
            "CAN-FD backend is not yet configured",
            "CAN-FD 待接入: 适配器型号与协议尚未配置",
        ),
    }
}
