/// Client a connected character uses (`ClientKind` on the wire).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OnlineClient {
    /// Not connected, or a peer that does not report its client.
    #[default]
    Unknown,
    /// The graphical client (desktop, Electron or graphical browser build).
    Desktop,
    /// The text-only web client.
    Web,
}

impl OnlineClient {
    /// Wire value of the generated `ClientKind`; unknown values fail closed.
    pub fn from_wire(value: u8) -> Self {
        match value {
            1 => Self::Desktop,
            2 => Self::Web,
            _ => Self::Unknown,
        }
    }

    /// Wire value sent in `C2sLogin.client_kind`.
    pub fn wire_value(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::Desktop => 1,
            Self::Web => 2,
        }
    }

    /// Indicator text for an online character. `None` when offline.
    pub fn indicator(self, online: bool) -> Option<&'static str> {
        online.then_some(match self {
            Self::Web => crate::tr!("网页端在线"),
            Self::Desktop => crate::tr!("客户端在线"),
            Self::Unknown => crate::tr!("在线"),
        })
    }
}
