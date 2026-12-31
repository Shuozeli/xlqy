//! The admin tool changed what a character has. Its client and everybody
//! near it see that at once, as after the character's own commands.

use xlqy3_shared::mailbox::MailboxResult;
use xlqy3_shared::models::PlayerState;

use super::{
    attr_update_with, clear_basic_attack, inventory_update, mount_appearance, state_update_with,
    PlayerStatePublication,
};
use crate::world::{LaterStep, World};

/// Which parts of the character are different.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    /// Anything it carries but does not wear.
    pub inventory: bool,
    /// What it wears.
    pub equipment: bool,
    pub mailbox: bool,
    /// The 3.0 bag.
    pub record: bool,
}

/// What follows from the change for the character itself: other equipment
/// gives other attributes. `player` is the changed copy, not in the world
/// yet; `before` is how it was.
pub(crate) fn settle(
    world: &World,
    before: &PlayerState,
    player: &mut PlayerState,
    changed: Changed,
) {
    if !changed.equipment {
        return;
    }
    let data = &world.data;
    let today = crate::inventory::source_local_day_at(world.simulation_clock.unix_time_ms());
    crate::equipment::recalculate_player(player, &data.items, today);
    crate::effects::clamp_player_resources(player, &data.skills);
    data.mounts.synchronize_player(player);
    if before.is_mounted() && !player.is_mounted() {
        crate::movement::reset_run(player);
        clear_basic_attack(player);
    }
}

/// Tell the client and everybody near. `World::online` has the changed
/// character already; `before` is how it was.
pub(crate) fn publish(world: &mut World, before: &PlayerState, changed: Changed) {
    let name = before.name.as_str();
    let data = std::sync::Arc::clone(&world.data);
    let Some(player) = world.online.get(name).cloned() else {
        return;
    };
    if changed.equipment {
        PlayerStatePublication {
            player: player.clone(),
        }
        .publish_in(before, world);
    }
    let messages = &world.mailboxes.messages;
    if changed.inventory || changed.equipment {
        messages.post(name, inventory_update(&player));
    }
    if changed.equipment {
        messages.post(name, mount_appearance(&player, &data));
        messages.post(name, attr_update_with(&player, &data));
        messages.post(name, state_update_with(&player, &data));
    }
    if changed.mailbox {
        let frame = crate::mailbox::status_frame(&player, MailboxResult::Ok, String::new());
        world.mailboxes.later.post(name, LaterStep::Frame(frame));
    }
    if changed.record || changed.equipment {
        world.mailboxes.later.post(name, LaterStep::V3Changed);
    }
}
