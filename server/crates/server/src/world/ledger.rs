//! The world's side of the item ledger ([`crate::item_ledger`]): where the
//! steps of a character end.

use xlqy3_shared::item_ledger::{self, Cause};
use xlqy3_shared::models::PlayerState;

use super::World;

impl World {
    /// A piece of work ends: whatever it changed is due to the cause of now.
    /// Costs a few comparisons for each character it touched.
    pub(super) fn end_steps(&mut self) {
        let mut names = self.online.take_touched();
        let bags = self.v3.unsaved.players.iter();
        names.extend(bags.cloned());
        for name in names {
            self.online.end_step(&name, self.v3.bag_of(&name));
        }
    }

    /// What `player`, a working copy, changed since its last step is due to
    /// what the game did before; what comes now is due to `cause`. Returns
    /// the cause before, for [`item_ledger::resume`].
    pub(crate) fn because(
        &self,
        player: &mut PlayerState,
        cause: impl Into<Cause>,
    ) -> Option<Cause> {
        player.end_step(self.v3.bag_of(&player.name));
        item_ledger::now_because(cause)
    }

    /// The end of [`Self::because`]: `before` is the cause again.
    pub(crate) fn because_no_more(&self, player: &mut PlayerState, before: Option<Cause>) {
        player.end_step(self.v3.bag_of(&player.name));
        item_ledger::resume(before);
    }

    /// [`Self::because`] for the character `name` in the world.
    pub(crate) fn because_for(&mut self, name: &str, cause: impl Into<Cause>) -> Option<Cause> {
        self.online.end_step(name, self.v3.bag_of(name));
        item_ledger::now_because(cause)
    }

    /// [`Self::because_no_more`] for the character `name` in the world.
    pub(crate) fn because_no_more_for(&mut self, name: &str, before: Option<Cause>) {
        self.online.end_step(name, self.v3.bag_of(name));
        item_ledger::resume(before);
    }

    /// Everything `player`, a working copy, changed since its last step was
    /// due to `cause`.
    pub(crate) fn that_was(&self, player: &mut PlayerState, cause: impl Into<Cause>) {
        player.end_step_because(self.v3.bag_of(&player.name), cause);
    }
}
