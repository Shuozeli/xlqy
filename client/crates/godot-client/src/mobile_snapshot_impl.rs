//! Projects typed client state (`SessionState`, `WorldSnapshot`, `UiModel`,
//! `Walker`, `MapGrid`, `CastPreparation`) into a single structured snapshot
//! consumed by the mobile touch UI (`client/web/mobile/`).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use bevy::prelude::Vec2;
use serde_json::{json, Map, Value};

use crate::bag_shop_commands;
use crate::craft_projection;
use crate::details_projection as details;
use crate::details_projection::{hash_items, hash_viewer};
use crate::dialogue_projection::{hash_convo, project_convo};
use crate::map_commands;
use crate::prompt_projection;
use crate::screen_ui::hud::{
    location::HudLocation,
    model::{BottomHudProjection, TopHudProjection},
};
use crate::{social_commands, ui, ConnStatus, MapGrid, Walker};

#[derive(Default)]
pub struct SectionCache {
    in_game: bool,
    full: Map<String, Value>,
    session_fp: u64,
    hero_fp: u64,
    cast_fp: u64,
    target_fp: u64,
    interact_fp: u64,
    quick_fp: u64,
    minimap_static_fp: u64,
    minimap_dots: Vec<Value>,
    minimap_dots_ms: u64,
    minimap_dots_seq: u64,
    minimap_fp: u64,
    chat_fp: u64,
    char_fp: u64,
    equip_fp: u64,
    bag_fp: u64,
    skills_fp: u64,
    tasks_fp: u64,
    convo_fp: u64,
    shop_fp: u64,
    storage_fp: u64,
    craft_fp: u64,
    workshop_fp: u64,
    recycle_fp: u64,
    social_prompt_fp: u64,
    vending_fp: u64,
    assistant_fp: u64,
    mailbox_fp: u64,
    activity_fp: u64,
    ranking_fp: u64,
    log_fp: u64,
    settings_fp: u64,
    hud: crate::hud_projection::HudState,
    guide_fp: u64,
}

impl SectionCache {
    pub fn full_map(&self) -> &Map<String, Value> {
        &self.full
    }

    /// The whole snapshot for a UI that missed a delta: the window sections
    /// not built yet are named, as in a delta.
    pub fn full_for_ui(&self) -> Map<String, Value> {
        let mut full = self.full.clone();
        if self.in_game {
            let missing = LAZY_SECTIONS.iter().filter(|name| !full.contains_key(**name));
            let missing: Vec<_> = missing.copied().collect();
            full.insert("lazy".into(), json!(missing));
        }
        full
    }
}

fn hash_of<F: FnOnce(&mut DefaultHasher)>(f: F) -> u64 {
    let mut h = DefaultHasher::new();
    // Non-zero sentinel seed so initial 0 fingerprint never collides with a real hash.
    0x9e37_79b9_7f4a_7c15u64.hash(&mut h);
    f(&mut h);
    let v = h.finish();
    if v == 0 { 1 } else { v }
}

/// Large sections only a window reads, 7-30 KB each. The delta just names one
/// in `lazy` when it changes, and it is not even built until a window asks for
/// it (`section_json`). Built and sent with every change, they stopped the main
/// thread for 10-20 ms with no window open.
pub const LAZY_SECTIONS: [&str; 10] = [
    "character", "equip", "bag", "skills", "tasks", "craft", "assistant", "activity", "ranking",
    "playerLog",
];

/// Which of [`LAZY_SECTIONS`] this update builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyBuild<'a> {
    None,
    Only(&'a str),
    /// Tests read the whole snapshot.
    All,
}

struct Delta<'a> {
    changed: Map<String, Value>,
    build: LazyBuild<'a>,
}

impl Delta<'_> {
    fn insert(&mut self, key: String, value: Value) {
        self.changed.insert(key, value);
    }

    fn name_lazy(&mut self, key: &str) {
        let names = self.changed.entry("lazy").or_insert_with(|| json!([]));
        if let Value::Array(names) = names {
            names.push(json!(key));
        }
    }
}

fn put_if_changed<F: FnOnce() -> Value>(
    full: &mut Map<String, Value>,
    delta: &mut Delta,
    slot_fp: &mut u64,
    next_fp: u64,
    key: &str,
    build: F,
) {
    let changed = *slot_fp != next_fp;
    *slot_fp = next_fp;
    if LAZY_SECTIONS.contains(&key) {
        if changed {
            full.remove(key);
            delta.name_lazy(key);
        }
        let wanted = match delta.build {
            LazyBuild::None => false,
            LazyBuild::Only(name) => name == key,
            LazyBuild::All => true,
        };
        if wanted && !full.contains_key(key) {
            full.insert(key.to_owned(), build());
        }
        return;
    }
    if !changed && full.contains_key(key) {
        return;
    }
    let value = build();
    // A fingerprint covers more than the section shows.
    if full.get(key) != Some(&value) {
        full.insert(key.to_owned(), value.clone());
        delta.insert(key.to_owned(), value);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_snapshot(
    cache: &mut SectionCache,
    rev: u64,
    in_game: bool,
    now_ms: u64,
    ui_rev: u64,
    world_rev: u64,
    asst_stamp: (u64, u64, u64, bool, u8, bool),
    active_sheet: &str,
    conn: ConnStatus,
    session: &xlqy_app::SessionState,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
    walker: &Walker,
    grid: &MapGrid,
    location: Option<&HudLocation>,
    preparation: &crate::preparation_lifecycle::CastPreparation,
    dialogue_state: &crate::screen_ui::dialogue::DialogueState,
    now_seconds: f64,
    guide: &crate::guide::Guide,
    build: LazyBuild,
) -> Map<String, Value> {
    let conn_label = match conn {
        ConnStatus::Connecting => "connecting",
        ConnStatus::Live => "live",
        ConnStatus::Lost => "lost",
    };
    if !in_game || world.char.name.is_empty() {
        if cache.in_game {
            *cache = SectionCache::default();
        }
        let session_json = project_session(session);
        let mut map = Map::new();
        map.insert("rev".into(), json!(rev));
        map.insert("inGame".into(), json!(false));
        map.insert("conn".into(), json!(conn_label));
        map.insert("reconnectMsg".into(), json!(session.reconnect_message()));
        map.insert("session".into(), session_json);
        cache.full = map.clone();
        return map;
    }

    if !cache.in_game {
        *cache = SectionCache {
            in_game: true,
            ..SectionCache::default()
        };
    }

    let mut delta = Delta { changed: Map::new(), build };
    delta.insert("rev".into(), json!(rev));
    delta.insert("inGame".into(), json!(true));
    delta.insert("conn".into(), json!(conn_label));

    let guide_fp = hash_of(|h| crate::guide::commands::fingerprint(guide, world, h));
    put_if_changed(&mut cache.full, &mut delta, &mut cache.guide_fp, guide_fp, "guide", || {
        crate::guide::commands::project(guide, world)
    });
    delta.insert("reconnectMsg".into(), json!(session.reconnect_message()));
    cache.full.insert("rev".into(), json!(rev));
    cache.full.insert("inGame".into(), json!(true));
    cache.full.insert("conn".into(), json!(conn_label));
    cache
        .full
        .insert("reconnectMsg".into(), json!(session.reconnect_message()));

    let session_fp = hash_of(|h| {
        format!("{:?}", session.screen).hash(h);
        session.is_login_connecting().hash(h);
        session.account.hash(h);
        session.password.len().hash(h);
        session.remember_account.hash(h);
        session.remember_login.hash(h);
        session.status.hash(h);
        session.selected.hash(h);
        session.new_character_name.hash(h);
        session.archetype.asset_key().hash(h);
        session.delete_prompt.hash(h);
        session.characters.len().hash(h);
        super::version_gate::current_state().1.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.session_fp,
        session_fp,
        "session",
        || project_session(session),
    );

    let fallback_loc;
    let loc = match location {
        Some(l) => l,
        None => {
            fallback_loc = crate::screen_ui::hud::location::project(world, walker, 0);
            &fallback_loc
        }
    };
    let hero_pos = if walker.have_pos {
        walker.pos
    } else {
        Vec2::new(world.char.x as f32, world.char.y as f32)
    };
    let hx = hero_pos.x.round() as i32;
    let hy = hero_pos.y.round() as i32;

    let assistant_can_stop = {
        let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
        av.can_stop()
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
        &mut delta,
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
                "autoplay": assistant_can_stop || world.autoplay,
                "pkMode": world.char.pk_mode,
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
        &mut delta,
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

    let viewer_find_hide = walker.control.finding_hidden() || world.control.find_hide_seconds > 0;
    let target_fp = hash_of(|h| {
        viewer_find_hide.hash(h);
        let tid = model.locked_target_id.as_deref().or_else(|| {
            world
                .combat
                .as_ref()
                .map(|c| c.target_id.as_str())
                .filter(|s| !s.is_empty())
        });
        tid.hash(h);
        if let Some(id) = tid {
            if let Some(ent) = world.entities.iter().find(|e| e.id == id) {
                ent.name.hash(h);
                ent.level.hash(h);
                ent.hp.hash(h);
                ent.state.hash(h);
                ent.hidden.hash(h);
            }
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.target_fp,
        target_fp,
        "target",
        || {
            project_locked_target(world, model.locked_target_id.as_deref(), viewer_find_hide)
                .unwrap_or(Value::Null)
        },
    );

    let interact_fp = hash_of(|h| {
        (hx / 16).hash(h);
        (hy / 16).hash(h);
        world.entities.len().hash(h);
        // Hash nearby interactive entities within 160px so loot/corpse/NPC buttons stay instant.
        for e in &world.entities {
            if (e.x as i32 - hx).abs() <= 160 && (e.y as i32 - hy).abs() <= 160 {
                e.id.hash(h);
                e.kind.hash(h);
                e.state.hash(h);
                e.resource_delay_seconds.hash(h);
            }
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.interact_fp,
        interact_fp,
        "interact",
        || project_interactions(world, hero_pos),
    );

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
        cache.full.insert("quickSkills".into(), quick_skills.clone());
        cache.full.insert("quickItems".into(), quick_items.clone());
        let cooldowns = project_skill_cooldowns(world);
        if cache.full.get("skillCooldowns") != Some(&cooldowns) {
            cache.full.insert("skillCooldowns".into(), cooldowns.clone());
            delta.insert("skillCooldowns".into(), cooldowns);
        }
        delta.insert("quickSkills".into(), quick_skills);
        delta.insert("quickItems".into(), quick_items);
    }

    // Minimap: cache static NPCs/portals per map+quest count, throttle radar dots to 4 Hz.
    let minimap_static_fp = hash_of(|h| {
        world.char.map.hash(h);
        grid.loaded_for.hash(h);
        grid.npc_placements.len().hash(h);
        world.portals.len().hash(h);
        world.quests.len().hash(h);
    });
    let places_changed =
        cache.minimap_static_fp != minimap_static_fp || !cache.full.contains_key("minimap");
    if places_changed || now_ms.saturating_sub(cache.minimap_dots_ms) >= 250 {
        cache.minimap_static_fp = minimap_static_fp;
        cache.minimap_dots_ms = now_ms;
        let dots = build_minimap_dots(world, hero_pos);
        if dots != cache.minimap_dots {
            cache.minimap_dots = dots;
            cache.minimap_dots_seq = cache.minimap_dots_seq.wrapping_add(1);
        }
    }

    let minimap_fp = hash_of(|h| {
        cache.minimap_static_fp.hash(h);
        cache.minimap_dots_seq.hash(h);
        (hx / 4).hash(h);
        (hy / 4).hash(h);
        loc.search.map(|(x, y)| (x as i32, y as i32)).hash(h);
        model.minimap_state.hash(h);
    });
    if cache.minimap_fp != minimap_fp {
        cache.minimap_fp = minimap_fp;
        // What moves. The places (杭州城: 346 NPCs, 20 KB) go out once per map:
        // the UI keeps the ones it has when a delta leaves them out.
        let mut minimap = json!({
            "heroX": hero_pos.x,
            "heroY": hero_pos.y,
            "dest": loc.search.map(|(x, y)| json!([x, y])),
            "dots": cache.minimap_dots,
            "state": model.minimap_state,
        });
        if places_changed {
            let portals: Vec<Value> = world
                .portals
                .iter()
                .map(|p| json!({ "x": p.x, "y": p.y, "to": p.to }))
                .collect();
            minimap["map"] = json!(world.char.map);
            minimap["imgUri"] =
                json!(if grid.loaded_for == world.char.map { grid.img.as_str() } else { "" });
            minimap["worldW"] = json!(grid.world_w);
            minimap["worldH"] = json!(grid.world_h);
            minimap["npcs"] = json!(build_minimap_npcs(world, grid));
            minimap["portals"] = json!(portals);
            minimap["worldMap"] = map_commands::world_map(&world.char.map);
            cache.full.insert("minimap".into(), minimap.clone());
        } else if let (Some(Value::Object(full)), Value::Object(moved)) =
            (cache.full.get_mut("minimap"), &minimap)
        {
            full.extend(moved.iter().map(|(key, value)| (key.clone(), value.clone())));
        }
        delta.insert("minimap".into(), minimap);
    }

    // Chat
    let chat_fp = hash_of(|h| {
        world.chat_log.len().hash(h);
        model.chat_colors.hash(h);
        // At the 1000-line cap the length stands still: look further back.
        for last in world.chat_log.iter().rev().take(60) {
            last.from.hash(h);
            last.text.hash(h);
            last.channel.hash(h);
        }
        (model.chat_channel as u8).hash(h);
        model.chat_target.hash(h);
        model.chat_channel_enabled.hash(h);
        social_commands::hash_chat_controls(model, h);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.chat_fp,
        chat_fp,
        "chat",
        || project_chat(world, model),
    );

    // Character
    let char_fp = hash_of(|h| {
        world.char.level.hash(h);
        world.char.exp.hash(h);
        world.char.base_pts.hash(h);
        world.char.str_.hash(h);
        world.char.cel.hash(h);
        world.char.body.hash(h);
        world.char.soul.hash(h);
        world.char.phys.hash(h);
        world.char.magic.hash(h);
        world.char.accuracy.hash(h);
        world.char.dodge.hash(h);
        (world.char.attack_wu_xing, world.char.defend_wu_xing).hash(h);
        (&world.char.partner, &world.char.master, &world.char.prentice, &world.char.rota).hash(h);
        (world.char.married, world.char.favor, world.char.asc_path).hash(h);
        format!("{:?}", world.char.asc_class).hash(h);
        world.char.fire.hash(h);
        world.char.thunder.hash(h);
        world.char.ice.hash(h);
        world.char.poison.hash(h);
        world.char.numen.hash(h);
        world.char.fame.hash(h);
        world.char.honor.hash(h);
        world.char.rank.hash(h);
        world.char.portrait.hash(h);
        world.char.title.hash(h);
        world.char.guild_name.hash(h);
        model.pending_alloc.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.char_fp,
        char_fp,
        "character",
        || project_character(world, model),
    );

    // Equip & Bag
    let equip_fp = hash_of(|h| {
        hash_viewer(h, world);
        hash_items(h, &world.equip);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.equip_fp,
        equip_fp,
        "equip",
        || Value::Array(project_equip(world)),
    );

    let bag_fp = hash_of(|h| {
        hash_viewer(h, world);
        world.char.gold.hash(h);
        world.item_gold.hash(h);
        world.item_locked.hash(h);
        hash_items(h, &world.bag);
        // The comparison card is against the worn item.
        hash_items(h, &world.equip);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.bag_fp,
        bag_fp,
        "bag",
        || project_bag(world),
    );

    // Skills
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
        &mut delta,
        &mut cache.skills_fp,
        skills_fp,
        "skills",
        || project_skills(world),
    );

    // Tasks
    let tasks_fp = hash_of(|h| {
        world.char.level.hash(h);
        world.char.map.hash(h);
        grid.npc_placements.len().hash(h);
        world.quests.len().hash(h);
        for q in &world.quests {
            q.id.hash(h);
            q.revision.hash(h);
            q.status.hash(h);
            q.timer_remaining_seconds.hash(h);
            for o in &q.objectives {
                o.progress.hash(h);
                o.required.hash(h);
            }
        }
        world.task_query.len().hash(h);
        for r in &world.task_query {
            r.taken.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.tasks_fp,
        tasks_fp,
        "tasks",
        || project_tasks(world, &grid.npc_placements),
    );

    // Convo
    let convo_fp = hash_of(|h| hash_convo(world.convo.as_ref(), dialogue_state, h));
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.convo_fp,
        convo_fp,
        "convo",
        || project_convo(world.convo.as_ref(), dialogue_state).unwrap_or(Value::Null),
    );

    // Shop
    let shop_fp = hash_of(|h| {
        if let Some(sh) = world.shop.as_ref() {
            sh.shop_id.hash(h);
            hash_viewer(h, world);
            sh.npc_name.hash(h);
            for entry in &sh.items {
                (&entry.item_id, entry.unit_price, entry.available).hash(h);
            }
            sh.last_result.as_ref().map(|r| &r.reason).hash(h);
            world.char.gold.hash(h);
            world.item_gold.hash(h);
        } else {
            0usize.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.shop_fp,
        shop_fp,
        "shop",
        || project_shop(world).unwrap_or(Value::Null),
    );

    // Storage
    let storage_fp = hash_of(|h| {
        model.is_open(ui::WindowId::Storage).hash(h);
        world.store_gold.hash(h);
        world.char.gold.hash(h);
        hash_viewer(h, world);
        hash_items(h, &world.store);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.storage_fp,
        storage_fp,
        "storage",
        || project_storage(model, world),
    );

    // Craft (375 recipes — only recomputed when skills, craft selection, or bag items change!)
    let craft_fp = hash_of(|h| {
        world.char.level.hash(h);
        world.char.live_pts.hash(h);
        model.craft_operation.hash(h);
        model.craft_recipe.hash(h);
        world.craft_recipes.len().hash(h);
        for s in &world.skills {
            s.skill_id.hash(h);
            s.level.hash(h);
        }
        hash_items(h, &world.bag);
        hash_items(h, &world.craft);
        craft_projection::hash_state(model, world, h);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.craft_fp,
        craft_fp,
        "craft",
        || craft_projection::project_craft(model, world),
    );

    // Workshop & Recycle
    let workshop_fp = hash_of(|h| {
        world.equipment_upgrade.open.hash(h);
        world.equipment_inlay.snapshot.is_some().hash(h);
        world.equipment_refine.snapshot.is_some().hash(h);
        world.auto_enhance.available.hash(h);
        world.auto_enhance.target_star.hash(h);
        world.auto_enhance.run.is_some().hash(h);
        world.char.gold.hash(h);
        world.char.numen.hash(h);
        hash_items(h, &world.equip);
        hash_items(h, &world.bag);
        if world.equipment_upgrade.open
            || world.equipment_inlay.snapshot.is_some()
            || world.equipment_refine.snapshot.is_some()
            || world.auto_enhance.run.is_some()
            || active_sheet == "craft"
        {
            world_rev.hash(h);
            ui_rev.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.workshop_fp,
        workshop_fp,
        "workshop",
        || project_workshop(model, world),
    );

    let recycle_fp = hash_of(|h| {
        let open = xlqy_core::equipment_recycle::view(&world.equipment_recycle).is_some();
        open.hash(h);
        hash_items(h, &world.bag);
        if open || active_sheet == "craft" {
            world_rev.hash(h);
            ui_rev.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.recycle_fp,
        recycle_fp,
        "recycle",
        || project_recycle(world).unwrap_or(Value::Null),
    );

    // Social & Prompt (only builds `ui::ViewState` when social/modal/invite state changes!)
    let social_prompt_fp = hash_of(|h| {
        ui_rev.hash(h);
        // Who asks, not only that someone does: the next one can follow at once.
        world.pending_team_invitation.as_ref().map(|p| &p.leader).hash(h);
        world.pending_team_application.as_ref().map(|p| &p.applicant).hash(h);
        world.pending_friend_invitation.as_ref().map(|p| &p.requester).hash(h);
        world.pending_trade_invitation.as_ref().map(|p| &p.requester_name).hash(h);
        world.guild.pending_invitation.as_ref().map(|p| (&p.guild_name, &p.inviter)).hash(h);
        for application in &world.guild.pending_applications {
            application.applicant.hash(h);
        }
        world.userdata.name.hash(h);
        format!("{:?}", world.userdata.inspection_kind).hash(h);
        world.userdata.details_visible.hash(h);
        (&world.userdata.location, world.userdata.x, world.userdata.y).hash(h);
        hash_items(h, &world.userdata.bag);
        world.userdata.life.hash(h);
        hash_items(h, &world.userdata.equip);
        if let Some(guild) = &world.inspected_guild {
            (&guild.name, guild.revision, guild.members.len(), guild.notices.len()).hash(h);
        }
        world.team.leader.hash(h);
        (world.team.exp_mode as u8).hash(h);
        (world.team.item_mode as u8).hash(h);
        world.team.members.len().hash(h);
        for m in &world.team.members {
            m.name.hash(h);
            m.level.hash(h);
            m.hp.hash(h);
            m.is_leader.hash(h);
            xlqy_core::team_presence(m.online_client).hash(h);
        }
        world.friends.len().hash(h);
        for f in &world.friends {
            f.name.hash(h);
            (f.level, f.favor, f.other_favor, f.unread).hash(h);
            (f.online, f.online_client.indicator(f.online)).hash(h);
        }
        for f in world.enemies.iter().chain(&world.blocked) {
            (&f.name, f.online).hash(h);
        }
        (world.enemies.len(), world.blocked.len()).hash(h);
        world.guild.revision.hash(h);
        world.guild.name.hash(h);
        world.guild.level.hash(h);
        world.guild.money.hash(h);
        world.guild.fame.hash(h);
        (world.guild.exp, world.guild.member_count, &world.guild.master).hash(h);
        world.guild.members.len().hash(h);
        for m in &world.guild.members {
            m.name.hash(h);
            m.rank.hash(h);
            m.title.hash(h);
            m.contribution.hash(h);
            m.online.hash(h);
        }
        world.guild.notices.len().hash(h);
        for n in &world.guild.notices {
            n.id.hash(h);
            n.text.hash(h);
        }
        world.trade.partner.hash(h);
        world.trade.mine.gold.hash(h);
        world.trade.mine.locked.hash(h);
        world.trade.mine.confirmed.hash(h);
        hash_items(h, &world.trade.mine.items);
        world.trade.theirs.gold.hash(h);
        world.trade.theirs.locked.hash(h);
        world.trade.theirs.confirmed.hash(h);
        hash_items(h, &world.trade.theirs.items);
        world.trade.reason.hash(h);
        for e in &world.entities {
            if e.kind == "player" {
                e.id.hash(h);
                e.on_sale.hash(h);
                e.sale_ad.hash(h);
            }
        }
    });
    if cache.social_prompt_fp != social_prompt_fp || !cache.full.contains_key("social") {
        cache.social_prompt_fp = social_prompt_fp;
        let view = ui::build_view(model, world);
        let social_json = project_social(model, world, &view);
        let mut prompt_json = project_prompt(model, &view).unwrap_or(Value::Null);
        if view.server_prompt.is_none() && prompt_json.is_object() {
            prompt_projection::add_details(&mut prompt_json, model, world);
        }
        for (key, value) in [("social", social_json), ("prompt", prompt_json)] {
            if cache.full.get(key) != Some(&value) {
                cache.full.insert(key.into(), value.clone());
                delta.insert(key.into(), value);
            }
        }
    }

    // Only `ui_rev` opens or closes it; the team decides what it offers.
    let player_menu = crate::player_menu::project(world, model);
    if cache.full.get("playerMenu") != Some(&player_menu) {
        cache.full.insert("playerMenu".into(), player_menu.clone());
        delta.insert("playerMenu".into(), player_menu);
    }

    // Vending
    let vending_fp = hash_of(|h| {
        model.is_open(ui::WindowId::VendingSeller).hash(h);
        model.is_open(ui::WindowId::VendingBuyer).hash(h);
        world.on_sale.hash(h);
        world.sale_ad.hash(h);
        hash_items(h, &world.sale);
        if let Some(v) = world.vending.as_ref() {
            (&v.seller_id, &v.seller_name).hash(h);
            v.advertisement.hash(h);
            v.listings.len().hash(h);
            for listing in &v.listings {
                (listing.slot, listing.unit_price).hash(h);
                hash_items(h, std::slice::from_ref(&listing.item));
            }
            v.last_result.as_ref().map(|r| &r.reason).hash(h);
        }
        if let Some(w) = world.vending_words.as_ref() {
            w.seller_id.hash(h);
            for row in &w.words {
                (&row.author, &row.word).hash(h);
            }
            w.words.len().hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.vending_fp,
        vending_fp,
        "vending",
        || project_vending(model, world),
    );

    // Assistant
    let assistant_fp = hash_of(|h| {
        asst_stamp.hash(h);
        ui_rev.hash(h);
        world.char.map.hash(h);
        world.quick_skill_ids.hash(h);
        {
            let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
            crate::assistant_projection::hash_run(&av, h);
            av.config_editor.saving.hash(h);
            av.config_editor.conflict.hash(h);
            av.config_editor.feedback.hash(h);
            av.statistics_ready.hash(h);
            av.statistics.sequence.hash(h);
            av.statistics.kills.hash(h);
            av.statistics.numen.hash(h);
            av.statistics.experience.hash(h);
            av.statistics.named_items.len().hash(h);
        }
        if active_sheet == "assistant" {
            world.entities.len().hash(h);
            hash_items(h, &world.bag);
            world.quests.len().hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.assistant_fp,
        assistant_fp,
        "assistant",
        || {
            let assistant_view = crate::runtime::inbox::ASSISTANT_SERVER_VIEW
                .lock()
                .unwrap()
                .clone();
            project_assistant(model, world, &assistant_view)
        },
    );

    // Mailbox
    let mailbox_fp = hash_of(|h| {
        ui_rev.hash(h);
        let hud = xlqy_core::mailbox_window::hud_button(model);
        hud.badge.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.mailbox_fp,
        mailbox_fp,
        "mailbox",
        || project_mailbox(model),
    );

    // Activity
    let activity_fp = hash_of(|h| {
        ui_rev.hash(h);
        world.char.level.hash(h);
        let badges = xlqy_core::activity_hub::badges(model, world);
        badges.daily_points.hash(h);
        badges.unsigned_today.hash(h);
        badges.claimable_season_levels.hash(h);
        crate::daily_projection::hash_view(model, world, h);
        grid.npc_placements.len().hash(h);
        world.quests.len().hash(h);
        for q in &world.quests {
            if q.activity {
                q.id.hash(h);
                q.revision.hash(h);
                for o in &q.objectives {
                    o.progress.hash(h);
                }
            }
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.activity_fp,
        activity_fp,
        "activity",
        || project_activity(model, world, &grid.npc_placements),
    );
    // The HUD shows this number without the rest of the section.
    let badge = json!(xlqy_core::activity_hub::badges(model, world)
        .count_for(xlqy_core::activity_shortcuts::ActivityShortcut::Main));
    if cache.full.get("activityBadge") != Some(&badge) {
        cache.full.insert("activityBadge".into(), badge.clone());
        delta.insert("activityBadge".into(), badge);
    }

    // Ranking, PlayerLog, Settings
    let ranking_fp = hash_of(|h| {
        (model.ranking.selected as u8).hash(h);
        let v = model.ranking.view();
        v.loading.hash(h);
        v.selected_row.hash(h);
        v.rows.len().hash(h);
        for row in &v.rows {
            row.cells.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.ranking_fp,
        ranking_fp,
        "ranking",
        || project_ranking(model),
    );

    let log_fp = hash_of(|h| {
        let log = model.player_log.log();
        log.filter().wire_value().hash(h);
        (log.loading(), log.has_more()).hash(h);
        let entries = log.entries();
        entries.len().hash(h);
        (entries.first().map(|e| e.seq), entries.last().map(|e| e.seq)).hash(h);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.log_fp,
        log_fp,
        "playerLog",
        || project_player_log(model),
    );

    let settings_fp = hash_of(|h| {
        world.char.pk_mode.hash(h);
        ((walker.view.zoom() * 100.0).round() as i32).hash(h);
        xlqy_core::i18n::ui_locale().code().hash(h);
        format!("{:?}", model.settings.ui_scale).hash(h);
        model.settings.frame_cap.fps().hash(h);
        model.system_options.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        &mut delta,
        &mut cache.settings_fp,
        settings_fp,
        "settings",
        || project_settings(model, world, walker),
    );

    delta.changed
}

fn project_session(session: &xlqy_app::SessionState) -> Value {
    let screen = match session.screen {
        xlqy_app::SessionScreen::Login => "login",
        xlqy_app::SessionScreen::Connecting => "connecting",
        xlqy_app::SessionScreen::CharacterSelect => "select",
        xlqy_app::SessionScreen::CharacterCreate => "create",
        xlqy_app::SessionScreen::EnteringGame => {
            if session.auto_login {
                "connecting"
            } else {
                "entering"
            }
        }
        xlqy_app::SessionScreen::Game => "game",
    };
    let characters: Vec<Value> = session
        .characters
        .iter()
        .enumerate()
        .map(|(idx, ch)| {
            let arch = ch
                .archetype()
                .map(|a| a.asset_key())
                .unwrap_or("warrior-male");
            let sect = match ch.profession {
                0 => "释家·武士",
                1 => "儒家·法师",
                2 => "道家·道士",
                _ => "江湖侠客",
            };
            let gender = if ch.gender == 1 { "女" } else { "男" };
            json!({
                "index": idx,
                "name": ch.name,
                "level": ch.level,
                "profession": ch.profession,
                "sectLabel": sect,
                "gender": ch.gender,
                "genderLabel": gender,
                "map": ch.map,
                "portrait": ch.portrait,
                "archetype": arch,
            })
        })
        .collect();

    let offline = super::offline::view();
    super::version_gate::observe_status(&session.status);
    let (vg_state, _vg_seq, vg_reason) = super::version_gate::current_state();

    json!({
        "screen": screen,
        "versionGate": super::version_gate::state_label(vg_state),
        "outdatedReason": vg_reason,
        "loginVersion": xlqy_wire::LOGIN_VERSION,
        "busy": session.is_login_connecting() || session.screen == xlqy_app::SessionScreen::EnteringGame,
        "account": session.account,
        "password": session.password,
        "rememberAccount": session.remember_account,
        "rememberLogin": session.remember_login,
        "status": session.status,
        "selected": session.selected,
        "newCharacterName": session.new_character_name,
        "archetype": session.archetype.asset_key(),
        "deletePrompt": session.delete_prompt,
        "characters": characters,
        // 联网版 / 单机版 (docs/mobile-redesign.md §15).
        "playMode": session.play_mode.map(|mode| mode.key()).unwrap_or(""),
        "offline": {
            "available": super::offline::available(),
            "phase": offline.phase.as_str(),
            "percent": offline.percent,
            "error": offline.error,
        },
    })
}

fn project_locked_target(
    world: &ui::WorldSnapshot,
    locked_id: Option<&str>,
    viewer_find_hide: bool,
) -> Option<Value> {
    let id = locked_id.or_else(|| {
        world
            .combat
            .as_ref()
            .map(|c| c.target_id.as_str())
            .filter(|s| !s.is_empty())
    })?;
    let ent = world.entities.iter().find(|e| e.id == id)?;
    if ent.state == 8
        || crate::corpse_peeling::is_dead_enemy(ent)
        || xlqy_core::entity_is_stealthed_from_viewer(world, ent, viewer_find_hide)
    {
        return None;
    }
    let hp_pct = if ent.hp_max > 0 {
        ((ent.hp.max(0) as f64 / ent.hp_max as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        100.0
    };
    Some(json!({
        "id": ent.id,
        "name": ent.name,
        "level": ent.level,
        "hp": ent.hp,
        "hpMax": ent.hp_max,
        "hpPct": hp_pct,
        "kind": ent.kind,
        "boss": ent.boss_kind.is_boss(),
    }))
}

fn project_interactions(world: &ui::WorldSnapshot, hero_pos: Vec2) -> Value {
    let mut talk_list: Vec<(&ui::Entity, f32, &str)> = world
        .entities
        .iter()
        .filter_map(|e| {
            let dx = (e.x as f32 - hero_pos.x).abs();
            let dy = (e.y as f32 - hero_pos.y).abs();
            if dx > 480.0 || dy > 360.0 {
                return None;
            }
            let verb = crate::world_entity_interaction(world, e)?;
            if !matches!(verb, "talk" | "harvest" | "skin" | "open-treasure") {
                return None;
            }
            let dist = Vec2::new(e.x as f32, e.y as f32).distance(hero_pos);
            Some((e, dist, verb))
        })
        .collect();
    talk_list.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.id.cmp(&b.0.id)));

    let talk_json: Vec<Value> = talk_list
        .into_iter()
        .take(6)
        .map(|(e, _, verb)| {
            let label = match (verb, e.interaction) {
                ("harvest", ui::EntityInteraction::Dig) => "挖掘",
                ("harvest", _) => "采集",
                ("skin", _) => "剥取",
                ("open-treasure", _) => "开启",
                _ => "对话",
            };
            json!({
                "id": e.id,
                "name": e.name,
                "verb": verb,
                "label": label,
            })
        })
        .collect();

    let pickup = world
        .entities
        .iter()
        .filter(|e| {
            let dx = (e.x as f32 - hero_pos.x).abs();
            let dy = (e.y as f32 - hero_pos.y).abs();
            dx <= 420.0 && dy <= 320.0 && crate::entity_interaction(e) == Some("pickup")
        })
        .min_by(|a, b| {
            let da = Vec2::new(a.x as f32, a.y as f32).distance(hero_pos);
            let db = Vec2::new(b.x as f32, b.y as f32).distance(hero_pos);
            da.total_cmp(&db)
        })
        .map(|loot| {
            json!({
                "id": loot.id,
                "name": loot.name,
            })
        });

    json!({
        "talk": talk_json,
        "pickup": pickup,
    })
}

fn build_minimap_dots(world: &ui::WorldSnapshot, hero_pos: Vec2) -> Vec<Value> {
    world
        .entities
        .iter()
        .filter(|e| {
            if e.state == 8 || crate::corpse_peeling::is_dead_enemy(e) {
                return false;
            }
            if e.kind == "player" && world.team.members.iter().any(|m| m.name == e.name) {
                return true;
            }
            (e.x as f32 - hero_pos.x).abs() <= 640.0 && (e.y as f32 - hero_pos.y).abs() <= 640.0
        })
        .take(64)
        .filter_map(|e| {
            let kind = if e.kind == "player" {
                if world.team.members.iter().any(|m| m.name == e.name) {
                    "teammate"
                } else if !e.hidden {
                    "player"
                } else {
                    return None;
                }
            } else {
                match e.interaction {
                    ui::EntityInteraction::Talk => "npc",
                    ui::EntityInteraction::PassiveAttack => "passive",
                    ui::EntityInteraction::ActiveAttack => {
                        if e.boss_kind.is_boss() {
                            "boss"
                        } else {
                            "monster"
                        }
                    }
                    _ => return None,
                }
            };
            Some(json!({ "x": e.x, "y": e.y, "kind": kind }))
        })
        .collect()
}

/// The map search list: the source `KmSearchNpc::ShowSearch` rows shared with
/// the desktop (friendly NPCs only, one row per name). Every placement
/// (monsters, repeats) was 452 rows in 杭州城 and froze the sheet for ~15 s.
pub(crate) fn build_minimap_npcs(world: &ui::WorldSnapshot, grid: &MapGrid) -> Vec<Value> {
    xlqy_core::project_npc_search(&ui::UiModel::default(), &grid.npc_placements)
        .rows
        .into_iter()
        .map(|row| {
            let has_task =
                crate::runtime::inbox::npc_task_marks::mark(&world.char.map, &row.name).is_some();
            json!({ "name": row.name, "x": row.x, "y": row.y, "hasTask": has_task })
        })
        .collect()
}

fn channel_tag(ch: u8) -> &'static str {
    match ch {
        0 => "世界",
        1 => "本图",
        2 => "附近",
        3 => "组队",
        4 => "帮派",
        5 => "私聊",
        7 => "公告",
        _ => "系统",
    }
}

pub(crate) fn strip_color_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut tag = String::new();
            let mut closed = false;
            while let Some(&nc) = chars.peek() {
                chars.next();
                if nc == '>' {
                    closed = true;
                    break;
                }
                tag.push(nc);
            }
            let lower = tag.to_ascii_lowercase();
            if closed && (lower.starts_with("color=") || lower == "/color") {
                continue;
            }
            out.push('<');
            out.push_str(&tag);
            if closed {
                out.push('>');
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub(crate) fn project_chat(world: &ui::WorldSnapshot, model: &ui::UiModel) -> Value {
    // Counted apart: the system feed logs every kill and would push the last
    // words of other players out of one shared window.
    let (mut chat_left, mut system_left) = (60usize, 60usize);
    let mut recent: Vec<&ui::ChatLine> = world
        .chat_log
        .iter()
        .rev()
        .filter(|line| crate::hud_projection::switched_on(line, model))
        .filter(|line| {
            let left = if ui::routes_to(line, ui::ChatRoute::SystemLog) {
                &mut system_left
            } else {
                &mut chat_left
            };
            let keep = *left > 0;
            *left = left.saturating_sub(1);
            keep
        })
        .collect();
    recent.reverse();
    let lines: Vec<Value> = recent
        .into_iter()
        .map(|line| {
            let (label, color) = crate::hud_projection::line_view(line, world, model);
            json!({
                "label": label,
                "color": color,
                "ch": line.channel,
                "chTag": channel_tag(line.channel),
                "from": line.from,
                "to": line.to,
                "text": strip_color_tags(&line.text),
                "menu": !line.from.is_empty() && line.from != world.char.name,
            })
        })
        .collect();

    let latest_chat = world
        .chat_log
        .iter()
        .rev()
        .find(|line| !line.item_receipt)
        .map(|line| {
            let clean = strip_color_tags(&line.text);
            json!({
                "ch": line.channel,
                "chTag": channel_tag(line.channel),
                "from": line.from,
                "text": clean,
            })
        });

    json!({
        "channel": model.chat_channel.name(),
        "channelId": model.chat_channel.source_id(),
        "target": model.chat_target,
        "latest": latest_chat,
        "lines": lines,
        "controls": social_commands::chat_controls(model),
        "palette": social_commands::chat_palette(),
    })
}

fn project_character(world: &ui::WorldSnapshot, model: &ui::UiModel) -> Value {
    let ch = &world.char;
    let al = &model.pending_alloc;
    let staged: i64 = al.iter().map(|n| i64::from(*n)).sum();
    json!({
        "potential": (ch.base_pts - staged).max(0),
        "staged": staged,
        "stats": [
            { "key": "Str", "label": "力量", "desc": "提升外功攻击与负重", "value": ch.str_, "pending": al[0] },
            { "key": "Cel", "label": "敏捷", "desc": "提升命中与闪避身法", "value": ch.cel, "pending": al[1] },
            { "key": "Body", "label": "体质", "desc": "提升气血上限与外防", "value": ch.body, "pending": al[2] },
            { "key": "Soul", "label": "精神", "desc": "提升法力上限与内功", "value": ch.soul, "pending": al[3] },
        ],
        "exp": [ch.exp, xlqy_core::source_level_experience(ch.level, ch.asc_class)],
        "combat": details::combat_rows(
            ch.phys,
            ch.magic,
            ch.fire,
            ch.thunder,
            ch.ice,
            ch.poison,
            ch.accuracy,
            ch.dodge,
            (i64::from(ch.attack_wu_xing), i64::from(ch.defend_wu_xing)),
        ),
        "numen": ch.numen,
        "fame": ch.fame,
        "honor": ch.honor,
        "rank": ch.rank,
        "guildName": ch.guild_name,
        "guildTitle": ch.guild_title,
        "ascension": xlqy_core::titles::ascension_title(ch.asc_class, ch.asc_path),
        "rota": xlqy_core::titles::rota_title(&ch.rota, ch.gender),
        "partner": ch.partner,
        "partnerLabel": if ch.married { xlqy_core::tr!("配偶") } else { xlqy_core::tr!("情侣") },
        "favor": ch.favor,
        "master": ch.master,
        "prentice": ch.prentice,
    })
}

pub(crate) fn project_item(world: &ui::WorldSnapshot, item: &ui::ItemInstance) -> Value {
    project_item_ext(world, item, false)
}

fn project_item_ext(world: &ui::WorldSnapshot, item: &ui::ItemInstance, with_compare: bool) -> Value {
    let def = xlqy_core::item_catalogue::definition_by_id(&world.item_defs, &item.definition_id);
    let icon = def
        .filter(|d| !d.visual_asset_id.is_empty())
        .map(|d| d.visual_asset_id.as_str())
        .unwrap_or(item.icon.as_str());
    let tooltip = ui::item_instance_tooltip(world, item);
    let category = if item.equippable {
        "equip"
    } else if item.usable {
        "usable"
    } else {
        match def.map(|d| d.kind).unwrap_or(ui::ItemKind::Unknown) {
            ui::ItemKind::Task => "task",
            ui::ItemKind::Gem | ui::ItemKind::Material => "material",
            _ => "other",
        }
    };

    json!({
        "slot": item.i,
        "id": item.definition_id,
        "name": item.name,
        "icon": icon,
        "qty": item.qty,
        "enchant": item.enchant,
        "quality": item.quality,
        "itemClass": item.item_class,
        "category": category,
        "equippable": item.equippable,
        "equipSlot": item.equip_slot,
        "usable": item.usable,
        "bound": item.bound,
        "unidentified": item.unidentified,
        "wear": item.wear,
        "wearMax": item.wear_max,
        "petName": item.pet_name,
        "petLevel": item.pet_level,
        "petLife": item.pet_life,
        "salePrice": item.sale_price,
        "sellPrice": tooltip.as_ref().map_or(0, xlqy_core::item_hint::sell_price),
        "reqMet": tooltip.as_ref().is_none_or(|t| t.req_met),
        "hint": tooltip.as_ref().map(details::item_hint),
        "compare": if with_compare {
            details::equip_comparison(world, item, tooltip.as_ref())
        } else {
            Value::Null
        },
    })
}

fn project_equip(world: &ui::WorldSnapshot) -> Vec<Value> {
    details::equip_slots(&world.equip, |item| project_item(world, item))
}

fn project_bag(world: &ui::WorldSnapshot) -> Value {
    let mut items: Vec<&ui::ItemInstance> = world
        .bag
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .collect();
    items.sort_by_key(|it| it.i);
    let cursor = world
        .cursor
        .as_ref()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .map(|it| project_item(world, it));
    json!({
        "capacity": ui::BAG_SLOT_COUNT,
        "locked": world.item_locked,
        "cursor": cursor,
        "items": items.into_iter().map(|it| project_item_ext(world, it, true)).collect::<Vec<_>>(),
    })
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

fn project_tasks(world: &ui::WorldSnapshot, placements: &[xlqy_core::MapNpcPlacement]) -> Value {
    let quests: Vec<Value> = world
        .quests
        .iter()
        .enumerate()
        .map(|(idx, q)| {
            json!({
                "idx": idx,
                "id": q.id,
                "activity": q.activity,
                "revision": q.revision,
                "title": strip_color_tags(&q.title),
                "status": strip_color_tags(&q.status),
                "done": q.status == "已完成",
                "category": q.category,
                "npc": q.npc,
                // NPCs of this step on the current map, as the desktop links them.
                "links": xlqy_core::project_task_npc_links(&q.npc, placements).iter().map(|link| json!({
                    "name": link.name,
                    "x": link.x,
                    "y": link.y,
                    "cell": [link.source_x, link.source_y],
                })).collect::<Vec<_>>(),
                "text": strip_color_tags(&q.text),
                "desc": strip_color_tags(&q.description),
                "rewardText": strip_color_tags(&q.reward_text),
                "timerSecs": q.timer_remaining_seconds,
                "exp": q.reward.exp,
                "gold": q.reward.gold,
                "items": q.reward.items.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>(),
                "objectives": q.objectives.iter().map(|o| json!({
                    "target": strip_color_tags(&o.target),
                    "progress": o.progress,
                    "required": o.required,
                    "complete": o.complete,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();

    let query: Vec<Value> = world
        .task_query
        .iter()
        .enumerate()
        .map(|(idx, row)| {
            let first_dest = row.destinations.first();
            json!({
                "idx": idx,
                "npc": strip_color_tags(&row.npc),
                "task": strip_color_tags(&row.task),
                "level": row.level,
                "taken": row.taken,
                "map": first_dest.map(|d| d.map.as_str()).unwrap_or(""),
                "x": first_dest.map_or(-1, |d| d.x),
                "y": first_dest.map_or(-1, |d| d.y),
            })
        })
        .collect();

    json!({
        "quests": quests,
        "tree": details::task_tree(&world.quests),
        "query": query,
    })
}

fn project_shop(world: &ui::WorldSnapshot) -> Option<Value> {
    let shop = world.shop.as_ref()?;
    let items: Vec<Value> = shop
        .items
        .iter()
        .enumerate()
        .map(|(idx, entry)| {
            let def = world
                .item_defs
                .iter()
                .find(|d| d.definition_id == entry.item_id || d.name == entry.item_name);
            let icon = def.map(|d| d.visual_asset_id.as_str()).unwrap_or("");
            let mut tooltip = if entry.currency == ui::ShopCurrency::ItemGold {
                ui::cash_shelf_tooltip(world, entry)
            } else {
                ui::item_definition_tooltip(world, &entry.item_id)
            };
            if let Some(tooltip) = tooltip.as_mut() {
                tooltip.shop_price = entry.unit_price;
                tooltip.shop_currency = entry.currency;
            }
            let kind_str = format!("{:?}", def.map(|d| d.kind).unwrap_or(ui::ItemKind::Unknown));
            json!({
                "idx": idx,
                "id": entry.item_id,
                "name": entry.item_name,
                "icon": icon,
                "itemKind": kind_str,
                "hint": tooltip.as_ref().map(details::item_hint),
                "price": entry.unit_price,
                "currency": prompt_projection::currency_name(entry.currency),
                "available": entry.available && def.is_some(),
                "qty": entry.configured_quantity.max(1),
            })
        })
        .collect();
    Some(json!({
        "shopId": shop.shop_id,
        "kind": format!("{:?}", shop.kind),
        "npcId": shop.npc_id,
        "npcName": if shop.npc_name.is_empty() { "藏珍阁 / 商铺" } else { shop.npc_name.as_str() },
        "items": items,
        "notice": shop.last_result.as_ref().map(|r| &r.reason),
    }))
}

fn project_storage(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Value {
    let mut items: Vec<&ui::ItemInstance> = world
        .store
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .collect();
    items.sort_by_key(|it| it.i);
    json!({
        "open": model.is_open(ui::WindowId::Storage),
        "storeGold": world.store_gold,
        "capacity": bag_shop_commands::STORAGE_SLOT_COUNT,
        "items": items.into_iter().map(|it| project_item(world, it)).collect::<Vec<_>>(),
    })
}

fn project_workshop(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Value {
    let preview = xlqy_core::equipment_workshop::enhance_preview(world);
    let open_view = xlqy_core::equipment_workshop::view(world);
    let inlay_view = xlqy_core::equipment_inlay::view(&world.equipment_inlay);
    let refine_view = xlqy_core::equipment_refine::view(&world.equipment_refine);
    let ae = &world.auto_enhance;
    let owned = |name: &str| -> i64 {
        world.bag.iter().filter(|it| it.name == name).map(|it| it.qty.max(0)).sum()
    };
    json!({
        "open": world.equipment_upgrade.open,
        "owned": [
            [xlqy_core::tr!("仙币"), world.char.gold],
            [xlqy_core::tr!("元神"), world.char.numen],
            [xlqy_core::tr!("强化宝石"), owned("强化宝石")],
            [xlqy_core::tr!("洗练石"), owned("洗练石")],
            [xlqy_core::tr!("神器碎片"), owned("神器碎片")],
        ],
        "activeTab": open_view.as_ref().map(|v| v.active_tab.id()).unwrap_or("enhance"),
        "tools": craft_projection::project_tools(model, world),
        "enhance": {
            "hasItem": preview.has_item,
            "itemName": preview.item_name,
            "star": preview.current_star,
            "nextStar": preview.next_star,
            "starCap": preview.star_cap,
            "successPct": preview.effective_success_pct,
            "basePct": preview.base_success_pct,
            "failDrop": preview.effective_fail_drop,
            "multPct": [preview.current_mult_pct, preview.next_mult_pct],
            "pity": preview.pity_points,
            "sureToday": preview.sure_today,
            "sureHint": preview.sure_hint,
            "noSetbackStar": preview.no_setback_star,
            "charms": [preview.luck_charms, preview.protect_charms, preview.spirit_charms],
            "gemsReq": preview.gems_required,
            "gemsOwned": preview.gems_available,
            "goldReq": preview.gold_required,
            "numenReq": preview.numen_required,
            "canEnhance": preview.can_enhance,
            "blocked": xlqy_core::equipment_workshop::enhance_blocked(world)
                .map(|reason| strip_color_tags(&reason)),
            "reason": strip_color_tags(&preview.refusal_reason),
            "notice": preview.notice.as_ref().map(|(ok, txt)| json!({ "ok": ok, "text": strip_color_tags(txt) })),
        },
        "autoEnhance": {
            "available": ae.available,
            "targetStar": ae.target_star.max(1),
            "running": ae.run.is_some(),
            "attempts": ae.run.as_ref().map_or(0, |r| r.attempts),
            "successes": ae.run.as_ref().map_or(0, |r| r.successes),
            "summary": ae.summary,
            "blocked": xlqy_core::equipment_workshop::auto_enhance_blocked(world),
        },
        "upgrade": open_view.as_ref().and_then(|v| v.upgrade.as_ref()).map(|up| json!({
            "forge": up.mode == xlqy_core::equipment_upgrade::EquipmentUpgradeMode::ForgeArtifact,
            "loaded": world.equipment_upgrade.preview.as_ref().is_some_and(|p| p.mode == up.mode),
            "current": up.current_name,
            "target": up.target_name,
            "targetId": up.target_template_id,
            "rows": up.rows.iter().map(|r| json!([r.label, r.before, r.after])).collect::<Vec<_>>(),
            "costs": up.cost_lines,
            "sources": up.cost_lines.iter().take(up.cost_lines.len().saturating_sub(2))
                .map(|line| craft_projection::project_source(
                    xlqy_core::equipment_workshop::MaterialSource::for_material(line),
                ))
                .collect::<Vec<_>>(),
            "message": strip_color_tags(&up.message),
            "ok": world.equipment_upgrade.last_result.as_ref().is_some_and(|r| r.ok),
            "confirm": up.confirm_enabled,
        })),
        "inlay": inlay_view.map(|iv| json!({
            "itemLine": iv.item_line,
            "message": strip_color_tags(&iv.message),
            "isError": iv.is_error,
            "rows": iv.rows.iter().map(|r| json!({
                "statWire": r.stat.wire(),
                "label": r.stat_label,
                "gem": r.gem,
                "stacks": r.stacks,
                "totalBonus": r.total_bonus,
                "nextBonus": r.next_bonus,
                "nextCost": r.next_cost,
                "gemsOwned": r.gems_available,
                "canInlay": r.can_inlay,
            })).collect::<Vec<_>>(),
        })),
        "refine": refine_view.map(|rv| json!({
            "itemName": rv.item_name,
            "lockMask": rv.lock_mask,
            "costLine": rv.cost_line,
            "pityLine": rv.pity_line,
            "message": strip_color_tags(&rv.message),
            "rollEnabled": rv.roll_enabled,
            "blocked": strip_color_tags(&xlqy_core::equipment_refine::roll_blocked(&world.equipment_refine)),
            "choiceEnabled": rv.choice_enabled,
            "rows": rv.rows.iter().map(|r| json!({
                "idx": r.index,
                "current": r.current,
                "currentColor": details::refine_color(r.current_tier),
                "candidate": r.candidate,
                "candidateColor": details::refine_color(r.candidate_tier),
                "locked": r.locked,
                "lockable": r.lockable,
                "toggledMask": r.toggled_mask,
            })).collect::<Vec<_>>(),
        })),
        "equippedItems": open_view.as_ref().map(|v| {
            v.equipped_items.iter().map(|row| json!({
                "slot": row.slot.name(),
                "name": row.name,
                "icon": row.icon,
                "tag": row.slot_tag,
                "star": row.star,
                "selected": row.selected,
            })).collect::<Vec<_>>()
        }).unwrap_or_default(),
        "bagItems": open_view.as_ref().map(|v| {
            v.bag_items.iter().map(|row| json!({
                "slot": row.slot.name(),
                "name": row.name,
                "icon": row.icon,
                "tag": row.slot_tag,
                "star": row.star,
                "selected": row.selected,
            })).collect::<Vec<_>>()
        }).unwrap_or_default(),
    })
}

fn project_recycle(world: &ui::WorldSnapshot) -> Option<Value> {
    let rv = xlqy_core::equipment_recycle::view(&world.equipment_recycle)?;
    Some(json!({
        "classMask": rv.class_mask,
        "counts": rv.counts,
        "decomposeItems": rv.decompose_items,
        "previewItems": rv.preview_items,
        "previewGold": rv.preview_gold,
        "previewNumen": rv.preview_numen,
        "canRecycle": rv.can_recycle,
        "canDecompose": rv.can_decompose,
        "caps": [
            [xlqy_core::tr!("强化宝石"), rv.enhance_today, rv.enhance_cap],
            [xlqy_core::tr!("洗练石"), rv.refine_today, rv.refine_cap],
            [xlqy_core::tr!("随机属性宝石"), rv.inlay_today, rv.inlay_cap],
        ],
        "auto": {
            "enabled": rv.auto.enabled,
            "maxLevel": rv.auto.max_level,
            "classMask": rv.auto.class_mask,
        },
        "message": strip_color_tags(&rv.message),
    }))
}

/// 帮派经验 of the next level, as the desktop guild window computes it.
pub fn guild_exp_needed(level: i64) -> i64 {
    level.pow(3) * 10
}

fn project_social(model: &ui::UiModel, world: &ui::WorldSnapshot, view: &ui::ViewState) -> Value {
    let nearby: Vec<Value> = ui::nearby_players(world)
        .into_iter()
        .enumerate()
        .map(|(idx, p)| {
            let ent = world
                .entities
                .iter()
                .find(|e| e.kind == "player" && (e.id == p.id || e.name == p.name));
            json!({
                "idx": idx,
                "id": p.id,
                "name": p.name,
                "level": p.level,
                "prof": p.prof,
                "onSale": ent.is_some_and(|e| e.on_sale),
                "saleAd": ent.map(|e| e.sale_ad.as_str()).unwrap_or(""),
            })
        })
        .collect();

    let team_members: Vec<Value> = world
        .team
        .members
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            let hp_pct = if m.hp[1] > 0 {
                ((m.hp[0].max(0) as f64 / m.hp[1] as f64) * 100.0).clamp(0.0, 100.0)
            } else {
                100.0
            };
            json!({
                "idx": idx,
                "name": m.name,
                "level": m.level,
                "prof": m.prof,
                "hpPct": hp_pct,
                "isLeader": m.is_leader,
                "presence": xlqy_core::team_presence(m.online_client),
            })
        })
        .collect();

    let map_rel = |list: &[ui::FriendRow]| -> Vec<Value> {
        list.iter()
            .enumerate()
            .map(|(idx, f)| {
                json!({
                    "idx": idx,
                    "name": f.name,
                    "level": f.level,
                    "online": f.online,
                    "favor": f.favor,
                    "otherFavor": f.other_favor,
                    "unread": f.unread,
                    "presence": f.online_client.indicator(f.online),
                })
            })
            .collect()
    };

    let friends = map_rel(&world.friends);
    let enemies = map_rel(&world.enemies);
    let blocked = map_rel(&world.blocked);

    let guild = &world.guild;
    let trade = &world.trade;

    let inspected_guild = social_commands::project_inspected_guild(world, model);
    let (is_master, recruits) = social_commands::guild_powers(world);

    let user_data = view
        .user_data
        .as_ref()
        .filter(|ud| !ud.name.is_empty())
        .map(|ud| details::inspected_player(&ud.source, |item| project_item(world, item)));

    json!({
        "nearby": nearby,
        "team": {
            "leader": world.team.leader,
            "isLeader": world.team.is_leader,
            "expMode": world.team.exp_mode as u8,
            "itemMode": world.team.item_mode as u8,
            "members": team_members,
        },
        "friends": friends,
        "enemies": enemies,
        "blocked": blocked,
        "inspectedGuild": inspected_guild,
        // Asked for, no answer yet: the server says nothing when it will not tell.
        "userDataPending": user_data.is_none() && model.is_open(ui::WindowId::UserData),
        "userData": user_data,
        "guild": {
            "joined": !guild.name.is_empty(),
            "name": guild.name,
            "master": guild.master,
            "level": guild.level,
            "exp": [guild.exp, guild_exp_needed(guild.level)],
            "fame": guild.fame,
            "memberCap": guild.level * 10,
            "money": guild.money,
            "memberCount": guild.member_count.max(guild.members.len() as i64),
            "isMaster": is_master,
            "recruits": recruits,
            "members": social_commands::project_members(&guild.members),
            "notices": guild.notices.iter().enumerate().map(|(idx, n)| json!({
                "idx": idx,
                "id": n.id,
                "author": n.author,
                "text": n.text,
            })).collect::<Vec<_>>(),
        },
        "trade": {
            "active": !trade.partner.is_empty(),
            "partner": trade.partner,
            "mineGold": trade.mine.gold,
            "mineLocked": trade.mine.locked,
            "mineConfirmed": trade.mine.confirmed,
            "mineItems": trade.mine.items.iter().map(|it| project_item(world, it)).collect::<Vec<_>>(),
            "theirsGold": trade.theirs.gold,
            "theirsLocked": trade.theirs.locked,
            "theirsConfirmed": trade.theirs.confirmed,
            "theirsItems": trade.theirs.items.iter().map(|it| project_item(world, it)).collect::<Vec<_>>(),
            "reason": trade.reason,
        },
    })
}

fn project_vending(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Value {
    let mut sale_items: Vec<&ui::ItemInstance> = world
        .sale
        .iter()
        .filter(|it| !it.name.is_empty() && it.qty > 0)
        .collect();
    sale_items.sort_by_key(|it| it.i);

    let buyer = world.vending.as_ref().map(|v| {
        json!({
            "sellerId": v.seller_id,
            "sellerName": v.seller_name,
            "ad": v.advertisement,
            "listings": v.listings.iter().map(|l| json!({
                "slot": l.slot,
                "price": l.unit_price,
                "item": project_item(world, &l.item),
            })).collect::<Vec<_>>(),
            "notice": social_commands::stall_notice(v),
        })
    });

    let words = world.vending_words.as_ref().map(|w| {
        json!({
            "sellerId": w.seller_id,
            "sellerName": w.seller_name,
            "mine": w.seller_name == world.char.name,
            "rows": w.words.iter().enumerate().map(|(idx, row)| json!({
                "idx": idx,
                "author": row.author,
                "word": row.word,
            })).collect::<Vec<_>>(),
        })
    });

    json!({
        "sellerOpen": model.is_open(ui::WindowId::VendingSeller),
        "buyerOpen": model.is_open(ui::WindowId::VendingBuyer) && buyer.is_some(),
        "onSale": world.on_sale,
        "saleAd": world.sale_ad,
        "selfSellerId": format!("entity/player/{}", world.char.name),
        "saleItems": sale_items.into_iter().map(|it| project_item(world, it)).collect::<Vec<_>>(),
        "buyer": buyer,
        "words": words,
    })
}

fn project_mailbox(model: &ui::UiModel) -> Value {
    let hud = xlqy_core::mailbox_window::hud_button(model);
    let view = xlqy_core::mailbox_window::project(model);
    json!({
        "badge": hud.badge,
        "page": view.page,
        "pages": view.pages,
        "unclaimed": view.unclaimed,
        "unread": view.unread,
        "notice": view.notice,
        "canClaimAll": view.can_claim_all,
        "canDeleteRead": view.can_delete_read,
        "rows": view.rows.iter().map(|r| json!({
            "id": r.id,
            "title": r.title,
            "time": r.time,
            "unread": r.unread,
            "claimable": r.claimable,
            "selected": r.selected,
        })).collect::<Vec<_>>(),
        "detail": view.detail.map(|d| json!({
            "id": d.id,
            "title": d.title,
            "sender": d.sender,
            "time": d.time,
            "body": d.body,
            "rewards": d.rewards,
            "claimable": d.claimable,
        })),
    })
}

fn project_assistant(
    model: &ui::UiModel,
    world: &ui::WorldSnapshot,
    server: &crate::assistant::AssistantServerStatus,
) -> Value {
    use xlqy_core::assistant::{
        filters::Kind as FilterKind,
        medicine::Resource as MedRes,
        AssistantQuickSlot,
    };

    let ed = &server.config_editor;
    let init = ed.initialized;
    let auto_attack = if init {
        ed.activity_enabled(4)
    } else {
        model.assistant.config.auto_attack
    };
    let auto_pickup = if init {
        ed.activity_enabled(0)
    } else {
        model.assistant.config.auto_pickup
    };
    let auto_gather = if init {
        ed.activity_enabled(2)
    } else {
        model.assistant.config.auto_gather
    };
    let auto_dig = if init {
        ed.activity_enabled(3)
    } else {
        model.assistant.config.auto_dig
    };
    let auto_peel = if init {
        ed.activity_enabled(1)
    } else {
        model.assistant.config.auto_peel
    };
    let auto_eat = if init {
        ed.draft.medicine.enabled
    } else {
        model.assistant.config.auto_eat
    };
    let auto_sit = if init {
        ed.draft.meditation.enabled
    } else {
        model.assistant.config.auto_sit
    };
    let auto_escape = if init {
        ed.draft.escape.enabled
    } else {
        model.assistant.config.auto_escape
    };

    let map_skill_rows = |support: bool, count: usize| -> Vec<Value> {
        let slots = if support {
            &ed.draft.support_skills
        } else {
            &ed.draft.attack_skills
        };
        (0..count)
            .map(|idx| {
                let slot = slots.get(idx);
                let default_q = AssistantQuickSlot::ALL[idx + if support { 6 } else { 0 }];
                let key = match slot {
                    None => Some(default_q),
                    Some(s) => s.quick_slot.and_then(AssistantQuickSlot::from_index),
                };
                let enabled = slot.is_some_and(|s| {
                    !s.disabled && s.quick_slot.is_some() && s.skill_id.is_empty()
                });
                let secs = slot.map_or(if support { 30 } else { 3 }, |s| {
                    (s.min_interval_ms / 1000).max(1)
                });
                json!({
                    "idx": idx,
                    "enabled": enabled,
                    "quickSlot": key.map_or(default_q.index() as i32, |k| k.index() as i32),
                    "label": key.map_or("未配置", |k| k.label()),
                    "intervalSec": secs,
                })
            })
            .collect()
    };

    let fv = ed.filter_view();
    let map_filter = |kind: FilterKind| -> Value {
        let cfg = fv.config.get(kind);
        json!({
            "enabled": cfg.enabled,
            "text": cfg.lines.join("\n"),
        })
    };

    let med_rows: Vec<Value> = [
        (MedRes::Life, "life", "生命", 0usize),
        (MedRes::Thew, "thew", "体力", 1usize),
        (MedRes::Mana, "mana", "法力", 2usize),
        (MedRes::PetLife, "pet", "宠血", 3usize),
    ]
    .into_iter()
    .map(|(res, key, label, ci)| {
        let rule = ed.draft.medicine.rule(res);
        json!({
            "key": key,
            "label": label,
            "enabled": rule.enabled,
            "threshold": rule.threshold_percent,
            "itemName": rule.item_name,
            "intervalSec": rule.interval_seconds,
            "choices": model.assistant.medicine_choices.get(ci).cloned().unwrap_or_default(),
        })
    })
    .collect();

    let sit = &ed.draft.meditation;
    let sit_rows: Vec<Value> = [
        ("life", "生命", &sit.life),
        ("thew", "体力", &sit.thew),
        ("mana", "法力", &sit.mana),
        ("pet", "宠血", &sit.pet_life),
    ]
    .into_iter()
    .map(|(key, label, rule)| {
        json!({
            "key": key,
            "label": label,
            "enabled": rule.enabled,
            "threshold": rule.threshold_percent,
        })
    })
    .collect();

    let items_view = xlqy_core::assistant::items::project_items(&model.assistant.items, world);
    let tasks_view = xlqy_core::assistant::tasks::project_tasks(&model.assistant.tasks, world);
    let exchanging = matches!(server.phase, crate::assistant::AssistantPhase::Exchanging);
    let run = crate::assistant_projection::run_control(server);

    json!({
        "synchronized": server.synchronized && init,
        "running": server.can_stop(),
        "canRun": run.enabled,
        "runReason": run.reason,
        "stopReason": run.stopped,
        "runCheckboxChecked": server.run_checkbox_checked,
        "exchanging": exchanging,
        "exchangeKind": model.assistant.runtime.exchange_kind.wire(),
        "exchangeLabel": model.assistant.runtime.exchange_kind.label(),
        "learningDiscipline": model.assistant.runtime.learning_discipline as u8,
        "phase": server.phase.label(),
        "phaseRaw": format!("{:?}", server.phase),
        // 显示血量数字 is a draft of the window, not of the editor.
        "dirty": ed.dirty
            || model.assistant.window.show_life_draft
                .is_some_and(|shown| shown != model.assistant.config.show_life),
        "saving": ed.saving,
        "conflict": ed.conflict,
        "feedback": ed.feedback,
        "kills": model.assistant.runtime.kills,
        "targetName": model.assistant.runtime.target_name,
        "autoAttack": auto_attack,
        "autoPickup": auto_pickup,
        "autoEat": auto_eat,
        "autoSit": auto_sit,
        "autoGather": auto_gather,
        "autoDig": auto_dig,
        "autoPeel": auto_peel,
        "autoEscape": auto_escape,
        "escapeGreen": ed.draft.escape.green,
        "escapeBlue": ed.draft.escape.blue,
        "escapePurple": ed.draft.escape.purple,
        "escapeGold": ed.draft.escape.gold,
        "autoTeam": ed.draft.auto_team,
        "autoMount": ed.draft.auto_mount,
        "autoOpenPackage": ed.draft.auto_open_package,
        "autoRepair": ed.draft.auto_repair,
        "autoIdentify": ed.draft.auto_identify,
        "autoCapture": ed.draft.auto_capture,
        "autoChat": ed.draft.chat.enabled,
        "showLife": xlqy_core::assistant::project_assistant(&model.assistant).show_life,
        "chatLines": ed.draft.chat.lines.join("\n"),
        "chatInterval": ed.draft.chat.interval_seconds,
        "chatChannel": ed.draft.chat.channel,
        "attackSkills": map_skill_rows(false, 6),
        "supportSkills": map_skill_rows(true, 4),
        "filters": {
            "combat": map_filter(FilterKind::Combat),
            "pickup": map_filter(FilterKind::Pickup),
            "gather": map_filter(FilterKind::Gather),
            "mine": map_filter(FilterKind::Mine),
        },
        "attackGrades": xlqy_core::assistant::filters::MONSTER_GRADES
            .iter()
            .map(|(grade, name)| json!({
                "grade": grade,
                "label": name,
                "on": fv.config.attacks_grade(*grade),
            }))
            .collect::<Vec<_>>(),
        "legacyFilters": fv.legacy.iter().map(|g| json!({
            "activity": g.activity,
            "title": g.title,
            "details": g.details,
        })).collect::<Vec<_>>(),
        "nearby": {
            "combat": crate::assistant_commands::nearby_names(world, FilterKind::Combat),
            "pickup": crate::assistant_commands::nearby_names(world, FilterKind::Pickup),
            "gather": crate::assistant_commands::nearby_names(world, FilterKind::Gather),
            "mine": crate::assistant_commands::nearby_names(world, FilterKind::Mine),
        },
        "medicine": med_rows,
        "meditation": sit_rows,
        "efficiency": {
            "enabled": ed.draft.efficiency.enabled,
            "interval": ed.draft.efficiency.interval_seconds,
        },
        "items": {
            "container": items_view.container as u8,
            "canActivate": crate::assistant_projection::can_activate(items_view.container),
            "shop": items_view.selected_shop as u8,
            "shops": xlqy_core::assistant::items::AssistantShop::ALL
                .iter()
                .map(|shop| shop.title())
                .collect::<Vec<_>>(),
            "feedback": items_view.feedback,
            "rows": items_view.rows.iter().enumerate().map(|(idx, r)| {
                let mut row = project_item(world, &r.selection.item);
                row["idx"] = idx.into();
                row["columns"] = crate::assistant_projection::item_columns(&r.columns);
                row["selected"] = r.selected.into();
                row
            }).collect::<Vec<_>>(),
        },
        "tasks": {
            "listedMap": tasks_view.listed_map,
            "canRefresh": tasks_view.can_refresh,
            "selectedNpc": tasks_view.selected,
            "feedback": tasks_view.feedback,
            "npcs": tasks_view.npc_names,
            "rows": tasks_view.rows.iter().map(|r| json!({
                "name": strip_color_tags(&r.name),
                "level": r.level,
                "npc": strip_color_tags(&r.npc),
                "completed": r.completed,
            })).collect::<Vec<_>>(),
        },
        "statsHourly": crate::assistant_projection::hourly_lines(&server.statistics),
        "statsKills": server.statistics.kills,
        "statsExp": server.statistics.experience,
        "statsNumen": server.statistics.numen,
        "statsDeaths": server.statistics.deaths,
        "statsPickups": server.statistics.pickup_attempts,
        "statsGathers": server.statistics.gather_attempts,
        "statsMines": server.statistics.mining_attempts,
        "statsSkins": server.statistics.skinning_attempts,
        "statsRunningSec": server.statistics.running_ms / 1_000,
        "statsCombatSec": server.statistics.combat_ms / 1_000,
        "namedItems": server.statistics.named_items.iter().map(|n| json!({ "name": n.name, "amount": n.amount })).collect::<Vec<_>>(),
        "namedKills": server.statistics.named_kills.iter().map(|n| json!({ "name": n.name, "amount": n.amount })).collect::<Vec<_>>(),
        "namedUses": server.statistics.named_uses.iter().map(|n| json!({ "name": n.name, "amount": n.amount })).collect::<Vec<_>>(),
    })
}

fn project_activity(
    model: &ui::UiModel,
    world: &ui::WorldSnapshot,
    placements: &[xlqy_core::MapNpcPlacement],
) -> Value {
    let badges = xlqy_core::activity_hub::badges(model, world);
    let hub = xlqy_core::activity_hub::project_hub(model, world);
    let guides = xlqy_core::activity_hub::guide_entries();
    let w = &hub.welfare;

    let chests: Vec<Value> = (0..5u8)
        .map(|idx| {
            let ch = w.chests.get(usize::from(idx));
            json!({
                "tier": ch.map_or(idx, |c| c.tier),
                "pointsRequired": ch.map_or(u16::from(idx + 1) * 20, |c| c.points_required),
                "claimed": ch.is_some_and(|c| c.claimed),
                "claimable": ch.is_some_and(|c| c.claimable && !c.claimed),
                "contents": ch.map(|c| c.contents.as_str()).unwrap_or(""),
            })
        })
        .collect();

    let weekly_chests: Vec<Value> = [300u16, 500, 700]
        .into_iter()
        .enumerate()
        .map(|(idx, def_req)| {
            let ch = w.weekly_chests.get(idx);
            json!({
                "tier": ch.map_or(idx as u8, |c| c.tier),
                "pointsRequired": ch.map_or(def_req, |c| c.points_required),
                "claimed": ch.is_some_and(|c| c.claimed),
                "claimable": ch.is_some_and(|c| c.claimable && !c.claimed),
                "contents": ch.map(|c| c.contents.as_str()).unwrap_or(""),
            })
        })
        .collect();

    let milestones: Vec<Value> = [7u8, 14, 21, 28]
        .into_iter()
        .enumerate()
        .map(|(idx, def_days)| {
            let m = w.sign_milestones.get(idx);
            let days = m.map_or(def_days, |v| v.days);
            let signed_count = w.sign_mask.count_ones() as u8;
            json!({
                "days": days,
                "reached": m.map_or(signed_count >= days, |v| v.reached),
                "contents": m.map(|v| v.contents.as_str()).unwrap_or(""),
            })
        })
        .collect();

    json!({
        "activeTab": crate::daily_projection::active_tab(model),
        "daily": crate::daily_projection::project(model, world, placements),
        "badge": badges.count_for(xlqy_core::activity_shortcuts::ActivityShortcut::Main),
        "points": badges.daily_points,
        "pointsCap": badges.daily_points_cap,
        "unsignedToday": badges.unsigned_today,
        "notice": hub.notice,
        "chests": chests,
        "cycleDone": hub.afk.cycle_done_today,
        "cycleMax": hub.afk.cycle_max.max(10),
        "offlineEnabled": hub.afk.offline_enabled,
        "commissions": hub.commissions.iter().map(|c| json!({
            "idx": c.index,
            "isGather": c.is_gather,
            "target": c.target,
            "map": c.map,
            "progress": c.progress,
            "required": c.required,
            "accepted": c.accepted,
            "completed": c.completed,
            "reward": c.reward,
        })).collect::<Vec<_>>(),
        "quests": hub.activity_quests.iter().map(|q| json!({
            "id": q.id,
            "revision": q.revision,
            "title": strip_color_tags(&q.title),
            "status": strip_color_tags(&q.status),
            "completed": q.completed,
            "location": q.location,
            "reward": strip_color_tags(&q.reward_text),
            "progress": q.progress,
            "required": q.required,
        })).collect::<Vec<_>>(),
        "welfare": {
            "signedToday": w.signed_today,
            "signToday": w.sign_today,
            "signMonthDays": w.sign_month_days.clamp(28, 31),
            "signMask": w.sign_mask,
            "signedCount": w.sign_mask.count_ones(),
            "signDailyContents": w.sign_daily_contents,
            "milestones": milestones,
            "weekItemGold": w.week_item_gold,
            "weekItemGoldCap": w.week_item_gold_cap.max(500),
            "accountClaimers": w.account_claimers,
            "accountClaimersMax": w.account_claimers_max.max(2),
            "atLevelCap": w.at_level_cap,
            "expPerNumen": w.exp_per_numen,
        },
        "weekly": {
            "weekPoints": w.week_points,
            "chests": weekly_chests,
            "seasonName": if w.season_name.is_empty() { "第一赛季" } else { w.season_name.as_str() },
            "seasonLevel": w.season_level,
            "seasonLevelMax": w.season_level_max.max(50),
            "seasonMilestones": xlqy_core::activity_hub::season_milestones(w).iter().map(|m| json!({
                "level": m.level,
                "contents": m.contents,
                "reached": m.reached,
                "claimed": m.claimed,
            })).collect::<Vec<_>>(),
            "claimableSeasonLevels": badges.claimable_season_levels,
            "achievements": w.achievements.iter().map(|a| json!({
                "id": a.id,
                "name": a.name,
                "desc": a.description,
                "progress": a.progress,
                "target": a.target,
                "achieved": a.achieved,
                "claimed": a.claimed,
                "contents": a.contents,
            })).collect::<Vec<_>>(),
        },
        "dungeon": {
            "towerTopFloor": w.tower_top_floor,
            "trialDifficulty": hub.trial_difficulty,
            "trials": w.trials.iter().map(|t| json!({
                "id": t.id,
                "name": t.name,
                "topGradeContents": t.top_grade_contents,
                "choiceLabels": t.choice_labels(),
                "rewardLine": t.reward_line(),
            })).collect::<Vec<_>>(),
        },
        "calendar": hub.calendar.iter().map(|c| json!({
            "name": c.name,
            "place": c.place,
            "hours": c.hours,
            "sundayOnly": c.sunday_only,
            "statusLabel": c.status.label(),
        })).collect::<Vec<_>>(),
        "guideEntry": hub.guide_entry,
        "guides": guides.iter().enumerate().map(|(idx, g)| json!({
            "idx": idx,
            "id": g.id,
            "title": g.title,
            "summary": g.summary,
            "sections": g.sections.iter().map(|sec| json!({
                "heading": sec.heading,
                "lines": sec.lines,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

fn project_ranking(model: &ui::UiModel) -> Value {
    let view = model.ranking.view();
    json!({
        "category": model.ranking.selected as u8,
        "loading": view.loading,
        "columns": view.columns,
        "selected": view.selected_row,
        "rows": view.rows.iter().map(|r| &r.cells).collect::<Vec<_>>(),
    })
}

/// Every entry read so far: the phone scrolls a long list itself, the desktop
/// window's ten visible rows mean nothing here.
fn project_player_log(model: &ui::UiModel) -> Value {
    let log = model.player_log.log();
    json!({
        "filter": log.filter().wire_value(),
        "loading": log.loading(),
        "hasMore": log.has_more(),
        "rows": log.entries().iter().map(|entry| json!({
            "seq": entry.seq,
            "time": xlqy_core::player_log::log_time_text(entry.at_unix_ms),
            "cat": entry.category.label(),
            "text": strip_color_tags(&entry.text),
        })).collect::<Vec<_>>(),
    })
}

fn project_settings(model: &ui::UiModel, world: &ui::WorldSnapshot, walker: &Walker) -> Value {
    let zoom_pct = (walker.view.zoom() * 100.0).round() as i32;
    json!({
        "pkMode": world.char.pk_mode,
        "zoomPct": zoom_pct,
        "locale": xlqy_core::i18n::ui_locale().code(),
        "uiScale": model.settings.ui_scale.percent(),
        "uiScales": crate::phone_settings::ui_scales(),
        "frameCap": model.settings.frame_cap.fps(),
        "look": crate::phone_settings::look(model),
        "options": crate::phone_settings::option_rows(model),
    })
}

pub(crate) fn project_prompt(model: &ui::UiModel, view: &ui::ViewState) -> Option<Value> {
    if let Some(sp) = &view.server_prompt {
        return Some(match sp {
            ui::ServerPromptView::TeamInvitation { leader } => json!({
                "kind": "server_invite",
                "subKind": "team_invite",
                "target": leader,
                "title": "组队邀请",
                "msg": format!("{leader} 邀请你加入队伍"),
            }),
            ui::ServerPromptView::TeamApplication { applicant } => json!({
                "kind": "server_invite",
                "subKind": "team_apply",
                "target": applicant,
                "title": "入队申请",
                "msg": format!("{applicant} 申请加入你的队伍"),
            }),
            ui::ServerPromptView::FriendInvitation { requester } => json!({
                "kind": "server_invite",
                "subKind": "friend_invite",
                "target": requester,
                "title": "好友申请",
                "msg": format!("{requester} 请求添加你为好友"),
            }),
            ui::ServerPromptView::TradeInvitation { requester_name } => json!({
                "kind": "server_invite",
                "subKind": "trade_invite",
                "target": requester_name,
                "title": "交易请求",
                "msg": format!("{requester_name} 请求与你进行交易"),
            }),
            ui::ServerPromptView::GuildInvitation {
                guild_name,
                inviter,
            } => json!({
                "kind": "server_invite",
                "subKind": "guild_invite",
                "target": guild_name,
                "title": "帮派邀请",
                "msg": format!("{inviter} 邀请你加入帮派「{guild_name}」"),
            }),
            ui::ServerPromptView::GuildApplication { applicant } => json!({
                "kind": "server_invite",
                "subKind": "guild_apply",
                "target": applicant,
                "title": "入帮申请",
                "msg": format!("{applicant} 申请加入本帮派"),
            }),
        });
    }
    match view.modal.as_ref()? {
        ui::ModalView::Dialogue => None,
        ui::ModalView::Confirm { msg, .. } => Some(json!({
            // A notice has nothing to refuse: the sheet shows 确定 alone.
            "kind": if matches!(model.modal, Some(ui::Modal::Notice { .. })) {
                "notice"
            } else {
                "confirm"
            },
            "title": "江湖提示",
            "msg": strip_color_tags(msg),
        })),
        ui::ModalView::Input { prompt, draft, .. } => Some(json!({
            "kind": "input",
            "title": "请输入",
            "msg": strip_color_tags(prompt),
            "draft": draft,
        })),
    }
}

#[cfg(test)]
#[path = "lazy_sections_tests.rs"]
mod lazy_sections_tests;
