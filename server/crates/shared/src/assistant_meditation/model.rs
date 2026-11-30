use serde::{Deserialize, Serialize};

/// Original editable percent, not restricted to the dropdown's suggestions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub enabled: bool,
    pub threshold_percent: i32,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_percent: 50,
        }
    }
}

/// Missing saved settings must not enable a newly introduced running behavior.
/// Original first-open UI defaults (enabled rows at 20) are a separate draft.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub enabled: bool,
    #[serde(default)]
    pub life: Rule,
    #[serde(default)]
    pub thew: Rule,
    #[serde(default)]
    pub mana: Rule,
    #[serde(default)]
    pub pet_life: Rule,
}
