//! What is different between two moments of one character.
//!
//! Parts that both moments share are skipped, and so are slots that hold
//! the same: what is left is what came, what went and what was changed. A
//! thing that only moved comes and goes at once and cancels out.

use std::collections::{BTreeMap, HashMap};

use xlqy3_shared::item_ledger::{Holdings, Money};
use xlqy3_shared::models::ItemSlot;
use xlqy3_shared::shared_part::Shared;
use xlqy3_shared::v3::bag::{ItemCategory, V3InfiniteBag, V3StackItem};
use xlqy3_shared::v3::equipment::{V3Affix, V3EquipmentItem};

use crate::equipment_progression::classes::is_equipment_or_mount;

const PET: u8 = 8;

/// What the ledger counts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum What {
    /// One of [`MONEY`], by its index.
    Money(u8),
    Item(String),
}

/// The money and points, in the order of [`amounts`]. Their numbers are
/// stored: only add at the end.
pub(super) const MONEY: [&str; 6] = [
    "gold",
    "item_gold",
    "numen",
    "fame",
    "treasure_points",
    "quest_points",
];

/// Amount, and what of it lies in the inn.
fn amounts(money: &Money) -> [(i64, i64); 6] {
    let whole = |amount: u64| i64::try_from(amount).unwrap_or(i64::MAX);
    let stored = whole(money.store_gold);
    [
        (whole(money.gold).saturating_add(stored), stored),
        (whole(money.item_gold), 0),
        (money.numen.into(), 0),
        (money.fame.into(), 0),
        (money.treasure_points.into(), 0),
        (money.quest_points.into(), 0),
    ]
}

/// One thing with a life of its own: equipment, a mount or a pet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Piece {
    pub name: String,
    pub bound: bool,
    pub stored: bool,
    /// Its numbers in the save. They are only good for this character.
    pub uid: u64,
    pub instance: u64,
    /// Enhancement, attributes, inlays: what makes it worth something.
    pub look: String,
}

/// How much more, and how much more of it in the warehouse.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Delta {
    pub amount: i64,
    pub stored: i64,
}

impl Delta {
    pub(super) fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Default)]
pub(super) struct Difference {
    /// Everything that is no piece, by name and whether it is bound.
    pub counted: BTreeMap<(What, bool), Delta>,
    pub gone: Vec<Piece>,
    pub come: Vec<Piece>,
    /// The same piece before and after. It may only have moved.
    pub changed: Vec<(Piece, Piece)>,
    /// One of a stack that is a piece now, and the other way round. The
    /// character has as many as before.
    pub became_piece: Vec<Piece>,
    pub became_count: Vec<Piece>,
}

impl Difference {
    fn count(&mut self, what: What, bound: bool, amount: i64, stored: bool) {
        let delta = self.counted.entry((what, bound)).or_default();
        delta.amount += amount;
        if stored {
            delta.stored += amount;
        }
    }

    fn item(&mut self, item: &ItemSlot, stored: bool, sign: i64) {
        if item.quantity == 0 {
            return;
        }
        if item.quantity == 1 && (is_equipment_or_mount(item.kind) || item.kind == PET) {
            self.piece(sign, piece_of(item, stored));
        } else {
            let amount = sign * i64::from(item.quantity);
            self.count(What::Item(item.name.clone()), item.bound, amount, stored);
        }
    }

    fn stack(&mut self, stack: &V3StackItem, sign: i64) {
        if stack.quantity == 1 && stack.category == ItemCategory::PetsMounts {
            let piece = Piece {
                name: stack.name.clone(),
                bound: stack.bound,
                stored: false,
                uid: stack.item_uid,
                instance: 0,
                look: affixes(&stack.mount_affixes),
            };
            self.piece(sign, piece);
        } else {
            let amount = i64::try_from(stack.quantity).unwrap_or(i64::MAX);
            let what = What::Item(stack.name.clone());
            self.count(what, stack.bound, sign * amount, false);
        }
    }

    fn piece(&mut self, sign: i64, piece: Piece) {
        if sign > 0 {
            self.come.push(piece);
        } else {
            self.gone.push(piece);
        }
    }

    fn slots(
        &mut self,
        before: &xlqy3_shared::slot_pages::SlotPages,
        now: &xlqy3_shared::slot_pages::SlotPages,
        stored: bool,
    ) {
        for index in now.changed_indices(before) {
            let before = before.get(index).and_then(Option::as_ref);
            let now = now.get(index).and_then(Option::as_ref);
            if let (Some(before), Some(now)) = (before, now) {
                if same(before, now) {
                    continue;
                }
            }
            if let Some(item) = before {
                self.item(item, stored, -1);
            }
            if let Some(item) = now {
                self.item(item, stored, 1);
            }
        }
    }

    fn v3(&mut self, before: &V3InfiniteBag, now: &V3InfiniteBag) {
        // Both are lists that grow at the end and lose something in the
        // middle, so what they share is at both ends.
        let (gone, come) = unlike(&before.equip_bag, &now.equip_bag);
        for (sign, pieces) in [(-1, gone), (1, come)] {
            for piece in pieces {
                self.piece(sign, piece_of_v3(piece));
            }
        }
        let (gone, come) = unlike(&before.item_bag, &now.item_bag);
        for (sign, stacks) in [(-1, gone), (1, come)] {
            for stack in stacks {
                self.stack(stack, sign);
            }
        }
    }

    /// Match what went with what came: first the same number, then the same
    /// look, then only the name.
    fn settle(&mut self) {
        let mut come: Vec<Option<Piece>> = self.come.drain(..).map(Some).collect();
        let mut by_number = HashMap::new();
        for (at, piece) in come.iter().flatten().enumerate() {
            for number in numbers(piece) {
                by_number.insert(number, at);
            }
        }
        let mut gone = std::mem::take(&mut self.gone);
        gone.retain(|gone| {
            let at = numbers(gone).find_map(|number| by_number.get(&number).copied());
            let same = at.and_then(|at| come[at].take_if(|come| come.name == gone.name));
            let left = same.is_none();
            self.changed.extend(same.map(|come| (gone.clone(), come)));
            left
        });
        for strict in [true, false] {
            gone.retain(|gone| {
                let same = come.iter_mut().find_map(|come| {
                    come.take_if(|come| {
                        come.name == gone.name && (!strict || come.look == gone.look)
                    })
                });
                let left = same.is_none();
                self.changed.extend(same.map(|come| (gone.clone(), come)));
                left
            });
        }
        self.gone = gone;
        self.come = come.into_iter().flatten().collect();
        // One place calls it a piece, the other a stack of one.
        let counted = &mut self.counted;
        let mut converted = |sign: i64, piece: &mut Piece| {
            let key = (What::Item(piece.name.clone()), piece.bound);
            let delta = counted.get_mut(&key);
            let Some(delta) = delta.filter(|delta| delta.amount * sign < 0) else {
                return false;
            };
            delta.amount += sign;
            if piece.stored {
                delta.stored += sign;
            }
            true
        };
        self.became_count = self
            .gone
            .extract_if(.., |piece| converted(-1, piece))
            .collect();
        self.became_piece = self
            .come
            .extract_if(.., |piece| converted(1, piece))
            .collect();
        self.counted.retain(|_, delta| !delta.is_none());
    }
}

/// The numbers a piece has in the save, told apart by who gave them.
fn numbers(piece: &Piece) -> impl Iterator<Item = (bool, u64)> {
    [(true, piece.uid), (false, piece.instance)]
        .into_iter()
        .filter(|(_, number)| *number != 0)
}

/// The items of two lists that are not the same at both ends.
fn unlike<'a, T: PartialEq>(before: &'a [T], now: &'a [T]) -> (&'a [T], &'a [T]) {
    let head = std::iter::zip(before, now)
        .take_while(|(a, b)| a == b)
        .count();
    let (before, now) = (&before[head..], &now[head..]);
    let tail = std::iter::zip(before.iter().rev(), now.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (&before[..before.len() - tail], &now[..now.len() - tail])
}

/// Whether the ledger sees no difference. Wear, prices and moods do not
/// matter to it.
fn same(a: &ItemSlot, b: &ItemSlot) -> bool {
    a.name == b.name
        && a.quantity == b.quantity
        && a.bound == b.bound
        && a.kind == b.kind
        && a.source_instance_id == b.source_instance_id
        && a.item_uid == b.item_uid
        && a.enchant == b.enchant
        && a.pet_aptitude == b.pet_aptitude
        && a.mount_tier == b.mount_tier
        && a.inlay_stacks == b.inlay_stacks
        && a.refine_lines == b.refine_lines
        && a.innate_affixes == b.innate_affixes
}

fn piece_of(item: &ItemSlot, stored: bool) -> Piece {
    let mut look = enhanced(item.enchant);
    let mut add = |text: String| {
        if !text.is_empty() {
            if !look.is_empty() {
                look.push(' ');
            }
            look.push_str(&text);
        }
    };
    add(affixes(&item.innate_affixes));
    for line in &item.refine_lines {
        add(xlqy3_shared::tr!("洗练 {}", line.text()));
    }
    for stack in &item.inlay_stacks {
        add(xlqy3_shared::tr!(
            "镶嵌 {}×{}",
            stack.stat.label(),
            stack.count
        ));
    }
    if item.pet_aptitude > 0 {
        add(xlqy3_shared::tr!("资质 {}", item.pet_aptitude));
    }
    if item.mount_tier > 0 {
        add(xlqy3_shared::tr!("{} 阶", item.mount_tier));
    }
    Piece {
        name: item.name.clone(),
        bound: item.bound,
        stored,
        uid: item.item_uid,
        instance: item.source_instance_id,
        look,
    }
}

fn piece_of_v3(piece: &V3EquipmentItem) -> Piece {
    let mut look = enhanced(piece.enhance_stars);
    let affixes = affixes(&piece.affixes);
    if !look.is_empty() && !affixes.is_empty() {
        look.push(' ');
    }
    look.push_str(&affixes);
    Piece {
        name: piece.name.clone(),
        bound: false,
        stored: false,
        uid: piece.item_uid,
        instance: 0,
        look,
    }
}

fn enhanced(level: u8) -> String {
    match level {
        0 => String::new(),
        level => format!("+{level}"),
    }
}

/// `攻击%12★ 暴击5`: the attributes something dropped with.
fn affixes(affixes: &[V3Affix]) -> String {
    let texts: Vec<String> = affixes
        .iter()
        .map(|affix| {
            let star = if affix.is_gold { "★" } else { "" };
            format!("{}+{}{}{star}", affix.label, affix.value, affix.unit)
        })
        .collect();
    texts.join(" ")
}

/// From `before` to `now`.
pub(super) fn difference(before: &Holdings, now: &Holdings) -> Difference {
    let mut found = Difference::default();
    compare(&mut found, Some(before), now);
    found.settle();
    found
}

/// From what the book says somebody has to `now`.
pub(super) fn difference_from_book(
    counts: impl Iterator<Item = (What, bool, Delta)>,
    pieces: impl Iterator<Item = Piece>,
    now: &Holdings,
) -> Difference {
    let mut found = Difference::default();
    for (what, bound, held) in counts {
        let less = Delta {
            amount: -held.amount,
            stored: -held.stored,
        };
        found.counted.insert((what, bound), less);
    }
    found.gone.extend(pieces);
    compare(&mut found, None, now);
    found.settle();
    found
}

/// The same for the 3.0 bag alone, of a character that is not in the world.
pub(super) fn bag_difference(
    before: &Shared<V3InfiniteBag>,
    now: &Shared<V3InfiniteBag>,
) -> Difference {
    let mut found = Difference::default();
    v3_difference(&mut found, Some(before), now);
    found.settle();
    found
}

/// Nothing `before` means that everything `now` has came.
fn compare(found: &mut Difference, before: Option<&Holdings>, now: &Holdings) {
    let none = Money::default();
    let money = amounts(before.map_or(&none, |before| &before.money));
    for (index, (old, new)) in (0_u8..).zip(std::iter::zip(money, amounts(&now.money))) {
        let delta = found
            .counted
            .entry((What::Money(index), false))
            .or_default();
        delta.amount += new.0 - old.0;
        delta.stored += new.1 - old.1;
    }
    let empty = Shared::<xlqy3_shared::slot_pages::SlotPages>::default();
    for (index, slots) in now.carried.iter().enumerate() {
        let old = before.map_or(&empty, |before| &before.carried[index]);
        if !old.is_same(slots) {
            found.slots(old, slots, false);
        }
    }
    let old = before.map_or(&empty, |before| &before.store);
    if !old.is_same(&now.store) {
        found.slots(old, &now.store, true);
    }
    let none = Shared::<Vec<ItemSlot>>::default();
    let old = before.map_or(&none, |before| &before.pending);
    if !old.is_same(&now.pending) {
        for item in old {
            found.item(item, false, -1);
        }
        for item in &now.pending {
            found.item(item, false, 1);
        }
    }
    let old = before.and_then(|before| before.cursor.as_ref());
    if old != now.cursor.as_ref() {
        if let Some(item) = old {
            found.item(item, false, -1);
        }
        if let Some(item) = &now.cursor {
            found.item(item, false, 1);
        }
    }
    if let Some(bag) = &now.v3 {
        v3_difference(found, before.and_then(|before| before.v3.as_ref()), bag);
    }
}

fn v3_difference(
    found: &mut Difference,
    before: Option<&Shared<V3InfiniteBag>>,
    now: &Shared<V3InfiniteBag>,
) {
    match before {
        Some(before) if before.is_same(now) => {}
        Some(before) => found.v3(before, now),
        None => found.v3(&V3InfiniteBag::default(), now),
    }
}
