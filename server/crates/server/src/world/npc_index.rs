//! O(1) lookup indices for [`super::MapInstance::npcs`], backed by
//! [`engine_space::index::SlotIndex`].

use engine_space::index::SlotIndex;
use xlqy3_shared::models::EntityKind;

use super::NpcInstance;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum OwnedNpcKey {
    Pet(String),
    Summon(String),
}

fn npc_id(npc: &NpcInstance) -> String {
    npc.id.clone()
}

fn npc_group(npc: &NpcInstance) -> Option<OwnedNpcKey> {
    if npc.owner_name.is_empty() {
        return None;
    }
    match npc.entity_kind {
        EntityKind::Pet => Some(OwnedNpcKey::Pet(npc.owner_name.clone())),
        EntityKind::Summon => Some(OwnedNpcKey::Summon(npc.owner_name.clone())),
        _ => None,
    }
}

#[derive(Debug, Default)]
pub(crate) struct NpcIndex {
    inner: SlotIndex<String, OwnedNpcKey>,
}

impl NpcIndex {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub(crate) fn is_dirty(&self, npcs_len: usize) -> bool {
        self.inner.is_dirty(npcs_len)
    }

    pub(crate) fn rebuild(&mut self, npcs: &[NpcInstance]) {
        self.inner.rebuild(npcs, npc_id, npc_group);
    }

    pub(crate) fn on_push(&mut self, index: usize, npc: &NpcInstance, npcs: &[NpcInstance]) {
        self.inner.on_push(index, npc, npcs, npc_id, npc_group);
    }

    pub(crate) fn on_swap_remove(
        &mut self,
        index: usize,
        removed: &NpcInstance,
        npcs: &[NpcInstance],
    ) {
        self.inner
            .on_swap_remove(index, removed, npcs, npc_id, npc_group);
    }

    pub(crate) fn find_id(&self, npcs: &[NpcInstance], id: &str) -> Option<usize> {
        self.inner.find_id(npcs, id, |npc, target| npc.id == target)
    }

    pub(crate) fn find_id_mut(&mut self, npcs: &[NpcInstance], id: &str) -> Option<usize> {
        self.inner
            .find_id_mut(npcs, id, npc_id, npc_group, |npc, target| npc.id == target)
    }

    pub(crate) fn find_pet_matching(
        &self,
        npcs: &[NpcInstance],
        owner_name: &str,
        mut pred: impl FnMut(&NpcInstance) -> bool,
    ) -> Option<usize> {
        let key = OwnedNpcKey::Pet(owner_name.to_string());
        if let Some(indices) = self.inner.group_indices(npcs.len(), &key) {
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

    /// Whether `pred` holds for a pet or summon of `owner_name`.
    pub(crate) fn any_companion(
        &self,
        npcs: &[NpcInstance],
        owner_name: &str,
        pred: impl Fn(&NpcInstance) -> bool,
    ) -> bool {
        let owned = |npc: &NpcInstance| {
            npc.owner_name == owner_name
                && matches!(npc.entity_kind, EntityKind::Pet | EntityKind::Summon)
                && pred(npc)
        };
        let keys = [
            OwnedNpcKey::Pet(owner_name.to_string()),
            OwnedNpcKey::Summon(owner_name.to_string()),
        ];
        keys.iter()
            .any(|key| match self.inner.group_indices(npcs.len(), key) {
                Some(slots) => slots
                    .iter()
                    .any(|&slot| npcs.get(slot).is_some_and(owned)),
                None => npcs.iter().any(owned),
            })
    }

    pub(crate) fn find_pet_mut_matching(
        &mut self,
        npcs: &[NpcInstance],
        owner_name: &str,
        mut pred: impl FnMut(&NpcInstance) -> bool,
    ) -> Option<usize> {
        let key = OwnedNpcKey::Pet(owner_name.to_string());
        let indices = self
            .inner
            .group_indices_mut(npcs, &key, npc_id, npc_group);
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
        let key = OwnedNpcKey::Summon(owner_name.to_string());
        self.inner
            .group_indices_mut(npcs, &key, npc_id, npc_group)
            .to_vec()
    }

    pub(crate) fn find_summon_mut(
        &mut self,
        npcs: &[NpcInstance],
        owner_name: &str,
    ) -> Option<usize> {
        let key = OwnedNpcKey::Summon(owner_name.to_string());
        let indices = self
            .inner
            .group_indices_mut(npcs, &key, npc_id, npc_group);
        indices.iter().copied().find(|&index| {
            npcs.get(index)
                .is_some_and(|npc| npc.entity_kind == EntityKind::Summon && npc.owner_name == owner_name)
        })
    }

    pub(crate) fn rename_owner(&mut self, _old_name: &str, _new_name: &str) {
        // Rare character rename: clear so the next lookup self-heals from `npcs`.
        self.inner = SlotIndex::new();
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
