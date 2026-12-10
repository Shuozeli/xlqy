use super::model::*;
use crate::equipment_progression::{InlayStack, InlayStat, RefineLine, RefineStat, RefineTier};
use crate::models::{C2sMsg, ItemSlot, S2cMsg};
use crate::proto::wrapper::xlqy3::proto as p;
use anyhow::{anyhow, bail, Result};
use flatbuffers::{FlatBufferBuilder, ForwardsUOffset, UnionWIPOffset, Vector, WIPOffset};

type Lines<'a> = WIPOffset<Vector<'a, ForwardsUOffset<p::RefineLine<'a>>>>;
type Inlays<'a> = WIPOffset<Vector<'a, ForwardsUOffset<p::InlayStack<'a>>>>;

/// `RefineLine` tables for `lines`.
pub fn build_refine_lines<'a>(b: &mut FlatBufferBuilder<'a>, lines: &[RefineLine]) -> Lines<'a> {
    let lines = lines
        .iter()
        .map(|line| {
            p::RefineLine::create(
                b,
                &p::RefineLineArgs {
                    stat: p::RefineStat(line.stat.wire()),
                    tier: p::RefineTier(line.tier.wire()),
                    value: line.value,
                },
            )
        })
        .collect::<Vec<_>>();
    b.create_vector(&lines)
}

/// `InlayStack` tables for `stacks`.
pub fn build_inlay_stacks<'a>(b: &mut FlatBufferBuilder<'a>, stacks: &[InlayStack]) -> Inlays<'a> {
    let stacks = stacks
        .iter()
        .filter(|stack| stack.count > 0)
        .map(|stack| {
            p::InlayStack::create(
                b,
                &p::InlayStackArgs {
                    stat: p::InlayStat(stack.stat.wire()),
                    count: stack.count,
                    bonus: stack.effective_bonus(),
                },
            )
        })
        .collect::<Vec<_>>();
    b.create_vector(&stacks)
}

/// The appended `ItemSlot` progression fields; absent when empty.
pub(crate) fn build_item_progression<'a>(
    b: &mut FlatBufferBuilder<'a>,
    item: &ItemSlot,
) -> (Option<Inlays<'a>>, Option<Lines<'a>>) {
    let inlays = (!item.inlay_stacks.is_empty()).then(|| build_inlay_stacks(b, &item.inlay_stacks));
    let lines = (!item.refine_lines.is_empty()).then(|| build_refine_lines(b, &item.refine_lines));
    (inlays, lines)
}

pub(crate) fn inlay_stacks_from_wire(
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

fn line_from_wire(line: p::RefineLine<'_>) -> Option<RefineLine> {
    Some(RefineLine {
        stat: RefineStat::from_wire(line.stat().0)?,
        tier: RefineTier::from_wire(line.tier().0)?,
        value: line.value(),
    })
}

/// Unknown stats or tiers are dropped (an item frame never fails on them).
pub(crate) fn refine_lines_from_wire(
    lines: Option<Vector<'_, ForwardsUOffset<p::RefineLine<'_>>>>,
) -> Vec<RefineLine> {
    lines
        .into_iter()
        .flatten()
        .filter_map(line_from_wire)
        .collect()
}

/// Strict variant for the 洗练 view: an unknown value fails the frame.
fn strict_lines(
    lines: Option<Vector<'_, ForwardsUOffset<p::RefineLine<'_>>>>,
) -> Result<Vec<RefineLine>> {
    lines
        .into_iter()
        .flatten()
        .map(|line| line_from_wire(line).ok_or_else(|| anyhow!("unknown refine line value")))
        .collect()
}

const ACTIONS: [(EquipmentRefineAction, p::EquipmentRefineAction); 5] = [
    (
        EquipmentRefineAction::Preview,
        p::EquipmentRefineAction::Preview,
    ),
    (EquipmentRefineAction::Roll, p::EquipmentRefineAction::Roll),
    (EquipmentRefineAction::Keep, p::EquipmentRefineAction::Keep),
    (
        EquipmentRefineAction::Discard,
        p::EquipmentRefineAction::Discard,
    ),
    (
        EquipmentRefineAction::Close,
        p::EquipmentRefineAction::Close,
    ),
];

const REJECTS: [(EquipmentRefineReject, p::EquipmentRefineReject); 9] = [
    (
        EquipmentRefineReject::None,
        p::EquipmentRefineReject::EquipmentRefineRejectNone,
    ),
    (
        EquipmentRefineReject::NotOpen,
        p::EquipmentRefineReject::NotOpen,
    ),
    (
        EquipmentRefineReject::CraftSlotCount,
        p::EquipmentRefineReject::CraftSlotCount,
    ),
    (
        EquipmentRefineReject::NotRefinable,
        p::EquipmentRefineReject::NotRefinable,
    ),
    (
        EquipmentRefineReject::LockInvalid,
        p::EquipmentRefineReject::LockInvalid,
    ),
    (
        EquipmentRefineReject::StoneShort,
        p::EquipmentRefineReject::StoneShort,
    ),
    (
        EquipmentRefineReject::CandidatePending,
        p::EquipmentRefineReject::CandidatePending,
    ),
    (
        EquipmentRefineReject::NoCandidate,
        p::EquipmentRefineReject::NoCandidate,
    ),
    (
        EquipmentRefineReject::Stale,
        p::EquipmentRefineReject::Stale,
    ),
];

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    action: EquipmentRefineAction,
    lock_mask: u8,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let action = ACTIONS
        .iter()
        .find(|(model, _)| *model == action)
        .map(|(_, wire)| *wire)
        .expect("refine action table");
    let m = p::C2sEquipmentRefine::create(b, &p::C2sEquipmentRefineArgs { action, lock_mask });
    (p::AnyC2s::C2sEquipmentRefine, m.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let m = wrapper
        .msg_as_c2s_equipment_refine()
        .ok_or_else(|| anyhow!("missing C2sEquipmentRefine"))?;
    let action = ACTIONS
        .iter()
        .find(|(_, wire)| *wire == m.action())
        .map(|(model, _)| *model)
        .ok_or_else(|| anyhow!("unknown equipment refine action"))?;
    Ok(C2sMsg::EquipmentRefine {
        action,
        lock_mask: m.lock_mask(),
    })
}

pub(crate) fn encode_s2c<'a>(
    b: &mut FlatBufferBuilder<'a>,
    state: &EquipmentRefineState,
) -> (p::AnyS2c, WIPOffset<UnionWIPOffset>) {
    let message = b.create_string(&state.message);
    let item_name = b.create_string(&state.item_name);
    let lines = build_refine_lines(b, &state.lines);
    let candidate = build_refine_lines(b, &state.candidate);
    let stone = b.create_string(&state.stone);
    let reject = REJECTS
        .iter()
        .find(|(model, _)| *model == state.reject)
        .map(|(_, wire)| *wire)
        .expect("refine reject table");
    let m = p::S2cEquipmentRefineState::create(
        b,
        &p::S2cEquipmentRefineStateArgs {
            reject,
            message: Some(message),
            item_name: Some(item_name),
            item_class: state.item_class,
            line_slots: state.line_slots,
            lines: Some(lines),
            candidate: Some(candidate),
            lock_mask: state.lock_mask,
            stone: Some(stone),
            stone_cost: state.stone_cost,
            stones_available: state.stones_available,
            rolls_since_purple: state.rolls_since_purple,
            rolls_since_gold: state.rolls_since_gold,
            purple_pity: state.purple_pity,
            gold_pity: state.gold_pity,
        },
    );
    (p::AnyS2c::S2cEquipmentRefineState, m.as_union_value())
}

pub(crate) fn decode_s2c(wrapper: p::S2cWrapper<'_>) -> Result<S2cMsg> {
    let m = wrapper
        .msg_as_s2c_equipment_refine_state()
        .ok_or_else(|| anyhow!("missing S2cEquipmentRefineState"))?;
    let Some(reject) = REJECTS
        .iter()
        .find(|(_, wire)| *wire == m.reject())
        .map(|(model, _)| *model)
    else {
        bail!("unknown equipment refine reject");
    };
    Ok(S2cMsg::EquipmentRefineState(EquipmentRefineState {
        reject,
        message: m.message().unwrap_or_default().to_owned(),
        item_name: m.item_name().unwrap_or_default().to_owned(),
        item_class: m.item_class(),
        line_slots: m.line_slots(),
        lines: strict_lines(m.lines())?,
        candidate: strict_lines(m.candidate())?,
        lock_mask: m.lock_mask(),
        stone: m.stone().unwrap_or_default().to_owned(),
        stone_cost: m.stone_cost(),
        stones_available: m.stones_available(),
        rolls_since_purple: m.rolls_since_purple(),
        rolls_since_gold: m.rolls_since_gold(),
        purple_pity: m.purple_pity(),
        gold_pity: m.gold_pity(),
    }))
}
