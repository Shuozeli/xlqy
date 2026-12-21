//! Identity enums + persistent UI state. ONLY [`super::reduce::reduce`] mutates
//! [`UiModel`]; everything here is plain data + serialization. (The bin wraps
//! `UiModel` in a Bevy `Resource` newtype; core itself stays bevy-free.)
use std::collections::HashMap;

use super::event::{ChatChannel, ChatFocus, ChatHistoryKind};
use super::{AssistantModel, ShopItemService};

mod system_option;
pub use system_option::SystemOption;

/// Product inventory capacity. Each page intentionally preserves the source
/// client's 8×5 geometry while global slot ids remain stable across pages.
pub const BAG_PAGE_SLOTS: u32 = 40;
pub const BAG_PAGE_COUNT: u32 = 5;
pub const BAG_SLOT_COUNT: u32 = BAG_PAGE_SLOTS * BAG_PAGE_COUNT;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ScreenMode {
    Windowed,
    #[default]
    Fullscreen,
}

/// Source `Status.cpp` fly-out surfaces owned by the persistent HUD rather
/// than by the fixed left/right window stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudPopup {
    Battle,
    Action,
    Help,
    Exit,
    WorldMap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitChoice { SystemOptions, OfflineTrust, ReturnToLogin, Quit, Return }

// ───────────────────────────── identity enums ─────────────────────────────

/// Every fixed-dock window/panel that owns an open/close state machine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WindowId {
    Character,       // 角色 / 人物状态
    Inventory,       // 背包
    Skill,           // 法术技能
    Task,            // 任务
    TaskQuery,       // 任务NPC查询 (任务窗「查询」弹出的独立窗)
    Nearby,          // 周围玩家列表 (交互键 → KmMpcView); 选中→组队/交易/好友/私聊
    UserData,        // 用户资料 (KmUserDataLog); 点在线好友「看好友」弹出, 9 字段
    LifeSkill,       // 生活技能 (Combined) — 4×8 材料物品栏
    Storage,         // 珍藏阁 / 仓库
    NpcSearch,       // NPC 查询 / 自动寻路 (原版 KmSearchNpc)
    Shop,            // 商城
    VendingSeller,   // 我的商店 / 摆摊
    VendingBuyer,    // 查看其他玩家摆摊
    VendingMessages, // 摆摊留言 (LeaveWordLog.cpp)
    Trade,           // 交易
    Team,            // 组队
    Friend,          // 好友
    Guild,           // 帮派
    Assistant,       // 仙侣助手
    TopTen,          // 仙侣风云榜 (independent source window)
    System,          // 系统设置
    PlayerLog,       // 日志 (server-kept event log; no source window)
    ActivityHub,     // 现代日常活动中心 (standalone daily/welfare/weekly/dungeon/calendar)
    Mailbox,         // 邮箱 (server-kept reward mails; no source window)
}
mod window_names;
impl WindowId {
    /// Source `m_X, m_Y` of windows managed by the original `m_UiList`
    /// replacement rule (`KmUiList::Hide(X, Y)`): opening one hides the
    /// others at the same origin. `None` windows (separate tool windows,
    /// popups and the ones the web client keeps independent today) never
    /// take part in replacement.
    pub const fn replacement_origin(self) -> Option<(i16, i16)> {
        match self {
            Self::Character
            | Self::LifeSkill
            | Self::Task
            | Self::Trade
            | Self::Storage
            | Self::Shop
            | Self::VendingSeller
            | Self::VendingBuyer => Some((0, 18)),
            Self::Inventory
            | Self::Skill
            | Self::TaskQuery
            | Self::Nearby
            | Self::Team
            | Self::System
            | Self::NpcSearch => Some((490, 18)),
            Self::Guild => Some((150, 50)),
            Self::UserData
            | Self::VendingMessages
            | Self::Friend
            | Self::Assistant
            | Self::TopTen
            | Self::PlayerLog
            | Self::ActivityHub
            | Self::Mailbox => None,
        }
    }

    pub const ALL: [Self; 24] = [
        Self::Character,
        Self::Inventory,
        Self::Skill,
        Self::Task,
        Self::TaskQuery,
        Self::Nearby,
        Self::UserData,
        Self::LifeSkill,
        Self::Storage,
        Self::NpcSearch,
        Self::Shop,
        Self::VendingSeller,
        Self::VendingBuyer,
        Self::VendingMessages,
        Self::Trade,
        Self::Team,
        Self::Friend,
        Self::Guild,
        Self::Assistant,
        Self::TopTen,
        Self::System,
        Self::PlayerLog,
        Self::ActivityHub,
        Self::Mailbox,
    ];
}

/// Equipment paper-doll parts (原版装备栏部位).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EquipSlot {
    Head,
    Body,
    Ring1,
    Ring2,
    Wrist,
    Robe,
    Foot,
    Weapon,
    Mount,
    Pet,
}
impl EquipSlot {
    /// server equip-slot index (matches the game's equip array `i`).
    pub fn to_idx(self) -> u32 {
        match self {
            EquipSlot::Head => 0,
            EquipSlot::Body => 1,
            EquipSlot::Ring1 => 2,
            EquipSlot::Ring2 => 3,
            EquipSlot::Wrist => 4,
            EquipSlot::Robe => 5,
            EquipSlot::Foot => 6,
            EquipSlot::Weapon => 7,
            EquipSlot::Mount => 8,
            EquipSlot::Pet => 9,
        }
    }
    pub fn from_idx(i: u32) -> Option<Self> {
        Some(match i {
            0 => EquipSlot::Head,
            1 => EquipSlot::Body,
            2 => EquipSlot::Ring1,
            3 => EquipSlot::Ring2,
            4 => EquipSlot::Wrist,
            5 => EquipSlot::Robe,
            6 => EquipSlot::Foot,
            7 => EquipSlot::Weapon,
            8 => EquipSlot::Mount,
            9 => EquipSlot::Pet,
            _ => return None,
        })
    }

    /// The selected Windows build stores an equipment *kind* (0–8) in item
    /// definitions. Ten paper-doll slots exist because kind 2 has two rings.
    pub fn accepts_kind(self, kind: u8) -> bool {
        const SOURCE_SLOT_KINDS: [u8; 10] = [0, 1, 2, 2, 3, 4, 5, 6, 7, 8];
        SOURCE_SLOT_KINDS[self.to_idx() as usize] == kind
    }

    pub fn first_for_kind(kind: u8) -> Option<Self> {
        (0..10)
            .filter_map(Self::from_idx)
            .find(|slot| slot.accepts_kind(kind))
    }
}

/// A concrete slot anywhere an item can live. EVERY item move routes through
/// `Cursor`: 源 → Cursor → 目标. The cursor holds at most one item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlotRef {
    Cursor,
    Bag(u32),
    Equip(EquipSlot),
    QuickItem(u32), // 底部快捷物品栏 (5 格)
    LifeSkill(u32), // 生活技能窗 4×8 = 32 材料格
    Trade(u32),     // 交易栏
    Storage(u32),   // 珍藏阁
    Sale(u32),      // 摆摊物品栏
}
impl SlotRef {
    pub fn name(self) -> String {
        match self {
            SlotRef::Cursor => "Cursor".into(),
            SlotRef::Bag(i) => format!("Bag:{i}"),
            SlotRef::Equip(s) => format!("Equip:{}", s.to_idx()),
            SlotRef::QuickItem(i) => format!("QuickItem:{i}"),
            SlotRef::LifeSkill(i) => format!("LifeSkill:{i}"),
            SlotRef::Trade(i) => format!("Trade:{i}"),
            SlotRef::Storage(i) => format!("Storage:{i}"),
            SlotRef::Sale(i) => format!("Sale:{i}"),
        }
    }
    /// parse "Bag:3" / "Equip:7" / "Cursor" …
    pub fn parse(container: &str, idx: u32) -> Option<Self> {
        Some(match container {
            "Cursor" => SlotRef::Cursor,
            "Bag" if idx < BAG_SLOT_COUNT => SlotRef::Bag(idx),
            "Equip" => SlotRef::Equip(EquipSlot::from_idx(idx)?),
            "QuickItem" => SlotRef::QuickItem(idx),
            "LifeSkill" => SlotRef::LifeSkill(idx),
            "Trade" => SlotRef::Trade(idx),
            "Storage" => SlotRef::Storage(idx),
            "Sale" if idx < 64 => SlotRef::Sale(idx),
            _ => return None,
        })
    }
}

// ───────────────────────────── model (state) ─────────────────────────────

/// Per-window state machine: `Closed ⇄ Open` + component-local view state
/// (self-managed; never in a central store).
#[derive(Default)]
pub struct WindowState {
    pub open: bool,
    pub tab: u8,
    pub selected: usize,
    pub scroll: f32,
}
impl WindowState {
    pub(crate) fn toggle(&mut self) {
        self.open = !self.open;
    }
    pub(crate) fn set_open(&mut self, v: bool) {
        self.open = v;
    }
}

/// A concrete item (enough to render + carry + emit server moves).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemRef {
    pub id: u64,
    pub name: String,
    pub icon: String,
    pub qty: u32,
    /// Source equipment kind (0–8); kind 2 may target either ring slot.
    pub equip_kind: Option<u8>,
    /// raw index the server uses for this slot (bag index / equip slot index)
    pub server_idx: u64,
    /// Neither usable nor equipment (materials, 符纸-kind 13): the item-menu
    /// 使用 falls through KmEquip::UseItem and sends nothing (ITEM-02).
    pub not_usable: bool,
}

/// The single item held on the cursor (picked up from `source`).
#[derive(Clone)]
pub struct Carried {
    pub source: SlotRef,
    pub item: ItemRef,
}

/// Original `ItemMenu.cpp` seven-row menu.  The selected slot and concrete
/// item identity live in the typed UI model so an egui repaint can never
/// invent or retain a stale menu after the authoritative slot changes.
#[derive(Clone)]
pub struct ItemMenuState {
    pub slot: SlotRef,
    pub item: ItemRef,
    pub anchor_x: i32,
    pub anchor_y: i32,
}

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreGoldDirection {
    Deposit,
    Withdraw,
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
        on_ok: super::event::ServerAction,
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

/// The whole persistent UI state. ONLY `reduce` mutates this.
pub struct UiModel {
    /// Monotonic typed presentation revision. Every event handled by the sole
    /// reducer advances it, so renderers never depend on debug text as an
    /// invalidation signal.
    pub(crate) presentation_revision: u64,
    /// per-window open/close state machines
    pub windows: HashMap<WindowId, WindowState>,
    /// cursor container: `Some` while an item is held (≤1)
    pub carried: Option<Carried>,
    /// Inventory-slot secondary-click menu. Quick items intentionally do not
    /// use this surface; the source client activates those directly.
    pub item_menu: Option<ItemMenuState>,
    /// Original Skill.cpp `m_PickSkill`: a learned active combat skill held on
    /// the mouse until it is placed into an F1..F10 quick slot or cancelled.
    pub picked_skill: Option<String>,
    /// Source `m_FreePick`: the held skill came off the quick bar, so
    /// dropping it frees (clears) it instead of returning it.
    pub picked_skill_from_quick: bool,
    /// Original `KmGame::m_UseSkill`: the last F1..F10 slot selected by a
    /// function key or HUD click. A world right-click starts from this slot.
    pub current_quick_skill: u8,
    /// XLQY 3.0 right-click F1..F6 round-robin cursor: tracks the last fallback
    /// slot cast while `current_quick_skill` was cooling down, and resets to
    /// `None` as soon as `current_quick_skill` is ready again or changed.
    pub right_click_rr_cursor: Option<u8>,
    /// open-order layering for overlapping fixed-dock windows (no dragging)
    pub z_order: Vec<WindowId>,
    /// dialogue / confirm modal
    pub modal: Option<Modal>,
    /// Renderer-independent input state for the active modal.
    pub modal_draft: String,
    /// The first 输入加锁密码： entry (KmEquip `m_Password1`, Equip.cpp:
    /// OnLockAgain), compared with the 重复输入密码： entry before sending.
    pub lock_password_first: Option<String>,
    /// Current-map NPC declaration captured when the 查询NPC坐标 prompt
    /// opened (SmallMap.cpp SearchNpc reads the map's NPC file).
    pub npc_locate_targets: Vec<crate::MapNpcPlacement>,
    /// current chat channel
    pub chat_channel: ChatChannel,
    /// Channel visibility is independent from the selected send channel.
    /// Indices 0..=5 are chat channels and 6 is the system log.
    pub chat_channel_enabled: [bool; 7],
    pub chat_channel_menu_open: bool,
    /// Renderer-independent source focus state. Enter and Tab semantics use
    /// this rather than relying on one egui frame's transient response.
    pub chat_focus: ChatFocus,
    /// Local source-style feedback for validation that cannot be sent.
    pub chat_notice: Option<String>,
    /// Source NameBox value used only by the private channel.
    pub chat_target: String,
    /// ChatMenu sender and the logical cursor position ChatLog captured.
    pub chat_player_menu: Option<String>,
    pub chat_player_menu_anchor: [i16; 2],
    /// World Ctrl+right-click (PopMenu) or team list HUD row menu.
    pub player_menu: Option<crate::player_menu::PlayerMenu>,
    /// Original ChatLog and SystemLog own independent line indices.
    pub chat_scroll: usize,
    pub system_log_scroll: usize,
    /// The two edit boxes own independent, most-recent-first unique histories.
    pub chat_target_history: Vec<String>,
    pub chat_draft_history: Vec<String>,
    /// `KmStrNode::m_Data`: when each draft history entry was last sent, in
    /// [`UiModel::clock_ms`] time. Parallel to `chat_draft_history`.
    pub chat_draft_history_ms: Vec<u64>,
    /// Source `static KmTimer Timer` in SendChatText: the last time a send
    /// passed the 2-second speaking interval check.
    pub chat_last_send_ms: Option<u64>,
    pub portrait_click_ms: [Option<u64>; 2],
    /// Injected monotonic UI clock in milliseconds. The application adapter
    /// writes it once per frame; core logic never reads the system time.
    pub clock_ms: u64,
    pub chat_history_menu: Option<ChatHistoryKind>,
    /// Typed draft owned by the UI model so renderer replacement/repaint never
    /// destroys text that has not been submitted yet.
    pub chat_draft: String,
    /// LeaveWordLog.cpp owns its own 28-character edit box and selected row.
    pub vending_word_draft: String,
    pub vending_word_selected: usize,
    /// Original ColorMenu.cpp keeps one local display colour per source
    /// channel. It is presentation state and is intentionally not sent over
    /// the chat protocol.
    pub chat_colors: [u8; 6],
    pub chat_color_menu_open: bool,
    pub chat_clear_confirmation: bool,
    /// 角色窗加点暂存 [力,敏,体,魂] — staged locally; 确定 flushes to server, 取消 clears
    pub pending_alloc: [i32; 4],
    /// Independent Combined.cpp list selections. These must never share the
    /// combat-skill page index.
    pub craft_operation: u8,
    pub craft_recipe: usize,
    /// Independent first visible rows for Combined.cpp's three KmUiListBoxes.
    pub craft_scroll: [usize; 3],
    /// Original Shop.cpp cursor modes `csCheckUp` / `csRepair`. The shop owns
    /// the mode; inventory clicks merely apply it to an authoritative slot,
    /// and a right-click cancels the cursor (`GameMain.cpp:587-591`).
    pub shop_service: Option<ShopItemService>,
    /// Announcement selection is independent from the member roster selection.
    pub guild_selected_notice: usize,
    /// Player whose guild SeeGroup shows (`GpPopMenu->m_Name`); 加入/邀请 address them.
    pub see_group_player: String,
    /// Client-local `Option.cpp` presentation preferences, never server-owned.
    pub system_options: [bool; 26],
    pub screen_mode: ScreenMode,
    pub settings: crate::system_settings::SystemSettings,
    /// At most one source HUD fly-out is visible. This is independent from the
    /// window z-order so opening a normal panel replaces only its dock peer.
    pub hud_popup: Option<HudPopup>,
    /// Original GameHelp starts on 更新公告 (row 3); rows 0..2 are full-screen.
    pub help_index: u8,
    /// HUD PK mode, switch timer and the PK exit countdown.
    pub pk: crate::pk_mode::PkUiState,
    /// Original KmSmallMap state: 0=160x120, 1=320x240 viewport,
    /// 2=320x240 whole-map projection.
    pub minimap_state: u8,
    /// Source `m_SmallMapMove`: right-drag pan point, kept until a ground click.
    pub minimap_pan: Option<(i32, i32)>,
    /// Source `GpSpc->m_Npc`: the currently locked target entity id, used by
    /// the top HUD target HP bar (`Menu.cpp:432-466`) and persistent ground
    /// selection ring (`GameMain.cpp:78-256`).
    pub locked_target_id: Option<String>,
    pub assistant: AssistantModel,
    pub ranking: crate::ranking::RankingState,
    pub player_log: crate::player_log::PlayerLogWindow,
    pub activity_hub: crate::activity_hub::ActivityHubState,
    pub mailbox: crate::mailbox_window::MailboxState, // 邮箱 status, selection, page
}
impl Default for UiModel {
    fn default() -> Self {
        Self {
            presentation_revision: 0,
            windows: HashMap::new(),
            carried: None,
            item_menu: None,
            picked_skill: None,
            picked_skill_from_quick: false,
            current_quick_skill: 0,
            right_click_rr_cursor: None,
            z_order: Vec::new(),
            modal: None,
            modal_draft: String::new(),
            lock_password_first: None,
            npc_locate_targets: Vec::new(),
            chat_channel: ChatChannel::default(),
            chat_channel_enabled: [true; 7],
            chat_channel_menu_open: false,
            chat_focus: ChatFocus::None,
            chat_notice: None,
            chat_target: String::new(),
            chat_player_menu: None,
            chat_player_menu_anchor: [0, 0],
            player_menu: None,
            chat_scroll: 0,
            system_log_scroll: 0,
            chat_target_history: Vec::new(),
            chat_draft_history: Vec::new(),
            chat_draft_history_ms: Vec::new(),
            chat_last_send_ms: None,
            portrait_click_ms: [None; 2],
            clock_ms: 0,
            chat_history_menu: None,
            chat_draft: String::new(),
            vending_word_draft: String::new(),
            vending_word_selected: 0,
            // KmOption.cpp stores the source RGB565 defaults. Mapped back to
            // the exact ColorMenu.cpp palette entries these are white,
            // magenta, cyan, green, yellow and blue.
            chat_colors: [19, 13, 7, 6, 5, 8],
            chat_color_menu_open: false,
            chat_clear_confirmation: false,
            pending_alloc: [0; 4],
            craft_operation: 0,
            craft_recipe: 0,
            craft_scroll: [0; 3],
            shop_service: None,
            guild_selected_notice: 0,
            see_group_player: String::new(),
            // KmOption::Load defaults; trade/mask (handlers commented out) stay off.
            system_options: [
                true, true, false, true, true, false, true, true, true, true, true, true, true,
                true, true, false, false, false, true, true, true, true, false, true, true, true,
            ],
            screen_mode: ScreenMode::Fullscreen,
            settings: Default::default(),
            hud_popup: None,
            help_index: 3,
            pk: Default::default(),
            minimap_state: 0,
            minimap_pan: None,
            locked_target_id: None,
            assistant: AssistantModel::default(),
            ranking: Default::default(),
            player_log: Default::default(),
            activity_hub: Default::default(),
            mailbox: Default::default(),
        }
    }
}
impl UiModel {
    pub const fn presentation_revision(&self) -> u64 {
        self.presentation_revision
    }
    pub fn is_open(&self, id: WindowId) -> bool {
        self.windows.get(&id).is_some_and(|w| w.open)
    }
    pub fn win(&self, id: WindowId) -> Option<&WindowState> {
        self.windows.get(&id)
    }
    pub(crate) fn win_mut(&mut self, id: WindowId) -> &mut WindowState {
        self.windows.entry(id).or_default()
    }
}

/// Source `m_ChatBox.m_MaxLength` in GBK bytes (Status.cpp:216).
pub const CHAT_DRAFT_MAX_BYTES: usize = 78;
/// Source `m_NameBox.m_MaxLength` in GBK bytes (Status.cpp:209).
pub const CHAT_TARGET_MAX_BYTES: usize = 18;
/// `Modal::Input` verb of the Menu.cpp 查询NPC坐标 prompt. It is resolved on
/// the client (SmallMap.cpp OnInput0Ok) and never sent to the server.
pub const NPC_LOCATE_VERB: &str = "npc-locate";
/// SmallMap.cpp Search: `GpInputBox->Input(..., 18)`.
pub const NPC_LOCATE_MAX_BYTES: usize = 18;
