use xlqy_core::{EquipSlot, ShopItemService, Stat, TradeIntent, VendingCommand};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogueResponseKind {
    Continue,
    Choose,
    Close,
    SubmitInput,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuildDecision {
    Reject,
    Accept,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceInteraction {
    Item,
    Dig,
    Gather,
}

/// Typed team controls carried by the generated FlatBuffers protocol.  Target
/// names are resolved from the authoritative projection before this boundary;
/// a renderer never sends a row index to the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TeamCommand {
    Create,
    Invite { target: String },
    Accept { leader: String },
    Reject { leader: String },
    Apply { leader: String },
    AcceptApplication { applicant: String },
    RejectApplication { applicant: String },
    Leave,
    Kick { target: String },
    TransferLeader { target: String },
    SetExpMode { mode: u8 },
    SetItemMode { mode: u8 },
    InspectAttributes { target: String },
    InspectCoordinates { target: String },
    InspectEquipment { target: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientCommand {
    AssistantLearning(xlqy_core::assistant::basic::LearningDiscipline),
    AssistantExchange(xlqy_core::assistant::basic::ExchangeCommand),
    AssistantStatistics(crate::assistant_statistics::Command),
    Companion(crate::companions::CompanionCommand),
    RequestRanking(xlqy_core::ranking::RankingCategory),
    /// One 日志 page (`C2sPlayerLogRequest`).
    RequestPlayerLog(xlqy_core::player_log::LogRequest),
    /// 挂机 status / 离线挂机 (`C2sAfkRequest`).
    Afk(xlqy_core::afk::AfkRequest),
    /// In-game language switch (`C2sSetLocale`).
    SetLocale(xlqy_core::i18n::Locale),
    /// 福利 / 活动大使 request (`C2sWelfareRequest`, HUD 活动 shortcuts).
    Welfare(xlqy_core::welfare::WelfareAction),
    /// 邮箱 request (`C2sMailboxRequest`, HUD 邮箱 window).
    Mailbox(xlqy_core::mailbox::MailboxAction),
    /// 问题反馈 (`C2sFeedback`).
    Feedback(xlqy_core::feedback::FeedbackRequest),
    V3(xlqy_core::v3_ui::V3ActionRequest),
    EquipmentUpgrade(xlqy_core::equipment_upgrade::EquipmentUpgradeRequest),
    EquipmentRefine(xlqy_core::equipment_refine::EquipmentRefineRequest),
    EquipmentInlay(xlqy_core::equipment_inlay::EquipmentInlayRequest),
    EquipmentRecycle(xlqy_core::equipment_recycle::EquipmentRecycleRequest),
    SetMount {
        mounted: bool,
    },
    Sit,
    SetPkMode {
        mode: u8,
    },
    Revive {
        method: u8,
    },
    Quit,
    Chat {
        channel: u8,
        text: String,
        to: String,
        show: String,
    },
    AllocateStat {
        stat: Stat,
        points: u8,
    },
    Equip {
        bag_slot: u16,
    },
    Unequip {
        equip_slot: EquipSlot,
    },
    MoveBagItem {
        from: u16,
        to: u16,
    },
    MoveItem {
        from_container: u8,
        from: u16,
        to_container: u8,
        to: u16,
    },
    StoreBatch {
        deposit: bool,
        picks: Vec<(u16, u64)>,
    },
    TransferStoreGold {
        amount: i64,
    },
    OpenShop {
        shop_id: String,
        npc_id: String,
    },
    OpenCashShopMenu,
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
    ItemService {
        service: ShopItemService,
        container: u8,
        slot: u16,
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
    Craft {
        discard_guard: u64,
        action: u8,
        recipe: String,
        quantity: u8,
    },
    /// `C2sCraft { prompt: true }`: ask for the 炼化/升华 cost confirm.
    CraftPrompt {
        action: u8,
    },
    SortBag,
    /// Split `quantity` off a bag stack into the empty bag slot `to_slot`.
    SplitItem {
        from_slot: u16,
        quantity: u16,
        to_slot: u16,
    },
    /// Authoritative `C2sItemCommand` (`common.fbs::ItemCommand`:
    /// 1=Bind, 2=RenamePet, 3=Lock, 4=Unlock, 5=ReleasePet).
    ItemCommand {
        discard_guard: u64,
        command: u8,
        container: u8,
        slot: u16,
        value: String,
    },
    /// Source KmEquip::DropItem confirm: destroy a whole bag stack.
    DropItem {
        discard_guard: u64,
        bag_slot: u16,
        quantity: u16,
    },
    UseBagItem {
        bag_slot: u16,
    },
    /// 批量使用: `quantity` uses of one bag stack; the server stops earlier
    /// when the stack, the level or the bag room runs out.
    UseBagItems {
        bag_slot: u16,
        quantity: u16,
    },
    UseQuickItem {
        quick_slot: u8,
    },
    SetPortrait {
        index: u8,
    },
    UpgradeSkill {
        skill_id: String,
    },
    AssignQuickSkill {
        skill_id: String,
        slot: u8,
    },
    ClearQuickSkill {
        skill_id: String,
    },
    Attack {
        target_id: String,
    },
    /// Ctrl+left click on the ground: one swing toward the snapped cell; the
    /// server picks the victim (GameClient GameMain.cpp:736-744).
    ForcedAttack {
        x: u16,
        y: u16,
    },
    Pickup {
        drop_id: String,
    },
    ResourceAction {
        npc_id: String,
        interaction: ResourceInteraction,
    },
    UseSkill {
        skill_id: String,
        target_id: String,
        target_x: u16,
        target_y: u16,
        client_action_id: u64,
    },
    Trade {
        intent: TradeIntent,
    },
    TradeRequest {
        target_id: String,
    },
    TradeInvitationDecision {
        partner_name: String,
        accept: bool,
    },
    Team(TeamCommand),
    FriendAdd {
        name: String,
    },
    FriendRemove {
        name: String,
    },
    FriendInspect {
        name: String,
    },
    FriendInvitationDecision {
        requester: String,
        accept: bool,
    },
    FriendRelationSet {
        name: String,
        kind: FriendRelationKind,
        present: bool,
    },
    TaskCommand {
        task_id: String,
        kind: TaskCommandKind,
        expected_revision: u64,
    },
    TalkToNpc {
        npc_id: String,
    },
    DialogueResponse {
        interaction_id: String,
        node_id: String,
        kind: DialogueResponseKind,
        choice_id: String,
        input_value: String,
    },
    GuildInspect {
        client_request_id: u64,
        target: String,
    },
    GuildCreate {
        client_request_id: u64,
        expected_revision: u64,
        name: String,
    },
    GuildApply {
        client_request_id: u64,
        expected_revision: u64,
        officer: String,
    },
    GuildApplicationDecision {
        client_request_id: u64,
        expected_revision: u64,
        applicant: String,
        decision: GuildDecision,
    },
    GuildInvite {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
    },
    GuildInvitationDecision {
        client_request_id: u64,
        expected_revision: u64,
        guild_name: String,
        decision: GuildDecision,
    },
    GuildPublishNotice {
        client_request_id: u64,
        expected_revision: u64,
        text: String,
    },
    GuildDeleteNotice {
        client_request_id: u64,
        expected_revision: u64,
        notice_id: u64,
    },
    GuildAssignRank {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
        rank: String,
    },
    GuildAssignTitle {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
        title: String,
    },
    GuildKick {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
        reason: String,
    },
    GuildLeave {
        client_request_id: u64,
        expected_revision: u64,
        reason: String,
    },
    GuildTransferMaster {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
        reason: String,
    },
    GuildDissolve {
        client_request_id: u64,
        expected_revision: u64,
        reason: String,
    },
    GuildDonate {
        client_request_id: u64,
        expected_revision: u64,
        gold: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendRelationKind {
    Enemy,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskCommandKind {
    Reset,
    Hint,
}
