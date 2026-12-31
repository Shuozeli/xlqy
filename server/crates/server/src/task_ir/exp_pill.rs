//! 经验丹 grants 2,000,000,000 experience (user decision 2026-11-18, an
//! intentional divergence; see docs/new-character-starter-pack.md).
//!
//! The source item script `物品\经验丹.txt` is `AddEffect(...)` then
//! `AddExp(5000000)`. Only that one argument changes; `AddExp` still runs the
//! source `AddSpcExp` level-up loop. The value fits the source `int`
//! parameter, so `GmFuncAddExp` would pass it unchanged. The script is pinned
//! by sha256 so a changed source fails startup instead of being rewritten
//! blindly.
//!
//! Levelling stops at the stage cap (`formulas::add_exp`, same decision). A
//! 经验丹 used at the cap would add nothing, so it is refused and kept
//! instead of being consumed like the source script would ([`refused_at_cap`]).

use super::TaskIrCatalogue;
use anyhow::{anyhow, ensure, Result};

pub(crate) const EXP_PILL_SCRIPT: &str = r"task\物品\经验丹.txt";
const EXP_PILL_SHA256: &str = "321bc7aaec1e63b6b67f3b2278088ac0ea366b4bacac8a2a95141c256b0effca";
const SOURCE_EXP: i64 = 5_000_000;
/// Experience one 经验丹 grants.
pub(crate) const EXP_PILL_EXP: i64 = 2_000_000_000;

const _: () = assert!(EXP_PILL_EXP <= i32::MAX as i64);

/// The item that runs [`EXP_PILL_SCRIPT`].
pub(crate) const EXP_PILL_ITEM: &str = "经验丹";
pub(crate) const AT_CAP_REASON: &str = "level-cap";
pub(crate) const AT_CAP_MESSAGE: &str = "已经达到当前等级上限，经验丹无法使用";
pub(crate) const ASCENSION_LIMIT_REASON: &str = "ascension-limit";
pub(crate) const ASCENSION_LIMIT_MESSAGE: &str = xlqy3_shared::tr!("三飞及以上无法使用经验丹");

/// Whether a 经验丹 use must be refused (and the pill kept), returning
/// `(reason, user_message)` for either the 三飞及以上 cap or the stage level cap.
pub(crate) fn refusal(
    player: &xlqy3_shared::models::PlayerState,
    intent: &crate::inventory::ItemScriptUse,
) -> Option<(&'static str, &'static str)> {
    if intent.selected_item.name != EXP_PILL_ITEM {
        return None;
    }
    if matches!(
        player.asc_class,
        xlqy3_shared::models::AscClass::Third
            | xlqy3_shared::models::AscClass::Fourth
            | xlqy3_shared::models::AscClass::Fifth
    ) {
        return Some((ASCENSION_LIMIT_REASON, ASCENSION_LIMIT_MESSAGE));
    }
    if player.level >= xlqy3_shared::formulas::source_top_level(player.asc_class) {
        return Some((AT_CAP_REASON, AT_CAP_MESSAGE));
    }
    None
}

/// Whether a 经验丹 use must be refused (and the pill kept) because the
/// character already stands at its stage cap.
#[cfg(test)]
pub(crate) fn refused_at_cap(
    player: &xlqy3_shared::models::PlayerState,
    intent: &crate::inventory::ItemScriptUse,
) -> bool {
    intent.selected_item.name == EXP_PILL_ITEM
        && player.level >= xlqy3_shared::formulas::source_top_level(player.asc_class)
}

impl TaskIrCatalogue {
    pub(super) fn install_exp_pill_value(&mut self) -> Result<()> {
        let script = self
            .server_scripts
            .iter_mut()
            .find(|script| script.id == EXP_PILL_SCRIPT)
            .ok_or_else(|| anyhow!("missing {EXP_PILL_SCRIPT}"))?;
        ensure!(
            script.source.sha256 == EXP_PILL_SHA256,
            "{EXP_PILL_SCRIPT} source script changed; review the 经验丹 value"
        );
        let mut add_exp = script.instructions.iter_mut().filter(|instruction| {
            instruction.op == "host_call" && instruction.host_name == "AddExp"
        });
        let instruction = add_exp
            .next()
            .ok_or_else(|| anyhow!("{EXP_PILL_SCRIPT} has no AddExp"))?;
        ensure!(
            add_exp.next().is_none(),
            "{EXP_PILL_SCRIPT} has more than one AddExp"
        );
        let [argument] = instruction.arguments.as_mut_slice() else {
            return Err(anyhow!("{EXP_PILL_SCRIPT} AddExp is not unary"));
        };
        ensure!(
            argument.kind == "integer" && argument.integer() == Some(SOURCE_EXP),
            "{EXP_PILL_SCRIPT} AddExp is no longer AddExp({SOURCE_EXP})"
        );
        argument.raw = EXP_PILL_EXP.to_string();
        argument.value = EXP_PILL_EXP.into();
        instruction.raw = format!("AddExp({EXP_PILL_EXP})");
        Ok(())
    }
}
