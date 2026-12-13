//! The complete `S2cAfkStatus` of one character.

use xlqy3_shared::afk::AfkStatus;
use xlqy3_shared::models::PlayerState;

use crate::world::World;

/// Build the status (result/message left for the caller).
pub(crate) fn build(player: &PlayerState, world: &World) -> AfkStatus {
    let today = crate::rewards::session::today(world);
    let (free_left, extra_left) = super::offline::allowance_left(player, today);
    let offline = &player.afk.offline;
    let rate = offline
        .rate
        .clone()
        .filter(|_| offline.since_unix_ms != 0)
        .unwrap_or_else(|| super::offline::efficiency(&offline.samples, today));
    AfkStatus {
        cycle_done_today: crate::rewards::cycle_done_today(player, today),
        cycle_max: crate::rewards::CYCLE_MAX,
        commission_day: today,
        commissions: super::commissions::views(player, world.afk.daily.as_ref(), today),
        offline_enabled: offline.enabled,
        offline_rate: rate,
        offline_free_left_secs: free_left,
        offline_extra_available_secs: extra_left,
        offline_percent: super::offline::OFFLINE_PERCENT as u8,
        daily: world
            .afk
            .daily
            .as_ref()
            .map(|catalogue| super::daily::view(player, catalogue, today)),
        last_report: offline.last_report.clone(),
        ..AfkStatus::default()
    }
}
