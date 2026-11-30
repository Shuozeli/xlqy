use crate::{models::C2sMsg, proto::wrapper::xlqy3::proto as p};
use anyhow::{bail, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

fn required(value: Option<&str>) -> Result<String> {
    match value {
        Some(value) if !value.is_empty() && value.len() <= 512 => Ok(value.to_owned()),
        _ => bail!("missing or invalid companion identity"),
    }
}

pub(crate) fn decode(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    match wrapper.msg_type() {
        p::AnyC2s::C2sCompanionAttack => {
            let m = wrapper
                .msg_as_c2s_companion_attack()
                .ok_or_else(|| anyhow::anyhow!("missing companion attack"))?;
            Ok(C2sMsg::CompanionAttack {
                map_id: required(m.map_id())?,
                target_id: required(m.target_id())?,
            })
        }
        p::AnyC2s::C2sCompanionMove => {
            let m = wrapper
                .msg_as_c2s_companion_move()
                .ok_or_else(|| anyhow::anyhow!("missing companion move"))?;
            Ok(C2sMsg::CompanionMove {
                map_id: required(m.map_id())?,
                x: m.x(),
                y: m.y(),
            })
        }
        p::AnyC2s::C2sCombatObject => {
            let m = wrapper
                .msg_as_c2s_combat_object()
                .ok_or_else(|| anyhow::anyhow!("missing combat object"))?;
            let target_id = m.target_id().unwrap_or_default();
            if target_id.len() > 512 {
                bail!("invalid combat object identity");
            }
            Ok(C2sMsg::CombatObject {
                map_id: required(m.map_id())?,
                target_id: target_id.to_owned(),
            })
        }
        _ => bail!("not a companion command"),
    }
}

pub(crate) fn encode<'a>(
    b: &mut FlatBufferBuilder<'a>,
    msg: &C2sMsg,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    match msg {
        C2sMsg::CompanionAttack { map_id, target_id } => {
            let map_id = b.create_string(map_id);
            let target_id = b.create_string(target_id);
            let m = p::C2sCompanionAttack::create(
                b,
                &p::C2sCompanionAttackArgs {
                    map_id: Some(map_id),
                    target_id: Some(target_id),
                },
            );
            (p::AnyC2s::C2sCompanionAttack, m.as_union_value())
        }
        C2sMsg::CompanionMove { map_id, x, y } => {
            let map_id = b.create_string(map_id);
            let m = p::C2sCompanionMove::create(
                b,
                &p::C2sCompanionMoveArgs {
                    map_id: Some(map_id),
                    x: *x,
                    y: *y,
                },
            );
            (p::AnyC2s::C2sCompanionMove, m.as_union_value())
        }
        C2sMsg::CombatObject { map_id, target_id } => {
            let map_id = b.create_string(map_id);
            let target_id = b.create_string(target_id);
            let m = p::C2sCombatObject::create(
                b,
                &p::C2sCombatObjectArgs {
                    map_id: Some(map_id),
                    target_id: Some(target_id),
                },
            );
            (p::AnyC2s::C2sCombatObject, m.as_union_value())
        }
        _ => unreachable!("only companion variants enter this codec"),
    }
}
