//! Server frames the text client handles beside the world store: path
//! replies, movement results, NPC panels, map navigation files and 挂机 state.

use xlqy_core::TaskPanelKind;
use xlqy_wire::S2cKind;

use super::Panel;
use crate::WebClient;

impl WebClient {
    /// Handle `kind` before the world store; returns it when the store
    /// should apply it too.
    pub(crate) fn receive_game_frame(&mut self, kind: S2cKind) -> Option<S2cKind> {
        let before = self.game.navigator.phase();
        match kind {
            S2cKind::CorrelatedPathResponse {
                request_id, path, ..
            } if self.hero_path_reply(request_id, Some(&path)) => {}
            S2cKind::ResourceError { request_id, .. }
                if self.hero_path_reply(request_id, None) => {}
            S2cKind::MoveResult { x, y, accepted }
                if self.game.hero.owner() == super::MotionOwner::Hero =>
            {
                self.hero_move_result(x, y, accepted);
                return Some(S2cKind::MoveResult { x, y, accepted });
            }
            S2cKind::ActionResult(outcome) => {
                self.hero_action_outcome(&outcome);
                return Some(S2cKind::ActionResult(outcome));
            }
            S2cKind::CorrelatedPathResponse {
                request_id, path, ..
            } => {
                let map = self.game.map.as_ref();
                let cell = map.map_or((64.0, 32.0), |map| (map.cell_width, map.cell_height));
                let blocked = |point: (f32, f32)| map.is_some_and(|map| map.is_blocked(point));
                let commands = self
                    .game
                    .navigator
                    .on_path_reply(request_id, &path, cell, blocked);
                self.send_navigation(commands);
            }
            S2cKind::ResourceError { request_id, .. } => {
                let commands = self.game.navigator.on_path_error(request_id);
                self.send_navigation(commands);
            }
            S2cKind::MoveResult { x, y, accepted } => {
                let commands = self.game.navigator.on_move_result(x, y, accepted);
                self.send_navigation(commands);
                self.after_navigation(before);
                return Some(S2cKind::MoveResult { x, y, accepted });
            }
            S2cKind::RankingList { category, rows } => {
                self.on_ranking_list(category, rows);
            }
            S2cKind::RankingFailed { category, .. } => {
                self.on_ranking_failed(category);
            }
            S2cKind::TaskPanel {
                kind,
                value,
                npc_id,
            } => self.open_panel(kind, value, npc_id),
            S2cKind::AssistantSnapshot(state) | S2cKind::AssistantStateChanged(state) => {
                if self.game.assistant.as_ref().is_some_and(|old| {
                    state.config_revision < old.config_revision
                        || state.runtime_revision < old.runtime_revision
                }) {
                    return None;
                }
                if let Some(config) = state.validated_config.clone() {
                    self.receive_assistant_config(
                        state.config_version,
                        state.config_revision,
                        config,
                    );
                }
                self.game.assistant = Some(state);
            }
            S2cKind::AssistantConfigChanged {
                config_revision,
                config_version,
                validated_config,
            } => {
                if config_revision < self.game.assistant_editor.server_revision
                    || self
                        .game
                        .assistant
                        .as_ref()
                        .is_some_and(|s| config_revision < s.config_revision)
                {
                    return None;
                }
                // An idle server answers a save with this frame only: the
                // next 开始挂机 must name the saved revision, not a stale one.
                if let Some(state) = self.game.assistant.as_mut() {
                    state.config_revision = config_revision;
                    state.config_version = config_version;
                    state.validated_config = Some(validated_config.clone());
                }
                self.receive_assistant_config(config_version, config_revision, validated_config)
            }
            S2cKind::AssistantControlResult(result) => {
                self.assistant_resume.answered(result.client_request_id, result.kind);
                self.game.assistant_editor.apply_control_result(
                    result.client_request_id,
                    result.kind,
                    &result.reason,
                );
                if !result.reason.is_empty() {
                    self.game.notice(result.reason.clone());
                }
            }
            S2cKind::ShopResult(result) => {
                let text = if !result.reason.is_empty() {
                    xlqy_core::action_feedback::rejection_message(&result.reason)
                } else if result.ok && result.item_name == "store-gold" {
                    xlqy_core::tr!("仓库银两已更新：{}两", result.store_gold)
                } else if result.ok && result.item_name == "discard-gold" {
                    xlqy_core::tr!("已丢弃银两：{}两", result.total_price)
                } else if result.ok {
                    xlqy_core::tr!("交易成功：{}×{}", self.display_names.display(&result.item_name), result.quantity)
                } else {
                    String::new()
                };
                self.game.notice(text);
                return Some(S2cKind::ShopResult(result));
            }
            S2cKind::SkillPresentation(event) => {
                if let Some(text) = self.firework_notice(&event) {
                    self.game.last_firework_cast = event.cast_id.clone();
                    self.game.notice(text);
                }
                self.record_fx(&event);
                return Some(S2cKind::SkillPresentation(event));
            }
            S2cKind::ScreenFade(fade) => {
                if fade.requires_completion {
                    self.outbox.push_back(xlqy_wire::encode_screen_fade_complete(
                        &fade.interaction_id,
                        &fade.fade_id,
                    ));
                }
            }
            other => return Some(other),
        }
        self.after_navigation(before);
        None
    }

    /// The text page draws no effects: an exchange's `AddEffect` firework
    /// (`效果/烟花/*`, SendSpcEffect to the player and nearby players)
    /// becomes a one-line notice instead.
    fn firework_notice(&self, event: &xlqy_core::SkillPresentation) -> Option<String> {
        if event.kind != xlqy_core::SkillPresentationKind::ActorEffect
            || !event.skill_id.starts_with("效果/烟花/")
            || event.cast_id == self.game.last_firework_cast
        {
            return None;
        }
        let world = self.world()?;
        if event.map_id != world.char.map {
            return None;
        }
        let actor = event.actor_id.strip_prefix("entity/player/")?;
        Some(if actor == world.char.name {
            xlqy_core::tr!("烟花绽放").to_owned()
        } else {
            xlqy_core::tr!(fmt "{actor}的烟花绽放")
        })
    }

    fn open_panel(&mut self, kind: TaskPanelKind, value: String, npc_id: String) {
        match kind {
            // Source shop panel: ask for the list like the desktop does.
            TaskPanelKind::Shop if !value.is_empty() => {
                self.game.panel = Panel::Shop;
                self.send_command(&xlqy_app::ClientCommand::OpenShop {
                    shop_id: value,
                    npc_id,
                });
            }
            TaskPanelKind::Shop => {}
            TaskPanelKind::Store => self.game.panel = Panel::Warehouse { npc_id },
            TaskPanelKind::TopTen => self.ranking_open(0),
            TaskPanelKind::Equipment => self.game.open_panel_request = Some("character".into()),
            TaskPanelKind::Help => self.game.open_panel_request = Some("help".into()),
            TaskPanelKind::Revive => self.game.open_panel_request = Some("revive".into()),
            TaskPanelKind::RevivePet => self.game.open_panel_request = Some("revive-pet".into()),
            TaskPanelKind::TamePet => self.game.open_panel_request = Some("tame-pet".into()),
        }
    }

    /// After a world frame: follow the authoritative placement and drop
    /// per-map state on a map change.
    pub(crate) fn observe_world(&mut self) {
        let Some(world) = self.store.world() else {
            return;
        };
        let map = world.char.map.clone();
        let position = (world.char.x as f32, world.char.y as f32);
        let before = self.game.navigator.phase();
        let changed = self.game.navigator.map() != map;
        let placed_before = !self.game.navigator.map().is_empty();
        let commands = self.game.navigator.observe_placement(&map, position);
        self.send_navigation(commands);
        if changed {
            self.scene_observe_map(&map);
            self.game.panel = Panel::None;
            self.game.talk_on_arrival = None;
            // The rejected portal step was the map change: never 被打断.
            self.game.held_interruption = None;
            self.game.portal_walk = false;
            if self
                .game
                .map
                .as_ref()
                .is_some_and(|loaded| loaded.map != map)
            {
                self.game.map = None;
            }
        }
        self.after_navigation(before);
        self.hero_observe_world();
        if changed && placed_before {
            self.continue_route();
        }
    }

    /// The page fetched `nav/<hash>.fbs` (a `WebMapNavDigest`).
    pub fn on_map_digest(&mut self, bytes: &[u8]) {
        let Some(digest) = xlqy_wire::decode_map_nav_digest(bytes) else {
            self.rejected_frames += 1;
            return;
        };
        let current = self.world().map(|world| world.char.map.as_str());
        if current != Some(digest.map.as_str()) {
            self.on_browse_resource(digest);
            return;
        }
        self.game.map = Some(digest);
        self.revision = self.revision.wrapping_add(1);
    }

    /// The navigation file the page should fetch next, if any.
    /// The current map's first, then the browsed 其他地图.
    pub fn wanted_map_asset(&self) -> Option<&'static str> {
        let world = self.world()?;
        let current_loaded = self
            .game
            .map
            .as_ref()
            .is_some_and(|map| map.map == world.char.map);
        if !current_loaded {
            if let Some(path) = super::map_asset_path(&world.char.map) {
                return Some(path);
            }
        }
        let browse = self.game.browse.as_ref()?;
        if browse.resource.is_some() || browse.name == world.char.map {
            return None;
        }
        super::map_asset_path(&browse.name)
    }
}
