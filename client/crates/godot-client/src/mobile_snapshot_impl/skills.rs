//! Quick slots and skills.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    Input,
};
use crate::{
    details_projection as details, details_projection::hash_items,
    screen_ui::hud::model::BottomHudProjection, ui,
};

/// The quick slots.
pub(super) fn update_quick_keys(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let quick_fp = hash_of(|h| {
        world.quick_skill_ids.hash(h);
        hash_items(h, &world.quick_items);
        world.skills.len().hash(h);
        for sk in &world.skills {
            sk.skill_id.hash(h);
            sk.level.hash(h);
            sk.cooldown.hash(h);
        }
    });
    if cache.quick_fp != quick_fp || !cache.full.contains_key("quickSkills") {
        cache.quick_fp = quick_fp;
        let bottom_hud = BottomHudProjection::from_world(world);
        let quick_skills: Value = (0..10)
            .map(|slot| match &bottom_hud.quick_skills[slot] {
                Some(sk) => json!({
                    "slot": slot,
                    "id": sk.skill_id,
                    "icon": sk.skill_id,
                    "name": sk.name,
                    "cd": sk.cooldown_remaining,
                    "cdMax": sk.cooldown_total,
                    "level": sk.progress.0,
                }),
                None => Value::Null,
            })
            .collect::<Vec<_>>()
            .into();
        let quick_items: Value = (0..5)
            .map(|slot| match &bottom_hud.quick_items[slot] {
                Some(it) => json!({
                    "slot": slot,
                    "name": it.name,
                    "icon": it.icon,
                    "qty": it.quantity,
                }),
                None => Value::Null,
            })
            .collect::<Vec<_>>()
            .into();
        cache
            .full
            .insert("quickSkills".into(), quick_skills.clone());
        cache.full.insert("quickItems".into(), quick_items.clone());
        let cooldowns = project_skill_cooldowns(world);
        if cache.full.get("skillCooldowns") != Some(&cooldowns) {
            cache
                .full
                .insert("skillCooldowns".into(), cooldowns.clone());
            delta.insert("skillCooldowns".into(), cooldowns);
        }
        delta.insert("quickSkills".into(), quick_skills);
        delta.insert("quickItems".into(), quick_items);
    }
}

/// The skill page.
pub(super) fn update_skills(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let skills_fp = hash_of(|h| {
        world.char.level.hash(h);
        world.char.fight_pts.hash(h);
        world.char.live_pts.hash(h);
        world.char.numen.hash(h);
        world.quick_skill_ids.hash(h);
        world.skills.len().hash(h);
        for s in &world.skills {
            s.skill_id.hash(h);
            s.level.hash(h);
            s.exp.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.skills_fp,
        skills_fp,
        "skills",
        || project_skills(world),
    );
}

/// Seconds left of every cooling skill, apart from the large `skills` section.
fn project_skill_cooldowns(world: &ui::WorldSnapshot) -> Value {
    let cooling = world.skills.iter().filter(|skill| skill.cooldown > 0);
    Value::Object(
        cooling
            .map(|skill| (skill.skill_id.clone(), skill.cooldown.into()))
            .collect(),
    )
}

fn project_skills(world: &ui::WorldSnapshot) -> Value {
    let ascii = match world.char.prof.as_str() {
        "道家" => Some("dao/"),
        "儒家" => Some("ru/"),
        "释家" => Some("shi/"),
        _ => None,
    };
    let canonical = ascii.map(|_| format!("{}/", world.char.prof));
    let tabs = match world.char.prof.as_str() {
        "释家" => ["武道", "禅宗", "密宗", "生活"],
        "道家" => ["咒术", "符术", "剑术", "生活"],
        "儒家" => ["火系", "电系", "冰系", "生活"],
        _ => ["系一", "系二", "系三", "生活"],
    };

    let mut list = Vec::new();
    for def in world.skill_defs.iter() {
        if !(0..=3).contains(&def.page) {
            continue;
        }
        let matches_sect = def.page == 3
            || ascii.is_none()
            || canonical
                .as_deref()
                .is_some_and(|p| def.skill_id.starts_with(p))
            || ascii.is_some_and(|p| def.skill_id.starts_with(p));
        if !matches_sect {
            continue;
        }
        let sv = xlqy_core::skill_view::skill_view(world, def);
        let bound_slot = world
            .quick_skill_ids
            .iter()
            .position(|qid| qid == &sv.skill_id)
            .map(|idx| idx as i32)
            .unwrap_or(-1);
        let is_passive = matches!(sv.state, ui::SkillState::Passive);
        list.push(json!({
            "id": sv.skill_id,
            "icon": sv.skill_id,
            "name": sv.name,
            "page": def.page,
            "level": sv.level,
            "maxLevel": sv.max_level,
            "learned": sv.learned,
            "isLife": sv.is_life,
            "isPassive": is_passive,
            "advanceRefusal": details::skill_point_refusal(world, def, &sv),
            "bindRefusal": details::skill_bind_refusal(&sv),
            "nextReqLevel": sv.next_req_level,
            "hint": details::skill_hint(&sv),
            "boundSlot": bound_slot,
        }));
    }

    json!({
        "fightPts": world.char.fight_pts,
        "livePts": world.char.live_pts,
        "tabs": tabs,
        "tabPoints": xlqy_core::skill_view::tab_points(world),
        "list": list,
    })
}
