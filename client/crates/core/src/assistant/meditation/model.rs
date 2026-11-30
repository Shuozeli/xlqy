/// Execution defaults, not the original first-open UI defaults (enabled/20).
#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub life: Rule,
    pub thew: Rule,
    pub mana: Rule,
    pub pet_life: Rule,
}
