//! 摆摊 snapshots (`S2cVending*`).
use super::ItemInstance;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum VendingCommand {
    #[default]
    Unspecified = 0,
    SetAdvertisement = 1,
    Start = 2,
    Stop = 3,
    View = 4,
    SetPrice = 5,
    Buy = 6,
    ViewWords = 7,
    PostWord = 8,
    DeleteWord = 9,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct VendingListing {
    pub slot: u8,
    pub item: ItemInstance,
    pub unit_price: u64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct VendingResult {
    pub command: VendingCommand,
    pub ok: bool,
    pub reason: String,
    pub seller_id: String,
    pub slot: u8,
    pub item_name: String,
    pub quantity: u16,
    pub unit_price: u64,
    pub total_price: u64,
    pub gold: u64,
    pub on_sale: bool,
    pub advertisement: String,
    pub buyer_name: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct VendingSnap {
    pub seller_id: String,
    pub seller_name: String,
    pub advertisement: String,
    pub listings: Vec<VendingListing>,
    pub last_result: Option<VendingResult>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct VendingWord {
    pub author: String,
    pub word: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct VendingWordsSnap {
    pub seller_id: String,
    pub seller_name: String,
    pub words: Vec<VendingWord>,
}
