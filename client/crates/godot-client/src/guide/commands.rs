//! The guide's phone commands, its frame step and its snapshot section.

use std::hash::{Hash, Hasher};

use glam::Vec2;
use serde_json::{json, Value};
use xlqy_core::wayfinding::Destination;
use xlqy_core::WorldSnapshot;

use super::{places, Guide, Scene, Step, Trip};
use crate::mobile_commands_impl::MobileCmd;
use crate::mobile_snapshot_impl::strip_color_tags;

const SEARCH_ROWS: usize = 40;

/// Handle the guide's own commands and let the player's movement stop it.
/// The other commands stay in `cmds`.
pub fn take(
    guide: &mut Guide,
    cmds: &mut Vec<MobileCmd>,
    world: &WorldSnapshot,
    pos: Vec2,
    now_ms: u64,
) -> Vec<Step> {
    let mut steps = Vec::new();
    cmds.retain(|cmd| {
        let quest = || usize::try_from(cmd.a).ok().and_then(|index| world.quests.get(index));
        match cmd.verb.as_str() {
            "guide_quest" => {
                if let Some(quest) = quest() {
                    steps.extend(guide.stop());
                    guide.start_quest(quest, world, now_ms);
                }
            }
            "guide_quest_go" => {
                if let Some(quest) = quest() {
                    steps.extend(guide.stop());
                    if let Err(why) = guide.start_quest_trip(quest, world, pos) {
                        steps.push(Step::Notice(why));
                    }
                }
            }
            "guide_track" => guide.tracked = quest().map(|quest| quest.id.clone()),
            "guide_query" => {
                let row = usize::try_from(cmd.a).ok().and_then(|index| world.task_query.get(index));
                if let Some(row) = row {
                    steps.extend(guide.stop());
                    let found = row.destinations.iter().map(|place| places::Place {
                        map: place.map.clone(),
                        point: Some((place.x as f32, place.y as f32)),
                    });
                    match places::nearest(super::here(world, pos), found.collect(), "") {
                        Some(place) => guide.start_trip(super::visit_trip(&row.npc, place)),
                        None => steps.push(Step::Notice(xlqy_core::tr!("走不到{}那里", row.npc))),
                    }
                }
            }
            // arg: name and map, split by a tab; a, b: the point, or -1.
            "guide_npc" | "guide_monster" => {
                if let Some((name, map)) = cmd.arg.split_once('\t') {
                    steps.extend(guide.stop());
                    let point = (cmd.a >= 0 && cmd.b >= 0)
                        .then(|| (cmd.a as f32, cmd.b as f32));
                    let label = xlqy_core::tr!(
                        "前往{}找{}",
                        xlqy_core::i18n::display_name(map),
                        name
                    );
                    let talk = (cmd.verb == "guide_npc").then_some(name);
                    guide.start_trip(Trip::new(map, point, talk, &label));
                }
            }
            // A name, map or cell of a quest's text. arg: the quest; a: its
            // position in `QuestText::links`.
            "guide_link" => {
                let link = world
                    .quests
                    .iter()
                    .find(|quest| quest.id == cmd.arg)
                    .and_then(|quest| {
                        let links = super::quest_text(quest).links();
                        usize::try_from(cmd.a).ok().and_then(|index| links.into_iter().nth(index))
                    });
                if let Some(link) = link {
                    steps.extend(guide.stop());
                    let seen = super::nearest_seen(world, &link.name, pos);
                    let to = link.destination(
                        super::here(world, pos),
                        seen.map(|(_, at)| at.into()),
                    );
                    let label = to.label();
                    match to {
                        Destination::Say(text) => steps.push(Step::Notice(text)),
                        Destination::Walk { map, point, .. } => {
                            guide.start_trip(Trip::new(&map, point, None, &label).careful());
                        }
                    }
                }
            }
            // An NPC by name, on whatever map is nearest.
            "guide_find" => {
                steps.extend(guide.stop());
                match places::nearest(super::here(world, pos), places::npc_places(&cmd.arg), "") {
                    Some(place) => guide.start_trip(super::visit_trip(&cmd.arg, place)),
                    None => steps.push(Step::Notice(xlqy_core::tr!("走不到{}那里", cmd.arg))),
                }
            }
            "guide_search" => guide.search.clone_from(&cmd.arg),
            "guide_stop" => steps.extend(guide.stop()),
            "dialogue_close" => {
                // Closing the dialogue says no to 自动任务 too.
                if guide.quest_id().is_some() {
                    steps.extend(guide.stop());
                    steps.push(Step::Notice(xlqy_core::tr!("已停止自动任务").into()));
                }
                return true;
            }
            "stick" | "walk_to" | "map_goto" | "interact" | "rest" | "jump"
            | "session_logout" => {
                // An NPC or monster tapped while the guide waits is the
                // player doing the step.
                steps.extend(guide.interrupt());
                return true;
            }
            // 自动任务 lets the player help; a walk ends with the player's act.
            "attack" | "quick_skill" | "cast_skill" | "follow_player" | "emote_action"
            | "autoplay" | "assistant_run"
                if guide.quest_id().is_none() =>
            {
                steps.extend(guide.interrupt());
                return true;
            }
            _ => return true,
        }
        false
    });
    steps
}

pub fn fingerprint(guide: &Guide, world: &WorldSnapshot, h: &mut impl Hasher) {
    (guide.active(), guide.waiting(), guide.status(), &guide.search).hash(h);
    (guide.quest_id(), &guide.tracked, &world.char.map).hash(h);
    xlqy_core::quest_tracker::newcomer_tip(world).is_some().hash(h);
    guide.trip.as_ref().map(|trip| &trip.map).hash(h);
    if let Some((index, quest)) = guide.shown_quest(world) {
        (index, &quest.id, quest.step, &quest.npc).hash(h);
        for goal in &quest.objectives {
            (goal.progress, goal.required, goal.complete).hash(h);
        }
    }
}

pub fn project(guide: &Guide, world: &WorldSnapshot) -> Value {
    let quest = guide.shown_quest(world).map(|(index, quest)| {
        let open = quest.objectives.iter().find(|goal| !goal.complete);
        let goal = match open {
            Some(goal) => {
                format!("{} {}/{}", strip_color_tags(&goal.target), goal.progress, goal.required)
            }
            None if !quest.npc.is_empty() => {
                xlqy_core::tr!("去找{}", quest.npc.split('、').next().unwrap_or_default())
            }
            None => String::new(),
        };
        json!({ "idx": index, "id": quest.id, "title": strip_color_tags(&quest.title), "goal": goal })
    });
    // A newcomer without any quest: whom to ask first. A tap sends `guide_find`.
    let tip = xlqy_core::quest_tracker::newcomer_tip(world)
        .and_then(|tip| Some(json!({ "title": tip.title, "goal": tip.goal, "npc": tip.link?.name })));
    let found = places::search(&guide.search, SEARCH_ROWS);
    json!({
        "active": guide.active(),
        "auto": guide.quest_id().is_some(),
        "waiting": guide.waiting(),
        "status": guide.status(),
        "route": guide.route(&world.char.map),
        "quest": quest,
        "tip": tip,
        "search": guide.search,
        "found": found.iter().map(|(name, map, x, y, npc)| json!({
            "name": name, "map": map, "x": x, "y": y, "npc": npc,
        })).collect::<Vec<_>>(),
    })
}

/// Everything the guide sees, from the phone client's own state.
pub fn scene<'a>(
    world: &'a WorldSnapshot,
    walker: &crate::Walker,
    grid: &crate::MapGrid,
    now_ms: u64,
    passable: &'a dyn Fn(Vec2, bool) -> bool,
) -> Scene<'a> {
    Scene {
        world,
        map_ready: walker.have_pos
            && grid.loaded_for == world.char.map
            && walker.last_map == world.char.map,
        pos: walker.pos,
        walking: walker.moving
            || walker.run_active
            || walker.path_waiting
            || walker.route_request.is_some()
            || walker.pending.is_some()
            || walker.requested_jump.is_some()
            || walker.jump.is_some(),
        assistant_running: crate::runtime::inbox::ASSISTANT_SERVER_VIEW
            .lock()
            .unwrap()
            .run_checkbox_checked,
        now_ms,
        map_size: Vec2::new(grid.world_w, grid.world_h),
        passable,
    }
}
