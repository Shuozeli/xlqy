//! `C2sAttack`: a targeted basic attack, or the Ctrl+left-click forced swing.

use flatbuffers::FlatBufferBuilder;

use crate::{decode::finish_c2s, proto::wrapper::xlqy3::proto as p};

pub fn encode_attack(target_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let target_id = b.create_string(target_id);
    let message = p::C2sAttack::create(
        &mut b,
        &p::C2sAttackArgs {
            target_id: Some(target_id),
            ..Default::default()
        },
    );
    finish_c2s(b, p::AnyC2s::C2sAttack, message.as_union_value())
}

/// Ctrl+left click on the ground (强制攻击, GameClient GameMain.cpp:736-744):
/// a `C2sAttack` with no target, `forced` set and the snapped cell.
pub fn encode_forced_attack(x: u16, y: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sAttack::create(
        &mut b,
        &p::C2sAttackArgs {
            target_id: None,
            forced: true,
            dest_x: x,
            dest_y: y,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sAttack, message.as_union_value())
}
