//! Back to where an item was, with everything that belongs to it.

use xlqy3_shared::mailbox::MailAttachment;
use xlqy3_shared::models::{ItemSlot, PlayerState};
use xlqy3_shared::v3::equipment::V3EquipmentItem;

use super::{send, take, Gift, Outcome};
use crate::admin::places::{attached, Character, Kept, Part, Place};
use crate::db::admin_log::OpenPart;
use crate::items::ItemCatalogue;

/// Take back what an earlier change did to the character. `undo` is the
/// number of the undo itself.
pub(crate) fn undo(
    character: &mut Character,
    item: &str,
    open: &[OpenPart],
    items: &ItemCatalogue,
    undo: i64,
    now_ms: i64,
) -> Outcome {
    let mut outcome = Outcome {
        before: character.count(item),
        ..Default::default()
    };
    // Once here and not for every item: that would hold up the game.
    character.player.inventory.normalize_source_item_order();
    // In reverse: what was taken last goes back first, into the old order.
    for part in open.iter().rev() {
        if let Kept::Sent { mail, name } = &part.part.kept {
            let taken = take_back(character, *mail, name, part.left);
            let found = taken.iter().map(|part| part.quantity).sum::<u64>();
            outcome.short += part.left - found;
            outcome.parts.extend(taken);
            // Settled, also what was not found: a second undo must not take
            // what the player gets later.
            outcome.undone.push((part.id, part.left));
            continue;
        }
        let mut left = part.left;
        while left > 0 {
            let back = put_back(character, &part.part, left, items, undo, now_ms);
            let Some(back) = back else {
                outcome.no_room += left;
                break;
            };
            left -= back.quantity;
            outcome.parts.push(back);
        }
        if left < part.left {
            outcome.undone.push((part.id, part.left - left));
        }
    }
    outcome.after = character.count(item);
    outcome
}

/// A mail nobody has claimed goes whole. Of a claimed one the items are
/// taken wherever they are now, but never one the player has worked on.
fn take_back(character: &mut Character, mail: u64, item: &str, quantity: u64) -> Vec<Part> {
    let mailbox = &mut character.player.mailbox;
    let sent = mailbox.mail(mail);
    if sent.is_some_and(|sent| sent.attachments.is_empty()) {
        // The tool has taken the items out of it before.
        return Vec::new();
    }
    if let Some(waiting) = sent.filter(|sent| sent.claimable()) {
        let there = waiting.attachments.iter().map(|a| attached(a, item)).sum();
        mailbox.mails.retain(|other| other.id != mail);
        return vec![Part {
            place: Place::Mail,
            slot: mail,
            quantity: quantity.min(there),
            kept: Kept::Attachment {
                mail,
                name: item.to_owned(),
            },
        }];
    }
    let elsewhere: Vec<Place> = Place::ALL
        .into_iter()
        .filter(|place| !matches!(place, Place::Mail | Place::Stacks | Place::Pieces))
        .collect();
    take(character, item, quantity, &elsewhere, |held| {
        held.enchant == 0
            && held.refine_lines.is_empty()
            && held.inlay_stacks.is_empty()
            && held.innate_affixes.is_empty()
            && held.v3_enchant_expires_ms == 0
            && held.pet_aptitude == 0
            && held.mount_tier == 0
    })
}

/// Put up to `quantity` units of a removed part back; `None` when there is
/// no room for any.
fn put_back(
    character: &mut Character,
    part: &Part,
    quantity: u64,
    items: &ItemCatalogue,
    undo: i64,
    now_ms: i64,
) -> Option<Part> {
    let landed = |place: Place, slot: u64, quantity: u64| Part {
        place,
        slot,
        quantity,
        kept: part.kept.clone(),
    };
    match &part.kept {
        Kept::Item { item } => {
            let (place, slot, quantity) = put_item(character, part, item, quantity, items)?;
            Some(landed(place, slot, quantity))
        }
        Kept::OnSale { item, piece } => {
            let slot = usize::try_from(part.slot).ok()?;
            let bag = &mut character.record.as_mut()?.bag;
            let sale = character.player.inventory.sale.get(slot)?;
            if sale.is_some() || bag.stalled_equips.contains_key(&piece.item_uid) {
                return Some(landed(Place::Pieces, put_piece(bag, piece), 1));
            }
            bag.stalled_equips.insert(piece.item_uid, piece.clone());
            insert(&mut character.player, Place::Sale, slot, item.clone());
            Some(landed(Place::Sale, part.slot, 1))
        }
        Kept::Piece { piece } => {
            let bag = &mut character.record.as_mut()?.bag;
            Some(landed(Place::Pieces, put_piece(bag, piece), 1))
        }
        Kept::Stack { stack } => {
            let stacks = &mut character.record.as_mut()?.bag.item_bag;
            let known = stacks.iter().position(|s| s.item_uid == stack.item_uid);
            let slot = match known {
                Some(slot) => {
                    stacks[slot].quantity += quantity;
                    slot
                }
                None => {
                    let mut stack = stack.clone();
                    stack.quantity = quantity;
                    stacks.push(stack);
                    stacks.len() - 1
                }
            };
            Some(landed(Place::Stacks, slot as u64, quantity))
        }
        Kept::Attachment { mail, name } | Kept::Sent { mail, name } => {
            let count = u32::try_from(quantity).ok()?;
            let old = character.player.mailbox.mail_mut(*mail);
            // Emptied by the tool and still there, or not claimed yet.
            if let Some(old) = old.filter(|old| old.claimable() || old.attachments.is_empty()) {
                let same = old.attachments.iter_mut().find_map(|other| match other {
                    MailAttachment::Item { name: other, count } if other == name => Some(count),
                    _ => None,
                });
                match same {
                    Some(there) => *there = there.saturating_add(count),
                    None => {
                        let name = name.clone();
                        old.attachments.push(MailAttachment::Item { name, count });
                    }
                }
                old.claimed = false;
                return Some(landed(Place::Mail, *mail, quantity));
            }
            let gift = Gift {
                change: undo,
                item: name.clone(),
                count,
                title: xlqy3_shared::tr!("物品退还").into(),
                text: xlqy3_shared::tr!("之前从你的邮件里取走的物品，现在退还给你。").into(),
            };
            let mail = send(&mut character.player, &gift, now_ms)?;
            Some(landed(Place::Mail, mail, quantity))
        }
    }
}

fn put_piece(bag: &mut xlqy3_shared::v3::bag::V3InfiniteBag, piece: &V3EquipmentItem) -> u64 {
    bag.add_equipment(piece.clone());
    bag.equip_bag.len() as u64 - 1
}

/// Whether two stacks differ in nothing but their size and number.
fn same_item(left: &ItemSlot, right: &ItemSlot) -> bool {
    let mut left = left.clone();
    left.quantity = right.quantity;
    left.source_instance_id = right.source_instance_id;
    left == *right
}

/// Back to its old slot, or into the bag. Returns where and how many.
fn put_item(
    character: &mut Character,
    part: &Part,
    item: &ItemSlot,
    quantity: u64,
    items: &ItemCatalogue,
) -> Option<(Place, u64, u64)> {
    let player = &mut character.player;
    let mut item = item.clone();
    item.quantity = u16::try_from(quantity).ok()?;
    let limit = items
        .definition(&item.name)
        .map_or(1, |definition| definition.behavior.stack.limit);
    let room = |held: &ItemSlot, item: &ItemSlot| {
        let fits = same_item(held, item);
        fits.then(|| limit.saturating_sub(held.quantity).min(item.quantity))
            .filter(|units| *units > 0)
    };
    let slot = usize::try_from(part.slot).ok()?;
    // What was offered in a trade goes to the bag: that trade is over.
    let old_place = Some(part.place).filter(|place| *place != Place::Trade);
    if let Some(slots) = old_place.and_then(|place| place.slots_mut(&mut player.inventory)) {
        match slots.get_mut(slot)? {
            None => {
                insert(player, part.place, slot, item);
                return Some((part.place, part.slot, quantity));
            }
            Some(held) => {
                if let Some(units) = room(held, &item) {
                    held.quantity += units;
                    return Some((part.place, part.slot, u64::from(units)));
                }
            }
        }
    }
    if part.place == Place::Cursor && player.inventory.cursor.is_none() {
        return Some(put_on_cursor(player, item, quantity));
    }
    // A price belongs to the stall.
    item.sale_price = 0;
    let bag = &player.inventory.bag;
    let joins = bag.iter().position(|held| {
        held.as_ref()
            .is_some_and(|held| room(held, &item).is_some())
    });
    if let Some(index) = joins {
        let held = player.inventory.bag[index].as_mut()?;
        let units = room(held, &item)?;
        held.quantity += units;
        return Some((Place::Bag, index as u64, u64::from(units)));
    }
    let empty = bag.iter().position(Option::is_none);
    if let Some(index) = empty {
        insert(player, Place::Bag, index, item);
        return Some((Place::Bag, index as u64, quantity));
    }
    if part.place == Place::Pending && player.inventory.cursor.is_none() {
        return Some(put_on_cursor(player, item, quantity));
    }
    if matches!(part.place, Place::Cursor | Place::Pending) {
        player.inventory.prepare_source_item_for_insert(&mut item);
        player.inventory.pending_pick_items.push(item);
        let last = player.inventory.pending_pick_items.len() - 1;
        return Some((Place::Pending, last as u64, quantity));
    }
    None
}

fn put_on_cursor(player: &mut PlayerState, mut item: ItemSlot, units: u64) -> (Place, u64, u64) {
    player.inventory.prepare_source_item_for_insert(&mut item);
    player.inventory.cursor = Some(item);
    (Place::Cursor, 0, units)
}

/// Put `item` into an empty slot of an inventory with its numbers in order.
/// It keeps its number unless another stack has it by now.
fn insert(player: &mut PlayerState, place: Place, slot: usize, mut item: ItemSlot) {
    let inventory = &mut player.inventory;
    if !inventory.source_item_number_is_free(item.source_instance_id) {
        inventory.prepare_source_item_for_insert(&mut item);
    }
    let number = item.source_instance_id;
    if let Some(slots) = place.slots_mut(inventory) {
        slots[slot] = Some(item);
    }
    inventory.note_source_item_appended(place.container(), number);
}
