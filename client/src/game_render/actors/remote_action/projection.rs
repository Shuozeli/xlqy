//! Select the source animation from the supplied remote actor projection.
//! A completed announced movement can already be idle in the rendering copy.
use crate::ui::Entity;

pub(super) const MAGIC_ACTION: &str = "法术";

pub(crate) fn select(entity: &Entity) -> Option<&'static str> {
    if entity.on_sale {
        Some("打坐")
    } else if entity.kind == "corpse" || entity.state == 8 {
        Some("死亡")
    } else if entity.kind == "player" {
        crate::ui::appearance_action_name(entity.appearance_action).or_else(|| locomotion(entity))
    } else {
        locomotion(entity)
    }
}

fn locomotion(entity: &Entity) -> Option<&'static str> {
    match entity.state {
        2 => Some("跑步"),
        3 if entity.kind == "player" => Some("打坐"),
        4 => Some("骑站"),
        5 => Some("骑行"),
        // NPC_JUMP: replayed from S2cPlayerJump by the remote presentation.
        6 if entity.kind == "player" => Some(xlqy_core::jump::JUMP_ACTION),
        7 if matches!(entity.kind.as_str(), "enemy" | "pet" | "summon") => Some("攻击"),
        9 if entity.kind == "player" => Some("采矿"),
        10 if entity.kind == "player" => Some("采集"),
        // Original RecvNpcMagic/RecvSummonMagic pass NPC_ATTACK to DoMagic;
        // NPC_MAGIC preserves that action index for enemies/summons while
        // remote players enter 法术 (KmNpc.cpp:2096-2123).
        13 if entity.kind == "player" => Some(MAGIC_ACTION),
        13 if matches!(entity.kind.as_str(), "enemy" | "summon") => Some("攻击"),
        _ => None,
    }
}
