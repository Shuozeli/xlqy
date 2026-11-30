#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Observation {
    pub run_id: u64,
    pub revision: u64,
    pub running: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Snapshot,
    Change,
    ExchangeStart,
    UserStop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Notice {
    Started,
    Stopped,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Ignore,
    Apply(Option<Notice>),
}
