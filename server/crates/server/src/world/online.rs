//! The online characters, with a change number for each.
//!
//! A session keeps a copy of its character and takes the world's before every
//! turn. A character is large, and most turns of a busy map (another player
//! moved, a monster was hit) do not touch it, so the session copies it only
//! when its change number is another one than at the last copy. Reading works
//! as on the map; every way to change a character goes through here.

use std::collections::HashMap;
use std::ops::Deref;

use xlqy3_shared::models::PlayerState;

use crate::item_ledger::Bag;

#[derive(Debug, Default)]
pub struct OnlinePlayers {
    players: HashMap<String, PlayerState>,
    changes: HashMap<String, u64>,
    last_change: u64,
    /// Whom somebody may have changed since [`Self::take_touched`].
    touched: Vec<String>,
}

impl OnlinePlayers {
    /// The number of `name`'s last change, never used twice; `None` when the
    /// character is not online.
    pub(crate) fn change(&self, name: &str) -> Option<u64> {
        self.changes.get(name).copied()
    }

    pub fn insert(&mut self, name: String, player: PlayerState) -> Option<PlayerState> {
        self.changed(&name);
        self.players.insert(name, player)
    }

    pub fn remove(&mut self, name: &str) -> Option<PlayerState> {
        self.changes.remove(name);
        self.players.remove(name)
    }

    /// `name`'s character, to change it.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut PlayerState> {
        if self.players.contains_key(name) {
            self.changed(name);
        }
        self.players.get_mut(name)
    }

    /// Every character, to change them.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut PlayerState> {
        self.touched.clear();
        for (name, change) in &mut self.changes {
            self.last_change += 1;
            *change = self.last_change;
            self.touched.push(name.clone());
        }
        self.players.values_mut()
    }

    /// The characters that may be different since the last call.
    pub(crate) fn take_touched(&mut self) -> Vec<String> {
        std::mem::take(&mut self.touched)
    }

    /// End a step of the item ledger for `name`, whose 3.0 bag is `bag`.
    /// Its session takes the noted step with the next copy.
    pub(crate) fn end_step(&mut self, name: &str, bag: Option<&Bag>) {
        let noted = self
            .players
            .get_mut(name)
            .is_some_and(|player| player.end_step(bag));
        if noted {
            self.renumber(name);
        }
    }

    fn changed(&mut self, name: &str) {
        if !self.touched.iter().any(|touched| touched == name) {
            self.touched.push(name.to_owned());
        }
        self.renumber(name);
    }

    fn renumber(&mut self, name: &str) {
        self.last_change += 1;
        match self.changes.get_mut(name) {
            Some(change) => *change = self.last_change,
            None => {
                self.changes.insert(name.to_owned(), self.last_change);
            }
        }
    }
}

impl Deref for OnlinePlayers {
    type Target = HashMap<String, PlayerState>;

    fn deref(&self) -> &Self::Target {
        &self.players
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_to_change_a_character_gives_it_a_new_number() {
        // Arrange
        let mut online = OnlinePlayers::default();
        online.insert("甲".into(), PlayerState::default());
        online.insert("乙".into(), PlayerState::default());
        let mut numbers = vec![online.change("甲")];

        // Act
        online.get_mut("甲").unwrap().gold = 1;
        numbers.push(online.change("甲"));
        online.values_mut().for_each(|player| player.gold += 1);
        numbers.push(online.change("甲"));
        online.insert("甲".into(), PlayerState::default());
        numbers.push(online.change("甲"));
        online.remove("甲");
        let gone = online.change("甲");
        online.insert("甲".into(), PlayerState::default());
        numbers.push(online.change("甲"));

        // Assert
        assert_eq!(gone, None);
        assert!(numbers.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn reading_a_character_or_changing_another_keeps_its_number() {
        // Arrange
        let mut online = OnlinePlayers::default();
        online.insert("甲".into(), PlayerState::default());
        online.insert("乙".into(), PlayerState::default());
        let before = online.change("甲");

        // Act
        let read = (online["甲"].gold, online.values().count());
        online.get_mut("乙").unwrap().gold = 5;
        online.get_mut("nobody");

        // Assert
        assert_eq!(read.1, 2);
        assert_eq!(online.change("甲"), before);
    }
}
