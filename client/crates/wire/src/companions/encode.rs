use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_app::companions::CompanionCommand;

pub(crate) fn command(command: &CompanionCommand) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let (kind, message) = match command {
        CompanionCommand::Attack { map_id, target_id } => {
            let map_id = b.create_string(map_id);
            let target_id = b.create_string(target_id);
            let message = p::C2sCompanionAttack::create(
                &mut b,
                &p::C2sCompanionAttackArgs {
                    map_id: Some(map_id),
                    target_id: Some(target_id),
                },
            );
            (p::AnyC2s::C2sCompanionAttack, message.as_union_value())
        }
        CompanionCommand::Move { map_id, x, y } => {
            let map_id = b.create_string(map_id);
            let message = p::C2sCompanionMove::create(
                &mut b,
                &p::C2sCompanionMoveArgs {
                    map_id: Some(map_id),
                    x: *x,
                    y: *y,
                },
            );
            (p::AnyC2s::C2sCompanionMove, message.as_union_value())
        }
        CompanionCommand::CombatObject { map_id, target_id } => {
            let map_id = b.create_string(map_id);
            let target_id = b.create_string(target_id);
            let message = p::C2sCombatObject::create(
                &mut b,
                &p::C2sCombatObjectArgs {
                    map_id: Some(map_id),
                    target_id: Some(target_id),
                },
            );
            (p::AnyC2s::C2sCombatObject, message.as_union_value())
        }
    };
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: kind,
            msg: Some(message),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}
