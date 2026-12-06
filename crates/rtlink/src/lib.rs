pub mod canfd;
pub mod ethercat;
pub mod jlink;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransportKind {
    Jlink,
    Ethercat,
    CanFd,
}
impl TransportKind {
    pub fn capability(self) -> AdapterCapability {
        match self {
            Self::Jlink => jlink::capability(),
            Self::Ethercat => ethercat::capability(),
            Self::CanFd => canfd::capability(),
        }
    }
}

pub struct AdapterCapability {
    pub kind: TransportKind,
    pub name: &'static str,
    pub available: bool,
    pub reason: &'static str,
}

pub fn capabilities() -> [AdapterCapability; 3] {
    [
        TransportKind::Jlink,
        TransportKind::Ethercat,
        TransportKind::CanFd,
    ]
    .map(TransportKind::capability)
}


