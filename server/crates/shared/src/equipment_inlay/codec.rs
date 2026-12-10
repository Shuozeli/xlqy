use super::model::*;
use crate::equipment_progression::InlayStat;
use crate::models::{C2sMsg, S2cMsg};
use crate::proto::wrapper::xlqy3::proto as p;
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

const ACTIONS: [(EquipmentInlayAction, p::EquipmentInlayAction); 3] = [
    (
        EquipmentInlayAction::Preview,
        p::EquipmentInlayAction::Preview,
    ),
    (EquipmentInlayAction::Inlay, p::EquipmentInlayAction::Inlay),
    (EquipmentInlayAction::Close, p::EquipmentInlayAction::Close),
];

const REJECTS: [(EquipmentInlayReject, p::EquipmentInlayReject); 6] = [
    (
        EquipmentInlayReject::None,
        p::EquipmentInlayReject::EquipmentInlayRejectNone,
    ),
    (
        EquipmentInlayReject::CraftEmpty,
        p::EquipmentInlayReject::CraftEmpty,
    ),
    (
        EquipmentInlayReject::CraftSlotCount,
        p::EquipmentInlayReject::CraftSlotCount,
    ),
    (
        EquipmentInlayReject::NotInlayable,
        p::EquipmentInlayReject::NotInlayable,
    ),
    (
        EquipmentInlayReject::InvalidStat,
        p::EquipmentInlayReject::InvalidStat,
    ),
    (
        EquipmentInlayReject::GemShort,
        p::EquipmentInlayReject::GemShort,
    ),
];

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    action: EquipmentInlayAction,
    stat: Option<InlayStat>,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let action = ACTIONS
        .iter()
        .find(|(model, _)| *model == action)
        .map(|(_, wire)| *wire)
        .expect("inlay action table");
    let stat = p::InlayStat(stat.map_or(0, InlayStat::wire));
    let m = p::C2sEquipmentInlay::create(b, &p::C2sEquipmentInlayArgs { action, stat });
    (p::AnyC2s::C2sEquipmentInlay, m.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let m = wrapper
        .msg_as_c2s_equipment_inlay()
        .ok_or_else(|| anyhow!("missing C2sEquipmentInlay"))?;
    let action = ACTIONS
        .iter()
        .find(|(_, wire)| *wire == m.action())
        .map(|(model, _)| *model)
        .ok_or_else(|| anyhow!("unknown equipment inlay action"))?;
    let stat = InlayStat::from_wire(m.stat().0);
    Ok(C2sMsg::EquipmentInlay { action, stat })
}

pub(crate) fn encode_s2c<'a>(
    b: &mut FlatBufferBuilder<'a>,
    state: &EquipmentInlayState,
) -> (p::AnyS2c, WIPOffset<UnionWIPOffset>) {
    let message = b.create_string(&state.message);
    let item_name = b.create_string(&state.item_name);
    let rows = state
        .rows
        .iter()
        .map(|row| {
            let gem = b.create_string(&row.gem);
            p::EquipmentInlayRow::create(
                b,
                &p::EquipmentInlayRowArgs {
                    stat: p::InlayStat(row.stat.wire()),
                    tier: row.tier,
                    gem: Some(gem),
                    stacks: row.stacks,
                    total_bonus: row.total_bonus,
                    next_bonus: row.next_bonus,
                    next_cost: row.next_cost,
                    gems_available: row.gems_available,
                },
            )
        })
        .collect::<Vec<_>>();
    let rows = b.create_vector(&rows);
    let reject = REJECTS
        .iter()
        .find(|(model, _)| *model == state.reject)
        .map(|(_, wire)| *wire)
        .expect("inlay reject table");
    let m = p::S2cEquipmentInlayState::create(
        b,
        &p::S2cEquipmentInlayStateArgs {
            reject,
            message: Some(message),
            item_name: Some(item_name),
            item_class: state.item_class,
            total_stacks: state.total_stacks,
            rows: Some(rows),
        },
    );
    (p::AnyS2c::S2cEquipmentInlayState, m.as_union_value())
}

pub(crate) fn decode_s2c(wrapper: p::S2cWrapper<'_>) -> Result<S2cMsg> {
    let m = wrapper
        .msg_as_s2c_equipment_inlay_state()
        .ok_or_else(|| anyhow!("missing S2cEquipmentInlayState"))?;
    let reject = REJECTS
        .iter()
        .find(|(_, wire)| *wire == m.reject())
        .map(|(model, _)| *model)
        .ok_or_else(|| anyhow!("unknown equipment inlay reject"))?;
    let rows = m
        .rows()
        .into_iter()
        .flatten()
        .map(|row| {
            let stat =
                InlayStat::from_wire(row.stat().0).ok_or_else(|| anyhow!("unknown inlay stat"))?;
            Ok(EquipmentInlayRow {
                stat,
                tier: row.tier(),
                gem: row.gem().unwrap_or_default().to_string(),
                stacks: row.stacks(),
                total_bonus: row.total_bonus(),
                next_bonus: row.next_bonus(),
                next_cost: row.next_cost(),
                gems_available: row.gems_available(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(S2cMsg::EquipmentInlayState(EquipmentInlayState {
        reject,
        message: m.message().unwrap_or_default().to_string(),
        item_name: m.item_name().unwrap_or_default().to_string(),
        item_class: m.item_class(),
        total_stacks: m.total_stacks(),
        rows,
    }))
}
