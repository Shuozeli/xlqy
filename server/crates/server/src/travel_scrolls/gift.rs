//! Every character gets one 回城卷轴 and one 随机传送卷轴, once: a new one
//! from its 新手大礼包, all others by mail at their next login.
//!
//! The character keeps a note that it had them, in the same save as the
//! scrolls or the mail. The note is among the values of the tasks that no
//! ascension and no new day clears, so its place is known to every server
//! that ever ran 3.0: one that knows nothing of these scrolls keeps it, and
//! nobody gets a second mail after a way back and forward again.

use anyhow::Result;
use xlqy3_shared::mailbox::MAX_MAILS;
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::{TravelRules, RANDOM, TOWN};
use crate::reward_grant::RewardEntry;
use crate::task_state;

const SECTION: &str = "TravelScrolls";
const GIVEN: &str = "Given";
/// The `source` of the mail.
pub(crate) const SOURCE: &str = "travel_scrolls";

pub(crate) fn had(player: &PlayerState) -> bool {
    task_state::source_value(player, SECTION, GIVEN) > 0
}

pub(crate) fn note(player: &mut PlayerState) -> Result<()> {
    task_state::set_source_value(player, SECTION, GIVEN, 1).map(drop)
}

/// Leave out of an opened 新手大礼包 what its owner had by mail.
pub(crate) fn leave_out_a_second_time(player: &PlayerState, pack: &mut Vec<ItemSlot>) {
    if had(player) {
        pack.retain(|item| super::scroll(&item.name).is_none());
    }
}

/// The mail at the first login since these scrolls are given out. Whoever
/// still has a closed 新手大礼包 finds them there. Returns whether a mail was
/// sent.
pub(crate) fn mail_on_login(
    player: &mut PlayerState,
    rules: TravelRules,
    now_ms: u64,
) -> Result<bool> {
    // A save with more mails cannot be read. It comes when there is room.
    if had(player) || has_closed_pack(player) || player.mailbox.mails.len() >= MAX_MAILS {
        return Ok(false);
    }
    note(player)?;
    let rewards = [TOWN, RANDOM].map(|name| RewardEntry::Item {
        name: name.to_owned(),
        count: 1,
    });
    crate::mailbox::send_rewards(
        player,
        xlqy3_shared::tr!("送你两张传送卷轴").into(),
        letter(rules),
        SOURCE.into(),
        &rewards,
        now_ms as i64,
    );
    Ok(true)
}

/// The mail window shows seven rows of 26 characters.
pub(super) fn letter(rules: TravelRules) -> String {
    let rest = rules.cooldown_seconds;
    let fight = rules.seconds_after_player_fight;
    [
        xlqy3_shared::tr!("使用后立刻传送，不用等待，用了也不会少，永久有效。").to_owned(),
        xlqy3_shared::tr!(fmt "每张卷轴用过后，过{rest}秒才能再用。"),
        xlqy3_shared::tr!(fmt "切磋和仇杀模式下、和玩家交手后{fight}秒内都不能用。"),
        xlqy3_shared::tr!("在坐骑上、摆摊时也不能用。").to_owned(),
        xlqy3_shared::tr!("随机传送卷轴在秘境和副本里不能用。").to_owned(),
    ]
    .join("\n")
}

fn has_closed_pack(player: &PlayerState) -> bool {
    let held = &player.inventory;
    [&held.bag, &held.quick, &held.craft, &held.store]
        .into_iter()
        .flat_map(|slots| slots.iter().flatten())
        .chain(&held.cursor)
        .chain(&held.pending_pick_items)
        .any(|item| item.name == crate::starter_pack::PACK_ITEM)
}

#[cfg(test)]
#[path = "gift_tests.rs"]
mod tests;
