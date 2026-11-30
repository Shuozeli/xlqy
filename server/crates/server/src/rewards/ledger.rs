//! The durable reward ledger (design §2.6, §3.7): one row per grant of the
//! rewards core. Local SQLite keeps it in the `reward_ledger` table (schema
//! version 2); Redis in the list `<prefix>:reward_ledger`. Neither stores
//! JSON: items are `name*quantity` joined by `|`, and a Redis row is the
//! tab-separated field list of [`RewardLedgerEntry::to_redis_row`].
//!
//! Sources: `activity_chest:<points>`, `sign_in`, `sign_in_milestone:<days>`,
//! `exp_to_numen`; server rewards through `reward_grant::grant_reward` as
//! `<kind>:<detail>` (`tower.first_clear`, `tower.all_time_first`,
//! `tower.sweep`, `tower.weekly_chest`, `tower.leaderboard`) plus
//! `<kind>.title:<title>` and `tower.weekly_title:…` rows for titles.
//! Spend rows: `refine_roll:<item>` (items = 洗练石 consumed),
//! `refine_keep:<item>` (no amounts) and `forge_artifact:<神器>` (negative
//! gold/元神, items = fragments consumed). 元宝 is the amount actually
//! granted after the weekly cap.

use anyhow::{bail, Context, Result};
use xlqy3_shared::welfare::RewardGrant;

/// One ledger row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardLedgerEntry {
    /// Storage row id; 0 for a row not yet written.
    pub id: i64,
    pub at_unix_ms: u64,
    pub account: String,
    pub character: String,
    pub source: String,
    /// Server local calendar day the grant belongs to.
    pub day: i32,
    pub gold: i64,
    pub numen: i64,
    pub item_gold: i64,
    pub items: Vec<(String, u32)>,
}

impl RewardLedgerEntry {
    pub fn from_grant(account: &str, character: &str, at_unix_ms: u64, grant: RewardGrant) -> Self {
        Self {
            id: 0,
            at_unix_ms,
            account: account.to_owned(),
            character: character.to_owned(),
            source: grant.source,
            day: grant.day,
            gold: grant.gold,
            numen: grant.numen,
            item_gold: grant.item_gold,
            items: grant.items,
        }
    }

    /// `name*quantity|…`.
    pub fn items_text(&self) -> String {
        self.items
            .iter()
            .map(|(name, quantity)| format!("{name}*{quantity}"))
            .collect::<Vec<_>>()
            .join("|")
    }

    pub fn parse_items(text: &str) -> Result<Vec<(String, u32)>> {
        if text.is_empty() {
            return Ok(Vec::new());
        }
        text.split('|')
            .map(|part| {
                let (name, quantity) = part
                    .rsplit_once('*')
                    .with_context(|| format!("malformed ledger item '{part}'"))?;
                if name.is_empty() {
                    bail!("empty ledger item name");
                }
                Ok((
                    name.to_owned(),
                    quantity.parse().context("ledger item quantity")?,
                ))
            })
            .collect()
    }

    /// Refuse values that would break the text encodings.
    pub fn validate(&self) -> Result<()> {
        for text in [&self.account, &self.character, &self.source] {
            if text.is_empty() || text.contains(['\t', '\n']) {
                bail!("invalid reward ledger field '{text}'");
            }
        }
        for (name, _) in &self.items {
            if name.is_empty() || name.contains(['|', '*', '\t', '\n']) {
                bail!("invalid reward ledger item '{name}'");
            }
        }
        Ok(())
    }

    pub fn to_redis_row(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.at_unix_ms,
            self.account,
            self.character,
            self.source,
            self.day,
            self.gold,
            self.numen,
            self.item_gold,
            self.items_text()
        )
    }

    pub fn from_redis_row(id: i64, row: &str) -> Result<Self> {
        let fields: Vec<&str> = row.split('\t').collect();
        if fields.len() != 9 {
            bail!("malformed reward ledger row ({} fields)", fields.len());
        }
        Ok(Self {
            id,
            at_unix_ms: fields[0].parse().context("ledger time")?,
            account: fields[1].to_owned(),
            character: fields[2].to_owned(),
            source: fields[3].to_owned(),
            day: fields[4].parse().context("ledger day")?,
            gold: fields[5].parse().context("ledger gold")?,
            numen: fields[6].parse().context("ledger numen")?,
            item_gold: fields[7].parse().context("ledger item gold")?,
            items: Self::parse_items(fields[8])?,
        })
    }

    /// Whether this row is an 活跃度 chest claim.
    pub fn is_chest_claim(&self) -> bool {
        self.source.starts_with(super::SOURCE_CHEST)
    }
}
