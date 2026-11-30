mod observation;
mod threats;
mod thresholds;
mod transitions;

use super::*;
use xlqy3_shared::assistant_meditation::{Config, Rule};

fn config() -> Config {
    let row = Rule {
        enabled: true,
        threshold_percent: 20,
    };
    Config {
        enabled: true,
        life: row.clone(),
        thew: row.clone(),
        mana: row.clone(),
        pet_life: row,
    }
}

fn actor() -> Observation {
    let full = Vitals {
        current: 100,
        maximum: 100,
    };
    Observation {
        running: true,
        life: full,
        thew: full,
        mana: full,
        pet_life: full,
        ..Default::default()
    }
}
mod profile;
