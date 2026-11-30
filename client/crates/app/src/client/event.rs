use xlqy_core::{ItemDef, SkillDef, UiEvent, WorldSnapshot};

use super::ConnectionState;

pub enum ServerEvent {
    ReplaceWorld(Box<WorldSnapshot>),
    Catalogue {
        item_defs: Vec<ItemDef>,
        skill_defs: Vec<SkillDef>,
    },
    Heartbeat {
        server_time_ms: u64,
    },
}

pub enum ClientEvent {
    Ui(UiEvent),
    Server(ServerEvent),
    Connection(ConnectionState),
}
