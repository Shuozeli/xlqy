use crate::assistant::{escape, meditation};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum State {
    #[default]
    Normal,
    Sitting,
    Escaping {
        minimum_class: u8,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Observation {
    pub meditation_config: xlqy3_shared::assistant_meditation::Config,
    pub escape_config: xlqy3_shared::assistant_escape::Config,
    pub meditation: meditation::Observation,
    pub escape: escape::Observation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Stand,
    Dismount,
    Sit,
    RandomMove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Token {
    pub run_id: u64,
    pub revision: u64,
    pub id: u64,
    pub commands: Vec<Command>,
}
