//! NPC-shop and 藏珍阁 shelf snapshots (`S2cShopList` / `S2cShopResult`).

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ShopKind {
    #[default]
    Unspecified,
    Normal,
    Cash,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ShopCurrency {
    #[default]
    Unspecified,
    Gold,
    ItemGold,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShopItemService {
    Identify,
    Repair,
}

impl ShopItemService {
    /// Equip.cpp:256-272: the 鉴定 / 修理 cursor sends its command only for
    /// an unidentified item, or one whose wear is below the maximum.
    pub fn needed_by(self, item: &super::ItemInstance) -> bool {
        match self {
            Self::Identify => item.unidentified,
            Self::Repair => item.wear < item.wear_max,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ShopEntry {
    pub item_id: String,
    pub item_name: String,
    pub unit_price: u64,
    pub currency: ShopCurrency,
    pub stock: i32,
    pub available: bool,
    pub hud_x: i32,
    pub hud_y: i32,
    pub configured_quantity: u16,
    /// 藏珍阁 rows: the delivered item's `ShopItem.txt` attributes
    /// (`KmItemShop::LoadItem`), zero on NPC-shop rows. `wu_xing` is the
    /// source `m_WuXing` index (0 none, 1..5 金木水火土).
    pub item_class: i64,
    pub quality: i64,
    pub wu_xing: u8,
    pub bound: bool,
    pub appearance_flags: u32,
    /// Local calendar day the delivered item lasts through, 0 = no expiry.
    pub expires_at_day: i32,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ShopSnap {
    pub shop_id: String,
    pub kind: ShopKind,
    pub npc_id: String,
    pub npc_name: String,
    pub items: Vec<ShopEntry>,
    pub last_result: Option<ShopResult>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ShopResult {
    pub ok: bool,
    pub reason: String,
    pub shop_id: String,
    pub item_name: String,
    pub quantity: u16,
    pub currency: ShopCurrency,
    pub unit_price: u64,
    pub total_price: u64,
    pub gold: u64,
    pub store_gold: u64,
    pub item_gold: u64,
}
