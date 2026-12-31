//! Which gifts there are (`data/operations/holiday_gifts.json`). Read once at
//! start and checked; never served to clients.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{ensure, Context, Result};
use chrono::NaiveDate;
use serde::Deserialize;

use crate::items::{ItemCatalogue, SOURCE_STACK_LIMIT};
use crate::reward_grant::RewardEntry;

#[cfg(test)]
pub(super) const PATH: &str = "operations/holiday_gifts.json";
const FORMAT: &str = "xlqy-holiday-gifts";
const VERSION: u32 = 1;
const MOST_USABLE_DAYS: u16 = 366;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct File {
    pub(crate) format: String,
    pub(crate) version: u32,
    /// For whoever edits it.
    #[serde(rename = "provenance")]
    pub(crate) _provenance: String,
    pub(crate) gifts: Vec<Gift>,
}

/// One gift: every account that is in the game on one of its days gets it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Gift {
    /// Kept in the save with every account that got it.
    pub id: String,
    pub title: String,
    /// The lines of the mail; [`super::letter`] adds those with dates and maps.
    pub letter: Vec<String>,
    pub(crate) from: Day,
    pub(crate) to: Day,
    /// The items work until the end of this many days after the mail came.
    pub(crate) usable_days: u16,
    pub bound: bool,
    pub(crate) items: Vec<GiftItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GiftItem {
    pub(crate) name: String,
    pub(crate) count: u16,
}

/// A day as the inventory counts them, written `2027-01-01`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Day(pub(crate) i32);

impl TryFrom<String> for Day {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let date = NaiveDate::parse_from_str(&text, "%Y-%m-%d").ok();
        // Only the one way to write a day: no `2027-1-1`.
        date.filter(|date| date.to_string() == text)
            .and_then(|date| i32::try_from((date - NaiveDate::default()).num_days()).ok())
            .map(Self)
            .ok_or_else(|| format!("'{text}' is no day"))
    }
}

impl Gift {
    pub(super) fn runs_on(&self, today: i32) -> bool {
        (self.from.0..=self.to.0).contains(&today)
    }

    /// The last day on which the items of a mail that came on `day` work.
    pub(super) fn last_day(&self, day: i32) -> i32 {
        day + i32::from(self.usable_days)
    }

    pub(super) fn contains(&self, item: &str) -> bool {
        self.items.iter().any(|gift| gift.name == item)
    }

    pub(super) fn rewards(&self) -> Vec<RewardEntry> {
        let item = |item: &GiftItem| RewardEntry::Item {
            name: item.name.clone(),
            count: u32::from(item.count),
        };
        self.items.iter().map(item).collect()
    }

    fn check(&self, items: &ItemCatalogue) -> Result<()> {
        let plain = |letter: char| matches!(letter, 'a'..='z' | '0'..='9' | '_');
        ensure!(
            !self.id.is_empty() && self.id.chars().all(plain),
            "an id has only small letters, digits and _"
        );
        let line = |text: &String| !text.trim().is_empty() && !text.contains('\n');
        ensure!(line(&self.title), "the title is not one line");
        ensure!(
            !self.letter.is_empty() && self.letter.iter().all(line),
            "the letter has an empty line, or none"
        );
        ensure!(self.from <= self.to, "it ends before it begins");
        ensure!(
            (1..=MOST_USABLE_DAYS).contains(&self.usable_days),
            "usable_days is not 1 to {MOST_USABLE_DAYS}"
        );
        ensure!(!self.items.is_empty(), "it is empty");
        let mut names = HashSet::new();
        for item in &self.items {
            ensure!(names.insert(&item.name), "'{}' is there twice", item.name);
            ensure!(
                (1..=SOURCE_STACK_LIMIT).contains(&item.count),
                "the count of '{}' is not 1 to {SOURCE_STACK_LIMIT}",
                item.name
            );
            let known = items.definition(&item.name);
            let known = known.with_context(|| format!("there is no item '{}'", item.name))?;
            ensure!(!known.kind.equipment, "'{}' is equipment", item.name);
        }
        Ok(())
    }
}

/// Read and check the gifts; the rules of 3.0 are loaded already.
pub(super) fn load(data: &Path, items: &ItemCatalogue) -> Result<Vec<Gift>> {
    let path = data.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
    let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    let file = crate::world_tables_fbs::goals_gifts::decode_holiday_gifts(&bytes)
        .with_context(|| format!("decode {}", path.display()))?;
    validate(file, items).with_context(|| format!("check {}", path.display()))
}

#[cfg(test)]
pub(super) fn parse(bytes: &[u8], items: &ItemCatalogue) -> Result<Vec<Gift>> {
    let file: File = serde_json::from_slice(bytes)?;
    validate(file, items)
}

fn validate(file: File, items: &ItemCatalogue) -> Result<Vec<Gift>> {
    ensure!(
        file.format == FORMAT && file.version == VERSION,
        "unknown format"
    );
    let mut ids = HashSet::new();
    for gift in &file.gifts {
        gift.check(items)
            .with_context(|| format!("the gift '{}'", gift.id))?;
        ensure!(ids.insert(&gift.id), "two gifts are called '{}'", gift.id);
    }
    Ok(file.gifts)
}
