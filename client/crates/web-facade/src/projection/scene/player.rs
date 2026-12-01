//! The hero as the scene draws it: the position and facing the local
//! movement rules predict (the touch walker, else the 前往 navigator),
//! resources for the HUD, and the mount's sheets.

use xlqy_core::world::WorldSnapshot;

use super::sprite::{action_sheet, normalize_sheet, MOUNT_RUN, MOUNT_STAND};
use super::{clamp_i32, clamp_u32, ScenePlayerView};
use crate::game::MotionOwner;
use crate::WebClient;

/// (x, y, direction, moving) of the hero now.
fn placement(client: &WebClient, world: &WorldSnapshot) -> (i32, i32, u8, bool) {
    let game = client.game();
    let hero = game.hero();
    if hero.owner() == MotionOwner::Hero && hero.walker().have_pos {
        let walker = hero.walker();
        let shown = walker.display_pos();
        let direction = xlqy_movement::facing_direction(walker.facing);
        return (
            shown.x.round() as i32,
            shown.y.round() as i32,
            direction,
            walker.moving,
        );
    }
    let (x, y) = game.navigator().position();
    let direction = world.char.direction.unwrap_or(0);
    if x > 0.0 || y > 0.0 {
        let moving = game.navigator().is_active();
        return (x.round() as i32, y.round() as i32, direction, moving);
    }
    (
        clamp_i32(world.char.x),
        clamp_i32(world.char.y),
        direction,
        false,
    )
}

pub(super) fn player(client: &WebClient, world: &WorldSnapshot) -> ScenePlayerView {
    let c = &world.char;
    let digest = client.game().map();
    let (x, y, direction, moving) = placement(client, world);
    let mount = c.mount_sprite.as_ref();
    let mount_sheet = mount.map_or_else(String::new, |sprite| {
        let stand = action_sheet(sprite, &MOUNT_STAND);
        if stand.is_empty() {
            normalize_sheet(&sprite.frame_base)
        } else {
            stand
        }
    });
    ScenePlayerView {
        x,
        y,
        direction,
        moving,
        life: clamp_i32(c.life[0]),
        life_max: clamp_i32(c.life[1].max(1)),
        mana: clamp_i32(c.mana[0]),
        mana_max: clamp_i32(c.mana[1].max(1)),
        thew: clamp_i32(c.thew[0]),
        thew_max: clamp_i32(c.thew[1].max(1)),
        dander: clamp_i32(c.dander[0]),
        dander_max: clamp_i32(c.dander[1].max(1)),
        exp_text: c.exp.to_string(),
        gold_text: c.gold.to_string(),
        item_gold_text: world.item_gold.to_string(),
        numen_text: c.numen.to_string(),
        level: clamp_u32(c.level),
        base_pts: clamp_u32(c.base_pts),
        fight_pts: clamp_u32(c.fight_pts),
        live_pts: clamp_u32(c.live_pts),
        dead: c.dead,
        mounted: c.mount,
        gender: u8::from(matches!(c.gender, xlqy_core::view::Gender::Female)),
        title: c.title.clone(),
        guild_name: c.guild_name.clone(),
        map_pk_mode: world.map_pk_mode,
        map_cols: digest.map_or(0, |map| map.columns),
        map_rows: digest.map_or(0, |map| map.rows),
        cell_width: digest.map_or(64.0, |map| map.cell_width),
        cell_height: digest.map_or(32.0, |map| map.cell_height),
        map_bg_asset: crate::game::map_bg_asset_path(&c.map)
            .unwrap_or("")
            .to_owned(),
        map_fbs_asset: crate::game::map_fbs_asset_path(&c.map)
            .unwrap_or("")
            .to_owned(),
        sprite_extra: c
            .sprite
            .as_ref()
            .map_or_else(String::new, |s| s.extra.clone()),
        mount_sheet,
        mount_run_sheet: mount.map_or_else(String::new, |s| action_sheet(s, &MOUNT_RUN)),
        mount_fw: mount.map_or(0, |s| s.fw.max(0.0) as u32),
        mount_fh: mount.map_or(0, |s| s.fh.max(0.0) as u32),
        mount_dirs: mount.map_or(8, |s| s.dirs.clamp(1, 8) as u8),
        mount_frames: mount.map_or(1, |s| s.frames.clamp(1, 64) as u16),
        mount_cx: mount.map_or(0, |s| s.cx.round() as i32),
        mount_cy: mount.map_or(0, |s| s.cy.round() as i32),
    }
}
