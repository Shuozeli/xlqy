use bevy::prelude::*;

use super::semantics::UiEventQueue;
use crate::{apply_ui_event, ui, Actions};

/// Inject the UI clock into the pure model once per frame. Core reducers read
/// `UiModel::clock_ms` instead of the system time, so tests drive it directly.
pub fn advance_ui_clock(time: Res<Time<Real>>, mut model: ResMut<ui::UiRes>) {
    let now = time.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    if model.0.clock_ms != now {
        model.0.clock_ms = now;
    }
}

/// The one application-side drain for screen events. It is scheduled before
/// world keyboard and pointer input (see `GameUiPlugin`), so events emitted by
/// the previous egui pass always reach the reducer before this frame's world
/// input instead of in an unspecified order.
pub fn drain_ui_events(
    mut queue: ResMut<UiEventQueue>,
    mut model: ResMut<ui::UiRes>,
    mut actions: ResMut<Actions>,
) {
    for event in queue.0.drain(..) {
        apply_ui_event(&mut model.0, event, &mut actions);
    }
    // Source `BeginLogout` runs once a second while `m_LogoutTimer >= 0`.
    if model.0.pk.logout_countdown.is_some() {
        let tick = ui::UiEvent::Pk(xlqy_core::pk_mode::PkUiEvent::LogoutTick);
        apply_ui_event(&mut model.0, tick, &mut actions);
    }
}
