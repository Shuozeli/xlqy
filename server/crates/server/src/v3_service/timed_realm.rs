//! Timed secret-realm ticket state, 1 Hz expiry enforcement, and login sanitization.
//!
//! Tickets are persisted as wall-clock Unix timestamps (`V3PlayerRecord.timed_realms`:
//! `map_name -> expires_at_ms`) so logging out or dying never pauses expiry, while
//! remaining time is preserved for free re-entry until `expires_at_ms`.

use std::collections::HashSet;

use xlqy3_shared::models::PlayerState;
use xlqy3_shared::v3::config::V3ConfigBundle;

use super::V3RuntimeService;
use crate::v3_config;
use crate::world::{RemoteRecallSessionEvent, TimedRealmExitEvent, World};

pub(crate) const TIMED_REALM_RETURN_MAP: &str = crate::dungeon::RETURN_MAP;
pub(crate) const TIMED_REALM_RETURN_X: u16 = 7_094;
pub(crate) const TIMED_REALM_RETURN_Y: u16 = 7_366;

const WARN_FIVE_MIN_MS: u64 = 5 * 60 * 1_000;
const WARN_ONE_MIN_MS: u64 = 60 * 1_000;
const WARN_BIT_FIVE_MIN: u8 = 0b01;
const WARN_BIT_ONE_MIN: u8 = 0b10;
const EXIT_THROTTLE_MS: u64 = 5_000;

impl V3RuntimeService {
    /// Wall-clock expiry (`unix_ms`) for `player_name` on timed realm `map_name` (`0` if none).
    pub fn timed_realm_expires_at(&self, player_name: &str, map_name: &str) -> u64 {
        self.players
            .get(player_name)
            .and_then(|rec| rec.timed_realms.get(map_name).copied())
            .unwrap_or(0)
    }

    /// Remaining seconds (`0` if expired or absent) on timed realm `map_name`.
    pub fn timed_realm_remaining_secs(&self, player_name: &str, map_name: &str, now_ms: u64) -> u64 {
        self.timed_realm_expires_at(player_name, map_name)
            .saturating_sub(now_ms)
            / 1_000
    }

    /// Persist a new wall-clock expiry for `player_name` on `map_name`.
    pub fn set_timed_realm_expires_at(
        &mut self,
        player_name: &str,
        map_name: &str,
        expires_at_ms: u64,
    ) {
        if let Some(rec) = self.players.get_mut(player_name) {
            if expires_at_ms == 0 {
                rec.timed_realms.remove(map_name);
            } else {
                rec.timed_realms.insert(map_name.to_string(), expires_at_ms);
            }
            self.unsaved.record(rec);
        }
    }

    /// Returns `true` when `SecretRealmTravel` is an in-place timed-realm renewal
    /// (player is already on that timed map and `param_u64 > 0`), which performs
    /// no teleport and is therefore allowed even while feud-locked.
    pub(crate) fn is_in_place_timed_realm_renewal(
        player: &PlayerState,
        cfg: &V3ConfigBundle,
        param_str: &str,
        param_u64: u64,
    ) -> bool {
        if param_u64 == 0 {
            return false;
        }
        cfg.secret_realm_destination(param_str)
            .is_some_and(|dest| !dest.timed_tiers.is_empty() && player.map == dest.map_name)
    }

    /// Format remaining seconds cleanly for Chinese system messages.
    pub(crate) fn format_timed_remaining_zh(secs: u64) -> String {
        let hours = secs / 3_600;
        let mins = (secs % 3_600) / 60;
        let rem_secs = secs % 60;
        if hours > 0 {
            xlqy3_shared::tr!("{}小时{}分", hours, mins)
        } else if mins > 0 {
            xlqy3_shared::tr!("{}分{}秒", mins, rem_secs)
        } else {
            xlqy3_shared::tr!("{}秒", rem_secs)
        }
    }
}

/// Configured timed secret-realm map names (all destinations with non-empty `timed_tiers`).
fn timed_realm_maps(cfg: &V3ConfigBundle) -> HashSet<&str> {
    cfg.economy
        .secret_realm_scroll
        .destinations
        .iter()
        .filter(|d| !d.timed_tiers.is_empty())
        .map(|d| d.map_name.as_str())
        .collect()
}

/// Layer 1 (1 Hz world tick): emit 5-min / 1-min expiry warnings and eject expired
/// players from shared timed secret realms back to `杭州城 (7094, 7366)`.
pub(crate) fn tick_timed_realms(world: &mut World) {
    let cfg = v3_config::current();
    let timed_maps = timed_realm_maps(cfg);
    if timed_maps.is_empty() {
        return;
    }
    let now_ms = world.simulation_clock.unix_time_ms();
    let present: Vec<(String, String)> = world
        .online
        .values()
        .filter(|p| timed_maps.contains(p.map.as_str()))
        .map(|p| (p.name.clone(), p.map.clone()))
        .collect();

    // Clear in-flight exit throttle once the player is no longer on a timed map.
    let present_names: HashSet<&str> = present.iter().map(|(n, _)| n.as_str()).collect();
    world
        .v3
        .timed_realm_exiting
        .retain(|name, _| present_names.contains(name.as_str()));

    let mut notices: Vec<(String, String)> = Vec::new();
    let mut exits: Vec<(String, TimedRealmExitEvent)> = Vec::new();

    for (player_name, map_name) in present {
        let expires_at_ms = world.v3.timed_realm_expires_at(&player_name, &map_name);
        if now_ms >= expires_at_ms {
            let throttled = world
                .v3
                .timed_realm_exiting
                .get(&player_name)
                .is_some_and(|&sent_at| now_ms.saturating_sub(sent_at) < EXIT_THROTTLE_MS);
            if !throttled {
                world
                    .v3
                    .timed_realm_exiting
                    .insert(player_name.clone(), now_ms);
                exits.push((
                    player_name,
                    TimedRealmExitEvent {
                        from_map: map_name.clone(),
                        dest_map: TIMED_REALM_RETURN_MAP.to_string(),
                        dest_x: TIMED_REALM_RETURN_X,
                        dest_y: TIMED_REALM_RETURN_Y,
                        revive: true,
                        notice: xlqy3_shared::tr!(
                            "{}通行时间已到期，已自动送回杭州城。",
                            map_name
                        ),
                    },
                ));
            }
            continue;
        }
        let remaining_ms = expires_at_ms.saturating_sub(now_ms);
        let key = (player_name.clone(), expires_at_ms);
        let flags = world.v3.timed_realm_warnings.entry(key).or_insert(0);
        if remaining_ms <= WARN_ONE_MIN_MS && (*flags & WARN_BIT_ONE_MIN) == 0 {
            *flags |= WARN_BIT_ONE_MIN | WARN_BIT_FIVE_MIN;
            notices.push((
                player_name,
                xlqy3_shared::tr!(
                    "【{}】通行时间剩余不足 1 分钟，到期将自动送回杭州城，可随时在秘境卷轴中原地续时。",
                    map_name
                ),
            ));
        } else if remaining_ms <= WARN_FIVE_MIN_MS && (*flags & WARN_BIT_FIVE_MIN) == 0 {
            *flags |= WARN_BIT_FIVE_MIN;
            notices.push((
                player_name,
                xlqy3_shared::tr!(
                    "【{}】通行时间剩余不足 5 分钟，可随时打开秘境卷轴原地续时。",
                    map_name
                ),
            ));
        }
    }

    // Prune expired warning watermarks to prevent unbounded growth.
    world
        .v3
        .timed_realm_warnings
        .retain(|(_, exp), _| *exp > now_ms);

    for (name, text) in notices {
        world
            .mailboxes
            .messages
            .post(&name, xlqy3_shared::chat_channel::system_text(text));
    }
    for (name, event) in exits {
        world
            .mailboxes
            .remote_recall
            .post(&name, RemoteRecallSessionEvent::TimedRealmExit(event));
    }
}

/// Layer 2 (login / reconnect sanitization): relocate expired players out of
/// timed secret realms back to `杭州城 (7094, 7366)` BEFORE `register_online_player`.
pub(crate) fn sanitize_expired_timed_realm_on_login(
    world: &World,
    player: &mut PlayerState,
) -> Option<String> {
    let cfg = v3_config::current();
    let timed_maps = timed_realm_maps(cfg);
    if !timed_maps.contains(player.map.as_str()) {
        return None;
    }
    let now_ms = world.simulation_clock.unix_time_ms();
    let expires_at_ms = world.v3.timed_realm_expires_at(&player.name, &player.map);
    if expires_at_ms > now_ms {
        return None;
    }
    let from_map = player.map.clone();
    player.map = TIMED_REALM_RETURN_MAP.to_string();
    player.x = TIMED_REALM_RETURN_X;
    player.y = TIMED_REALM_RETURN_Y;
    player.pending_resource_action = None;
    crate::session::stand_after_enter_map(player);
    Some(xlqy3_shared::tr!(
        "{}通行时间已到期，已自动送回杭州城。",
        from_map
    ))
}

#[cfg(test)]
#[path = "timed_realm_tests.rs"]
mod tests;
