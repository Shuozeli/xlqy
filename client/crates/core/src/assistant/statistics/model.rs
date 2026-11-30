/// Original Assistant.cpp actions Button12 (refresh) and Button13 (reset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Refresh,
    Clear,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedCount {
    pub name: String,
    pub amount: u64,
}

/// Published Memo6 observation, not the assistant's live running counters.
/// Attempts and actual item quantities deliberately have separate fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub sequence: u64,
    pub running_ms: u64,
    pub combat_ms: u64,
    pub kills: u64,
    pub deaths: u64,
    pub experience: i64,
    pub numen: i64,
    pub pickup_attempts: u64,
    pub gather_attempts: u64,
    pub mining_attempts: u64,
    pub skinning_attempts: u64,
    pub named_items: Vec<NamedCount>,
    pub named_kills: Vec<NamedCount>,
    pub named_uses: Vec<NamedCount>,
}
