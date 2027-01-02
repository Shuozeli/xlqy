use super::ItemSlot;
use serde::{Deserialize, Serialize};

/// Server-accepted presentation action. Durable mutation is carried by the
/// dedicated state, entity, inventory, item, and map messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ActionKind {
    #[default]
    Unspecified = 0,
    BasicAttack = 1,
    Skill = 2,
    Interact = 3,
    Pickup = 4,
    Death = 5,
    Teleport = 6,
    Revive = 7,
    ItemMove = 8,
    ItemSplit = 9,
    ItemUse = 10,
    ItemDiscard = 11,
    Equip = 12,
    Unequip = 13,
    Identify = 14,
    Repair = 15,
    ItemBind = 16,
    PetRename = 17,
    ItemLock = 18,
    Vending = 19,
    PetRelease = 20,
    // 21 was a refused 离线托管 request (removed in 3.0).
}

impl ActionKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::BasicAttack,
            2 => Self::Skill,
            3 => Self::Interact,
            4 => Self::Pickup,
            5 => Self::Death,
            6 => Self::Teleport,
            7 => Self::Revive,
            8 => Self::ItemMove,
            9 => Self::ItemSplit,
            10 => Self::ItemUse,
            11 => Self::ItemDiscard,
            12 => Self::Equip,
            13 => Self::Unequip,
            14 => Self::Identify,
            15 => Self::Repair,
            16 => Self::ItemBind,
            17 => Self::PetRename,
            18 => Self::ItemLock,
            19 => Self::Vending,
            20 => Self::PetRelease,
            _ => Self::Unspecified,
        }
    }
}

/// Source inventory containers exposed to authoritative item operations.
/// Equipment is appended to preserve the existing bag/quick wire values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ItemContainer {
    #[default]
    Unspecified = 0,
    Bag = 1,
    Quick = 2,
    Equip = 3,
    /// Source `m_CombItem`, the 32-slot life-skill/crafting container.
    Craft = 4,
    /// Source `m_PickItem`, the single item currently held by the cursor.
    Cursor = 5,
    /// Source `m_SaleItem`, the durable 8 x 8 player-vending container.
    Sale = 6,
    /// Source `m_StoreItem`, the paged warehouse container.
    Store = 7,
    /// Source `m_TradeItem`, the persisted 24-slot direct-trade container.
    Trade = 8,
}

impl ItemContainer {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Bag,
            2 => Self::Quick,
            3 => Self::Equip,
            4 => Self::Craft,
            5 => Self::Cursor,
            6 => Self::Sale,
            7 => Self::Store,
            8 => Self::Trade,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ItemService {
    #[default]
    Unspecified = 0,
    Identify = 1,
    Repair = 2,
}

impl ItemService {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Identify,
            2 => Self::Repair,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ItemCommand {
    #[default]
    Unspecified = 0,
    Bind = 1,
    RenamePet = 2,
    Lock = 3,
    Unlock = 4,
    ReleasePet = 5,
    /// Item-menu 销毁 (ItemMenu.cpp:110-122, GameMain.cpp:14143-14163).
    Destroy = 6,
}

impl ItemCommand {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Bind,
            2 => Self::RenamePet,
            3 => Self::Lock,
            4 => Self::Unlock,
            5 => Self::ReleasePet,
            6 => Self::Destroy,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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

impl VendingCommand {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::SetAdvertisement,
            2 => Self::Start,
            3 => Self::Stop,
            4 => Self::View,
            5 => Self::SetPrice,
            6 => Self::Buy,
            7 => Self::ViewWords,
            8 => Self::PostWord,
            9 => Self::DeleteWord,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TradeCommand {
    #[default]
    Unspecified = 0,
    Request = 1,
    Accept = 2,
    Decline = 3,
    AddItem = 4,
    RemoveItem = 5,
    SetGold = 6,
    Lock = 7,
    Unlock = 8,
    Confirm = 9,
    Cancel = 10,
}

impl TradeCommand {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Request,
            2 => Self::Accept,
            3 => Self::Decline,
            4 => Self::AddItem,
            5 => Self::RemoveItem,
            6 => Self::SetGold,
            7 => Self::Lock,
            8 => Self::Unlock,
            9 => Self::Confirm,
            10 => Self::Cancel,
            _ => Self::Unspecified,
        }
    }
}

/// Stable dispatch order from `TMainForm::GetLiveSkill`/`CombinItem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum CraftOperation {
    MakeHat = 0,
    MakeBracer = 1,
    MakeClothes = 2,
    MakeShoes = 3,
    MakeWeapon = 4,
    Cook = 5,
    Brew = 6,
    MakeMedicine = 7,
    MakePill = 8,
    Combine = 9,
    Decompose = 10,
    Epurate = 11,
    Enchase = 12,
    Bind = 13,
    Refine = 14,
    Sublime = 15,
    RevivePet = 16,
    TamePet = 17,
    Repair = 18,
    Identify = 19,
    Destroy = 20,
}

impl CraftOperation {
    pub const ALL: [Self; 21] = [
        Self::MakeHat,
        Self::MakeBracer,
        Self::MakeClothes,
        Self::MakeShoes,
        Self::MakeWeapon,
        Self::Cook,
        Self::Brew,
        Self::MakeMedicine,
        Self::MakePill,
        Self::Combine,
        Self::Decompose,
        Self::Epurate,
        Self::Enchase,
        Self::Bind,
        Self::Refine,
        Self::Sublime,
        Self::RevivePet,
        Self::TamePet,
        Self::Repair,
        Self::Identify,
        Self::Destroy,
    ];

    pub fn from_u8(value: u8) -> Option<Self> {
        Self::ALL.get(usize::from(value)).copied()
    }

    pub fn from_source_name(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|operation| operation.source_name() == value)
    }

    pub const fn source_name(self) -> &'static str {
        match self {
            Self::MakeHat => "造帽子",
            Self::MakeBracer => "造护腕",
            Self::MakeClothes => "造衣物",
            Self::MakeShoes => "制造鞋",
            Self::MakeWeapon => "造武器",
            Self::Cook => "烹饪",
            Self::Brew => "酿酒",
            Self::MakeMedicine => "制药",
            Self::MakePill => "炼丹",
            Self::Combine => crate::tr!("合成"),
            Self::Decompose => crate::tr!("分解"),
            Self::Epurate => crate::tr!("精炼"),
            Self::Enchase => crate::tr!("镶嵌"),
            Self::Bind => crate::tr!("认主"),
            Self::Refine => crate::tr!("炼化"),
            Self::Sublime => crate::tr!("升华"),
            Self::RevivePet => "复活",
            Self::TamePet => crate::tr!("驯化"),
            Self::Repair => crate::tr!("修理"),
            Self::Identify => crate::tr!("鉴定"),
            Self::Destroy => crate::tr!("销毁"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum CraftPhase {
    #[default]
    Unspecified = 0,
    Pending = 1,
    Completed = 2,
    /// KmCombined::EnhanceItem's 确定/取消 box (Combined.cpp:1299-1319): open
    /// the 生活技能 window and, when `reason` is non-empty, ask it. OK sends
    /// `C2sCraft { action: 21 }`.
    Confirm = 3,
}

impl CraftPhase {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Pending,
            2 => Self::Completed,
            3 => Self::Confirm,
            _ => Self::Unspecified,
        }
    }
}

/// Source shop families. Normal shops spend carried gold; the selected
/// 藏珍阁 path spends character item-gold (元宝).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ShopKind {
    #[default]
    Unspecified = 0,
    Normal = 1,
    Cash = 2,
}

impl ShopKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Normal,
            2 => Self::Cash,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ShopCurrency {
    #[default]
    Unspecified = 0,
    Gold = 1,
    ItemGold = 2,
}

impl ShopCurrency {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Gold,
            2 => Self::ItemGold,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShopItemView {
    pub item_id: String,
    pub item_name: String,
    pub unit_price: u64,
    pub currency: ShopCurrency,
    /// The selected lists have unlimited stock and therefore use -1.
    pub stock: i32,
    /// False preserves source entries displayed by the client but rejected by
    /// server ItemList/ShopItem authority.
    pub available: bool,
    pub hud_x: i32,
    pub hud_y: i32,
    pub configured_quantity: u16,
    /// 藏珍阁 rows only: the delivered item's `ShopItem.txt` attributes
    /// (`KmItemShop::LoadItem`); zero/`Unspecified` on NPC-shop rows.
    pub item_class: i32,
    pub quality: i32,
    pub wu_xing: crate::wu_xing::WuXing,
    pub bound: bool,
    pub appearance_flags: u32,
    /// Local calendar day the delivered item lasts through, 0 = no expiry.
    pub expires_at_day: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VendingListing {
    pub slot: u8,
    pub item: ItemSlot,
    pub unit_price: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VendingWord {
    pub author: String,
    pub word: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TradeOfferItem {
    pub slot: u8,
    pub item: ItemSlot,
}

/// Outcome of one authoritative action decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ActionResultKind {
    #[default]
    Unspecified = 0,
    Accepted = 1,
    Rejected = 2,
    Hit = 3,
    Miss = 4,
    Killed = 5,
}

impl ActionResultKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Accepted,
            2 => Self::Rejected,
            3 => Self::Hit,
            4 => Self::Miss,
            5 => Self::Killed,
            _ => Self::Unspecified,
        }
    }
}

/// Authoritative browser presentation boundary for one released source magic
/// object graph. Values are append-only on every production transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum SkillPresentationKind {
    #[default]
    Unspecified = 0,
    Released = 1,
    Retired = 2,
    ActorEffect = 3,
    Preparing = 4,
    Cancelled = 5,
}

impl SkillPresentationKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Released,
            2 => Self::Retired,
            3 => Self::ActorEffect,
            4 => Self::Preparing,
            5 => Self::Cancelled,
            _ => Self::Unspecified,
        }
    }
}

/// Ephemeral source task presentation delivered to every connected current-map
/// subscriber. It is intentionally distinct from combat `SkillPresentation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum MapPresentationKind {
    #[default]
    Unspecified = 0,
    SelfAttachedEffect = 1,
    WeatherLayer = 2,
}

impl MapPresentationKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::SelfAttachedEffect,
            2 => Self::WeatherLayer,
            _ => Self::Unspecified,
        }
    }
}

/// Private selected-client window command emitted by source task hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TaskPanelKind {
    #[default]
    Unspecified = 0,
    Shop = 1,
    Store = 2,
    TopTen = 3,
    Equipment = 4,
    Help = 5,
    Revive = 6,
    RevivePet = 7,
    TamePet = 8,
}

impl TaskPanelKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Shop,
            2 => Self::Store,
            3 => Self::TopTen,
            4 => Self::Equipment,
            5 => Self::Help,
            6 => Self::Revive,
            7 => Self::RevivePet,
            8 => Self::TamePet,
            _ => Self::Unspecified,
        }
    }
}

/// Player name colour from ascension level (飞升 m_Class).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum AscClass {
    #[default]
    Mortal = 0,
    First = 1,
    Second = 2,
    Third = 3,
    Fourth = 4,
    Fifth = 5,
}

/// Ascension path choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum AscPath {
    #[default]
    None = 0,
    Immortal = 1, // 修仙
    Demon = 2,    // 修魔
}

