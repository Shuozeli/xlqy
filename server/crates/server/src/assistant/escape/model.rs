#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum State {
    #[default]
    Normal,
    /// Source m_NpcClass remembers the selected checkbox threshold, not the
    /// actual class of the monster that caused entry.
    Escaping { minimum_class: u8 },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Observation {
    pub running: bool,
    pub dead: bool,
    pub casting_or_gathering: bool,
    pub moving: bool,
    /// GetBossNpc(1..=4, distance), in checkbox order.
    pub within_700: [bool; 4],
    pub within_800: [bool; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    ResetNpcName,
    RandomMove { reuse_destination: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub state: State,
    pub commands: Vec<Command>,
}
