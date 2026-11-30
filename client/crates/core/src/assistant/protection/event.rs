/// Source protection-page fields. These edit a draft, never execute an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    Life,
    Thew,
    Mana,
    PetLife,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Green,
    Blue,
    Purple,
    Gold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EfficiencyConfig {
    pub enabled: bool,
    pub interval_seconds: i32,
}

impl Default for EfficiencyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_seconds: 60,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    MeditationMaster(bool),
    MeditationEnabled(Resource, bool),
    MeditationThreshold(Resource, i32),
    EscapeMaster(bool),
    EscapeColor(Color, bool),
    AutoMount(bool),
    EfficiencyEnabled(bool),
    EfficiencyInterval(i32),
}
