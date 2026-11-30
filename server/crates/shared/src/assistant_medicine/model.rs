use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub enabled: bool,
    pub threshold_percent: i32,
    pub interval_seconds: i32,
    pub item_name: String,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_percent: 50,
            interval_seconds: 2,
            item_name: String::new(),
        }
    }
}

/// Missing protection fields mean disabled, never implicitly activate a newly
/// introduced behavior. Fresh original-UI master defaults are an explicit UI
/// initialization choice, not a migration side effect.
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
