//! A title won while others are watching, plus dynamic ranking #1 crown reconciliation.

use std::collections::BTreeMap;

use xlqy3_shared::models::{PlayerState, S2cMsg};
use xlqy3_shared::v3::titles::{
    compute_effective_titles, revoke_title, unlock_title, TitleUnlockOutcome,
};

use super::{LaterStep, World};

impl World {
    /// Give `player` a title. The first one is worn at once: whoever is on
    /// the map sees it.
    pub(crate) fn unlock_title(
        &mut self,
        player: &mut PlayerState,
        title_id: &str,
        now_ms: u64,
    ) -> Option<TitleUnlockOutcome> {
        let before = player.active_title.clone();
        let won = self.v3.unlock_player_title(player, title_id, now_ms);
        if player.active_title != before {
            if let Some(online) = self.online.get_mut(&player.name) {
                online.active_title.clone_from(&player.active_title);
                online.active_title_tier = player.active_title_tier;
            }
            if let Some(map) = self.maps.get(&player.map) {
                map.broadcast(S2cMsg::NpcChanged {
                    npc: super::player_view(player, &self.data),
                });
            }
        }
        won
    }

    /// Reconcile all ranking #1 crown titles against `winners` (`title_id -> Option<winner_name>`).
    ///
    /// - Displaced online holders lose the crown immediately (overhead cleared,
    ///   `NpcChanged` broadcast on map, `StateUpdate` + `V3Changed` + system
    ///   notice posted, V3 record marked unsaved).
    /// - Online winners receive or refresh the crown immediately (overhead &
    ///   bonuses updated, `NpcChanged` + `StateUpdate` + `V3Changed` + notice).
    /// - Offline displaced holders & winners are reconciled cleanly on their
    ///   next login inside `V3RuntimeService::sync_player_titles`.
    pub(crate) fn reconcile_ranking_crowns(
        &mut self,
        winners: BTreeMap<&'static str, Option<String>>,
        now_ms: u64,
    ) {
        let cfg = crate::v3_config::current();
        self.v3.crowns_initialized = true;

        for &title_id in &crate::ranking::ALL_RANKING_CROWN_IDS {
            let new_holder = winners.get(title_id).cloned().flatten();
            let prev_holder = self.v3.current_crowns.get(title_id).cloned();
            let title_name = cfg
                .titles
                .find(title_id)
                .map(|d| d.name.as_str())
                .unwrap_or(title_id);

            match &new_holder {
                Some(holder) => {
                    self.v3
                        .current_crowns
                        .insert(title_id.to_owned(), holder.clone());
                }
                None => {
                    self.v3.current_crowns.remove(title_id);
                }
            }

            if prev_holder != new_holder {
                if let Some(prev_name) = prev_holder.as_deref() {
                    self.revoke_online_crown(
                        prev_name,
                        title_id,
                        title_name,
                        new_holder.as_deref(),
                        now_ms,
                    );
                }
            }

            if let Some(winner_name) = new_holder.as_deref() {
                let newly_won = prev_holder.as_deref() != Some(winner_name);
                self.grant_or_refresh_online_crown(
                    winner_name,
                    title_id,
                    title_name,
                    newly_won,
                    now_ms,
                );
            }
        }

        // Sweep any online player who still owns a crown title they no longer
        // hold (e.g., held from before a server restart or just turned red-named).
        let online_names: Vec<String> = self.online.keys().cloned().collect();
        for player_name in online_names {
            let is_red = self
                .online
                .get(&player_name)
                .is_some_and(|p| self.data.pk_rules.is_red(p));
            for &title_id in &crate::ranking::ALL_RANKING_CROWN_IDS {
                let current_holder = self.v3.current_crowns.get(title_id).cloned();
                if !is_red && current_holder.as_deref() == Some(player_name.as_str()) {
                    continue;
                }
                let owns_crown = self
                    .v3
                    .players
                    .get(&player_name)
                    .is_some_and(|rec| rec.titles.owned.iter().any(|o| o.id == title_id));
                if owns_crown {
                    let title_name = cfg
                        .titles
                        .find(title_id)
                        .map(|d| d.name.as_str())
                        .unwrap_or(title_id);
                    self.revoke_online_crown(
                        &player_name,
                        title_id,
                        title_name,
                        current_holder.as_deref(),
                        now_ms,
                    );
                }
            }
        }
    }

    fn revoke_online_crown(
        &mut self,
        player_name: &str,
        title_id: &str,
        title_name: &str,
        overtaker: Option<&str>,
        now_ms: u64,
    ) {
        if !self.online.contains_key(player_name) {
            return;
        }
        let cfg = crate::v3_config::current();
        let Some(rec) = self.v3.players.get_mut(player_name) else {
            return;
        };
        if !revoke_title(&mut rec.titles, title_id) {
            return;
        }
        let summary = compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
        let snap = rec.clone();
        self.v3.unsaved.record(&snap);

        let updated = if let Some(online) = self.online.get_mut(player_name) {
            online.active_title = summary.active_overhead_name;
            online.active_title_tier = summary.active_overhead_tier;
            online.title_bonuses = summary.total_bonus;
            Some(online.clone())
        } else {
            None
        };
        if let Some(online) = updated {
            if let Some(map) = self.maps.get(&online.map) {
                map.broadcast(S2cMsg::NpcChanged {
                    npc: super::player_view(&online, &self.data),
                });
            }
            self.mailboxes.messages.post(
                player_name,
                crate::session::state_update_with(&online, &self.data),
            );
            let notice = match overtaker {
                Some(by) if by != player_name => xlqy3_shared::tr!(
                    "您的榜首称号【{}】已被「{}」超越收回",
                    title_name,
                    by
                ),
                _ => xlqy3_shared::tr!("您的榜首称号【{}】已被收回", title_name),
            };
            self.mailboxes
                .messages
                .post(player_name, xlqy3_shared::chat_channel::system_text(notice));
            self.mailboxes
                .later
                .post(player_name, LaterStep::V3Changed);
        }
    }

    fn grant_or_refresh_online_crown(
        &mut self,
        player_name: &str,
        title_id: &str,
        title_name: &str,
        newly_won_seat: bool,
        now_ms: u64,
    ) {
        let Some(online_snapshot) = self.online.get(player_name).cloned() else {
            return;
        };
        if self.data.pk_rules.is_red(&online_snapshot) {
            return;
        }
        let cfg = crate::v3_config::current();
        self.v3.ensure_player_record(&online_snapshot);
        let outcome = {
            let Some(rec) = self.v3.players.get_mut(player_name) else {
                return;
            };
            let Ok(out) = unlock_title(&mut rec.titles, &cfg.titles, title_id, now_ms) else {
                return;
            };
            let summary = compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
            let snap = rec.clone();
            if out.newly_unlocked || out.refreshed_timed {
                self.v3.unsaved.record(&snap);
            }
            (out, summary)
        };
        let (out, summary) = outcome;
        let (changed_view, updated) = if let Some(online) = self.online.get_mut(player_name) {
            let changed = online.active_title != summary.active_overhead_name
                || online.active_title_tier != summary.active_overhead_tier
                || online.title_bonuses != summary.total_bonus;
            online.active_title = summary.active_overhead_name;
            online.active_title_tier = summary.active_overhead_tier;
            online.title_bonuses = summary.total_bonus;
            (changed, Some(online.clone()))
        } else {
            (false, None)
        };
        if let Some(online) = updated {
            let announce = out.newly_unlocked || newly_won_seat;
            if changed_view || announce {
                if let Some(map) = self.maps.get(&online.map) {
                    map.broadcast(S2cMsg::NpcChanged {
                        npc: super::player_view(&online, &self.data),
                    });
                }
                self.mailboxes.messages.post(
                    player_name,
                    crate::session::state_update_with(&online, &self.data),
                );
                self.mailboxes
                    .later
                    .post(player_name, LaterStep::V3Changed);
            }
            if announce {
                let notice = xlqy3_shared::tr!(
                    "恭喜登顶榜首！获得特殊称号【{}】（掉榜或红名将自动收回）",
                    title_name
                );
                self.mailboxes
                    .messages
                    .post(player_name, xlqy3_shared::chat_channel::system_text(notice));
            }
        }
    }
}
