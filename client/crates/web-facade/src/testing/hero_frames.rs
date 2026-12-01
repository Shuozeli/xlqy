//! Test-only frames for the touch hero (facade API v2): a combat baseline
//! with skills, a quick bar, a mount and monsters; action results; and a
//! navigation file that carries the static obstacle grid.

use flatbuffers::FlatBufferBuilder;
use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid};
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::frames::finish;
use super::MAP;

/// One learned skill: (id, remaining cooldown seconds).
pub(crate) struct Skill {
    pub id: &'static str,
    pub cooldown: i32,
}

/// The combat baseline of a hero test.
pub(crate) struct Combat<'a> {
    pub at: (i32, i32),
    pub mounted: bool,
    pub skills: &'a [Skill],
    /// F1..F10 bindings (missing entries are unbound).
    pub quick: &'a [&'static str],
    /// Monsters (id, x, y).
    pub monsters: &'a [(&'static str, i32, i32)],
}

pub(crate) fn combat_world(combat: &Combat<'_>) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(xlqy_core::tr!("网页角色"));
    let map = b.create_string(MAP);
    let character = p::SnapChar::create(
        &mut b,
        &p::SnapCharArgs {
            name: Some(name),
            map: Some(map),
            level: 30,
            x: combat.at.0,
            y: combat.at.1,
            speed: 4,
            mount: combat.mounted,
            life: 100,
            life_max: 100,
            mana: 100,
            mana_max: 100,
            thew: 100,
            thew_max: 100,
            online_client: p::ClientKind::Web,
            ..Default::default()
        },
    );
    let entities: Vec<_> = combat
        .monsters
        .iter()
        .map(|&(id, x, y)| {
            let id = b.create_string(id);
            let name = b.create_string(xlqy_core::tr!("山鸡"));
            let kind = b.create_string("enemy");
            p::SnapEntity::create(
                &mut b,
                &p::SnapEntityArgs {
                    id: Some(id),
                    name: Some(name),
                    x,
                    y,
                    kind: Some(kind),
                    hp: 30,
                    hp_max: 30,
                    state: 1,
                    interaction: p::EntityInteraction::PassiveAttack,
                    ..Default::default()
                },
            )
        })
        .collect();
    let entities = b.create_vector(&entities);
    let skills: Vec<_> = combat
        .skills
        .iter()
        .map(|skill| {
            let id = b.create_string(skill.id);
            let name = b.create_string(skill.id);
            p::SnapSkillEntry::create(
                &mut b,
                &p::SnapSkillEntryArgs {
                    skill_id: Some(id),
                    name: Some(name),
                    level: 1,
                    cooldown: skill.cooldown,
                    exp: 0,
                },
            )
        })
        .collect();
    let skills = b.create_vector(&skills);
    let quick: Vec<_> = (0..10)
        .map(|slot| b.create_string(combat.quick.get(slot).copied().unwrap_or("")))
        .collect();
    let quick = b.create_vector(&quick);
    let msg = p::S2cWorldSnapshot::create(
        &mut b,
        &p::S2cWorldSnapshotArgs {
            char: Some(character),
            entities: Some(entities),
            skills: Some(skills),
            quick_skill_ids: Some(quick),
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cWorldSnapshot, msg.as_union_value())
}

/// A rejected or accepted action of the local hero.
pub(crate) fn action_result(
    kind: p::ActionKind,
    accepted: bool,
    reason: &str,
    action_id: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let actor = b.create_string(&format!("entity/player/{}", xlqy_core::tr!("网页角色")));
    let reason = b.create_string(reason);
    let msg = p::S2cActionResult::create(
        &mut b,
        &p::S2cActionResultArgs {
            kind,
            result: if accepted {
                p::ActionResult::Accepted
            } else {
                p::ActionResult::Rejected
            },
            actor_id: Some(actor),
            reason: Some(reason),
            client_action_id: action_id,
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cActionResult, msg.as_union_value())
}

/// A `cols` x `rows` source grid of `MAP` with `blocked` map-obstacle cells.
pub(crate) fn grid_digest(cols: usize, rows: usize, blocked: &[(usize, usize)]) -> Vec<u8> {
    let mut classes = vec![ObstacleClass::Passable; cols * rows];
    for &(col, row) in blocked {
        classes[row * cols + col] = ObstacleClass::MapObstacle;
    }
    let resource = xlqy_core::MapResource {
        map: MAP.into(),
        cell_width: 64.0,
        cell_height: 32.0,
        obstacles: SourceObstacleGrid::from_classes(cols, rows, classes),
        ..Default::default()
    };
    let digest = xlqy_core::MapNavDigest::from_resource(&resource).expect("test digest");
    xlqy_wire::encode_map_nav_digest(&digest)
}

/// A size-prefixed `S2cMapResource` of `map` with a 2x1 tile grid and one
/// scene object (`sprite_index` 0).
pub(crate) fn map_resource_frame(map: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map = b.create_string(map);
    let tile_base = b.create_string(&format!("static/png/source/tile/{MAP}/"));
    let tiles = [b.create_string("a.png"), b.create_string("b.png")];
    let tile_names = b.create_vector(&tiles);
    let tile_indices = b.create_vector(&[1u16, 2]);
    let house_sprite = format!(
        "static/png/source/image/{MAP}/{}_f000.png",
        xlqy_core::tr!("房子")
    );
    let sprites = [b.create_string(&house_sprite)];
    let sprite_names = b.create_vector(&sprites);
    let house = p::MapSceneObject::create(
        &mut b,
        &p::MapSceneObjectArgs {
            sprite_index: 0,
            x: 200,
            y: 180,
            x1: 100,
            y1: 50,
            x2: 300,
            y2: 200,
            ..Default::default()
        },
    );
    let scene_objects = b.create_vector(&[house]);
    let msg = p::S2cMapResource::create(
        &mut b,
        &p::S2cMapResourceArgs {
            map: Some(map),
            tile_base: Some(tile_base),
            world_width: 256,
            world_height: 64,
            tile_columns: 2,
            tile_rows: 1,
            cell_width: 64.0,
            cell_height: 32.0,
            tile_names: Some(tile_names),
            tile_indices: Some(tile_indices),
            sprite_names: Some(sprite_names),
            scene_objects: Some(scene_objects),
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cMapResource, msg.as_union_value())
}
