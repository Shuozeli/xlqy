//! The complete `S2cAfkStatus` of one character.

use xlqy3_shared::afk::AfkStatus;
use xlqy3_shared::models::PlayerState;

use crate::world::World;

/// Build the status (result/message left for the caller). The 离线挂机 fields
/// stay zero: 3.0 has none.
pub(crate) fn build(player: &PlayerState, world: &World) -> AfkStatus {
    let today = crate::rewards::session::today(world);
    let daily = world.afk.daily.as_ref().map(|catalogue| xlqy3_shared::afk::DailyTasksView {
        trade_days: world.trading.unlock_daily_days,
        ..super::daily::view(player, catalogue, today)
    });
    AfkStatus {
        cycle_done_today: crate::rewards::cycle_done_today(player, today),
        cycle_max: crate::rewards::CYCLE_MAX,
        commission_day: today,
        commissions: super::commissions::views(player, world.afk.daily.as_ref(), today),
        daily,
        ..AfkStatus::default()
    }
}
