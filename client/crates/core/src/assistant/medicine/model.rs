/// Original editable numeric fields; do not clamp to combobox suggestions.
#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub life: Rule,
    pub thew: Rule,
    pub mana: Rule,
    pub pet_life: Rule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resource {
    Life,
    Thew,
    Mana,
    PetLife,
}

impl Config {
    pub fn rule(&self, resource: Resource) -> &Rule {
        match resource {
            Resource::Life => &self.life,
            Resource::Thew => &self.thew,
            Resource::Mana => &self.mana,
            Resource::PetLife => &self.pet_life,
        }
    }

    pub fn rule_mut(&mut self, resource: Resource) -> &mut Rule {
        match resource {
            Resource::Life => &mut self.life,
            Resource::Thew => &mut self.thew,
            Resource::Mana => &mut self.mana,
            Resource::PetLife => &mut self.pet_life,
        }
    }
}
