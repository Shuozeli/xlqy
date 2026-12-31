//! What the screens are shown.

use std::sync::atomic::Ordering;

use serde_json::Value;

use super::GameCore;
use crate::{
    bridge_queue::{ACTIVE_SHEET, FULL_SNAPSHOT_JSON, LAST_DELTA_JSON, SNAPSHOT_REV},
    e2e_rpc, frame_cost, mobile_bridge, monotonic_elapsed, net,
    runtime::inbox::*,
    screen_ui::{self},
    ui,
};

impl GameCore {
    /// A window is about to read this section: build it if it is stale.
    pub(crate) fn lazy_section(&mut self, name: &str) -> String {
        if !self.section_cache.full_map().contains_key(name) {
            let now_ms = (monotonic_elapsed().as_secs_f64() * 1_000.0)
                .round()
                .max(0.0) as u64;
            self.publish_snapshot(now_ms, mobile_bridge::snapshot::LazyBuild::Only(name));
        }
        self.section_cache
            .full_map()
            .get(name)
            .unwrap_or(&Value::Null)
            .to_string()
    }

    pub(crate) fn publish_snapshot(
        &mut self,
        now_ms: u64,
        build: mobile_bridge::snapshot::LazyBuild,
    ) {
        let rev = SNAPSHOT_REV.load(Ordering::Acquire).wrapping_add(1);
        let in_game = self.session.in_game_world();
        let world_rev = FBS_WORLD_REVISION.load(Ordering::Relaxed);
        let placement_rev = FBS_PLACEMENT_REVISION.load(Ordering::Relaxed);
        let asst_stamp = {
            let v = ASSISTANT_SERVER_VIEW.lock().unwrap();
            (
                v.run_id,
                v.runtime_revision,
                v.config_revision,
                v.config_editor.dirty,
                v.phase as u8,
                v.run_checkbox_checked,
                v.asked as u8,
            )
        };
        let active_sheet = ACTIVE_SHEET.lock().unwrap().clone();
        let conn = net::conn_display();

        // Never hold `FBS_WORLD` across `update_snapshot` (prevents any lock-order inversion)
        let world_arc = self.sync_cached_world();
        let world: &ui::WorldSnapshot = &world_arc;
        let location = in_game.then(|| {
            let mut loc = screen_ui::hud::location::project(world, &self.walker, placement_rev);
            loc.search = self
                .walker
                .route_destination
                .or(self.walker.target)
                .map(|p| (p.x, p.y));
            loc
        });

        let delta = mobile_bridge::snapshot::update_snapshot(
            &mut self.section_cache,
            rev,
            in_game,
            now_ms,
            self.ui_rev,
            world_rev,
            asst_stamp,
            &active_sheet,
            conn,
            &self.session,
            world,
            &self.model,
            &self.walker,
            &self.grid,
            location.as_ref(),
            &self.preparation,
            &self.dialogue_state,
            self.elapsed_sec,
            &self.mobile_runtime,
            build,
        );

        // Only advance SNAPSHOT_REV when at least one section or connection state changed
        let actual_in_game = delta
            .get("inGame")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let conn_str = delta
            .get("conn")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let meta_changed =
            self.last_pub_in_game != Some(actual_in_game) || self.last_pub_conn != conn_str;
        let section_changed = if actual_in_game {
            delta.len() > 4
        } else {
            let cur_sess = delta.get("session").cloned().unwrap_or(Value::Null);
            if cur_sess != self.last_pregame_session {
                self.last_pregame_session = cur_sess;
                true
            } else {
                false
            }
        };

        if meta_changed || section_changed || rev <= 2 {
            self.last_pub_in_game = Some(actual_in_game);
            self.last_pub_conn = conn_str;
            if frame_cost::recording() {
                for (name, section) in &delta {
                    if section.is_object() || section.is_array() {
                        let bytes = section.to_string().len() as u32;
                        frame_cost::record(&format!("bytes.{name}"), bytes);
                    }
                }
            }
            if let Ok(d_str) = serde_json::to_string(&Value::Object(delta)) {
                *LAST_DELTA_JSON.lock().unwrap() = d_str;
            }
            // Avoid cloning/serializing the full 150 KB map 12x/sec during normal Release gameplay;
            // only eagerly materialize `FULL_SNAPSHOT_JSON` on phase transitions or when E2E/tests run!
            if meta_changed
                || rev <= 2
                || (e2e_rpc::is_running() && !frame_cost::recording())
                || cfg!(test)
            {
                if let Ok(f_str) =
                    serde_json::to_string(&Value::Object(self.section_cache.full_map().clone()))
                {
                    *FULL_SNAPSHOT_JSON.lock().unwrap() = f_str;
                }
            }
            SNAPSHOT_REV.store(rev, Ordering::Release);
        }
    }
}
