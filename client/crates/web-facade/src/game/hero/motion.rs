//! The shared walker on the page clock: engine handoff with the text
//! navigator, the per-tick Run, server replies and the packets it sends.

use xlqy_app::ClientCommand;
use xlqy_core::{MapCoord, PathResponse};
use xlqy_movement::{source_point, MoveCommand, Outbox, StepFrame};

use super::world::{run_context, DigestGrid, StoreWorld};
use super::{MotionOwner, NoticeKind};
use crate::WebClient;

impl WebClient {
    /// Touch input takes the hero: a 前往 in progress stands first, and the
    /// walker starts from where the navigator left the hero.
    pub(crate) fn claim_hero(&mut self) {
        if self.game.hero.owner == MotionOwner::Hero {
            return;
        }
        if self.game.navigator.is_active() {
            let before = self.game.navigator.phase();
            let commands = self.game.navigator.stop();
            self.send_navigation(commands);
            self.after_navigation(before);
        }
        self.game.route = None;
        self.game.talk_on_arrival = None;
        let (x, y) = self.game.navigator.position();
        let walker = &mut self.game.hero.walker;
        if walker.have_pos && !self.game.navigator.map().is_empty() {
            let point = xlqy_movement::Vec2::new(x, y);
            walker.pos = point;
            walker.prev_tick_pos = point;
            walker.last_sent = point;
            walker.last_server = point;
        }
        self.game.hero.owner = MotionOwner::Hero;
    }

    /// A 前往 list entry takes the hero back: the walker stands at its
    /// reported point and the navigator continues from there.
    pub(crate) fn claim_navigator(&mut self) {
        if self.game.hero.owner == MotionOwner::Navigator {
            return;
        }
        let hero = &mut self.game.hero;
        let running = hero.walker.run_active;
        let mut out = Outbox::new();
        let (x, y, direction) = xlqy_movement::stand_in_place(&mut hero.walker, &mut out);
        if running {
            out.push(MoveCommand::Stand { x, y, direction });
        }
        hero.stick = None;
        hero.intent = None;
        hero.owner = MotionOwner::Navigator;
        let position = (hero.walker.pos.x, hero.walker.pos.y);
        self.send_motion(out);
        self.game.navigator.adopt_position(position);
    }

    /// One page tick of the hero's Run (source `KmNpc::OnRun`).
    pub(crate) fn tick_hero(&mut self, now_ms: u64) {
        let last = self.game.hero.last_tick_ms.replace(now_ms);
        if self.game.hero.owner != MotionOwner::Hero {
            return;
        }
        let frame_seconds = last.map_or(0.0, |last| now_ms.saturating_sub(last) as f32 / 1_000.0);
        let world = self.store.world();
        let walker = &mut self.game.hero.walker;
        let context = run_context(world);
        let mut out = Outbox::new();
        if let Some(world) = world {
            let released =
                xlqy_movement::observe_control(walker, world.control, now_ms as f64 / 1_000.0);
            if let (true, Some(target)) = (released, walker.pending_target) {
                xlqy_movement::request_walk_path(walker, target, context, &mut out);
            }
            if let Some((action, target_id, _)) = walker.pending.as_ref() {
                let alive = world
                    .entities
                    .iter()
                    .any(|entity| &entity.id == target_id && entity.hp >= 0 && entity.state != 8);
                if action == "attack" && !alive {
                    walker.pending = None;
                    walker.pending_target = None;
                }
            }
        }
        xlqy_movement::advance_clock(walker, frame_seconds);
        if walker.pending.is_none() {
            walker.pending_unrouted = false;
        }
        let frame = StepFrame {
            now_ms,
            delta_seconds: frame_seconds,
            speed: context.speed,
        };
        let grid = DigestGrid(self.game.map.as_ref());
        xlqy_movement::walk_step(walker, frame, &grid, &StoreWorld(world), &mut out);
        self.send_motion(out);
        self.report_unreachable_route(now_ms);
        self.advance_cast_intent(now_ms);
        self.advance_auto_attack(now_ms);
        self.run_deferred_tap(now_ms);
        let shown = self.game.hero.walker.display_pos();
        if shown.distance(self.game.hero.shown) > 0.5 {
            self.game.hero.shown = shown;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Send the walker's ordered commands as FlatBuffers frames.
    pub(crate) fn send_motion(&mut self, out: Outbox) {
        for command in out {
            let frame = match command {
                MoveCommand::Run {
                    x,
                    y,
                    dest_x,
                    dest_y,
                    speed,
                } => xlqy_wire::encode_run(x, y, dest_x, dest_y, speed),
                MoveCommand::Move { x, y } => xlqy_wire::encode_move(x, y),
                MoveCommand::Stand { x, y, direction } => {
                    xlqy_wire::encode_stand(x, y, direction, 0, "")
                }
                MoveCommand::RequestPath {
                    map,
                    start,
                    end,
                    mounted,
                } => {
                    let id = self.game.hero.next_path_request();
                    self.game.hero.path_request = Some(id);
                    let (start, end) = (source_point(start), source_point(end));
                    xlqy_wire::encode_path_request(id, &map, start, end, mounted, false)
                }
                MoveCommand::Act {
                    action, argument, ..
                } => match interaction_command(&action, argument) {
                    Some(command) => xlqy_wire::encode_client_command(&command),
                    None => continue,
                },
            };
            self.outbox.push_back(frame);
        }
    }

    /// A correlated path reply for the hero's own request. Returns whether
    /// it was the hero's.
    pub(crate) fn hero_path_reply(&mut self, request_id: u64, path: Option<&PathResponse>) -> bool {
        if self.game.hero.path_request != Some(request_id) {
            return false;
        }
        self.game.hero.path_request = None;
        let walker = &mut self.game.hero.walker;
        let failed;
        let reply = match path {
            Some(path) => path.clone(),
            None => {
                // The server refused the request: an empty reply for it.
                let end = walker
                    .route_destination
                    .map(source_point)
                    .unwrap_or_default();
                let end = MapCoord {
                    x: i32::from(end.0),
                    y: i32::from(end.1),
                };
                PathResponse {
                    request_end: end,
                    effective_end: end,
                    ..Default::default()
                }
            }
        };
        failed = reply.waypoints.is_empty();
        let mounted = self.store.world().is_some_and(|world| world.char.mount);
        let grid = DigestGrid(self.game.map.as_ref());
        xlqy_movement::apply_path_reply(walker, &grid, &reply, mounted);
        if failed && walker.target.is_none() {
            // The server's FindPath found nothing: say so now (the shared
            // unreachable flag would report it again on the next tick).
            walker.route_unreachable = false;
            walker.unreachable_reported_ms = Some(self.now_ms);
            let text = xlqy_core::tr!("无法到达").to_owned();
            self.game.hero.notice(NoticeKind::Path, "no-path", text);
        }
        true
    }

    /// A local route with no way at all (source FindPath failure): 无法到达,
    /// at most once per `UNREACHABLE_NOTICE_MS` while the stick is held.
    fn report_unreachable_route(&mut self, now_ms: u64) {
        if xlqy_movement::take_route_unreachable(&mut self.game.hero.walker, now_ms) {
            let text = xlqy_core::tr!("无法到达").to_owned();
            self.game.hero.notice(NoticeKind::Path, "no-path", text);
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Source RecvSpcPos for the hero's Run.
    pub(crate) fn hero_move_result(&mut self, x: u16, y: u16, accepted: bool) {
        let running = self.game.hero.walker.run_active;
        let mut out = Outbox::new();
        xlqy_movement::apply_move_result(&mut self.game.hero.walker, (x, y), accepted, &mut out);
        self.send_motion(out);
        if !accepted && running {
            let text = xlqy_core::tr!("移动被打断").to_owned();
            self.game
                .hero
                .notice(NoticeKind::Path, "move-rejected", text);
        }
    }
}

/// The typed command of a completed approach (source `DoWithObject`).
fn interaction_command(action: &str, target_id: String) -> Option<ClientCommand> {
    match action {
        "attack" => Some(ClientCommand::Attack { target_id }),
        "talk" => Some(ClientCommand::TalkToNpc { npc_id: target_id }),
        "pickup" => Some(ClientCommand::Pickup { drop_id: target_id }),
        _ => None,
    }
}
