//! Visible entities and portals of the scene.

use xlqy_core::world::WorldSnapshot;

use super::sprite::{action_sheet, geometry, mobile_sprite, sprite_of, stand_sheet, ATTACK, RUN};
use super::{clamp_i32, clamp_u32, SceneEntityView, ScenePortalView};
use crate::WebClient;

pub(super) fn entities(client: &WebClient, world: &WorldSnapshot) -> Vec<SceneEntityView> {
    let names = client.display_names();
    let task_marks = client.game().task_marks();
    world
        .entities
        .iter()
        .filter(|entity| !entity.hidden)
        .map(|entity| {
            let sprite = sprite_of(entity, world);
            let shape = geometry(sprite);
            let sheet =
                |names: &[&str]| sprite.map_or_else(String::new, |s| action_sheet(s, names));
            SceneEntityView {
                id: entity.id.clone(),
                name: names.display(&entity.name).to_owned(),
                kind: entity.kind.clone(),
                x: clamp_i32(entity.x),
                y: clamp_i32(entity.y),
                direction: entity.direction.clamp(0, 7) as u8,
                hp: clamp_i32(entity.hp),
                hp_max: clamp_i32(entity.hp_max),
                level: clamp_u32(entity.level),
                interaction: entity.interaction as u8,
                monster_grade: entity.monster_grade as u8,
                is_boss: entity.boss_kind.is_boss(),
                tap: crate::game::tap_action(entity)
                    .unwrap_or_default()
                    .to_owned(),
                task_mark: task_marks
                    .mark(&world.char.map, &entity.name)
                    .map_or_else(String::new, |mark| mark.text().to_owned()),
                owner_name: entity.owner_name.clone(),
                guild_name: entity.guild_name.clone(),
                on_sale: entity.on_sale,
                sale_ad: entity.sale_ad.clone(),
                icon_id: super::super::item_icon_id(&entity.item_icon),
                sprite_asset: sprite.map_or_else(String::new, mobile_sprite),
                orig_sheet: sprite.map_or_else(String::new, stand_sheet),
                orig_run_sheet: sheet(&RUN),
                orig_atk_sheet: sheet(&ATTACK),
                sprite_fw: shape.fw,
                sprite_fh: shape.fh,
                sprite_dirs: shape.dirs,
                sprite_frames: shape.frames,
                sprite_cx: shape.cx,
                sprite_cy: shape.cy,
                sprite_frame_ms: shape.frame_ms,
                state: entity.state.clamp(0, 255) as u8,
                profession: entity.profession.clone(),
                sprite_extra: sprite.map_or_else(String::new, |s| s.extra.clone()),
            }
        })
        .collect()
}

pub(super) fn portals(client: &WebClient, world: &WorldSnapshot) -> Vec<ScenePortalView> {
    world
        .portals
        .iter()
        .map(|portal| ScenePortalView {
            name: client.display_names().display(&portal.to).to_owned(),
            x: clamp_i32(portal.x),
            y: clamp_i32(portal.y),
        })
        .collect()
}
