//! Gifts for holidays: whoever is in the game on one of the days of a gift
//! gets it by mail, once per account ([`rules::Gift`]).
//!
//! An account that got a gift is kept like one that used a 礼包码
//! ([`crate::gift_codes::GiftCodes::give`]), in the same transaction as the
//! character with the mail, so neither can exist without the other.
//!
//! The items are bound and work for some days only. The mail says so in its
//! `source` ([`Terms`]), which its claim reads: what a mail holds does not
//! depend on the rules of a later day.

pub(crate) mod rules;

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::Datelike;
use xlqy3_shared::mailbox::{MailboxState, MAX_MAILS};

use crate::items::ItemCatalogue;
use crate::reward_grant::ItemTerms;
use crate::session::outside_change::{self, Changed};
use crate::world::World;
use rules::Gift;

/// The first part of the `source` of such a mail.
const SOURCE: &str = "holiday_gift:";

/// The gifts there are; the default is none.
#[derive(Debug, Clone, Default)]
pub(crate) struct HolidayGifts(Arc<[Gift]>);

impl HolidayGifts {
    pub(crate) fn load(data: &Path, items: &ItemCatalogue) -> Result<Self> {
        rules::load(data, items).map(|gifts| Self(gifts.into()))
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

/// Once a second: everybody who plays and has not got a gift of today gets it.
/// A character whose player is away does not count.
pub(crate) fn tick(world: &mut World) {
    let now_ms = world.simulation_clock.unix_time_ms();
    let today = crate::inventory::source_local_day_at(now_ms);
    let gifts = world.holiday_gifts.clone();
    for gift in gifts.0.iter().filter(|gift| gift.runs_on(today)) {
        let known = &world.storage_revisions;
        let linked = world.owners.linked.iter();
        let waiting: Vec<(String, String)> = linked
            // One who is still on the way in gets it a moment later.
            .filter(|(name, _)| known.contains_key(*name))
            .filter(|(_, session)| !world.gift_codes.was_given(&gift.id, &session.account))
            .map(|(name, session)| (session.account.clone(), name.clone()))
            .collect();
        for (account, name) in waiting {
            give(world, gift, &account, &name, now_ms, today);
        }
    }
}

fn give(world: &mut World, gift: &Gift, account: &str, name: &str, now_ms: u64, today: i32) {
    let Some(before) = world.online.get(name).cloned() else {
        return;
    };
    // A save with more mails cannot be read. It comes when there is room.
    if before.mailbox.mails.len() >= MAX_MAILS {
        return;
    }
    let last_day = gift.last_day(today);
    let terms = ItemTerms {
        bound: gift.bound,
        last_day,
    };
    let mut player = before.clone();
    let line = crate::mailbox::send_rewards(
        &mut player,
        gift.title.clone(),
        letter(gift, last_day),
        source(&gift.id, terms),
        &gift.rewards(),
        now_ms as i64,
    );
    let Some(given) = world.gift_codes.give(&gift.id, account, name, now_ms) else {
        return;
    };
    world.begin_turn();
    world.online.insert(name.to_owned(), player);
    let rows = world.changed_rows(name).into_iter().collect();
    world.save_together(rows);
    world.save_given_gift(given);
    let mailbox = Changed {
        mailbox: true,
        ..Changed::default()
    };
    outside_change::publish(world, &before, mailbox);
    if let Some(line) = line {
        let line = xlqy3_shared::chat_channel::system_text(line);
        world.mailboxes.messages.post(name, line);
    }
    world.end_turn();
    tracing::info!(player = %name, gift = %gift.id, "holiday gift sent");
}

/// The mail: the lines of the rules, and what changes with the day and the
/// maps.
fn letter(gift: &Gift, last_day: i32) -> String {
    let mut lines = gift.letter.clone();
    if let Some(date) = crate::inventory::date_from_day_number(last_day) {
        lines.push(xlqy3_shared::tr!(
            "请在{}年{}月{}日24点前领取并用完，过期作废。",
            date.year(),
            date.month(),
            date.day()
        ));
    }
    let rules = crate::v3_config::current();
    if gift.contains(&rules.economy.death_immunity_pill.item_name) {
        let maps = rules.map_policy.maps.iter();
        let maps = maps.map(|map| (map.map_name.as_str(), map.allow_death_immunity));
        let places = places_without(&maps.collect::<Vec<_>>());
        if !places.is_empty() {
            lines.push(xlqy3_shared::tr!(
                "免死丹在这些地方（连同那里的洞和水底）不起作用：{}",
                places.join("、")
            ));
        }
    }
    lines.join("\n")
}

/// The maps that do not allow it, without those that belong to another one of
/// them: 巫山 stands for 巫山秘道 too, unless some map called 巫山… allows it.
fn places_without<'a>(maps: &[(&'a str, bool)]) -> Vec<&'a str> {
    let part_of = |part: &str, whole: &str| part != whole && part.starts_with(whole);
    let stands = |whole: &str| {
        !maps
            .iter()
            .any(|(map, allows)| *allows && part_of(map, whole))
    };
    let closed: Vec<&str> = maps
        .iter()
        .filter_map(|(map, allows)| (!allows).then_some(*map))
        .collect();
    let covered = |map: &str| {
        closed
            .iter()
            .any(|whole| part_of(map, whole) && stands(whole))
    };
    closed.iter().copied().filter(|map| !covered(map)).collect()
}

fn source(id: &str, terms: ItemTerms) -> String {
    let ItemTerms { bound, last_day } = terms;
    format!("{SOURCE}{id} bound={bound} last_day={last_day}")
}

/// The terms of the items in a mail with this `source`; none for other mails.
/// Terms that cannot be read are an error: nobody gets the items without them.
pub(crate) fn terms_of(source: &str) -> Result<Option<ItemTerms>> {
    let Some(rest) = source.strip_prefix(SOURCE) else {
        return Ok(None);
    };
    let field = |key: &str| {
        let fields = rest.split(' ').filter_map(|field| field.split_once('='));
        let value = fields.into_iter().find(|(name, _)| *name == key);
        value
            .map(|(_, value)| value)
            .with_context(|| format!("no {key} in '{source}'"))
    };
    Ok(Some(ItemTerms {
        bound: field("bound")?.parse()?,
        last_day: field("last_day")?.parse()?,
    }))
}

/// Nothing is left to claim in the mails whose items do not work any more.
/// Returns their ids.
pub(crate) fn lapse(mailbox: &mut MailboxState, today: i32) -> Vec<u64> {
    let over = |source: &str| {
        let terms = terms_of(source).ok().flatten();
        terms.is_some_and(|terms| terms.last_day < today)
    };
    let mails = mailbox.mails.iter_mut();
    mails
        .filter(|mail| mail.claimable() && over(&mail.source))
        .map(|mail| {
            mail.claimed = true;
            mail.id
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
