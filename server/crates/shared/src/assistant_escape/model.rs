use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub enabled: bool,
    #[serde(default)]
    pub green: bool,
    #[serde(default)]
    pub blue: bool,
    #[serde(default)]
    pub purple: bool,
    #[serde(default)]
    pub gold: bool,
}
