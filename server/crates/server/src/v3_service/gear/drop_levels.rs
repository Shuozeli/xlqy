//! What the monsters of a map with a highest level leave
//! (`drop_level_groups` of `map_policy.json`). 3.0's own drop asks for a
//! piece that fits ([`Wearer::hunting_on`]); the original drop tables name
//! theirs, so one above the limit becomes the piece of the same place,
//! profession and gender below it. How often something falls, and how good it
//! is, stays as it was.

use super::*;

fn highest_on(map_key: &str) -> Option<u16> {
    let policy = &v3_config::current().map_policy;
    policy.highest_drop_level(map_key)
}

impl Wearer {
    /// The same person as far as the monsters of this map care: one of a map
    /// with a limit leaves what fits that level at most.
    pub(in crate::v3_service) fn hunting_on(self, map_key: &str) -> Self {
        self.up_to(highest_on(map_key))
    }

    fn up_to(mut self, highest: Option<u16>) -> Self {
        self.level = highest.map_or(self.level, |highest| self.level.min(highest));
        self
    }
}

impl GearTable {
    /// The best piece up to this level that takes the place of an item of
    /// this kind, profession and gender.
    fn below(&self, highest: u16, kind: u8, profession: i32, gender: i32) -> Option<&Piece> {
        let place = PLACE_KINDS.iter().position(|own| *own == kind)? as u8;
        self.pieces
            .iter()
            .filter(|piece| piece.place == place && piece.level <= highest)
            .filter(|piece| piece.profession == 0 || piece.profession == profession)
            .filter(|piece| piece.gender == 0 || piece.gender == gender)
            .max_by_key(|piece| piece.level)
    }

    /// Whether everybody finds a piece for every place up to this level.
    fn has_all_up_to(&self, highest: u16) -> bool {
        let mut everybody = (1..=3).flat_map(|profession| [(profession, 1), (profession, 2)]);
        everybody.all(|(profession, gender)| {
            let found = |kind: &u8| self.below(highest, *kind, profession, gender).is_some();
            PLACE_KINDS.iter().all(found)
        })
    }

    /// `name`, or what falls instead of it where nothing above `highest` does.
    fn instead_of<'a>(
        &'a self,
        items: &ItemCatalogue,
        highest: Option<u16>,
        name: &'a str,
    ) -> &'a str {
        let piece = highest.and_then(|highest| {
            let item = items.definition(name)?;
            let (kind, wanted) = (item.kind.source_id, &item.requirements);
            match wanted.level > i32::from(highest) {
                true => self.below(highest, kind, wanted.profession, wanted.gender),
                false => None,
            }
        });
        piece.map_or(name, |piece| &piece.name)
    }
}

impl V3RuntimeService {
    /// What falls on this map when the original drop table names `name`.
    pub(crate) fn original_drop<'a>(
        &'a self,
        items: &ItemCatalogue,
        map_key: &str,
        name: &'a str,
    ) -> &'a str {
        self.gear.instead_of(items, highest_on(map_key), name)
    }

    /// At the start: refuse a limit below which some place has no piece, and
    /// name the maps no group knows; those have no limit.
    pub(crate) fn check_drop_levels<'a>(
        &self,
        public_maps: impl Iterator<Item = &'a str>,
    ) -> Result<(), String> {
        let policy = &v3_config::current().map_policy;
        for group in &policy.drop_level_groups {
            let limit = group.highest_level;
            if limit.is_some_and(|highest| !self.gear.has_all_up_to(highest)) {
                let id = &group.id;
                return Err(format!(
                    "some place has no equipment up to {limit:?} (group {id})"
                ));
            }
        }
        let (ungrouped, unknown) = policy.compare_drop_level_groups(public_maps);
        if !ungrouped.is_empty() {
            tracing::error!(maps = ?ungrouped, "in no drop level group: equipment of any level falls there");
        }
        if !unknown.is_empty() {
            tracing::error!(maps = ?unknown, "the drop level groups name maps that do not exist");
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "drop_levels_tests.rs"]
mod tests;
