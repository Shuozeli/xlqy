//! Wire actions (`ServerAction`) emitted by the reducer and destructive-discard
//! targets (`DiscardTarget`).

use super::trade_intent::TradeIntent;
use super::super::model::SlotRef;
use super::super::{ShopItemService, VendingCommand};

/// Three distinct source rules. Every destructive action must carry the
/// stamp captured when the player chose the item, never a fresh lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscardTarget {
    Drop { slot: u16, quantity: u16 },
    Menu(u16),
    Craft(u32),
}

impl DiscardTarget {
    pub fn slot(self) -> SlotRef {
        match self {
            Self::Drop { slot, .. } | Self::Menu(slot) => SlotRef::Bag(u32::from(slot)),
            Self::Craft(slot) => SlotRef::LifeSkill(slot),
        }
    }
}

/// What is actually sent to the server (mirrors the existing action wire
/// `{"action":verb,"arg":arg,"idx":idx}`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerAction {
    Discard {
        target: DiscardTarget,
        guard: u64,
    },
    AssistantStatistics(crate::assistant::statistics::Action),
    AssistantFilters(crate::assistant::filters::Command),
    AssistantChat(crate::assistant::chat::Edit),
    AssistantBasic(crate::assistant::basic::Edit),
    AssistantLearning(crate::assistant::basic::LearningDiscipline),
    AssistantExchange(crate::assistant::basic::ExchangeCommand),
    AssistantActivityEnabled { kind: u8, enabled: bool },
    AssistantMedicine(crate::assistant::medicine::Edit),
    AssistantProtection(crate::assistant::protection::Edit),
    AssistantSkill(crate::assistant::AssistantSkillEdit),
    AssistantWindow(crate::assistant::window::WindowCommand),
    RequestRanking(crate::ranking::RankingCategory),
    RequestPlayerLog(crate::player_log::LogRequest),
    /// 挂机 status / 离线挂机 (`C2sAfkRequest`).
    Afk(crate::afk::AfkRequest),
    /// In-game language switch (`C2sSetLocale`).
    SetLocale(crate::i18n::Locale),
    /// 教程: the shell opens the page in the system's browser; the server hears
    /// nothing of it.
    OpenGuide(crate::guide_links::GuideTopic),
    /// 福利 / 活动大使 request (`C2sWelfareRequest`).
    Welfare(crate::welfare::WelfareAction),
    Mailbox(crate::mailbox::MailboxAction), // 邮箱 request (`C2sMailboxRequest`)
    Feedback(crate::feedback::FeedbackRequest), // 问题反馈 (`C2sFeedback`)
    V3(crate::v3_ui::V3ActionRequest), // XLQY 3.0 live gameplay action (`C2sV3Action`)
    Act {
        verb: String,
        arg: String,
        idx: u64,
    },
    Trade(TradeIntent),
    Chat {
        channel: u8,
        text: String,
        to: String,
        /// The place of what the line shows; empty for none.
        show: String,
    },
    /// Exact source Combined operation. Quantity is explicit because the
    /// medicine/cooking families accept a 1..=99 batch count.
    Craft {
        action: u8,
        recipe: String,
        quantity: u8,
    },
    /// Ask the server for the 炼化 (14) / 升华 (15) cost confirm of the first
    /// Combined-box item (CheckRefine / CheckSublime).
    CraftPrompt { action: u8 },
    /// Generic FlatBuffers item-container transfer. Storage uses the same
    /// authoritative server operation as bag/craft/cursor rather than a local
    /// mirror or renderer-specific command string.
    MoveItem {
        from: SlotRef,
        to: SlotRef,
    },
    StoreBatch {
        deposit: bool,
        picks: Vec<(u16, u64)>,
    },
    /// Positive deposits character gold; negative withdraws warehouse gold.
    TransferStoreGold {
        amount: i64,
    },
    /// Run the original selected-client 藏珍阁 menu on the server.  This is
    /// deliberately distinct from opening a known NPC shop.
    OpenCashShopMenu,
    OpenAssistantShop(crate::assistant::items::AssistantShop),
    BuyItem {
        shop_id: String,
        npc_id: String,
        item_name: String,
        quantity: u16,
    },
    SellItem {
        shop_id: String,
        npc_id: String,
        bag_slot: u16,
        quantity: u16,
    },
    /// Original Assistant.cpp delegates to Equip::UseItem / Shop::SaleItem
    /// without requiring an NPC shop window to be open.
    InventoryItem {
        operation: crate::assistant::items::ItemOperation,
        bag_slot: u16,
        quantity: u16,
    },
    ItemService {
        service: ShopItemService,
        container: SlotRef,
        all_items: bool,
        shop_id: String,
        npc_id: String,
    },
    Vending {
        command: VendingCommand,
        target_id: String,
        slot: u8,
        unit_price: u64,
        advertisement: String,
    },
    BuyVendingItem {
        seller_id: String,
        slot: u8,
        quantity: u16,
        expected_unit_price: u64,
    },
    /// Client-local source `SearchNpc` + `AutoMove` effect. It is typed so the
    /// selected query row cannot be confused with an arbitrary server verb.
    NavigateTaskNpc {
        query_index: usize,
    },
    /// Client-local `KmSearchNpc` destination selected from the typed static
    /// map declaration. The server still validates each movement checkpoint.
    NavigateNpc {
        name: String,
        x: i32,
        y: i32,
    },
    /// Client-local walk to a linked place of a quest text, over several maps
    /// when it must. The server validates each movement as usual.
    GoTo(crate::wayfinding::LinkTarget),
    ToggleMount,
    Sit,
    AppearanceAction(u8),
    SetPkMode(u8),
    Quit,
    ReturnToLogin,
    EquipmentUpgrade(crate::equipment_upgrade::EquipmentUpgradeRequest),
    EquipmentRefine(crate::equipment_refine::EquipmentRefineRequest),
    EquipmentInlay(crate::equipment_inlay::EquipmentInlayRequest),
    EquipmentRecycle(crate::equipment_recycle::EquipmentRecycleRequest),
}

impl ServerAction {
    pub(crate) fn act(verb: &str, arg: &str, idx: u64) -> Self {
        Self::Act { verb: verb.into(), arg: arg.into(), idx }
    }
}
