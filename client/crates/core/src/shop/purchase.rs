//! `KmShop::OnMouseDown` / `KmItemShop::OnMouseDown` purchase flow:
//! merchandise that stacks asks for a quantity; everything else is a one-item
//! confirmation. An NPC shop (`Shop.cpp:162-168`) asks from `ITEM_MATERIAL`
//! up with "输入物品数量："; the 藏珍阁 (`ItemShop.cpp:130-137`) asks for
//! every kind above `ITEM_PET`, gems included, with "输入购买数量：". Both
//! prompts open empty and focused (`InputBox.cpp:87-94` `ShowModal` clears
//! the edit box).
//!
//! The product raised the original 100-item stack to 10,000 (user decision,
//! `docs/changelog.md`), so one purchase may ask for up to a full stack. A
//! larger request is refused in the prompt and never silently reduced: the
//! server charges for exactly the quantity this module sends.

use super::uses_quantity_prompt;
use crate::{
    item_catalogue::definition_by_id, ItemKind, Modal, ModalOwner, ServerAction, ShopEntry,
    ShopKind, SlotRef, UiModel, WindowId, WorldSnapshot,
};

/// Per-slot stack cap; mirrors the server's `xlqy3_shared::models::ITEM_STACK_LIMIT`.
pub const ITEM_STACK_LIMIT: u16 = 10_000;

/// Digits the quantity edit box accepts. The source `MaxLen` 3
/// (`ItemShop.cpp:132`, `Shop.cpp:164`) held its 100-item cap; the product's
/// 10,000 cap needs five.
pub const QUANTITY_MAX_DIGITS: usize = 5;

/// Largest quantity one purchase of this item kind may request: a full stack
/// for quantity-prompt merchandise, exactly one otherwise.
pub const fn buy_quantity_limit(kind: ItemKind) -> u16 {
    if uses_quantity_prompt(kind) {
        ITEM_STACK_LIMIT
    } else {
        1
    }
}

/// [`buy_quantity_limit`] in a shop of `shop_kind`: the 藏珍阁 also sells
/// gems by quantity (`ItemShop.cpp:130` `m_Kind > ITEM_PET`).
pub const fn shop_buy_quantity_limit(shop_kind: ShopKind, kind: ItemKind) -> u16 {
    if matches!(shop_kind, ShopKind::Cash) && matches!(kind, ItemKind::Gem) {
        ITEM_STACK_LIMIT
    } else {
        buy_quantity_limit(kind)
    }
}

/// [`shop_buy_quantity_limit`] for a shelf entry of the open shop; an
/// unresolved definition buys one.
pub fn entry_buy_quantity_limit(world: &WorldSnapshot, entry: &ShopEntry) -> u16 {
    let shop_kind = world.shop.as_ref().map_or(ShopKind::Normal, |shop| shop.kind);
    definition_by_id(&world.item_defs, &entry.item_id).map_or(1, |definition| {
        shop_buy_quantity_limit(shop_kind, definition.kind)
    })
}

/// Opens the quantity prompt for stackable merchandise, else the source
/// "确定要购买这件物品吗？" confirmation for exactly one item.
pub(crate) fn request_buy(
    model: &mut UiModel,
    shop_kind: ShopKind,
    shop_id: String,
    npc_id: String,
    item_name: String,
    item_kind: ItemKind,
) {
    if shop_buy_quantity_limit(shop_kind, item_kind) > 1 {
        let prompt = if matches!(shop_kind, ShopKind::Cash) {
            crate::tr!("输入购买数量：")
        } else {
            crate::tr!("输入物品数量：")
        };
        model.modal = Some(Modal::ShopQuantityInput {
            owner: ModalOwner::Shop,
            prompt: prompt.into(),
            shop_id,
            npc_id,
            item_name,
        });
        model.modal_draft.clear();
    } else {
        model.modal = Some(Modal::Confirm {
            owner: ModalOwner::Shop,
            msg: crate::tr!("确定要购买这件物品吗？").into(),
            on_ok: ServerAction::BuyItem {
                shop_id,
                npc_id,
                item_name,
                quantity: 1,
            },
        });
    }
}

/// Dismisses the open prompt without running it (Escape, 取消, or its
/// window closing). Cancelling 确定出售该物品？ also puts the bag item back:
/// while it stayed on the cursor every shelf click was another sale, and the
/// 藏珍阁 ignored the click (ItemShop.cpp:124-126), so nothing could be bought.
pub(crate) fn cancel_prompt(model: &mut UiModel) {
    if let Some(Modal::Confirm {
        on_ok: ServerAction::SellItem { bag_slot, .. },
        ..
    }) = model.modal.take()
    {
        let sold = SlotRef::Bag(u32::from(bag_slot));
        if model.carried.as_ref().is_some_and(|held| held.source == sold) {
            model.carried = None;
        }
    }
    model.modal_draft.clear();
}

/// Hiding a trading window cancels the prompt it opened. The source boxes
/// are modal (InputBox.cpp `ShowModal`), so there a shop cannot close under
/// its prompt; here it can, and the prompt would still trade with a shop or
/// stall the player no longer sees.
pub(crate) fn drop_prompt_of_closed_window(model: &mut UiModel, window: WindowId) {
    let owned = match (window, model.modal.as_ref()) {
        (
            WindowId::Shop,
            Some(Modal::Confirm { owner, .. } | Modal::ShopQuantityInput { owner, .. }),
        ) => *owner == ModalOwner::Shop,
        (
            WindowId::VendingBuyer,
            Some(
                Modal::VendingQuantityInput { .. }
                | Modal::Confirm {
                    on_ok: ServerAction::BuyVendingItem { .. },
                    ..
                },
            ),
        ) => true,
        _ => false,
    };
    if owned {
        cancel_prompt(model);
    }
}

/// Submits the quantity prompt. A valid 1..=10,000 quantity is sent exactly;
/// over-limit input keeps the prompt open. Empty, zero or malformed input
/// buys one, as `StrToIntDef(.., 0)` then `if (Num < 1) Num = 1`
/// (InputBox.cpp:98, Shop.cpp:15-17).
pub(crate) fn submit_quantity(
    model: &mut UiModel,
    modal: Modal,
    text: &str,
) -> Option<ServerAction> {
    let Modal::ShopQuantityInput {
        owner,
        prompt,
        shop_id,
        npc_id,
        item_name,
    } = modal
    else {
        model.modal = Some(modal);
        return None;
    };
    let trimmed = text.trim();
    let requested = (!trimmed.is_empty() && trimmed.chars().all(|ch| ascii_digit(ch).is_some()))
        .then(|| {
            trimmed
                .chars()
                .filter_map(ascii_digit)
                .collect::<String>()
                .parse::<u64>()
                .ok()
        })
        .flatten()
        .filter(|quantity| *quantity > 0)
        .or(Some(1));
    match requested {
        Some(quantity @ 1..) if quantity <= u64::from(ITEM_STACK_LIMIT) => {
            model.modal_draft.clear();
            Some(ServerAction::BuyItem {
                shop_id,
                npc_id,
                item_name,
                quantity: quantity as u16,
            })
        }
        over_or_invalid => {
            let prompt = if over_or_invalid.is_some_and(|q| q > u64::from(ITEM_STACK_LIMIT)) {
                crate::tr!("一次最多购买10000个，请重新输入：").into()
            } else {
                prompt
            };
            model.modal = Some(Modal::ShopQuantityInput {
                owner,
                prompt,
                shop_id,
                npc_id,
                item_name,
            });
            model.modal_draft = quantity_digits(text);
            None
        }
    }
}

/// The quantity edit box keeps decimal digits only, at most
/// [`QUANTITY_MAX_DIGITS`]. A Chinese IME commits full-width digits for the
/// same keys, so they are kept as their ASCII digit instead of being dropped.
pub fn quantity_digits(text: &str) -> String {
    text.chars()
        .filter_map(ascii_digit)
        .take(QUANTITY_MAX_DIGITS)
        .collect()
}

fn ascii_digit(ch: char) -> Option<char> {
    match ch {
        '0'..='9' => Some(ch),
        '０'..='９' => char::from_u32(u32::from(ch) - u32::from('０') + u32::from('0')),
        _ => None,
    }
}
