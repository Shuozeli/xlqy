//! Every place of a character that can hold an item.

use serde::{Deserialize, Serialize};
use xlqy3_shared::mailbox::MailAttachment;
use xlqy3_shared::models::{Inventory, ItemContainer, ItemSlot, PlayerState};
use xlqy3_shared::v3::bag::V3StackItem;
use xlqy3_shared::v3::equipment::V3EquipmentItem;

use crate::v3_store::V3PlayerRecord;

/// A character, in the world or read from its save.
pub(crate) struct Character {
    pub player: PlayerState,
    /// The 3.0 bag and what else 3.0 keeps; `None` when it has none yet.
    pub record: Option<V3PlayerRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Place {
    Bag,
    Quick,
    Craft,
    Sale,
    Store,
    Trade,
    Cursor,
    /// Received with a full bag; the player gets it when there is room.
    Pending,
    /// The stacks of the 3.0 bag.
    Stacks,
    /// The equipment in the 3.0 bag.
    Pieces,
    /// Attachments nobody has claimed yet.
    Mail,
    Equip,
}

impl Place {
    /// In the order in which items are taken: what is worn goes last.
    pub(crate) const ALL: [Self; 12] = [
        Self::Bag,
        Self::Quick,
        Self::Craft,
        Self::Sale,
        Self::Store,
        Self::Trade,
        Self::Cursor,
        Self::Pending,
        Self::Stacks,
        Self::Pieces,
        Self::Mail,
        Self::Equip,
    ];

    /// Its name in the log.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Bag => "bag",
            Self::Quick => "quick",
            Self::Craft => "craft",
            Self::Sale => "sale",
            Self::Store => "store",
            Self::Trade => "trade",
            Self::Cursor => "cursor",
            Self::Pending => "pending",
            Self::Stacks => "v3_stacks",
            Self::Pieces => "v3_pieces",
            Self::Mail => "mail",
            Self::Equip => "equip",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.key() == key)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Bag => xlqy3_shared::tr!("背包"),
            Self::Quick => xlqy3_shared::tr!("快捷栏"),
            Self::Craft => xlqy3_shared::tr!("合成格"),
            Self::Sale => xlqy3_shared::tr!("摆摊"),
            Self::Store => xlqy3_shared::tr!("仓库"),
            Self::Trade => xlqy3_shared::tr!("交易格"),
            Self::Cursor => xlqy3_shared::tr!("鼠标上"),
            Self::Pending => xlqy3_shared::tr!("待拾取"),
            Self::Stacks => xlqy3_shared::tr!("3.0材料包"),
            Self::Pieces => xlqy3_shared::tr!("3.0装备包"),
            Self::Mail => xlqy3_shared::tr!("邮件附件"),
            Self::Equip => xlqy3_shared::tr!("身上装备"),
        }
    }

    /// The places that are a row of slots.
    pub(super) fn slots(
        self,
        inventory: &Inventory,
    ) -> Option<&xlqy3_shared::slot_pages::SlotPages> {
        Some(match self {
            Self::Bag => &inventory.bag,
            Self::Quick => &inventory.quick,
            Self::Craft => &inventory.craft,
            Self::Sale => &inventory.sale,
            Self::Store => &inventory.store,
            Self::Trade => &inventory.trade,
            Self::Equip => &inventory.equip,
            _ => return None,
        })
    }

    pub(super) fn slots_mut(
        self,
        inventory: &mut Inventory,
    ) -> Option<&mut xlqy3_shared::slot_pages::SlotPages> {
        Some(match self {
            Self::Bag => &mut inventory.bag,
            Self::Quick => &mut inventory.quick,
            Self::Craft => &mut inventory.craft,
            Self::Sale => &mut inventory.sale,
            Self::Store => &mut inventory.store,
            Self::Trade => &mut inventory.trade,
            Self::Equip => &mut inventory.equip,
            _ => return None,
        })
    }

    /// Its name for the inventory, which keeps the order of some of them.
    pub(super) fn container(self) -> ItemContainer {
        match self {
            Self::Bag => ItemContainer::Bag,
            Self::Quick => ItemContainer::Quick,
            Self::Craft => ItemContainer::Craft,
            _ => ItemContainer::Unspecified,
        }
    }
}

/// An item with everything that belongs to it, so it can come back whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Kept {
    Item {
        item: ItemSlot,
    },
    /// 3.0 equipment on the stall: what the stall shows, and the piece.
    OnSale {
        item: ItemSlot,
        piece: V3EquipmentItem,
    },
    Piece {
        piece: V3EquipmentItem,
    },
    Stack {
        stack: V3StackItem,
    },
    /// Taken out of a mail that was not claimed yet.
    Attachment {
        mail: u64,
        name: String,
    },
    /// A mail the tool sent.
    Sent {
        mail: u64,
        name: String,
    },
}

/// Units of an item at one place.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Part {
    pub place: Place,
    /// Counted from 0; the number of the mail for [`Place::Mail`].
    pub slot: u64,
    pub quantity: u64,
    pub kept: Kept,
}

/// Where a character holds how many of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Spot {
    pub place: Place,
    pub slot: u64,
    pub quantity: u64,
}

/// The units of `item` in an attachment.
pub(super) fn attached(attachment: &MailAttachment, item: &str) -> u64 {
    match attachment {
        MailAttachment::Item { name, count } if name == item => u64::from(*count),
        _ => 0,
    }
}

impl Character {
    /// Every place that holds `item`.
    pub(crate) fn spots(&self, item: &str) -> Vec<Spot> {
        let mut spots = Vec::new();
        for place in Place::ALL {
            let mut add = |slot: u64, quantity: u64| {
                if quantity > 0 {
                    spots.push(Spot {
                        place,
                        slot,
                        quantity,
                    });
                }
            };
            let inventory = &self.player.inventory;
            let bag = self.record.as_ref().map(|record| &record.bag);
            if let Some(slots) = place.slots(inventory) {
                for (slot, held) in (0..).zip(slots.iter()) {
                    let held = held.as_ref().filter(|held| held.name == item);
                    add(slot, held.map_or(0, |held| u64::from(held.quantity)));
                }
                continue;
            }
            match place {
                Place::Cursor => {
                    let held = inventory.cursor.as_ref().filter(|held| held.name == item);
                    add(0, held.map_or(0, |held| u64::from(held.quantity)));
                }
                Place::Pending => {
                    for (slot, held) in (0..).zip(inventory.pending_pick_items.iter()) {
                        if held.name == item {
                            add(slot, u64::from(held.quantity));
                        }
                    }
                }
                Place::Stacks => {
                    for (slot, stack) in (0..).zip(bag.iter().flat_map(|bag| &bag.item_bag)) {
                        if stack.name == item {
                            add(slot, stack.quantity);
                        }
                    }
                }
                Place::Pieces => {
                    for (slot, piece) in (0..).zip(bag.iter().flat_map(|bag| &bag.equip_bag)) {
                        if piece.name == item {
                            add(slot, 1);
                        }
                    }
                }
                _ => {
                    for mail in self.player.mailbox.mails.iter().filter(|m| m.claimable()) {
                        add(
                            mail.id,
                            mail.attachments.iter().map(|a| attached(a, item)).sum(),
                        );
                    }
                }
            }
        }
        spots
    }

    pub(crate) fn count(&self, item: &str) -> u64 {
        self.spots(item).iter().map(|spot| spot.quantity).sum()
    }
}
