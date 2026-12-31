//! Taking items from a character, mailing them, and undoing both.

use xlqy3_shared::mailbox::{MailAttachment, NewMail, MAX_MAILS};
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::places::{Character, Kept, Part, Place};

mod undo;
pub(crate) use undo::undo;

/// What a command did to one character, or would do.
#[derive(Debug, Clone, Default)]
pub(crate) struct Outcome {
    /// How many of the item the character had, with unclaimed mail.
    pub before: u64,
    pub after: u64,
    /// What was taken or put, and where.
    pub parts: Vec<Part>,
    /// Parts of an earlier change that are settled now.
    pub undone: Vec<(i64, u64)>,
    /// Units an undo did not find: used, sold or given away.
    pub short: u64,
    /// Units an undo has no room for now; a later undo tries again.
    pub no_room: u64,
    /// Why nothing was done.
    pub refused: Option<&'static str>,
}

impl Outcome {
    pub(crate) fn changed(&self) -> bool {
        !self.parts.is_empty() || !self.undone.is_empty()
    }
}

/// Take up to `limit` units of `item`, the worn ones last.
pub(crate) fn remove(character: &mut Character, item: &str, limit: u64) -> Outcome {
    let before = character.count(item);
    let parts = take(character, item, limit, &Place::ALL, |_| true);
    Outcome {
        before,
        after: character.count(item),
        parts,
        ..Default::default()
    }
}

fn take(
    character: &mut Character,
    item: &str,
    limit: u64,
    places: &[Place],
    may_go: fn(&ItemSlot) -> bool,
) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut left = limit;
    for place in places {
        // From the last to the first: taking one may move those behind it.
        for spot in character.spots(item).into_iter().rev() {
            if spot.place != *place || left == 0 {
                continue;
            }
            let quantity = spot.quantity.min(left);
            if let Some(kept) = take_at(character, item, *place, spot.slot, quantity, may_go) {
                left -= quantity;
                parts.push(Part {
                    place: *place,
                    slot: spot.slot,
                    quantity,
                    kept,
                });
            }
        }
    }
    parts
}

/// Take `quantity` units, which are there, from one spot.
fn take_at(
    character: &mut Character,
    item: &str,
    place: Place,
    slot: u64,
    quantity: u64,
    may_go: fn(&ItemSlot) -> bool,
) -> Option<Kept> {
    let index = usize::try_from(slot).ok()?;
    let units = u16::try_from(quantity).unwrap_or(u16::MAX);
    let inventory = &mut character.player.inventory;
    let bag = character.record.as_mut().map(|record| &mut record.bag);
    match place {
        Place::Cursor => {
            let held = inventory.cursor.as_mut().filter(|held| may_go(held))?;
            let taken = split(held, units);
            if held.quantity == 0 {
                inventory.cursor = None;
            }
            Some(Kept::Item { item: taken })
        }
        Place::Pending => {
            let held = inventory.pending_pick_items.get(index)?;
            if !may_go(held) {
                return None;
            }
            let held = &mut inventory.pending_pick_items[index];
            let taken = split(held, units);
            if held.quantity == 0 {
                inventory.pending_pick_items.remove(index);
            }
            Some(Kept::Item { item: taken })
        }
        Place::Stacks => {
            let stacks = &mut bag?.item_bag;
            let stack = stacks.get_mut(index)?;
            let mut taken = stack.clone();
            taken.quantity = quantity;
            stack.quantity -= quantity;
            if stack.quantity == 0 {
                stacks.remove(index);
            }
            Some(Kept::Stack { stack: taken })
        }
        Place::Pieces => {
            let pieces = &mut bag?.equip_bag;
            (index < pieces.len()).then(|| Kept::Piece {
                piece: pieces.remove(index),
            })
        }
        Place::Mail => {
            let mail = character.player.mailbox.mail_mut(slot)?;
            let mut left = u32::try_from(quantity).unwrap_or(u32::MAX);
            for attachment in &mut mail.attachments {
                if let MailAttachment::Item { name, count } = attachment {
                    if name == item {
                        let taken = left.min(*count);
                        *count -= taken;
                        left -= taken;
                    }
                }
            }
            mail.attachments
                .retain(|a| !matches!(a, MailAttachment::Item { count: 0, .. }));
            // A mail with nothing to claim counts as claimed.
            mail.claimed = mail.attachments.is_empty();
            Some(Kept::Attachment {
                mail: slot,
                name: item.to_owned(),
            })
        }
        _ => {
            let held = place.slots(inventory)?.get(index)?.as_ref()?;
            if !may_go(held) {
                return None;
            }
            let held = place.slots_mut(inventory)?.get_mut(index)?;
            let taken = split(held.as_mut()?, units);
            if held.as_ref().is_some_and(|held| held.quantity == 0) {
                *held = None;
                inventory.note_source_item_removed(taken.source_instance_id);
            }
            let listed = (place == Place::Sale && taken.item_uid != 0)
                .then(|| bag?.stalled_equips.remove(&taken.item_uid))
                .flatten();
            Some(match listed {
                Some(piece) => Kept::OnSale { item: taken, piece },
                None => Kept::Item { item: taken },
            })
        }
    }
}

fn split(held: &mut ItemSlot, units: u16) -> ItemSlot {
    let mut taken = held.clone();
    taken.quantity = units.min(held.quantity);
    held.quantity -= taken.quantity;
    taken
}

/// A mail with items.
#[derive(Debug, Clone)]
pub(crate) struct Gift {
    /// Of the change, for the reward ledger.
    pub change: i64,
    pub item: String,
    pub count: u32,
    pub title: String,
    pub text: String,
}

/// Mail `gift` to the character.
pub(crate) fn give(character: &mut Character, gift: &Gift, now_ms: i64) -> Outcome {
    let before = character.count(&gift.item);
    let Some(mail) = send(&mut character.player, gift, now_ms) else {
        return Outcome {
            before,
            after: before,
            refused: Some(xlqy3_shared::tr!("邮箱满了，没有发")),
            ..Default::default()
        };
    };
    Outcome {
        before,
        after: character.count(&gift.item),
        parts: vec![Part {
            place: Place::Mail,
            slot: mail,
            quantity: u64::from(gift.count),
            kept: Kept::Sent {
                mail,
                name: gift.item.clone(),
            },
        }],
        ..Default::default()
    }
}

fn send(player: &mut PlayerState, gift: &Gift, now_ms: i64) -> Option<u64> {
    player.mailbox.prune(now_ms);
    if player.mailbox.mails.len() >= MAX_MAILS {
        return None;
    }
    Some(player.mailbox.deliver(
        NewMail {
            title: gift.title.clone(),
            body: gift.text.clone(),
            sender: xlqy3_shared::tr!("系统").into(),
            source: format!("admin:{}", gift.change),
            attachments: vec![MailAttachment::Item {
                name: gift.item.clone(),
                count: gift.count,
            }],
        },
        now_ms,
    ))
}
