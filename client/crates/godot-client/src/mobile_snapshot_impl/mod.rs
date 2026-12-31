//! Projects typed client state (`SessionState`, `WorldSnapshot`, `UiModel`,
//! `Walker`, `MapGrid`, `CastPreparation`) into a single structured snapshot
//! consumed by the mobile touch UI (`client/web/mobile/`).

mod activity;
mod assistant;
mod bag;
mod cache;
mod character;
mod craft;
mod delta;
mod hero;
mod mail;
mod minimap;
mod prompt;
mod session;
mod settings;
mod shop;
mod skills;
mod social;
mod stall;
mod target;
mod tasks;
mod text;

pub(crate) use bag::project_item;
pub use cache::SectionCache;
pub use delta::{LazyBuild, LAZY_SECTIONS};
#[cfg(test)]
pub(crate) use minimap::build_minimap_npcs;
#[cfg(test)]
pub(crate) use prompt::project_prompt;
pub use social::guild_exp_needed;
pub(crate) use text::strip_color_tags;

use std::hash::Hash;

use activity::update_activity;
use assistant::update_assistant;
use bag::update_bag;
use bevy::prelude::Vec2;
use character::update_character;
use craft::update_craft;
use delta::{hash_of, put_if_changed, Delta};
use hero::update_hero;
use mail::update_mail;
use minimap::update_minimap;
use serde_json::{json, Map, Value};
use session::{project_session, update_session};
use settings::update_settings;
use shop::update_shop;
use skills::{update_quick_keys, update_skills};
use social::update_social;
use stall::update_vending;
use target::update_target;
use tasks::update_tasks;

use crate::{screen_ui::hud::location::HudLocation, ui, ConnStatus, MapGrid, Walker};

/// What the sections are built from.
struct Input<'a> {
    ui_rev: u64,
    world_rev: u64,
    now_ms: u64,
    /// Changes with everything the assistant window shows.
    asst_stamp: (u64, u64, u64, bool, u8, bool, u8),
    active_sheet: &'a str,
    session: &'a xlqy_app::SessionState,
    world: &'a ui::WorldSnapshot,
    model: &'a ui::UiModel,
    walker: &'a Walker,
    grid: &'a MapGrid,
    preparation: &'a crate::preparation_lifecycle::CastPreparation,
    dialogue_state: &'a crate::screen_ui::dialogue::DialogueState,
    now_seconds: f64,
    runtime: &'a crate::mobile_commands_impl::MobileRuntimeState,
    loc: &'a HudLocation,
    hero_pos: Vec2,
    /// The place of the player in whole pixels.
    hx: i32,
    hy: i32,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_snapshot(
    cache: &mut SectionCache,
    rev: u64,
    in_game: bool,
    now_ms: u64,
    ui_rev: u64,
    world_rev: u64,
    asst_stamp: (u64, u64, u64, bool, u8, bool, u8),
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
    runtime: &crate::mobile_commands_impl::MobileRuntimeState,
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

    let mut delta = Delta {
        changed: Map::new(),
        build,
    };
    delta.insert("rev".into(), json!(rev));
    delta.insert("inGame".into(), json!(true));
    delta.insert("conn".into(), json!(conn_label));
    delta.insert("reconnectMsg".into(), json!(session.reconnect_message()));
    cache.full.insert("rev".into(), json!(rev));
    cache.full.insert("inGame".into(), json!(true));
    cache.full.insert("conn".into(), json!(conn_label));
    cache
        .full
        .insert("reconnectMsg".into(), json!(session.reconnect_message()));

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

    let input = Input {
        ui_rev,
        world_rev,
        now_ms,
        asst_stamp,
        active_sheet,
        session,
        world,
        model,
        walker,
        grid,
        preparation,
        dialogue_state,
        now_seconds,
        runtime,
        loc,
        hero_pos,
        hx,
        hy,
    };
    update_guide_and_pages(cache, &mut delta, &input);
    update_session(cache, &mut delta, &input);
    update_hero(cache, &mut delta, &input);
    update_target(cache, &mut delta, &input);
    update_quick_keys(cache, &mut delta, &input);
    update_minimap(cache, &mut delta, &input);
    update_chat(cache, &mut delta, &input);
    update_character(cache, &mut delta, &input);
    update_bag(cache, &mut delta, &input);
    update_skills(cache, &mut delta, &input);
    update_tasks(cache, &mut delta, &input);
    update_shop(cache, &mut delta, &input);
    update_craft(cache, &mut delta, &input);
    update_social(cache, &mut delta, &input);
    update_vending(cache, &mut delta, &input);
    update_assistant(cache, &mut delta, &input);
    update_mail(cache, &mut delta, &input);
    update_activity(cache, &mut delta, &input);
    update_settings(cache, &mut delta, &input);

    delta.changed
}

/// 自动任务 and the 3.0 pages.
fn update_guide_and_pages(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let ui_rev = input.ui_rev;
    let world_rev = input.world_rev;
    let active_sheet = input.active_sheet;
    let world = input.world;
    let runtime = input.runtime;
    let guide = &runtime.guide;
    let guide_fp = hash_of(|h| crate::guide::commands::fingerprint(guide, world, h));
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.guide_fp,
        guide_fp,
        "guide",
        || crate::guide::commands::project(guide, world),
    );
    let pages = &runtime.v3_pages;
    let v3_state_fp = hash_of(|h| pages.hash_state(active_sheet, world_rev, ui_rev, h));
    if cache.v3_state_fp != v3_state_fp {
        cache.v3_state_fp = v3_state_fp;
        // Every blow of a fight changes the world and few change the page, so
        // the page itself says whether there is something new to draw.
        let page = pages.project(active_sheet, world);
        let fp = hash_of(|h| page.to_string().hash(h));
        put_if_changed(
            &mut cache.full,
            delta,
            &mut cache.v3_page_fp,
            fp,
            "v3Page",
            || page,
        );
    }
    let v3_hud_fp = hash_of(|h| pages.hash_hud(h));
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.v3_hud_fp,
        v3_hud_fp,
        "v3Hud",
        || pages.project_hud(),
    );
}

/// The chat.
fn update_chat(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let model = input.model;
    let chat = input.runtime.chat_page;
    let chat_fp = hash_of(|h| chat.hash(world, model, h));
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.chat_fp,
        chat_fp,
        "chat",
        || chat.project(world, model),
    );
}

#[cfg(test)]
#[path = "../lazy_sections_tests.rs"]
mod lazy_sections_tests;
