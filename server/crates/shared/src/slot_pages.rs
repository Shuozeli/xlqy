//! Fixed visual indices. Shared owns the directory, each populated page owns
//! its own copy-on-write allocation. Empty pages need no ItemSlot storage.
use crate::{
    models::{Inventory, ItemSlot},
    shared_part::Shared,
};
use serde::{ser::SerializeSeq, Deserialize, Deserializer, Serialize, Serializer};
use std::{
    ops::{Index, IndexMut},
    sync::Arc,
};
const WIDTH: usize = Inventory::BAG_PAGE_SLOTS;
type Cell = Option<ItemSlot>;
type Page = Option<Arc<Vec<Cell>>>;

#[derive(Default, Clone, Debug)]
pub struct SlotPages {
    len: usize,
    pages: Vec<Page>,
}

fn writable(page: &mut Page, len: usize) -> &mut Vec<Cell> {
    Arc::make_mut(page.get_or_insert_with(|| Arc::new(vec![None; len])))
}

impl SlotPages {
    pub fn empty(len: usize) -> Self {
        Self {
            len,
            pages: vec![None; len.div_ceil(WIDTH)],
        }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn contains(&self, v: &Cell) -> bool {
        self.iter().any(|c| c == v)
    }
    pub fn items_mut(&mut self) -> impl Iterator<Item = &mut ItemSlot> {
        self.pages
            .iter_mut()
            .flatten()
            .flat_map(|p| Arc::make_mut(p).iter_mut().flatten())
    }
    pub fn get(&self, i: usize) -> Option<&Cell> {
        (i < self.len).then(|| &self[i])
    }
    pub fn get_mut(&mut self, i: usize) -> Option<&mut Cell> {
        (i < self.len).then(|| &mut self[i])
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Cell> + DoubleEndedIterator + Clone {
        (0..self.len).map(|i| &self[i])
    }
    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Cell> {
        let len = self.len;
        self.pages
            .iter_mut()
            .enumerate()
            .flat_map(move |(p, page)| writable(page, WIDTH.min(len - p * WIDTH)).iter_mut())
    }
    pub fn items(&self) -> impl Iterator<Item = &ItemSlot> {
        self.pages.iter().flatten().flat_map(|p| p.iter().flatten())
    }
    pub fn occupied(&self) -> impl DoubleEndedIterator<Item = (usize, &ItemSlot)> {
        self.pages
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((i, p.as_ref()?)))
            .flat_map(|(i, p)| {
                p.iter()
                    .enumerate()
                    .filter_map(move |(j, v)| Some((i * WIDTH + j, v.as_ref()?)))
            })
    }
    /// Visit only matching occupied cells. A mutable scan of *all* cells
    /// would materialize holes and detach every shared page.
    pub fn matching_mut(
        &mut self,
        predicate: impl Fn(&ItemSlot) -> bool,
    ) -> impl Iterator<Item = &mut Cell> {
        self.pages
            .iter_mut()
            .flatten()
            .filter_map(move |page| {
                let mask = page.iter().enumerate().fold(0u64, |bits, (i, v)| {
                    bits | (u64::from(v.as_ref().is_some_and(&predicate)) << i)
                });
                (mask != 0).then(|| (mask, Arc::make_mut(page)))
            })
            .flat_map(|(mask, page)| {
                page.iter_mut()
                    .enumerate()
                    .filter_map(move |(i, v)| (mask & (1 << i) != 0).then_some(v))
            })
    }
    pub fn edit_where(
        &mut self,
        predicate: impl Fn(&ItemSlot) -> bool,
        change: impl FnMut(&mut Cell),
    ) {
        self.matching_mut(predicate).for_each(change);
    }
    pub fn release_empty_pages(&mut self) {
        for page in &mut self.pages {
            if page.as_ref().is_some_and(|p| p.iter().all(Option::is_none)) {
                *page = None;
            }
        }
    }
    pub fn changed_indices<'a>(&'a self, old: &'a Self) -> impl Iterator<Item = usize> + 'a {
        let shared_len = self.len.min(old.len);
        self.pages
            .iter()
            .zip(&old.pages)
            .enumerate()
            .filter(|(_, pair)| match pair {
                (None, None) => false,
                (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
                _ => true,
            })
            .flat_map(move |(p, _)| p * WIDTH..shared_len.min((p + 1) * WIDTH))
            .filter(move |&i| self[i] != old[i])
            .chain((shared_len..self.len.max(old.len)).filter(move |&i| {
                self.get(i)
                    .or_else(|| old.get(i))
                    .is_some_and(Option::is_some)
            }))
    }
    pub fn to_vec(&self) -> Vec<Cell> {
        self.iter().cloned().collect()
    }
    pub fn resize(&mut self, len: usize, value: Cell) {
        let old = self.len;
        if old == len {
            return;
        }
        self.pages.resize(len.div_ceil(WIDTH), None);
        let p = old.min(len) / WIDTH;
        if let Some(Some(page)) = self.pages.get_mut(p) {
            let size = WIDTH.min(len - p * WIDTH);
            if page.len() != size {
                Arc::make_mut(page).resize(size, None);
            }
        }
        self.len = len;
        if value.is_some() {
            for i in old..len {
                self[i] = value.clone()
            }
        }
    }
    pub fn truncate(&mut self, len: usize) {
        self.resize(self.len.min(len), None);
    }
    pub fn fill(&mut self, value: Cell) {
        if value.is_none() {
            self.pages.fill(None)
        } else {
            for slot in self.iter_mut() {
                *slot = value.clone();
            }
        }
    }
    pub fn swap(&mut self, a: usize, b: usize) {
        assert!(a < self.len && b < self.len);
        if a != b {
            let v = self[a].take();
            self[a] = std::mem::replace(&mut self[b], v);
        }
    }
}
impl Shared<SlotPages> {
    /// Reclaim newly vacated pages at the ledger boundary, before publishing
    /// the next snapshot. Unchanged directories and pages stay shared.
    pub(crate) fn reclaim_since(&mut self, old: &Self) {
        if self.is_same(old) {
            return;
        }
        let mut empty = Vec::new();
        for (i, page) in self.pages.iter().enumerate() {
            let Some(page) = page else { continue };
            if old
                .pages
                .get(i)
                .and_then(Option::as_ref)
                .is_some_and(|other| Arc::ptr_eq(page, other))
            {
                continue;
            }
            if page.iter().all(Option::is_none) {
                empty.push(i);
            }
        }
        for i in empty {
            self.pages[i] = None;
        }
    }
}
impl PartialEq for SlotPages {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.changed_indices(other).next().is_none()
    }
}
impl Eq for SlotPages {}
impl Index<usize> for SlotPages {
    type Output = Cell;
    fn index(&self, i: usize) -> &Cell {
        assert!(i < self.len);
        self.pages[i / WIDTH]
            .as_ref()
            .map_or(&None, |p| &p[i % WIDTH])
    }
}
impl IndexMut<usize> for SlotPages {
    fn index_mut(&mut self, i: usize) -> &mut Cell {
        assert!(i < self.len);
        &mut writable(
            &mut self.pages[i / WIDTH],
            WIDTH.min(self.len - i / WIDTH * WIDTH),
        )[i % WIDTH]
    }
}
impl FromIterator<Cell> for SlotPages {
    fn from_iter<I: IntoIterator<Item = Cell>>(iter: I) -> Self {
        let iter = iter.into_iter();
        let mut result = Self::empty(iter.size_hint().0);
        for (i, v) in iter.enumerate() {
            if i >= result.len {
                result.resize(i + 1, None)
            }
            if v.is_some() {
                result[i] = v;
            }
        }
        result
    }
}
impl From<Vec<Cell>> for Shared<SlotPages> {
    fn from(v: Vec<Cell>) -> Self {
        v.into_iter().collect()
    }
}
impl<'a> IntoIterator for &'a SlotPages {
    type Item = &'a Cell;
    type IntoIter = Box<dyn DoubleEndedIterator<Item = Self::Item> + 'a>;
    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}
impl<'a> IntoIterator for &'a mut SlotPages {
    type Item = &'a mut Cell;
    type IntoIter = Box<dyn DoubleEndedIterator<Item = Self::Item> + 'a>;
    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter_mut())
    }
}
impl Serialize for SlotPages {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.iter())
    }
}
impl<'de> Deserialize<'de> for SlotPages {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Dense;
        impl<'de> serde::de::Visitor<'de> for Dense {
            type Value = SlotPages;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a fixed slot array")
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<SlotPages, A::Error> {
                let mut out =
                    SlotPages::empty(seq.size_hint().unwrap_or(0).min(Inventory::STORE_SLOTS));
                let mut i = 0;
                while let Some(v) = seq.next_element::<Cell>()? {
                    if i >= Inventory::STORE_SLOTS {
                        return Err(serde::de::Error::custom("overlong inventory geometry"));
                    }
                    if i >= out.len {
                        out.resize((i / WIDTH + 1) * WIDTH, None);
                    }
                    if v.is_some() {
                        out[i] = v;
                    }
                    i += 1;
                }
                out.truncate(i);
                Ok(out)
            }
        }
        d.deserialize_seq(Dense)
    }
}

// Save v15. Dense arrays are accepted only for migration by the envelope reader.
pub fn serialize_sparse<S: Serializer>(slots: &Shared<SlotPages>, s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeStruct;
    // Format v15 fixes the width at 40, independently of UI pagination.
    const _: () = assert!(WIDTH == 40);
    struct Packed<'a>(&'a [Cell]);
    impl Serialize for Packed<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.collect_seq(self.0.iter().flatten())
        }
    }
    struct Entries<'a>(&'a SlotPages);
    impl Serialize for Entries<'_> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let mut seq = s.serialize_seq(None)?;
            for (number, page) in self.0.pages.iter().enumerate() {
                let Some(page) = page else { continue };
                let mask = page
                    .iter()
                    .enumerate()
                    .fold(0u64, |bits, (i, v)| bits | (u64::from(v.is_some()) << i));
                if mask != 0 {
                    seq.serialize_element(&(number, mask, Packed(page)))?;
                }
            }
            seq.end()
        }
    }
    let mut map = s.serialize_struct("SparseSlots", 2)?;
    map.serialize_field("capacity", &slots.len)?;
    map.serialize_field("pages", &Entries(slots))?;
    map.end()
}
pub fn deserialize_sparse<'de, D: Deserializer<'de>>(d: D) -> Result<Shared<SlotPages>, D::Error> {
    use serde::de::{
        value::{MapAccessDeserializer, SeqAccessDeserializer},
        Error, MapAccess, SeqAccess, Visitor,
    };
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Sparse {
        capacity: usize,
        pages: Vec<(usize, u64, Vec<ItemSlot>)>,
    }
    struct Reader;
    impl<'de> Visitor<'de> for Reader {
        type Value = SlotPages;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a sparse slot directory or legacy array")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, a: A) -> Result<SlotPages, A::Error> {
            SlotPages::deserialize(SeqAccessDeserializer::new(a))
        }
        fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<SlotPages, A::Error> {
            let Sparse { capacity, pages } = Sparse::deserialize(MapAccessDeserializer::new(a))?;
            if capacity > Inventory::STORE_SLOTS {
                return Err(A::Error::custom("oversized slot directory"));
            }
            let mut slots = SlotPages::empty(capacity);
            for (p, mut mask, items) in pages {
                if p >= slots.pages.len()
                    || slots.pages[p].is_some()
                    || mask == 0
                    || mask >> WIDTH.min(capacity - p * WIDTH) != 0
                    || mask.count_ones() as usize != items.len()
                {
                    return Err(A::Error::custom(
                        "duplicate page, invalid mask or wrong item count",
                    ));
                }
                for v in items {
                    let slot = p * WIDTH + mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    slots[slot] = Some(v);
                }
            }
            Ok(slots)
        }
    }
    d.deserialize_any(Reader).map(Shared::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: u64) -> Cell {
        Some(ItemSlot {
            source_instance_id: id,
            name: "药草".into(),
            quantity: 1,
            ..Default::default()
        })
    }

    #[test]
    fn reads_and_order_repairs_leave_unaffected_pages_shared() {
        let mut original = Inventory::default();
        assert!(original
            .bag
            .pages
            .iter()
            .chain(&original.store.pages)
            .all(Option::is_none));
        assert!(original.store.iter().all(Option::is_none));
        original.bag[39] = item(1);
        original.bag[40] = item(2);
        original.store[1999] = item(3);
        original.normalize_source_item_order();
        let mut copy = original.clone();
        assert!(!copy.normalize_source_item_order());
        assert!(copy.bag.is_same(&original.bag) && copy.store.is_same(&original.store));
        copy.bag[40] = item(1);
        assert!(copy.normalize_source_item_order());
        assert_eq!(original.bag[40], item(2));
        assert_eq!(copy.bag[40], item(4));
        assert_eq!(
            copy.bag.changed_indices(&original.bag).collect::<Vec<_>>(),
            [40]
        );
        let shared = |i: usize| {
            Arc::ptr_eq(
                original.bag.pages[i].as_ref().unwrap(),
                copy.bag.pages[i].as_ref().unwrap(),
            )
        };
        assert!(shared(0) && !shared(1));
        assert!(copy.store.is_same(&original.store));
        assert_eq!(
            copy.bag
                .matching_mut(|it| it.source_instance_id == 99)
                .count(),
            0
        );
        assert!(Arc::ptr_eq(
            original.bag.pages[0].as_ref().unwrap(),
            copy.bag.pages[0].as_ref().unwrap()
        ));
        copy.bag[40] = None;
        copy.bag.reclaim_since(&original.bag);
        assert!(copy.bag.pages[1].is_none());
        assert_eq!(
            copy.bag.changed_indices(&original.bag).collect::<Vec<_>>(),
            [40]
        );
    }
    #[test]
    fn sparse_roundtrip_and_corrupt_pages() {
        let mut inv = Inventory::default();
        for i in [0, 39, 40, 255, 256, 999] {
            inv.bag[i] = item(i as u64 + 1);
        }
        inv.store[1999] = item(1001);
        inv.normalize_source_item_order();
        let saved = serde_json::to_value(&inv).unwrap();
        assert_eq!(saved["bag"]["pages"][0][1], 1u64 + (1 << 39));
        assert_eq!(saved["store"]["pages"][0][0], 49);
        let restored: Inventory = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.bag, inv.bag);
        assert_eq!(restored.store, inv.store);
        assert!(restored.source_item_order_normalized());
        assert_eq!(restored.store.pages.iter().flatten().count(), 1);
        let page = &saved["bag"]["pages"][1];
        for bad in [
            serde_json::json!([page, page]),
            serde_json::json!([[25, 1, page[2]]]),
            serde_json::json!([[0, 1u64 << 40, page[2]]]),
            serde_json::json!([[0, 3, page[2]]]),
            serde_json::json!([[0, 0, []]]),
            serde_json::json!([[0, 1, [null]]]),
        ] {
            let mut corrupt = saved.clone();
            corrupt["bag"]["pages"] = bad;
            assert!(serde_json::from_value::<Inventory>(corrupt).is_err());
        }
    }
    #[test]
    fn partial_pages_resize_without_resurrecting_items() {
        let mut slots = SlotPages::empty(64);
        slots[63] = item(5);
        slots.resize(2000, None);
        assert_eq!(slots[63], item(5));
        slots.truncate(63);
        slots.resize(2000, None);
        assert_eq!(slots[63], None);
        assert_eq!(slots.iter_mut().count(), 2000);
    }
}
