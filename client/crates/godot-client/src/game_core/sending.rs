//! Sending the actions of this frame.

use super::GameCore;
use crate::{
    action_dispatch,
    actions::QueuedAction,
    movement_sync::{self, request_walk_path},
    net, ranking_inbox,
    runtime::{self},
    screen_ui, ui, world_scene,
};

impl GameCore {
    pub(super) fn flush_actions(&mut self, now_ms: u64) {
        runtime::latency::send_due_ping(net::try_send_bytes);
        if let Some((due_ms, target_mounted)) = self.pending_mount_target {
            if now_ms >= due_ms {
                self.pending_mount_target = None;
                self.last_mount_sent_ms = Some(now_ms);
                if self.walker.moving
                    || self.walker.run_active
                    || self.walker.path_waiting
                    || self.walker.server_motion.is_some()
                    || self.walker.act == "打坐"
                {
                    let (x, y, dir) = movement_sync::stand_in_place(&mut self.walker);
                    net::send_stand(x, y, dir);
                }
                net::send_bytes(&xlqy_wire::encode_client_command(
                    &xlqy_app::ClientCommand::SetMount {
                        mounted: target_mounted,
                    },
                ));
            }
        }
        if self.actions.0.is_empty() {
            return;
        }

        struct NativeTransport;
        impl action_dispatch::UiActionTransport for NativeTransport {
            type Error = std::convert::Infallible;
            fn send_flatbuffer(&mut self, payload: &[u8]) -> Result<(), Self::Error> {
                net::send_bytes(payload);
                Ok(())
            }
            fn sent(&mut self, command: &xlqy_app::ClientCommand) {
                runtime::latency::answers::sent(command, net::try_send_bytes);
            }
        }

        let mut transport = NativeTransport;
        let world_arc = self.sync_cached_world();
        let world: &ui::WorldSnapshot = &world_arc;
        let hero_pos = if self.walker.have_pos {
            self.walker.pos
        } else {
            glam::Vec2::new(world.char.x as f32, world.char.y as f32)
        };
        let auto =
            xlqy_movement::auto_target(&world, self.model.locked_target_id.as_deref(), hero_pos);
        let cursor = action_dispatch::SkillCursor {
            hovered_id: auto.entity().map(|e| e.id.clone()),
            point: auto
                .entity()
                .map(|e| (e.x.max(0) as u16, e.y.max(0) as u16)),
            locked_target_id: self.model.locked_target_id.clone(),
        };

        for action in self.actions.0.drain(..) {
            match action {
                QueuedAction::Routed(a, _arg, idx) if a == "follownearby" => {
                    if let Some(target) = world
                        .entities
                        .iter()
                        .filter(|e| e.kind == "player")
                        .nth(idx as usize)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        request_walk_path(
                            &mut self.walker,
                            glam::Vec2::new(target.x as f32, target.y as f32),
                        );
                    }
                }
                QueuedAction::Routed(a, arg, idx) => {
                    world_scene::predict_local_attack(
                        &self.walker,
                        &world,
                        &a,
                        &arg,
                        self.elapsed_sec,
                    );
                    let _ = action_dispatch::dispatch_ui_action_at(
                        &mut transport,
                        &world,
                        &a,
                        &arg,
                        idx,
                        &cursor,
                    );
                }
                QueuedAction::Typed(command) => {
                    if let xlqy_app::ClientCommand::RequestRanking(cat) = command {
                        ranking_inbox::send(cat, net::try_send_bytes);
                    } else if let xlqy_app::ClientCommand::SetMount { mounted } = command {
                        if let Some(last_ms) = self
                            .last_mount_sent_ms
                            .filter(|&last| now_ms.saturating_sub(last) < 1_350)
                        {
                            self.pending_mount_target = Some((last_ms + 1_350, mounted));
                        } else {
                            self.pending_mount_target = None;
                            self.last_mount_sent_ms = Some(now_ms);
                            if self.walker.moving
                                || self.walker.run_active
                                || self.walker.path_waiting
                                || self.walker.server_motion.is_some()
                                || self.walker.act == "打坐"
                            {
                                let (x, y, dir) = movement_sync::stand_in_place(&mut self.walker);
                                net::send_stand(x, y, dir);
                            }
                            net::send_bytes(&xlqy_wire::encode_client_command(&command));
                        }
                    } else {
                        net::send_bytes(&xlqy_wire::encode_client_command(&command));
                        runtime::latency::answers::sent(&command, net::try_send_bytes);
                    }
                }
                QueuedAction::NavigateTaskNpc(query_index) => {
                    if let Ok((x, y)) =
                        screen_ui::tasks::navigation::current_map_destination(&world, query_index)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        request_walk_path(&mut self.walker, glam::Vec2::new(x, y));
                    }
                }
                QueuedAction::NavigateNpc { x, y, .. } => {
                    if x >= 0 && y >= 0 {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        request_walk_path(&mut self.walker, glam::Vec2::new(x as f32, y as f32));
                    }
                }
                QueuedAction::AppearanceAction(app_act) => {
                    let (x, y, dir) = movement_sync::stand_in_place(&mut self.walker);
                    net::send_bytes(&xlqy_wire::encode_stand(x, y, dir, app_act, ""));
                }
            }
        }
    }
}
