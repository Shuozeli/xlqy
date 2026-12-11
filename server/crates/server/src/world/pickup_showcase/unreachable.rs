use crate::world::{floor_item_view, World};
use anyhow::{ensure, Context, Result};
use xlqy3_shared::models::{EntityState, FloorItem, S2cMsg};

// The two-window browser proof deliberately keeps one shared item alive while
// it samples stop/start, source RandomMove, and two nearby-list refreshes.
// Keep this debug-only fixture stable on slow release/automation machines;
// production drops retain their source lifetime.
const DEBUG_E2E_ITEM_LIFE_TICKS: i32 = 600;

impl World {
    /// A real, disconnected source-map route: A must fail DoRun while B can
    /// collect the same public drop through the ordinary pickup transaction.
    pub(crate) fn arrange_debug_unreachable_pickup(
        &mut self,
        player_name: &str,
        peer_name: &str,
        batch: u32,
    ) -> Result<()> {
        ensure!(
            self.debug_simulation,
            "pickup showcase requires debug simulation"
        );
        ensure!(
            player_name.starts_with("Art")
                && peer_name.starts_with("Art")
                && player_name != peer_name
                && batch > 0,
            "only distinct owned art fixtures"
        );
        for name in [player_name, peer_name] {
            let player = self.online.get(name).context("fixture player is offline")?;
            ensure!(
                self.mailboxes.messages.is_open(name),
                "fixture player has no connection"
            );
            ensure!(
                !player.actor.dead
                    && matches!(
                        player.actor.entity_state,
                        EntityState::Stand | EntityState::MountedStand
                    )
                    && !player.motion.move_running
                    && !player.vending.on_sale
                    && player.effects.timers[crate::effects::TIMER_FIXUP] <= 0
                    && player.effects.timers[crate::effects::TIMER_FAINT] <= 0
                    && crate::movement::authoritative_speed(player) > 0,
                "fixture player must be standing and able to move"
            );
            ensure!(
                self.assistant_runtimes
                    .get(name)
                    .is_none_or(|runtime| runtime.phase == crate::assistant::Phase::Idle),
                "stop both assistants before arranging items"
            );
            ensure!(
                self.data.passability.is_passable(
                    &player.location.map,
                    player.location.x,
                    player.location.y,
                    player.is_mounted()
                ),
                "fixture player cell is blocked"
            );
        }
        let player = &self.online[player_name];
        let peer = &self.online[peer_name];
        ensure!(
            player.location.map == peer.location.map,
            "fixture players must share a map"
        );
        let dx = i64::from(player.location.x) - i64::from(peer.location.x);
        let dy = i64::from(player.location.y) - i64::from(peer.location.y);
        let distance_squared = dx * dx + 4 * dy * dy;
        ensure!(
            (201 * 201..401 * 401).contains(&distance_squared),
            "fixture drop must require A's source pickup chase"
        );
        // This is the exact source-grid planner called by plan_navigation.
        // Do not manufacture obstacles, move either actor, or invoke reject.
        ensure!(
            self.data
                .passability
                .find_source_path(
                    &player.location.map,
                    player.location.x,
                    player.location.y,
                    peer.location.x,
                    peer.location.y,
                    player.is_mounted(),
                )
                .is_none_or(|path| path.waypoints.is_empty()),
            "fixture route is reachable for A"
        );
        let prefix = format!("debug-pickup/{player_name}/unreachable/{peer_name}/");
        let prepared = FloorItem {
            id: format!("{prefix}{batch}/0"),
            item: self.data.items.new_slot("铁矿石", 2)?,
            x: peer.location.x,
            y: peer.location.y,
            owner: String::new(),
            protect_ticks: 0,
            life_ticks: DEBUG_E2E_ITEM_LIFE_TICKS,
        };
        let map = self
            .maps
            .get_mut(&player.location.map)
            .context("fixture map is not loaded")?;
        // Only a previous item from this exact two-player fixture may be
        // replaced. All validations above precede any world mutation.
        let removed: Vec<_> = map
            .floor_items
            .iter()
            .filter(|item| item.id.starts_with(&prefix) && item.owner.is_empty())
            .map(floor_item_view)
            .collect();
        map.floor_items
            .retain(|item| !(item.id.starts_with(&prefix) && item.owner.is_empty()));
        for item in removed {
            map.broadcast(S2cMsg::FloorItem {
                item,
                appeared: false,
            });
        }
        let item = floor_item_view(&prepared);
        map.floor_items.push(prepared);
        map.broadcast(S2cMsg::FloorItem {
            item,
            appeared: true,
        });
        Ok(())
    }
}
