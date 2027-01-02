//! Equipment belongs to one class for good (owner decision 2026-12-28:
//! 「转职装备不能变，也不允许把装备切换成别的职业」).
//!
//! 万八卦's menu entry and conversion rules are updated directly in
//! `data/scripts/talk/杭州城/万八卦.xlqy`. At runtime:
//!
//! - a `RunTask` to one of the closed converter scripts is answered with
//!   [`NOTICE`] and never loaded;
//! - `SetItemName`, the one host that renames a piece, refuses a name that
//!   belongs to another class, whatever script calls it.

use super::IrScript;
use crate::items::ItemDefinition;
use anyhow::{ensure, Result};

pub(super) const NOTICE: &str = xlqy3_shared::tr!("装备不能转换成别的职业。");

const CLOSED_SCRIPTS: [&str; 3] = [
    xlqy3_shared::tr!(r"task\活动\装备转换脚本战.txt"),
    xlqy3_shared::tr!(r"task\活动\装备转换脚本法.txt"),
    xlqy3_shared::tr!(r"task\活动\装备转换脚本道.txt"),
];

pub(super) fn is_closed(script: &IrScript) -> bool {
    CLOSED_SCRIPTS
        .iter()
        .any(|id| script.id.eq_ignore_ascii_case(id))
}

/// Why `current` may not become `target`: a piece keeps its class.
pub(super) fn ensure_same_class(current: &ItemDefinition, target: &ItemDefinition) -> Result<()> {
    ensure!(
        !(current.kind.equipment && target.kind.equipment)
            || current.requirements.profession == target.requirements.profession,
        "SetItemName may not turn '{}' into '{}' of another class",
        current.name,
        target.name
    );
    Ok(())
}
