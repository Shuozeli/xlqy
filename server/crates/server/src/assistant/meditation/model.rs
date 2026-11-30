#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum State {
    #[default]
    Normal,
    Sitting,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pose {
    #[default]
    Stand,
    Run,
    Sit,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Resource {
    Life,
    Thew,
    Mana,
    PetLife,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Vitals {
    pub current: i32,
    pub maximum: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Observation {
    pub running: bool,
    pub dead: bool,
    /// OnNormal is blocked by NPC_MAGIC, NPC_GET and NPC_DIG.
    pub casting_or_gathering: bool,
    /// Source AutoEscape is evaluated before AutoSit, never afterward.
    pub escape_selected: bool,
    pub pose: Pose,
    pub mounted: bool,
    pub chaser_within_800: bool,
    pub life: Vitals,
    pub thew: Vitals,
    pub mana: Vitals,
    pub pet_life: Vitals,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Stand,
    Dismount,
    Sit,
    /// Source RandomMove keeps the old destination only while already running.
    RandomMove {
        reuse_destination: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub state: State,
    pub triggered_by: Option<Resource>,
    pub commands: Vec<Command>,
}
