//! 礼包码 for the players of 2.0 (`docs/design/old-player-gifts.md`).
//!
//! 3.0 starts anew: no account, character or item comes over. What an account
//! did in 2.0 ([`Past`]) decides its gift, so everybody gets their own, and
//! its owner gets a code for it ([`issue`]),
//! which the website shows to whoever knows the 2.0 password ([`claims`]). In 3.0 the code is given to
//! the 活动大使 (the 邮箱 has a button for it) and the gift comes by mail.
//!
//! Codes are kept only as hashes. The game holds them in memory
//! ([`GiftCodes`]); a redeemed code is saved in the same transaction as the
//! character that got the mail, so neither can exist without the other.

mod claims;
mod code;
pub(crate) mod issue;
mod past;
pub(crate) mod rules;

use std::collections::{HashMap, HashSet};

use xlqy3_shared::models::PlayerState;

use crate::world::World;
pub(crate) use claims::{Answer, Claims};
pub(crate) use code::CodeHash;
pub(crate) use past::Past;
pub(crate) use rules::GiftRules;

/// A code as it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredCode {
    pub hash: CodeHash,
    pub batch: String,
    /// What its owner did in 2.0; never who that is.
    pub past: Past,
    /// The account that used it.
    pub redeemed_by: Option<String>,
}

/// A gift that everybody gets was just given, on its way into storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Given {
    pub gift: String,
    pub by: Redeemed,
}

/// A code that was just used, on its way into storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Redeemed {
    pub hash: CodeHash,
    pub account: String,
    pub character: String,
    pub at_ms: u64,
}

struct Known {
    batch: String,
    past: Past,
    used: bool,
}

/// Every code there is, and who has used one.
#[derive(Default)]
pub(crate) struct GiftCodes {
    rules: Option<GiftRules>,
    codes: HashMap<CodeHash, Known>,
    /// Batch and account: an account gets one gift of a batch.
    served: HashSet<(String, String)>,
}

/// Why a code gives nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    Unknown,
    Used,
    AccountServed,
}

impl Refusal {
    fn text(self) -> &'static str {
        match self {
            Self::Unknown => xlqy3_shared::tr!("礼包码不对，请检查后再输入"),
            Self::Used => xlqy3_shared::tr!("这个礼包码已经用过了"),
            Self::AccountServed => xlqy3_shared::tr!("这个账号已经领过老玩家礼包了"),
        }
    }
}

impl GiftCodes {
    pub(crate) fn new(rules: GiftRules, stored: Vec<StoredCode>) -> Self {
        let mut codes = HashMap::with_capacity(stored.len());
        let mut served = HashSet::new();
        for row in stored {
            let used = row.redeemed_by.is_some();
            if let Some(account) = row.redeemed_by {
                served.insert((row.batch.clone(), account));
            }
            let known = Known {
                batch: row.batch,
                past: row.past,
                used,
            };
            codes.insert(row.hash, known);
        }
        Self {
            rules: Some(rules),
            codes,
            served,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.codes.len()
    }

    /// Whether `account` got the gift `gift` ([`crate::holiday_gifts`]).
    pub(crate) fn was_given(&self, gift: &str, account: &str) -> bool {
        self.served.contains(&(gift.to_owned(), account.to_owned()))
    }

    /// `account` gets the gift `gift` for its character, and never again: it
    /// is kept as a batch of its own, with a used code that nobody can type.
    /// `None` when the account has it already.
    pub(crate) fn give(
        &mut self,
        gift: &str,
        account: &str,
        character: &str,
        at_ms: u64,
    ) -> Option<Given> {
        let new = self.served.insert((gift.to_owned(), account.to_owned()));
        new.then(|| Given {
            gift: gift.to_owned(),
            by: Redeemed {
                hash: code::hash_given(gift, account),
                account: account.to_owned(),
                character: character.to_owned(),
                at_ms,
            },
        })
    }

    /// Use up a code for `account`; the past it stands for.
    fn take(&mut self, hash: &CodeHash, account: &str) -> Result<Past, Refusal> {
        let known = self.codes.get_mut(hash).ok_or(Refusal::Unknown)?;
        if known.used {
            return Err(Refusal::Used);
        }
        let key = (known.batch.clone(), account.to_owned());
        if self.served.contains(&key) {
            return Err(Refusal::AccountServed);
        }
        known.used = true;
        self.served.insert(key);
        Ok(known.past)
    }
}

/// Redeem what the player typed: the gift goes into the mailbox and the code
/// is used up. `Err` says why nothing happened.
pub(crate) fn redeem_in(
    player: &mut PlayerState,
    world: &mut World,
    typed: &str,
) -> std::result::Result<String, String> {
    let refused = |refusal: Refusal| refusal.text().to_owned();
    let hash = code::hash_typed(typed).ok_or_else(|| refused(Refusal::Unknown))?;
    let account = world
        .process_player_account(&player.name)
        .ok_or_else(|| refused(Refusal::Unknown))?
        .to_owned();
    let past = world.gift_codes.take(&hash, &account).map_err(|refusal| {
        tracing::info!(player = %player.name, ?refusal, "gift code refused");
        refused(refusal)
    })?;
    // `take` found the code, so there are rules.
    let Some(rules) = world.gift_codes.rules.clone() else {
        return Err(refused(Refusal::Unknown));
    };
    let now_ms = world.simulation_clock.unix_time_ms();
    let line = crate::mailbox::send_rewards(
        player,
        xlqy3_shared::tr!("老玩家回归礼").to_owned(),
        past.letter(),
        format!("gift_code:batch={}", rules.batch),
        &rules.gift(&past),
        now_ms as i64,
    );
    let mut message = line.unwrap_or_default();
    if let Some(won) = world.unlock_title(player, &rules.title_id, now_ms) {
        message.push_str(&xlqy3_shared::tr!("，并获得称号「{}」", won.title_name));
    }
    world.save_redeemed_code(Redeemed {
        hash,
        account,
        character: player.name.clone(),
        at_ms: now_ms,
    });
    tracing::info!(player = %player.name, "gift code redeemed");
    Ok(message)
}

#[cfg(test)]
mod tests;
