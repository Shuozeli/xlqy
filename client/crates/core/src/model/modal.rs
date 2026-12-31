//! The box that asks one question.

use super::*;

/// Modal layer — blocks the HUD underneath while `Some`. Confirm/Input carry the
/// action to fire on OK (so the button that opened the modal decides what happens).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalOwner {
    Shared,
    Guild,
    Trade,
    Craft,
    Storage,
    Shop,
    Vending,
}

#[derive(Clone)]
pub enum Modal {
    Dialogue,
    /// `GpGame->ShowMessage(Text)` with no OK event: both buttons only close.
    Notice { owner: ModalOwner, msg: String },
    /// 确认框 (KmMessageBox): 确定 → send `on_ok`; 取消 → dismiss.
    Confirm {
        owner: ModalOwner,
        msg: String,
        on_ok: crate::event::ServerAction,
    },
    /// 输入框: 提交文本 → send `act(verb, text, 0)`; 取消 → dismiss.
    Input {
        owner: ModalOwner,
        prompt: String,
        verb: String,
        idx: u64,
    },
    /// Source Trade.cpp gold icon input. Its submitted value becomes a typed
    /// `TradeIntent::SetGold`, never a renderer string command.
    TradeGoldInput {
        owner: ModalOwner,
        prompt: String,
    },
    /// Source Combined quantity prompt for cooking/brewing/medicine/pills.
    CraftQuantityInput {
        owner: ModalOwner,
        prompt: String,
        action: u8,
        recipe: String,
    },
    /// Source Store.cpp 存钱/取钱 prompt. The signed transfer is produced only
    /// after parsing and clamping against the authoritative currency balance.
    StoreGoldInput {
        owner: ModalOwner,
        prompt: String,
        direction: StoreGoldDirection,
        available: u64,
    },
    /// Original Shop.cpp quantity prompt for material-class merchandise.
    ShopQuantityInput {
        owner: ModalOwner,
        prompt: String,
        shop_id: String,
        npc_id: String,
        item_name: String,
    },
    VendingAdvertisementInput {
        owner: ModalOwner,
        prompt: String,
    },
    VendingPriceInput {
        owner: ModalOwner,
        prompt: String,
        slot: u8,
    },
    VendingQuantityInput {
        owner: ModalOwner,
        prompt: String,
        seller_id: String,
        slot: u8,
        available: u16,
        expected_unit_price: u64,
    },
}
