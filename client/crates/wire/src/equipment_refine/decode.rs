use crate::{decode::S2cKind, proto::wrapper::xlqy3::proto as p};
use flatbuffers::{ForwardsUOffset, Vector};
use xlqy_core::equipment_progression::{InlayStack, InlayStat, RefineLine, RefineStat, RefineTier};
use xlqy_core::equipment_refine::{EquipmentRefineReject, EquipmentRefineSnapshot};

pub(crate) fn inlay_stacks(
    stacks: Option<Vector<'_, ForwardsUOffset<p::InlayStack<'_>>>>,
) -> Vec<InlayStack> {
    stacks
        .into_iter()
        .flatten()
        .filter_map(|stack| {
            let stat = InlayStat::from_wire(stack.stat().0)?;
            let count = stack.count();
            if count == 0 {
                return None;
            }
            Some(InlayStack {
                stat,
                count,
                bonus: stack.bonus(),
            })
        })
        .collect()
}

fn line(value: p::RefineLine<'_>) -> Option<RefineLine> {
    Some(RefineLine {
        stat: RefineStat::from_wire(value.stat().0)?,
        tier: RefineTier::from_wire(value.tier().0)?,
        value: value.value(),
    })
}

/// Item hint lines: unknown values are skipped, never shown wrongly.
pub(crate) fn refine_lines(
    lines: Option<Vector<'_, ForwardsUOffset<p::RefineLine<'_>>>>,
) -> Vec<RefineLine> {
    lines.into_iter().flatten().filter_map(line).collect()
}

fn strict_lines(
    lines: Option<Vector<'_, ForwardsUOffset<p::RefineLine<'_>>>>,
) -> Result<Vec<RefineLine>, String> {
    lines
        .into_iter()
        .flatten()
        .map(|value| line(value).ok_or_else(|| "unknown refine line value".to_string()))
        .collect()
}

fn reject(value: p::EquipmentRefineReject) -> Result<EquipmentRefineReject, String> {
    Ok(match value {
        p::EquipmentRefineReject::EquipmentRefineRejectNone => EquipmentRefineReject::None,
        p::EquipmentRefineReject::NotOpen => EquipmentRefineReject::NotOpen,
        p::EquipmentRefineReject::CraftSlotCount => EquipmentRefineReject::CraftSlotCount,
        p::EquipmentRefineReject::NotRefinable => EquipmentRefineReject::NotRefinable,
        p::EquipmentRefineReject::LockInvalid => EquipmentRefineReject::LockInvalid,
        p::EquipmentRefineReject::StoneShort => EquipmentRefineReject::StoneShort,
        p::EquipmentRefineReject::CandidatePending => EquipmentRefineReject::CandidatePending,
        p::EquipmentRefineReject::NoCandidate => EquipmentRefineReject::NoCandidate,
        p::EquipmentRefineReject::Stale => EquipmentRefineReject::Stale,
        other => return Err(format!("unknown equipment refine reject {}", other.0)),
    })
}

fn snapshot(value: p::S2cEquipmentRefineState<'_>) -> Result<EquipmentRefineSnapshot, String> {
    Ok(EquipmentRefineSnapshot {
        reject: reject(value.reject())?,
        message: value.message().unwrap_or_default().to_owned(),
        item_name: value.item_name().unwrap_or_default().to_owned(),
        item_class: value.item_class(),
        line_slots: value.line_slots(),
        lines: strict_lines(value.lines())?,
        candidate: strict_lines(value.candidate())?,
        lock_mask: value.lock_mask(),
        stone: value.stone().unwrap_or_default().to_owned(),
        stone_cost: value.stone_cost(),
        stones_available: value.stones_available(),
        rolls_since_purple: value.rolls_since_purple(),
        rolls_since_gold: value.rolls_since_gold(),
        purple_pity: value.purple_pity(),
        gold_pity: value.gold_pity(),
    })
}

/// Unknown reject or line values fail closed as an invalid frame.
pub(crate) fn decode(wrapper: &p::S2cWrapper<'_>) -> S2cKind {
    match wrapper
        .msg_as_s2c_equipment_refine_state()
        .ok_or_else(|| "missing equipment refine state".to_string())
        .and_then(snapshot)
    {
        Ok(snapshot) => S2cKind::EquipmentRefine(snapshot),
        Err(error) => S2cKind::Invalid(error),
    }
}
