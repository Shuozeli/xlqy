//! The player and the cast under way.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    Input,
};
use crate::{
    screen_ui::hud::model::{BottomHudProjection, TopHudProjection},
    ui,
};

/// The player, the numbers at the top, and the cast under way.
pub(super) fn update_hero(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let now_ms = input.now_ms;
    let world = input.world;
    let model = input.model;
    let walker = input.walker;
    let preparation = input.preparation;
    let now_seconds = input.now_seconds;
    let loc = input.loc;
    let hx = input.hx;
    let hy = input.hy;
    let assistant_can_stop = {
        let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
        av.shown_running()
    };

    let hero_fp = hash_of(|h| {
        world.char.name.hash(h);
        world.char.prof.hash(h);
        world.char.level.hash(h);
        world.char.title.hash(h);
        world.char.portrait.hash(h);
        loc.map.hash(h);
        (hx / 2).hash(h);
        (hy / 2).hash(h);
        world.char.dead.hash(h);
        world.char.mount.hash(h);
        world.char.body_transformed.hash(h);
        (assistant_can_stop || world.autoplay).hash(h);
        world.char.pk_mode.hash(h);
        world.char.gold.hash(h);
        world.item_gold.hash(h);
        world.store_gold.hash(h);
        world.item_locked.hash(h);
        world.char.base_pts.hash(h);
        world.char.fight_pts.hash(h);
        world.char.live_pts.hash(h);
        world.char.life.hash(h);
        world.char.mana.hash(h);
        world.char.thew.hash(h);
        world.char.dander.hash(h);
        world.char.exp.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.hero_fp,
        hero_fp,
        "hero",
        || {
            let top_hud = TopHudProjection::from_world_with_target(
                world,
                loc,
                &walker.control,
                model.locked_target_id.as_deref(),
            );
            let bottom_hud = BottomHudProjection::from_world(world);
            let gender_dir = match world.char.gender {
                ui::Gender::Male => "male",
                ui::Gender::Female => "female",
            };
            let portrait_uri = format!(
                "assets/ui/character-team/portraits/{gender_dir}/{:03}_f000.png",
                world.char.portrait.rem_euclid(51)
            );
            json!({
                "name": world.char.name,
                "prof": world.char.prof,
                "level": world.char.level,
                "title": world.char.title,
                "gender": world.char.gender.label(),
                "portrait": world.char.portrait,
                "portraitUri": portrait_uri,
                "map": loc.map,
                "posLabel": top_hud.map_and_position,
                "x": hx,
                "y": hy,
                "dead": world.char.dead,
                "mount": world.char.mount,
                "bodyTransformed": world.char.body_transformed,
                "autoplay": assistant_can_stop || world.autoplay,
                "pkMode": world.char.pk_mode,
                "feudLockMs": world.char.feud_lock_remaining_ms,
                "isRed": world.char.is_red,
                "gold": world.char.gold,
                "itemGold": world.item_gold,
                "storeGold": world.store_gold,
                "itemLocked": world.item_locked,
                "basePts": world.char.base_pts,
                "fightPts": world.char.fight_pts,
                "livePts": world.char.live_pts,
                "hp": world.char.life,
                "mp": world.char.mana,
                "thew": world.char.thew,
                "dander": world.char.dander,
                "expLabel": bottom_hud.experience_label,
                "expPct": (bottom_hud.experience_fraction * 100.0).clamp(0.0, 100.0),
                "stateText": top_hud.state,
            })
        },
    );

    if let Some(hud) = cache
        .hud
        .due(world, model, &walker.control, now_ms, now_seconds)
    {
        if cache.full.get("hud") != Some(&hud) {
            cache.full.insert("hud".into(), hud.clone());
            delta.insert("hud".into(), hud);
        }
    }

    let cast_pct_bucket = preparation.active.as_ref().map(|active| {
        let cur_ms = (now_seconds * 1_000.0).max(0.0);
        let elapsed_ms = (cur_ms - active.started_at_ms as f64).max(0.0);
        let total_ms = f64::from(active.duration_ms.max(50));
        (((elapsed_ms / total_ms) * 100.0).clamp(0.0, 100.0) as i32) / 2
    });
    let cast_fp = hash_of(|h| {
        preparation.active.as_ref().map(|a| &a.skill_name).hash(h);
        cast_pct_bucket.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.cast_fp,
        cast_fp,
        "cast",
        || {
            preparation
                .active
                .as_ref()
                .map(|active| {
                    let cur_ms = (now_seconds * 1_000.0).max(0.0);
                    let elapsed_ms = (cur_ms - active.started_at_ms as f64).max(0.0);
                    let total_ms = f64::from(active.duration_ms.max(50));
                    json!({
                        "name": active.skill_name,
                        "pct": ((elapsed_ms / total_ms) * 100.0).clamp(0.0, 100.0),
                    })
                })
                .unwrap_or(Value::Null)
        },
    );
}
