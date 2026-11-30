use xlqy_core::{UiModel, WorldSnapshot};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectionState {
    #[default]
    Connecting,
    Live,
    Lost,
}

#[derive(Default)]
pub struct ClientState {
    pub(crate) world: WorldSnapshot,
    pub(crate) ui: UiModel,
    pub(crate) connection: ConnectionState,
    pub(crate) last_heartbeat_ms: Option<u64>,
}

impl ClientState {
    pub fn with_world(world: WorldSnapshot) -> Self {
        Self {
            world,
            ..Self::default()
        }
    }

    pub fn world(&self) -> &WorldSnapshot {
        &self.world
    }

    pub fn connection(&self) -> ConnectionState {
        self.connection
    }

    pub fn last_heartbeat_ms(&self) -> Option<u64> {
        self.last_heartbeat_ms
    }
}
