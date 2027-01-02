//! The semantic intent vocabulary (`UiEvent`) components emit, plus the wire
//! `ServerAction`. Components ONLY emit these; [`super::reduce`] does the rest.
use super::model::{
    ExitChoice, HudPopup, ItemRef, ScreenMode, SlotRef, StoreGoldDirection, SystemOption, WindowId,
};
use super::{AssistantSetting, AssistantTab, ItemKind, ShopItemService, VendingCommand};

// ─────────────────────────── events / intents ───────────────────────────

/// Semantic intents emitted by pure component draw fns (NOT raw input). Grown as
/// components are added.
pub use crate::stat::Stat;

mod trade_intent;
pub use trade_intent::{CraftList, TradeAct, TradeIntent};

mod social;
pub use social::{FriendTab, SocialAct, TeamAct};
/// 任务窗底部按钮
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskAct {
    Reset,
    Query,
    Hint,
}

pub use crate::chat_player_menu::ChatPlayerAction;
pub use crate::player_menu::{PlayerMenu, PlayerMenuAction};

pub use crate::team_modes::{TeamExpMode, TeamItemMode};
/// 聊天频道
mod chat;
pub use chat::{ChatChannel, ChatFocus, ChatHistoryKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuildAct {
    PublishNotice,
    DeleteNotice,
    AssignRank,
    AssignTitle,
    KickMember,
    Leave,
    TransferMaster,
    Donate,
}

/// The COMPLETE UI event vocabulary — every semantic interaction a component can
/// emit. Components ONLY emit these; `reduce` is the ONLY thing that mutates the
/// model / talks to the server. (Raw mouse/keys never leave the view layer.)
#[derive(Clone)]
pub enum UiEvent {
    EquipmentUpgrade(crate::equipment_upgrade::EquipmentUpgradeUiEvent),
    EquipmentWorkshop(crate::equipment_workshop::EquipmentWorkshopUiEvent),
    /// The 生活技能 box worked by taps (`crate::craft_box`).
    CraftBox(crate::craft_box::CraftBoxUiEvent),
    EquipmentRefine(crate::equipment_refine::EquipmentRefineUiEvent),
    EquipmentInlay(crate::equipment_inlay::EquipmentInlayUiEvent),
    EquipmentRecycle(crate::equipment_recycle::EquipmentRecycleUiEvent),
    /// 自动强化 panel (`crate::auto_enhance`).
    AutoEnhance(crate::auto_enhance::AutoEnhanceUiEvent),
    AssistantStatistics(crate::assistant::statistics::Action),
    AssistantFilters(crate::assistant::filters::Command),
    AssistantChat(crate::assistant::chat::Edit),
    AssistantBasic(crate::assistant::basic::Edit),
    AssistantLearning(crate::assistant::basic::LearningDiscipline),
    AssistantExchangeSelection(crate::assistant::basic::ExchangeKind),
    AssistantExchange(crate::assistant::basic::ExchangeCommand),
    AssistantActivityEnabled {
        kind: u8,
        enabled: bool,
    },
    AssistantMedicine(crate::assistant::medicine::Edit),
    AssistantProtection(crate::assistant::protection::Edit),
    AssistantSkill(crate::assistant::AssistantSkillEdit),
    AssistantWindow(crate::assistant::window::WindowEvent),
    Ranking(crate::ranking::RankingEvent),
    PlayerLog(crate::player_log::PlayerLogEvent),
    // ── window state machines (点击 HUD 键 / 快捷键 / 窗口 ✕) ──
    ToggleWindow(WindowId),
    /// The one button for both windows: open what is closed, or close both.
    ToggleCharacterAndSkill,
    OpenWindow(WindowId),
    CloseWindow(WindowId),

    // ── cursor-as-container item movement (源 → Cursor → 目标) ──
    /// the ONE move interaction. `occupant` = what's in the clicked slot now.
    SlotClicked {
        slot: SlotRef,
        occupant: Option<ItemRef>,
    },
    OpenItemMenu {
        slot: SlotRef,
        occupant: ItemRef,
        anchor_x: i32,
        anchor_y: i32,
    },
    CloseItemMenu,
    ActivateItemMenu(u8),
    /// Source `KmEquip::m_LockButton` (`加锁` / `解锁`, `Equip.cpp:82-88`).
    InventoryLockToggle { locked: bool },
    /// Reconcile the authoritative source m_PickItem without replacing an
    /// unrelated local drag already in progress.
    SyncServerCursor(Option<ItemRef>),
    CancelCarry,       // 右键 / Esc → 放回源格
    UseSlot(SlotRef),  // 双击/右键使用(吃药/学技能书…)
    DropSlot(SlotRef), // 丢到地上

    // ── inventory (背包) ──
    SortBag,      // 整理
    BagPage(u32), // 翻到第 n 页 (前端翻页)

    // ── character (角色) ── 加点是本地暂存，确定/取消才落地
    AllocStat(Stat),  // 力/敏/体/魂 +1 (暂存)
    ConfirmAlloc,     // 确定 → 发服务器
    CancelAlloc,      // 取消 → 清暂存
    SetPortrait(i64), // 换头像 (`<`/`>` 循环 0–50) → 发 "头像"

    // ── skill (法术技能) ──
    Cast(String),         // 施放技能 id
    UpgradeSkill(String), // 升级技能 (右键加点)
    SkillPage(u8),        // 切技能页 (门派系1/2/3 + 生活)

    // ── life skill / Combined.cpp ──
    SelectCraftOperation(u8),
    SelectCraftRecipe(usize),
    ScrollCraftList {
        list: CraftList,
        line: usize,
    },
    /// 开始 with `items` occupied Combined slots (KmCombined::CombItem).
    StartCraft { action: u8, recipe: String, items: u8 },

    // ── task (任务) ──
    SelectTask(usize),
    TaskAction(TaskAct),
    SelectQueryRow(usize),  // 任务查询弹窗：选中查询列表某行
    AutoFindTask,           // 「自动寻找」→ 寻路到该 NPC
    ScrollTaskQuery(usize), // KmUiListBox 滚动：首个可见行

    // ── current-map NPC query (original KmSearchNpc) ──
    SelectNpcSearchRow(usize),
    ScrollNpcSearch(usize),
    AutoFindNpc {
        name: String,
        x: i32,
        y: i32,
    },

    /// A linked name, map or cell of a quest text (`wayfinding`).
    GoTo(crate::wayfinding::LinkTarget),

    // ── original Shop.cpp ──
    /// HUD 藏珍阁按钮：请求服务端运行原版九分类商店脚本。
    OpenCashShopMenu,
    ShopBuyRequested {
        shop_kind: crate::ShopKind,
        shop_id: String,
        npc_id: String,
        item_name: String,
        item_kind: ItemKind,
    },
    ShopSellRequested {
        shop_id: String,
        npc_id: String,
        bag_slot: u16,
        quantity: u16,
    },
    SetShopService(Option<ShopItemService>),
    ApplyShopService {
        service: ShopItemService,
        slot: SlotRef,
        shop_id: String,
        npc_id: String,
    },
    ApplyShopServiceAll {
        service: ShopItemService,
        shop_id: String,
        npc_id: String,
    },
    // ── original SaleItem.cpp / BuyItem.cpp ──
    VendingAdvertisementInputRequested,
    VendingToggleRequested {
        on_sale: bool,
    },
    VendingPriceInputRequested {
        slot: u8,
    },
    VendingBuyRequested {
        seller_id: String,
        slot: u8,
        available: u16,
        expected_unit_price: u64,
    },
    VendingMessagesRequested {
        seller_id: String,
    },
    VendingWordDraftChanged(String),
    VendingWordSelected {
        index: usize,
        author: String,
    },
    VendingWordPostRequested {
        seller_id: String,
    },
    VendingWordDeleteRequested {
        seller_id: String,
        index: u8,
    },

    // ── 周围玩家列表 (交互键) ──
    SelectNearby(usize), // 选中周围玩家某行
    Social(SocialAct),   // 对选中玩家: 组队/交易/好友/私聊

    // ── 社交三窗 ──
    SelectTeamMember(usize),
    TeamAction(TeamAct),
    TeamExpMode(TeamExpMode),
    TeamItemMode(TeamItemMode),
    SelectFriend(usize),  // 点击好友行 (本地选中; 离线 → inline 好感)
    FriendInspect(usize), // 原版行点击: 选中并请求在线好友资料
    FriendScroll(usize),  // 原版 KmUiListBox::SetLineIndex，以行为单位
    SeePlayer(crate::player_sheet::SheetPage, String), // 看某人的资料/属性/座标/装备
    FriendTab(FriendTab), // 切 好友/仇人/屏蔽
    FriendAdd,            // 「添加」→ 弹输入框 modal
    FriendDelete,         // 「删除」→ 好友tab弹确认modal, 其它直接删
    FriendInvitationDecision {
        requester: String,
        accept: bool,
    },
    TradeAction(TradeAct), // 锁定/交易/取消
    TradeGoldInputRequested,
    StorageEdit(crate::warehouse::Edit),
    StoreBatch {
        deposit: bool,
        picks: Vec<(u16, u64)>,
    },
    StoreGoldInputRequested {
        direction: StoreGoldDirection,
        available: u64,
    },
    TeamInvitationDecision {
        leader: String,
        accept: bool,
    },
    TeamApplicationRequest {
        leader: String,
    },
    TeamApplicationDecision {
        applicant: String,
        accept: bool,
    },
    TradeInvitationDecision {
        partner_name: String,
        accept: bool,
    },

    // ── guild (帮派) ──
    SelectGuildMember(usize),
    SelectGuildNotice(usize),
    GuildAction(GuildAct),
    /// SeeGroup.cpp 加入 (`invite == false`, 申请加入帮派) or 邀请
    /// (`invite == true`, 邀请加入帮派), addressed to the inspected player.
    SeeGroupAction {
        invite: bool,
    },
    GuildInvitationDecision {
        guild_name: String,
        accept: bool,
    },
    GuildApplicationDecision {
        applicant: String,
        accept: bool,
    },

    // ── modal 解算 ──
    ModalConfirm, // 确认框「确定」→ 执行携带的动作
    ModalCancel,  // 关闭 modal (不执行)
    ShowNotice(String), // GpGame->ShowMessage(Text): KmMessageBox, no OK event
    /// Server 欧冶子 `EnhanceItem()`: open 生活技能 and, when non-empty, ask the
    /// 确定开始强化吗？ sentence (KmCombined::EnhanceItem).
    EnhancePrompt(String),
    /// The server's 炼化/升华 confirm sentence (`ok`) or refusal text.
    CraftPrompt { action: u8, ok: bool, sentence: String },
    ModalDraftChanged(String),
    ModalInput(String), // 输入框「提交」→ 发 act(verb, text)

    // ── NPC dialogue (typed; separate from generic local modals) ──
    DialogueContinue,
    DialogueChoose(u32),
    DialogueClose,
    DialogueCancel,
    DialogueSubmit(String),

    // ── quick bars (底部快捷栏) ──
    PickSkill(String),
    AssignPickedSkill(u32),
    DropPickedSkill,
    QuickSkill(u32), // 第 n 格施放
    /// Status.cpp SkillMouseDown left button: place the held skill (taking
    /// whatever occupied the slot into the hand) or pick the slot's skill up.
    QuickSkillSlotClicked {
        slot: u32,
        occupant: Option<String>,
    },
    /// Status.cpp SkillMouseDown right: select an occupied slot's skill, no cast.
    SelectQuickSkill(u32),
    QuickItem(u32), // 第 n 格使用

    // ── chat (聊天) ──
    ChatChannel(ChatChannel),
    ChatChannelMenu,
    ChatChannelFilter(u8),
    ChatChannelSwitch(u8), // Channel.cpp:49-60 menu m_Switch: silent toggle
    /// Chat window: open a tab.
    ChatTab(crate::chat_window::ChatTab),
    /// Chat window: open the private lines with one person, or with everybody.
    ChatPartner(Option<String>),
    ChatLootInOverview,
    ChatPhraseMenu,
    ChatNextTextSize,
    /// Chat window: the people around in place of the open tab.
    ChatPeople,
    ChatSearch(String),
    /// Chat window: the one kind of line the 系统 tab shows.
    ChatOnlyKind(Option<crate::world::SystemLineKind>),
    /// Chat popup / HUD chat log: moved or resized.
    ChatPopupPlace(crate::chat_window::PopupPlace),
    HudChatPlace(crate::chat_window::HudChatPlace),
    HudChatCompact(bool),
    HudChatFold(bool),
    SideChatOpen(bool),
    /// 【系】 box: rows, kinds, presets, menu, clear.
    SystemBoxRows(u8),
    SystemBoxKind(crate::world::SystemLineKind),
    SystemBoxShort,
    SystemBoxPreset(crate::chat_window::SystemFilterPreset),
    SystemBoxMenu,
    /// 【系】 box: empty it; the log keeps every line.
    SystemBoxClear,
    /// Chat window: walk to a place named in a line.
    ChatPlace(crate::v3_ui::UiChatCoord),
    /// Chat window: put my own place into the line I am writing.
    ChatInsertMyPlace,
    /// Chat window: put a ready phrase into the line I am writing.
    ChatInsertText(String),
    /// Speak to somebody: "@name" in the line I am writing.
    ChatMention(String),
    /// Name something of mine in chat (`bag:<n>`, `equip:<n>`, or `piece:<item_uid>`).
    ChatShow { place: String, name: String },
    ChatFocus(ChatFocus),
    ChatTargetChanged(String),
    ChatPlayerMenuOpened {
        name: String,
        x: i16,
        y: i16,
    },
    ChatPlayerMenuClosed,
    ChatPlayerAction(ChatPlayerAction),
    /// World Ctrl+right-click on a player, or right-click on a team list row.
    PlayerMenuOpened(PlayerMenu),
    PlayerMenuClosed,
    PlayerMenuAction(PlayerMenuAction),
    /// Source ChatLog/PageUp and PageDown resolve their bounded line index in
    /// the renderer, where the current visible message count is known.
    ChatScroll(usize),
    /// Source SystemLog owns an independent line index and scrollbar.
    SystemLogScroll(usize),
    ChatHistoryMenu(ChatHistoryKind),
    ChatHistorySelected {
        kind: ChatHistoryKind,
        index: usize,
    },
    ChatHistoryClosed,
    /// KmUiEditBox.cpp OnKeyDown: Up (`ListUp`) or Down (`ListDown`) in a
    /// focused chat editor recalls that editor's own send history.
    ChatHistoryRecall {
        kind: ChatHistoryKind,
        older: bool,
    },
    ChatDraftChanged(String),
    ChatSubmit(String),
    /// Alt+7: Status.cpp SetChannel(6) re-opens the system log.
    ChatSystemChannel,
    /// GameMain.cpp:618-631: a ground click while the cursor holds an item
    /// asks to destroy it (KmEquip::DropItem); while it holds a skill the
    /// skill is dropped (KmMySkill::DropPickSkill). The player never walks.
    GroundClickWhileCarrying,
    /// GameMain.cpp:595-604 / SmallMap.cpp GetAutoMovePiont: a left click on
    /// the minimap auto-moves to that world point.
    /// Right-drag on the minimap: show this image point at its centre.
    MinimapPan {
        x: i32,
        y: i32,
    },
    MinimapWalk {
        x: i32,
        y: i32,
    },
    /// Menu.cpp OnMinimize -> SmallMap.cpp Search: open the
    /// "请输入NPC名称或坐标：" prompt for the current map's NPCs.
    OpenNpcLocatePrompt {
        npcs: Vec<crate::MapNpcPlacement>,
    },
    ChatClearRequested,
    ChatClearConfirmed,
    ChatClearCancelled,
    ChatColorMenu,
    ChatColorSelected(u8),

    // ── 仙侣助手 local configuration ──
    AssistantTab(AssistantTab),
    AssistantItems(crate::assistant::items::ItemListEvent),
    AssistantTasks(crate::assistant::tasks::TaskPageEvent),
    AssistantSetting(AssistantSetting),

    // ── 系统设置 (Option.cpp, 语言 / Language, 画面缩放; client-local typed state) ──
    ToggleSystemOption(SystemOption),
    SetScreenMode(ScreenMode),
    SetLocale(crate::i18n::Locale),
    OpenGuide(crate::guide_links::GuideTopic), // 教程: a page of the website's guide
    SystemSettings(crate::system_settings::SystemSettingsEvent),

    // ── source Status.cpp fly-out menus / panels ──
    ToggleHudPopup(HudPopup),
    CloseHudPopup,
    SelectHudAction(u8),
    Pk(crate::pk_mode::PkUiEvent),
    SelectHelpPage(u8),
    ExitChoice(ExitChoice),
    CycleMinimapSize,
    ResizeMinimap(i8),
    /// HUD 活动 shortcut beside the minimap.
    ActivityShortcut(crate::activity_shortcuts::ActivityShortcut),
    ActivityHub(crate::activity_hub::ActivityHubEvent), // 活动中心 and daily tracker
    Mailbox(crate::mailbox_window::MailboxEvent), // 邮箱 window intents + status frames
    Feedback(crate::feedback::FeedbackEvent), // 问题反馈 window intents + the answer
    V3Action(crate::v3_ui::V3ActionRequest), // XLQY 3.0 live gameplay actions (`C2sV3Action`)
    DailyPanel(crate::daily_panel::DailyEvent),   // 每日日常 panel intents

    // ── world actions from the HUD ──
    Autoplay, // 全局助手启停意图；由运行时根据服务端状态决定 Start/Stop。
    Mount,    // 上/下坐骑
    Rest,     // 打坐
    Revive,   // 复活
    Interact, // 拾取/交互
}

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
