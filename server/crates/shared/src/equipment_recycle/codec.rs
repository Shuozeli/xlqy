use super::model::*;
use crate::models::{C2sMsg, S2cMsg};
use crate::proto::wrapper::xlqy3::proto as p;
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

const ACTIONS: [(EquipmentRecycleAction, p::EquipmentRecycleAction); 5] = [
    (
        EquipmentRecycleAction::Preview,
        p::EquipmentRecycleAction::Preview,
    ),
    (
        EquipmentRecycleAction::Recycle,
        p::EquipmentRecycleAction::Recycle,
    ),
    (
        EquipmentRecycleAction::Close,
        p::EquipmentRecycleAction::Close,
    ),
    (
        EquipmentRecycleAction::Decompose,
        p::EquipmentRecycleAction::Decompose,
    ),
    (
        EquipmentRecycleAction::SetAutoRecycle,
        p::EquipmentRecycleAction::SetAutoRecycle,
    ),
];

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    action: EquipmentRecycleAction,
    class_mask: u8,
    auto: AutoRecycleRequest,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let action = ACTIONS
        .iter()
        .find(|(model, _)| *model == action)
        .map(|(_, wire)| *wire)
        .expect("recycle action table");
    let m = p::C2sEquipmentRecycle::create(
        b,
        &p::C2sEquipmentRecycleArgs {
            action,
            class_mask,
            auto_enabled: auto.enabled,
            auto_max_level: auto.max_level,
            auto_class_mask: auto.class_mask,
        },
    );
    (p::AnyC2s::C2sEquipmentRecycle, m.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let m = wrapper
        .msg_as_c2s_equipment_recycle()
        .ok_or_else(|| anyhow!("missing C2sEquipmentRecycle"))?;
    let action = ACTIONS
        .iter()
        .find(|(_, wire)| *wire == m.action())
        .map(|(model, _)| *model)
        .ok_or_else(|| anyhow!("unknown equipment recycle action"))?;
    Ok(C2sMsg::EquipmentRecycle {
        action,
        class_mask: m.class_mask(),
        auto: AutoRecycleRequest {
            enabled: m.auto_enabled(),
            max_level: m.auto_max_level(),
            class_mask: m.auto_class_mask(),
        },
    })
}

pub(crate) fn encode_s2c<'a>(
    b: &mut FlatBufferBuilder<'a>,
    state: &EquipmentRecycleState,
) -> (p::AnyS2c, WIPOffset<UnionWIPOffset>) {
    let message = b.create_string(&state.message);
    let m = p::S2cEquipmentRecycleState::create(
        b,
        &p::S2cEquipmentRecycleStateArgs {
            class_mask: state.class_mask,
            count_class1: state.count_class1,
            count_class2: state.count_class2,
            count_class3: state.count_class3,
            count_class4: state.count_class4,
            preview_items: state.preview_items,
            preview_gold: state.preview_gold,
            preview_numen: state.preview_numen,
            enhance_today: state.enhance_today,
            enhance_cap: state.enhance_cap,
            refine_today: state.refine_today,
            refine_cap: state.refine_cap,
            inlay_today: state.inlay_today,
            inlay_cap: state.inlay_cap,
            message: Some(message),
            decompose_items: state.decompose_items,
            auto_enabled: state.auto.enabled,
            auto_max_level: state.auto.max_level,
            auto_class_mask: state.auto.class_mask,
        },
    );
    (p::AnyS2c::S2cEquipmentRecycleState, m.as_union_value())
}

pub(crate) fn decode_s2c(wrapper: p::S2cWrapper<'_>) -> Result<S2cMsg> {
    let m = wrapper
        .msg_as_s2c_equipment_recycle_state()
        .ok_or_else(|| anyhow!("missing S2cEquipmentRecycleState"))?;
    Ok(S2cMsg::EquipmentRecycleState(EquipmentRecycleState {
        class_mask: m.class_mask(),
        count_class1: m.count_class1(),
        count_class2: m.count_class2(),
        count_class3: m.count_class3(),
        count_class4: m.count_class4(),
        preview_items: m.preview_items(),
        preview_gold: m.preview_gold(),
        preview_numen: m.preview_numen(),
        enhance_today: m.enhance_today(),
        enhance_cap: m.enhance_cap(),
        refine_today: m.refine_today(),
        refine_cap: m.refine_cap(),
        inlay_today: m.inlay_today(),
        inlay_cap: m.inlay_cap(),
        message: m.message().unwrap_or_default().to_string(),
        decompose_items: m.decompose_items(),
        auto: AutoRecycleRequest {
            enabled: m.auto_enabled(),
            max_level: m.auto_max_level(),
            class_mask: m.auto_class_mask(),
        },
    }))
}
