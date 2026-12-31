//! Walks to a linked place of a quest text (`xlqy_core::wayfinding`), through
//! as many maps as it takes. The phone's guide drives the same trip.
//!
//! The player always has the last word: a click on the ground, an attack, a
//! skill or another 寻路 ends the trip, as it ended the original's AutoMove.

use bevy::prelude::*;
use xlqy_core::wayfinding::places::{self, Here, Place};
use xlqy_core::wayfinding::{Destination, LinkKind, LinkTarget, Trip, TripScene, TripState, TripStep};
use xlqy_core::WorldSnapshot;

use crate::clock::RenderTimeline;
use crate::movement_sync::{request_walk_path, MapGrid, Walker};
use crate::runtime::inbox::{ASSISTANT_SERVER_VIEW, FBS_WORLD};
use crate::screen_ui::hud::minimap::search::MinimapSearch;
use crate::action_queue::{Actions, QueuedAction};

/// A jump of the trip has landed by then, and the next one is not due yet.
const OWN_JUMP_MS: u64 = 2_500;

#[derive(Resource, Default)]
pub(crate) struct AutoWalk {
    trip: Option<Trip>,
    /// The run the trip asked for, or the one from before it (the outer
    /// `None`: not looked yet); any other run is the player's.
    asked: Option<Option<Vec2>>,
    /// 打坐 and getting up that the trip itself put into the queue.
    own: u8,
    /// Until when a jump is the trip's own.
    jump_ms: u64,
}

impl AutoWalk {
    pub(crate) fn active(&self) -> bool {
        self.trip.is_some()
    }

    pub(crate) fn stop(&mut self) {
        *self = Self::default();
    }

    /// Another action of the player ends the trip.
    pub(crate) fn yield_to(&mut self, action: &QueuedAction) {
        use xlqy_app::ClientCommand as Command;
        let pose = matches!(
            action,
            QueuedAction::Typed(Command::Sit) | QueuedAction::AppearanceAction(0)
        );
        if pose && self.own > 0 {
            self.own -= 1;
            return;
        }
        let players = match action {
            QueuedAction::Routed(verb, _, _) => matches!(
                verb.as_str(),
                "attack" | "cast" | "quickskill" | "talk" | "pickup" | "harvest" | "skin"
                    | "open-treasure" | "follownearby"
            ),
            QueuedAction::Typed(command) => matches!(
                command,
                Command::Attack { .. }
                    | Command::ForcedAttack { .. }
                    | Command::UseSkill { .. }
                    | Command::TalkToNpc { .. }
                    | Command::Sit
            ),
            QueuedAction::NavigateTaskNpc(_)
            | QueuedAction::NavigateNpc { .. }
            | QueuedAction::GoTo(_)
            | QueuedAction::AppearanceAction(_) => true,
        };
        if players {
            self.stop();
        }
    }

    /// Whether the player sent the character elsewhere since the last frame.
    fn moved_otherwise(&mut self, now: Option<Vec2>, assistant_running: bool) -> bool {
        if assistant_running {
            // 仙侣助手 still walks until it is off.
            self.asked = Some(now);
        }
        let asked = *self.asked.get_or_insert(now);
        now.is_some_and(|now| asked.is_none_or(|asked| asked.distance(now) > 0.5))
    }

    /// A clicked link. Returns what to tell the player.
    pub(crate) fn go_to(
        &mut self,
        link: &LinkTarget,
        world: &WorldSnapshot,
        pos: Vec2,
    ) -> Option<String> {
        let here = Here { map: &world.char.map, pos: pos.into() };
        self.begin(link.destination(here, nearest_seen(world, &link.name, pos)), &world.char.map)
    }

    /// A clicked link. Monsters that live all over this map are outside the
    /// city: whoever stands inside walks out to them.
    pub(crate) fn go_to_or_out(
        &mut self,
        link: &LinkTarget,
        world: &WorldSnapshot,
        pos: Vec2,
        grid: &MapGrid,
    ) -> Option<String> {
        let here = Here { map: &world.char.map, pos: pos.into() };
        let all_over = link.kind == LinkKind::Monster
            && link.place(here).is_some_and(|at| at.map == here.map && at.point.is_none())
            && nearest_seen(world, &link.name, pos).is_none();
        if all_over && grid.loaded_for == here.map && places::in_city(here.map, here.pos) {
            let passable = |(x, y): (f32, f32)| {
                grid.obstacle_class(x as i32, y as i32).is_passable(false)
            };
            let size = (grid.world_w, grid.world_h);
            if let Some(point) = places::search_point(here, size, &[], &passable) {
                return self.begin(
                    Destination::Walk {
                        map: here.map.to_owned(),
                        point: Some(point),
                        name: link.name.clone(),
                    },
                    here.map,
                );
            }
        }
        self.go_to(link, world, pos)
    }

    /// A 任务查询 row whose person is on another map.
    pub(crate) fn go_to_row(
        &mut self,
        world: &WorldSnapshot,
        query_index: usize,
        pos: Vec2,
    ) -> Option<String> {
        let row = world.task_query.get(query_index)?;
        let here = Here { map: &world.char.map, pos: pos.into() };
        let places = row.destinations.iter().map(|at| Place {
            map: at.map.clone(),
            point: Some((at.x as f32, at.y as f32)),
        });
        let Some(place) = xlqy_core::wayfinding::places::closest(here, places.collect()) else {
            return Some(xlqy_core::tr!("走不到{}那里", row.npc));
        };
        self.begin(
            Destination::Walk { map: place.map, point: place.point, name: row.npc.clone() },
            &world.char.map,
        )
    }

    fn begin(&mut self, destination: Destination, here: &str) -> Option<String> {
        self.stop();
        let label = destination.label();
        match destination {
            Destination::Say(text) => Some(text),
            Destination::Walk { map, point, .. } => {
                let abroad = map != here;
                self.trip = Some(Trip::new(&map, point, None, &label).careful());
                abroad.then_some(label)
            }
        }
    }
}

/// The closest living one of this name in view.
fn nearest_seen(world: &WorldSnapshot, name: &str, pos: Vec2) -> Option<(f32, f32)> {
    world
        .entities
        .iter()
        .filter(|entity| entity.name == name && entity.state != 8 && entity.kind != "corpse")
        .map(|entity| Vec2::new(entity.x as f32, entity.y as f32))
        .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)))
        .map(Into::into)
}

/// Whether the walker still runs, or was asked to.
fn walking(walker: &Walker) -> bool {
    walker.moving
        || walker.run_active
        || walker.path_waiting
        || walker.route_request.is_some()
        || walker.pending.is_some()
        || walker.requested_jump.is_some()
        || walker.jump.is_some()
}

/// Returns whether 仙侣助手 has to be switched off for the walk.
pub(crate) fn auto_walk_system(
    mut auto_walk: ResMut<AutoWalk>,
    mut walker: ResMut<Walker>,
    grid: Res<MapGrid>,
    timeline: Res<RenderTimeline>,
    mut minimap_search: ResMut<MinimapSearch>,
    mut actions: ResMut<Actions>,
) -> bool {
    if !auto_walk.active() {
        minimap_search.on_trip = false;
        return false;
    }
    let mut locked = FBS_WORLD.lock().unwrap();
    let Some(world) = locked.as_mut() else {
        auto_walk.stop();
        return false;
    };
    let assistant_running = ASSISTANT_SERVER_VIEW.lock().unwrap().run_checkbox_checked;
    let moved_otherwise =
        auto_walk.moved_otherwise(walker.last_navigation_request, assistant_running);
    let now_ms = timeline.now.as_millis().try_into().unwrap_or(u64::MAX);
    let jumped = walker.jump.is_some() && now_ms > auto_walk.jump_ms;
    if world.char.dead || walker.pending.is_some() || jumped || moved_otherwise {
        auto_walk.stop();
        return false;
    }
    let mut steps = Vec::new();
    let passable = |(x, y): (f32, f32), riding: bool| {
        grid.obstacle_class(x as i32, y as i32).is_passable(riding)
    };
    let trip = auto_walk.trip.as_mut().expect("active");
    let state = trip.step(
        &TripScene {
            map: &world.char.map,
            map_ready: walker.have_pos
                && grid.loaded_for == world.char.map
                && walker.last_map == world.char.map,
            pos: walker.pos.into(),
            walking: walking(&walker),
            mounted: world.char.mount,
            has_mount: xlqy_core::wayfinding::has_mount(world),
            assistant_running,
            talking: false,
            life: world.char.life[0],
            stamina: (world.char.thew[0], world.char.thew[1]),
            now_ms,
            map_size: (grid.world_w, grid.world_h),
            passable: &passable,
            person: &|_| None,
        },
        &mut steps,
    );
    let mark = trip.point.filter(|_| trip.map == world.char.map);
    if let TripState::Ended(text) = &state {
        xlqy_core::action_feedback::push_system_line(world, text.clone());
    }
    if steps.contains(&TripStep::Rest) {
        xlqy_core::action_feedback::push_system_line(world, xlqy_core::wayfinding::rest_text());
    }
    let map = world.char.map.clone();
    // A run asks the world for the speed itself.
    drop(locked);
    let mut stop_assistant = false;
    for step in steps {
        match step {
            TripStep::Walk(point) => {
                auto_walk.own = 0;
                request_walk_path(&mut walker, point.into());
                // Unchanged while 定身 refuses the run: the trip asks again.
                auto_walk.asked = Some(walker.last_navigation_request);
            }
            TripStep::StopAssistant => stop_assistant = true,
            TripStep::Mount => {
                actions.push_typed(xlqy_app::ClientCommand::SetMount { mounted: true });
            }
            TripStep::Jump(point) => {
                walker.requested_jump = Some(point.into());
                auto_walk.jump_ms = now_ms + OWN_JUMP_MS;
            }
            TripStep::Rest => {
                auto_walk.own += 1;
                actions.push_sit();
            }
            TripStep::Stand => {
                auto_walk.own += 1;
                xlqy_movement::get_up(&mut walker);
                actions.push_disengage();
            }
            // Only a trip that opens a dialogue asks for this.
            TripStep::Interact(_) => {}
        }
    }
    minimap_search.on_trip = mark.is_some();
    if let Some(point) = mark {
        minimap_search.begin(point.into(), &map);
    }
    if state != TripState::Going {
        auto_walk.stop();
        minimap_search.on_trip = false;
    }
    stop_assistant
}

#[cfg(test)]
#[path = "auto_walk_tests.rs"]
mod tests;
