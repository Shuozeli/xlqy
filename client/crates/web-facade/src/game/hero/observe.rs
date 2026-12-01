//! The hero follows the authoritative world: placement baselines, live
//! cooldowns, and a map change that ends every touch intent.

use crate::WebClient;

impl WebClient {
    /// A frame started a placement baseline (first world, EnterMap).
    pub(crate) fn hero_expect_placement(&mut self) {
        self.game.hero.placement_revision = self.game.hero.placement_revision.wrapping_add(1);
    }

    /// After a world frame (`observe_world`).
    pub(crate) fn hero_observe_world(&mut self) {
        let Some(world) = self.store.world() else {
            return;
        };
        let hero = &mut self.game.hero;
        let map_changed = hero.walker.last_map != world.char.map;
        let revision = hero.placement_revision;
        if xlqy_movement::apply_placement(&mut hero.walker, world, revision) {
            hero.shown = hero.walker.pos;
            hero.path_request = None;
            if map_changed {
                hero.stick = None;
                hero.intent = None;
                hero.locked_target = None;
            }
        }
        hero.clock.observe_skills(&world.skills, self.now_ms);
    }
}
