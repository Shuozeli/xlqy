//! Which character names are taken.
//!
//! Read from storage once at the start and kept in step by whoever creates,
//! deletes, restores or renames a character. A script that asks for a name
//! does not wait for storage, and two players cannot take one name at once.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;

#[derive(Debug, Default)]
pub(crate) struct CharacterNames {
    active: Arc<HashSet<String>>,
    /// How many deleted characters have each name.
    deleted: Arc<HashMap<String, u32>>,
    /// Every name that cannot be taken, upper and lower case alike. The name
    /// of a deleted character stays reserved.
    reserved: HashSet<String>,
}

fn folded(name: &str) -> String {
    name.to_ascii_lowercase()
}

impl CharacterNames {
    /// Read the names from storage (at the start; this waits).
    pub(crate) fn load(storage_url: &str) -> Result<Self> {
        let active = crate::db::active_character_names(storage_url)?;
        let deleted = crate::db::deleted_character_counts(storage_url)?;
        Ok(Self {
            reserved: active
                .iter()
                .chain(deleted.keys())
                .map(|name| folded(name))
                .collect(),
            active: Arc::new(active),
            deleted: Arc::new(deleted),
        })
    }

    pub(crate) fn active(&self) -> Arc<HashSet<String>> {
        Arc::clone(&self.active)
    }

    pub(crate) fn deleted(&self) -> Arc<HashMap<String, u32>> {
        Arc::clone(&self.deleted)
    }

    /// Take `name` for a character that is being created; false when it is
    /// taken.
    pub(crate) fn reserve(&mut self, name: &str) -> bool {
        self.reserved.insert(folded(name))
    }

    /// Give a reserved name back: its character was not created.
    pub(crate) fn release(&mut self, name: &str) {
        self.reserved.remove(&folded(name));
    }

    /// The character that reserved `name` exists now.
    pub(crate) fn created(&mut self, name: &str) {
        if !self.active.contains(name) {
            self.reserved.insert(folded(name));
            Arc::make_mut(&mut self.active).insert(name.to_owned());
        }
    }

    pub(crate) fn delete(&mut self, name: &str) {
        Arc::make_mut(&mut self.active).remove(name);
        *Arc::make_mut(&mut self.deleted)
            .entry(name.to_owned())
            .or_insert(0) += 1;
    }

    /// A task script brings `name` back. Storage does so only when exactly
    /// one deleted character has that name.
    pub(crate) fn restore(&mut self, name: &str) {
        if self.deleted.get(name) == Some(&1) {
            Arc::make_mut(&mut self.deleted).remove(name);
            Arc::make_mut(&mut self.active).insert(name.to_owned());
        }
    }

    /// Whether the character `old` may be called `new`.
    pub(crate) fn can_rename(&self, old: &str, new: &str) -> bool {
        old != new && (folded(old) == folded(new) || !self.reserved.contains(&folded(new)))
    }

    pub(crate) fn rename(&mut self, old: &str, new: &str) {
        self.reserved.remove(&folded(old));
        Arc::make_mut(&mut self.active).remove(old);
        self.created(new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(active: &[&str]) -> CharacterNames {
        let mut names = CharacterNames::default();
        for name in active {
            names.created(name);
        }
        names
    }

    #[test]
    fn a_name_is_taken_once_whatever_its_case() {
        // Arrange
        let mut names = names(&["Hero"]);

        // Act
        let taken = names.reserve("hero");
        let free = names.reserve("other");
        let again = names.reserve("Other");
        names.release("other");

        // Assert
        assert_eq!((taken, free, again), (false, true, false));
        assert!(names.reserve("OTHER"));
    }

    #[test]
    fn a_deleted_name_stays_reserved_and_comes_back_with_its_character() {
        // Arrange
        let mut names = names(&["甲", "乙"]);

        // Act
        names.delete("甲");
        let while_deleted = (names.active().contains("甲"), names.can_rename("乙", "甲"));
        names.restore("甲");

        // Assert
        assert_eq!(while_deleted, (false, false));
        assert!(names.active().contains("甲"));
        assert!(names.deleted().is_empty());
    }

    #[test]
    fn a_rename_frees_the_old_name() {
        // Arrange
        let mut names = names(&["甲", "乙", "Hero"]);

        // Act
        let taken = names.can_rename("甲", "乙");
        let own_case = names.can_rename("Hero", "HERO");
        names.rename("甲", "丙");

        // Assert
        assert_eq!((taken, own_case), (false, true));
        assert!(names.can_rename("乙", "甲"));
        assert!(!names.can_rename("乙", "丙"));
        assert!(!names.active().contains("甲"));
    }
}
