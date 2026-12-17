use super::{EquipmentRefineReject, EquipmentRefineState};
use crate::equipment_progression::{RefineLine, RefineTier};

/// One line row: current line, candidate line and the lock box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipmentRefineRow {
    pub index: u8,
    pub current: String,
    pub current_tier: Option<RefineTier>,
    pub candidate: String,
    pub candidate_tier: Option<RefineTier>,
    pub locked: bool,
    /// The lock box can be toggled (an existing line, no candidate pending).
    pub lockable: bool,
    /// The lock mask after toggling this row.
    pub toggled_mask: u8,
}

/// Everything the 洗练 panel paints.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentRefineView {
    pub item_name: String,
    pub lock_mask: u8,
    pub rows: Vec<EquipmentRefineRow>,
    pub cost_line: String,
    pub pity_line: String,
    pub message: String,
    pub roll_enabled: bool,
    pub choice_enabled: bool,
}

fn line_text(line: Option<&RefineLine>) -> (String, Option<RefineTier>) {
    line.map_or_else(
        || (crate::tr!("（空）").to_string(), None),
        |line| (line.text(), Some(line.tier)),
    )
}

/// `None` while the view is closed.
pub fn view(state: &EquipmentRefineState) -> Option<EquipmentRefineView> {
    if !state.open {
        return None;
    }
    let Some(snapshot) = state.snapshot.as_ref() else {
        return Some(EquipmentRefineView::default());
    };
    let has_candidate = !snapshot.candidate.is_empty();
    let rows = (0..snapshot.line_slots)
        .map(|index| {
            let slot = usize::from(index);
            let (current, current_tier) = line_text(snapshot.lines.get(slot));
            let (candidate, candidate_tier) = if has_candidate {
                line_text(snapshot.candidate.get(slot))
            } else {
                (String::new(), None)
            };
            EquipmentRefineRow {
                index,
                current,
                current_tier,
                candidate,
                candidate_tier,
                locked: state.lock_mask & (1 << index) != 0,
                lockable: !has_candidate && slot < snapshot.lines.len() && !state.pending_action,
                toggled_mask: state.lock_mask ^ (1 << index),
            }
        })
        .collect();
    let refinable = snapshot.line_slots > 0;
    Some(EquipmentRefineView {
        item_name: snapshot.item_name.clone(),
        lock_mask: state.lock_mask,
        rows,
        cost_line: if refinable {
            crate::tr!(
                "消耗：{}×{}（现有{}个）",
                snapshot.stone, snapshot.stone_cost, snapshot.stones_available
            )
        } else {
            String::new()
        },
        pity_line: crate::tr!(
            "保底：{}/{}次必出稀有，{}/{}次必出传说",
            snapshot.rolls_since_purple,
            snapshot.purple_pity,
            snapshot.rolls_since_gold,
            snapshot.gold_pity
        ),
        message: snapshot.message.clone(),
        roll_enabled: refinable
            && !has_candidate
            && !state.pending_action
            && matches!(
                snapshot.reject,
                EquipmentRefineReject::None | EquipmentRefineReject::StoneShort
            )
            && u32::from(snapshot.stone_cost) <= snapshot.stones_available,
        choice_enabled: has_candidate && !state.pending_action,
    })
}

/// Why 洗练 is off; empty while it works, waits for an answer or holds a result
/// to keep or discard. The server names a short stock only after a roll, which
/// the button no longer sends then.
pub fn roll_blocked(state: &EquipmentRefineState) -> String {
    let Some(snapshot) = state.snapshot.as_ref() else {
        return String::new();
    };
    if !state.open || state.pending_action || !snapshot.candidate.is_empty() {
        return String::new();
    }
    let short = u32::from(snapshot.stone_cost) > snapshot.stones_available;
    match snapshot.reject {
        EquipmentRefineReject::None | EquipmentRefineReject::StoneShort
            if snapshot.line_slots > 0 =>
        {
            if short {
                crate::tr!("{}不足（需要 {} 个）", snapshot.stone, snapshot.stone_cost).into()
            } else {
                String::new()
            }
        }
        _ => snapshot.message.clone(),
    }
}
