use crate::world::{floor_item_view, World};
use anyhow::{ensure, Context, Result};
use xlqy3_shared::models::{FloorItem, FloorItemView, S2cMsg};

/// The resource pair the assistant pickup fixtures arrange.
const PICKUP_RESOURCES: &[(&str, u16)] = &[("铁矿石", 2), ("孔雀石", 3)];
/// One 凡器 with a 分解.txt rule (孔雀石 5% else 兔毛).
const PICKUP_EQUIPMENT: &[(&str, u16)] = &[("金鳞刀", 1)];

impl World {
    #[cfg(test)]
    /// Arrange only source-backed ground items; never execute pickup or award
    /// inventory. Prefix ownership makes repeated isolated tests recoverable.
    pub(crate) fn arrange_debug_pickup(&mut self, player_name: &str, batch: u32) -> Result<()> {
        self.arrange_debug_pickup_layout(player_name, batch, false)
    }

    pub(crate) fn arrange_debug_pickup_layout(
        &mut self,
        player_name: &str,
        batch: u32,
        corner: bool,
    ) -> Result<()> {
        self.arrange_debug_pickup_layout_mode(player_name, batch, corner, false, PICKUP_RESOURCES)
    }

    /// One owned 凡器 floor item (金鳞刀, which has a 分解.txt rule) beside
    /// the fixture player, for the 自动回收 pickup browser test.
    pub(crate) fn arrange_debug_equipment_pickup(
        &mut self,
        player_name: &str,
        batch: u32,
    ) -> Result<()> {
        self.arrange_debug_pickup_layout_mode(player_name, batch, false, false, PICKUP_EQUIPMENT)
    }

    /// Insert a real source-backed floor item after the assistant has already
    /// cached a resource. Only the debug route can call this; the normal
    /// showcase continues to require an idle assistant.
    pub(crate) fn arrange_debug_pickup_late(
        &mut self,
        player_name: &str,
        batch: u32,
        corner: bool,
    ) -> Result<()> {
        self.arrange_debug_pickup_layout_mode(player_name, batch, corner, true, PICKUP_RESOURCES)
    }

    fn arrange_debug_pickup_layout_mode(
        &mut self,
        player_name: &str,
        batch: u32,
        corner: bool,
        late: bool,
        stock: &[(&str, u16)],
    ) -> Result<()> {
        ensure!(
            self.debug_simulation,
            "pickup showcase requires debug simulation"
        );
        ensure!(
            player_name.starts_with("Art") && batch > 0,
            "only owned art fixtures"
        );
        let player = self
            .online
            .get(player_name)
            .context("fixture player is offline")?;
        ensure!(!player.actor.dead, "fixture player is dead");
        if late {
            ensure!(
                self.assistant_runtimes
                    .get(player_name)
                    .is_some_and(|runtime| {
                        runtime.phase == crate::assistant::Phase::Pursuing
                            && runtime.target.as_ref().is_some_and(|target| {
                                matches!(
                                    target.activity,
                                    crate::assistant::ActivityKind::Gather
                                        | crate::assistant::ActivityKind::Mine
                                        | crate::assistant::ActivityKind::Skin
                                )
                            })
                    }),
                "late pickup showcase requires a pursued resource"
            );
        } else {
            ensure!(
                self.assistant_runtimes
                    .get(player_name)
                    .is_none_or(|runtime| runtime.phase == crate::assistant::Phase::Idle),
                "stop assistant before arranging items"
            );
        }
        let mut positions = Vec::new();
        for (dx, dy) in [(64, 0), (-64, 0), (0, 32), (0, -32), (64, 32), (-64, -32)] {
            let (Some(x), Some(y)) = (
                player.location.x.checked_add_signed(dx),
                player.location.y.checked_add_signed(dy),
            ) else {
                continue;
            };
            if self
                .data
                .passability
                .is_passable(&player.location.map, x, y, false)
            {
                positions.push((x, y));
            }
        }
        ensure!(
            positions.len() >= stock.len(),
            "not enough nearby passable fixture cells"
        );
        if corner {
            // Inside the old rectangle, outside source's weighted distance200.
            // The test must actually walk before sending a pickup request.
            let far = [(200, 100), (-200, 100), (-200, -100), (200, -100)]
                .into_iter()
                .find_map(|(dx, dy)| {
                    let x = player.location.x.checked_add_signed(dx)?;
                    let y = player.location.y.checked_add_signed(dy)?;
                    if !self.data.passability.is_passable(
                        &player.location.map,
                        x,
                        y,
                        player.is_mounted(),
                    ) {
                        return None;
                    }
                    let path = self.data.passability.find_source_path(
                        &player.location.map,
                        player.location.x,
                        player.location.y,
                        x,
                        y,
                        player.is_mounted(),
                    )?;
                    (!path.waypoints.is_empty()).then_some((x, y))
                });
            positions[0] = far.context("no reachable pickup corner fixture cell")?;
        }
        let prefix = format!("debug-pickup/{player_name}/");
        let prepared = stock
            .iter()
            .copied()
            .enumerate()
            .map(|(index, (name, quantity))| {
                Ok(FloorItem {
                    id: format!("{prefix}{batch}/{index}"),
                    item: self.data.items.new_slot(name, quantity)?,
                    x: positions[index].0,
                    y: positions[index].1,
                    owner: player_name.into(),
                    protect_ticks: 30,
                    life_ticks: 90,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let map = self
            .maps
            .get_mut(&player.location.map)
            .context("fixture map is not loaded")?;
        // All validation occurs before removal. Other actors' drops, NPCs,
        // player storage and the simulation clock are left untouched.
        // Source ProcessMapItem clears owner after 30 seconds, before expiry.
        // The reserved fixture ID still identifies which test created the drop.
        let belongs_to_fixture = |item: &FloorItem| {
            item.id.starts_with(&prefix)
                && (item.owner == player_name || (item.owner.is_empty() && item.protect_ticks <= 0))
        };
        let removed: Vec<FloorItemView> = map
            .floor_items
            .iter()
            .filter(|item| belongs_to_fixture(item))
            .map(floor_item_view)
            .collect();
        map.floor_items.retain(|item| !belongs_to_fixture(item));
        for item in removed {
            map.broadcast(S2cMsg::FloorItem {
                item,
                appeared: false,
            });
        }
        for item in prepared {
            let view = floor_item_view(&item);
            map.floor_items.push(item);
            map.broadcast(S2cMsg::FloorItem {
                item: view,
                appeared: true,
            });
        }
        Ok(())
    }
}
