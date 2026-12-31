//! How many reports may leave: a fault that comes back every frame, or at
//! every start, is one report and not a flood.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

const PER_RUN: usize = 5;
const PER_DAY: u32 = 10;
const SAME_PER_DAY: u32 = 3;

#[derive(Default, Serialize, Deserialize)]
struct Day {
    /// Days since 1970.
    day: u64,
    total: u32,
    same: BTreeMap<String, u32>,
}

pub(super) struct Budget {
    run: HashSet<String>,
    today: Day,
}

impl Budget {
    /// `saved`: what [`Budget::save`] gave, or anything else for none.
    pub fn new(saved: &str) -> Self {
        Self { run: HashSet::new(), today: serde_json::from_str(saved).unwrap_or_default() }
    }

    pub fn save(&self) -> String {
        serde_json::to_string(&self.today).unwrap_or_default()
    }

    /// Whether this error may be reported now; counts it if so.
    pub fn take(&mut self, kind: &str, message: &str, day: u64) -> bool {
        // Errors that differ only in a number are the same one.
        let words: String = message.chars().filter(|c| !c.is_ascii_digit()).collect();
        let key = blake3::hash(format!("{kind}\n{words}").as_bytes()).to_hex()[..16].to_owned();
        if self.today.day != day {
            self.today = Day { day, ..Day::default() };
        }
        let same = self.today.same.get(&key).copied().unwrap_or(0);
        if self.run.len() >= PER_RUN
            || self.run.contains(&key)
            || self.today.total >= PER_DAY
            || same >= SAME_PER_DAY
        {
            return false;
        }
        self.today.same.insert(key.clone(), same + 1);
        self.today.total += 1;
        self.run.insert(key);
        true
    }
}
