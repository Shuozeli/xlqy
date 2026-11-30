//! `jump.fbs`: the owner's `C2sJump` and other players' `S2cPlayerJump`.

use flatbuffers::FlatBufferBuilder;
use xlqy_core::jump::{JumpFlight, PlayerJump};
use xlqy_core::WorldSnapshot;

use crate::{decode::S2cKind, proto::wrapper::xlqy3::proto as p};

#[cfg(test)]
mod tests;

/// `NM_SPC_JUMP {X, Y, DestX, DestY}` from the owner's frame position.
pub fn encode_jump(x: u16, y: u16, dest_x: u16, dest_y: u16) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let jump = p::C2sJump::create(
        &mut builder,
        &p::C2sJumpArgs {
            x,
            y,
            dest_x,
            dest_y,
        },
    );
    crate::decode::finish_c2s(builder, p::AnyC2s::C2sJump, jump.as_union_value())
}

pub(crate) fn decode(wrapper: &p::S2cWrapper<'_>, message_kind: u8) -> S2cKind {
    match wrapper.msg_as_s2c_player_jump() {
        Some(jump) => S2cKind::PlayerJump(PlayerJump {
            entity_id: jump.entity_id().unwrap_or_default().to_string(),
            from: (jump.from_x(), jump.from_y()),
            to: (jump.to_x(), jump.to_y()),
        }),
        None => S2cKind::Other(message_kind),
    }
}

/// The server keeps the jumper's position until its checkpoints land it, so
/// the world copy moves to the source landing point and the presentation
/// replays the arc in between.
pub(crate) fn apply(world: &mut WorldSnapshot, jump: &PlayerJump) -> bool {
    let from = (i32::from(jump.from.0), i32::from(jump.from.1));
    let to = (i32::from(jump.to.0), i32::from(jump.to.1));
    let Some(landing) = JumpFlight::new(from, to).map(|flight| flight.landing()) else {
        return false;
    };
    let Some(entity) = world
        .entities
        .iter_mut()
        .find(|entity| entity.id == jump.entity_id)
    else {
        return false;
    };
    entity.x = i64::from(landing.0);
    entity.y = i64::from(landing.1);
    entity.appearance_action = 0;
    true
}
