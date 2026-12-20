//! O(1) lookup indices for [`super::MapInstance::npcs`].
//!
//! `MapInstance::npcs` remains a `Vec<NpcInstance>` for compact cache-friendly
//! iteration and legacy test compatibility. Maintaining parallel hash indices
//! eliminates linear scans in `find_npc`, `find_npc_mut`, `take_owned_pet`,
//! `take_owned_summon`, and owned-pet/summon recovery while self-healing if a
//! unit test mutates `map.npcs` directly.

use std::collections::HashMap;

use xlqy3_shared::models::EntityKind;

use super::NpcInstance;

#[derive(Debug, Default)]
pub(crate) struct NpcIndex {
    by_id: HashMap<String, usize>,
    pet_by_owner: HashMap<String, Vec<usize>>,
    summon_by_owner: HashMap<String, Vec<usize>>,
    indexed_len: usize,
}

impl NpcIndex {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub(crate) fn is_dirty(&self, npcs_len: usize) -> bool {
        self.indexed_len != npcs_len
    }

    pub(crate) fn rebuild(&mut self, npcs: &[NpcInstance]) {
        self.by_id.clear();
        self.pet_by_owner.clear();
        self.summon_by_owner.clear();
        self.by_id.reserve(npcs.len());
        for (index, npc) in npcs.iter().enumerate() {
            self.insert_entry(index, npc);
        }
        self.indexed_len = npcs.len();
    }

    pub(crate) fn on_push(&mut self, index: usize, npc: &NpcInstance, npcs: &[NpcInstance]) {
        if self.indexed_len != index {
            self.rebuild(npcs);
            return;
        }
        self.insert_entry(index, npc);
        self.indexed_len = npcs.len();
    }

    pub(crate) fn on_swap_remove(
        &mut self,
        index: usize,
        removed: &NpcInstance,
        npcs: &[NpcInstance],
    ) {
        if self.indexed_len != npcs.len() + 1 {
            self.rebuild(npcs);
            return;
        }
        self.remove_entry(index, removed);
        let old_tail = npcs.len();
        if let Some(moved) = npcs.get(index) {
            self.remove_entry(old_tail, moved);
            self.insert_entry(index, moved);
        }
        self.indexed_len = npcs.len();
    }

    pub(crate) fn find_id(&self, npcs: &[NpcInstance], id: &str) -> Option<usize> {
        if let Some(&index) = self.by_id.get(id) {
            if npcs.get(index).is_some_and(|npc| npc.id == id) {
                return Some(index);
            }
        }
        if self.indexed_len == npcs.len() {
            return None;
        }
        npcs.iter().position(|npc| npc.id == id)
    }

    pub(crate) fn find_id_mut(&mut self, npcs: &[NpcInstance], id: &str) -> Option<usize> {
        if let Some(&index) = self.by_id.get(id) {
            if npcs.get(index).is_some_and(|npc| npc.id == id) {
                return Some(index);
            }
        }
        if self.indexed_len == npcs.len() {
            return None;
        }
        self.rebuild(npcs);
        self.by_id
            .get(id)
            .copied()
            .filter(|&index| npcs.get(index).is_some_and(|npc| npc.id == id))
    }

    pub(crate) fn find_pet_matching(
        &self,
        npcs: &[NpcInstance],
        owner_name: &str,
        mut pred: impl FnMut(&NpcInstance) -> bool,
    ) -> Option<usize> {
        if self.indexed_len == npcs.len() {
            let indices = self.pet_by_owner.get(owner_name)?;
            return indices.iter().copied().find(|&index| {
                npcs.get(index).is_some_and(|npc| {
                    npc.entity_kind == EntityKind::Pet
                        && npc.owner_name == owner_name
                        && pred(npc)
                })
            });
        }
        npcs.iter().position(|npc| {
            npc.entity_kind == EntityKind::Pet && npc.owner_name == owner_name && pred(npc)
        })
    }

    pub(crate) fn find_pet_mut_matching(
        &mut self,
        npcs: &[NpcInstance],
        owner_name: &str,
        mut pred: impl FnMut(&NpcInstance) -> bool,
    ) -> Option<usize> {
        if self.indexed_len != npcs.len() {
            self.rebuild(npcs);
        }
        let indices = self.pet_by_owner.get(owner_name)?;
        indices.iter().copied().find(|&index| {
            npcs.get(index).is_some_and(|npc| {
                npc.entity_kind == EntityKind::Pet && npc.owner_name == owner_name && pred(npc)
            })
        })
    }

    pub(crate) fn find_pet_mut(&mut self, npcs: &[NpcInstance], owner_name: &str) -> Option<usize> {
        self.find_pet_mut_matching(npcs, owner_name, |_| true)
    }

    pub(crate) fn summon_indices_mut(&mut self, npcs: &[NpcInstance], owner_name: &str) -> Vec<usize> {
        if self.indexed_len != npcs.len() {
            self.rebuild(npcs);
        }
        self.summon_by_owner
            .get(owner_name)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn find_summon_mut(
        &mut self,
        npcs: &[NpcInstance],
        owner_name: &str,
    ) -> Option<usize> {
        if self.indexed_len != npcs.len() {
            self.rebuild(npcs);
        }
        let indices = self.summon_by_owner.get(owner_name)?;
        indices.iter().copied().find(|&index| {
            npcs.get(index)
                .is_some_and(|npc| npc.entity_kind == EntityKind::Summon && npc.owner_name == owner_name)
        })
    }

    pub(crate) fn rename_owner(&mut self, old_name: &str, new_name: &str) {
        if let Some(indices) = self.pet_by_owner.remove(old_name) {
            self.pet_by_owner
                .entry(new_name.to_string())
                .or_default()
                .extend(indices);
        }
        if let Some(indices) = self.summon_by_owner.remove(old_name) {
            self.summon_by_owner
                .entry(new_name.to_string())
                .or_default()
                .extend(indices);
        }
    }

    fn insert_entry(&mut self, index: usize, npc: &NpcInstance) {
        self.by_id.insert(npc.id.clone(), index);
        if !npc.owner_name.is_empty() {
            match npc.entity_kind {
                EntityKind::Pet => {
                    let list = self.pet_by_owner.entry(npc.owner_name.clone()).or_default();
                    if !list.contains(&index) {
                        list.push(index);
                    }
                }
                EntityKind::Summon => {
                    let list = self
                        .summon_by_owner
                        .entry(npc.owner_name.clone())
                        .or_default();
                    if !list.contains(&index) {
                        list.push(index);
                    }
                }
                _ => {}
            }
        }
    }

    fn remove_entry(&mut self, index: usize, npc: &NpcInstance) {
        if self.by_id.get(&npc.id).copied() == Some(index) {
            self.by_id.remove(&npc.id);
        }
        if !npc.owner_name.is_empty() {
            let map = match npc.entity_kind {
                EntityKind::Pet => Some(&mut self.pet_by_owner),
                EntityKind::Summon => Some(&mut self.summon_by_owner),
                _ => None,
            };
            if let Some(map) = map {
                let empty = if let Some(list) = map.get_mut(&npc.owner_name) {
                    list.retain(|&i| i != index);
                    list.is_empty()
                } else {
                    false
                };
                if empty {
                    map.remove(&npc.owner_name);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{source_instance, MapInstance};
    use xlqy3_shared::models::{EntityInteraction, NpcSpawnProvenance, NpcTemplate};

    fn make_npc(id: &str, kind: EntityKind, owner: &str) -> NpcInstance {
        let mut template = NpcTemplate::default();
        template.entity_kind = kind;
        template.name = id.to_string();
        template.life_max = 100;
        let mut npc = source_instance(
            template,
            id,
            kind,
            "",
            0,
            EntityInteraction::Unspecified,
            0,
            0,
            0,
            false,
            100,
            100,
            NpcSpawnProvenance::default(),
        );
        npc.id = id.to_string();
        npc.owner_name = owner.to_string();
        npc
    }

    #[test]
    fn push_swap_remove_and_find_stay_consistent() {
        let mut map = MapInstance::new("test-map".to_string());
        map.push_npc(make_npc("npc-a", EntityKind::Enemy, ""));
        map.push_npc(make_npc("pet-1", EntityKind::Pet, "alice"));
        map.push_npc(make_npc("summon-1", EntityKind::Summon, "bob"));
        map.push_npc(make_npc("npc-b", EntityKind::Enemy, ""));

        assert_eq!(map.find_npc("npc-a").map(|n| n.id.as_str()), Some("npc-a"));
        assert_eq!(map.find_npc("npc-b").map(|n| n.id.as_str()), Some("npc-b"));
        assert!(map.find_npc("missing").is_none());

        // Swap-remove middle element (pet-1 -> npc-b moves into slot 1).
        let taken = map.take_owned_pet("alice").expect("alice pet");
        assert_eq!(taken.id, "pet-1");
        assert!(map.take_owned_pet("alice").is_none());
        assert_eq!(map.find_npc("npc-b").map(|n| n.id.as_str()), Some("npc-b"));
        assert_eq!(
            map.find_npc("summon-1").map(|n| n.id.as_str()),
            Some("summon-1")
        );

        let taken_summon = map.take_owned_summon("bob").expect("bob summon");
        assert_eq!(taken_summon.id, "summon-1");
        assert!(map.take_owned_summon("bob").is_none());
    }

    #[test]
    fn self_heals_after_raw_npcs_push() {
        let mut map = MapInstance::new("test-map".to_string());
        map.npcs.push(make_npc("raw-npc", EntityKind::Enemy, ""));
        map.npcs.push(make_npc("raw-pet", EntityKind::Pet, "carol"));

        assert_eq!(
            map.find_npc("raw-npc").map(|n| n.id.as_str()),
            Some("raw-npc")
        );
        assert!(map.find_npc_mut("raw-npc").is_some());
        assert_eq!(
            map.take_owned_pet("carol").map(|n| n.id),
            Some("raw-pet".to_string())
        );
    }
}
