//! A title won while others are watching.

use xlqy3_shared::models::{PlayerState, S2cMsg};
use xlqy3_shared::v3::titles::TitleUnlockOutcome;

use super::World;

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
}
