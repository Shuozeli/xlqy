use super::{
    AssistantExchangeKind, AssistantStatistics, ClientKind, DialogueResponseKind,
    EntityInteraction, FriendRelationKind, GuildDecision, ItemCommand, ItemContainer, ItemService,
    MoveCommand, QuestionCommandKind, SkillCommandKind, StoredAssistantConfig, TaskCommandKind,
    TeamControlKind, TradeCommand, VendingCommand,
};
use serde::{Deserialize, Serialize};

/// Client → Server messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum C2sMsg {
    AssistantSnapshotRequest {
        client_request_id: u64,
    },
    AssistantStatisticsRefresh {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
    },
    AssistantStatisticsClear {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
        expected_statistics_sequence: u64,
    },
    AssistantStatisticsImport {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
        expected_statistics_sequence: u64,
        statistics: AssistantStatistics,
    },
    CompanionAttack {
        map_id: String,
        target_id: String,
    },
    CompanionMove {
        map_id: String,
        x: u16,
        y: u16,
    },
    /// Plain left click on a combat object (`m_Spc.m_Object`); empty clears.
    CombatObject {
        map_id: String,
        target_id: String,
    },
    /// Log in again with the in-memory resume token after a dropped link
    /// (`C2sResume`); answered exactly like `Login`.
    Resume {
        token: String,
        version: u32,
        client_kind: ClientKind,
        locale: crate::i18n::RequestedLocale,
    },
    /// Forget a remembered login on the server (`C2sRevokeResume`).
    RevokeResume {
        token: String,
    },
    /// Transport latency probe; echoed as `S2cPong` without game state.
    Ping {
        nonce: u32,
    },
    /// 日志 page request (`C2sPlayerLogRequest`), answered on the transport
    /// loop with an `S2cPlayerLogPage` frame.
    PlayerLogRequest {
        before_seq: u64,
        limit: u16,
        category: crate::player_log::PlayerLogCategory,
    },
    /// 福利 status or claim (`C2sWelfareRequest`), answered with a complete
    /// `S2cWelfareStatus` frame.
    WelfareRequest {
        action: crate::welfare::WelfareAction,
        tier: u8,
        /// Batch 4: the 成就 id of `ClaimAchievement` (empty otherwise).
        key: String,
    },
    /// 邮箱 status, read, claim or delete (`C2sMailboxRequest`), answered
    /// with a complete `S2cMailboxStatus` frame.
    MailboxRequest {
        action: crate::mailbox::MailboxAction,
        mail_id: u64,
    },
    /// 问题反馈 (`C2sFeedback`), answered with an `S2cFeedbackResult` frame.
    Feedback {
        text: String,
        details: String,
    },
    /// XLQY 3.0 live gameplay actions (`C2sV3Action`), answered with `S2cV3State`.
    V3Action {
        action: crate::v3::codec::V3ActionKind,
        param_str: String,
        param_u64: u64,
        min_tier: u8,
        min_affixes: u8,
        min_gold_affixes: u8,
        #[serde(default)]
        filter: crate::v3::codec::V3EquipFilterWire,
    },
    /// 挂机 status or setting (`C2sAfkRequest`: 离线挂机; the removed 任务挂机
    /// actions are refused), answered with a complete `S2cAfkStatus` frame.
    AfkRequest {
        request: crate::afk::AfkRequest,
    },
    /// Windows `NM_SPC_JUMP`: Alt+left-click jump from the client's frame
    /// position to `dest`. Mid-flight positions arrive as `Move` checkpoints.
    Jump {
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
    },
    /// 欧冶子 one-step upgrade window (preview / confirm / close).
    EquipmentUpgrade {
        action: crate::equipment_upgrade::EquipmentUpgradeAction,
        /// Confirm only: the target template the preview showed.
        target_template_id: String,
        /// 升级装备 or 锻造神器 (appended 2026-11-19).
        #[serde(default)]
        mode: crate::equipment_upgrade::EquipmentUpgradeMode,
    },
    /// 欧冶子 洗练 (equipment progression v2).
    EquipmentRefine {
        action: crate::equipment_refine::EquipmentRefineAction,
        lock_mask: u8,
    },
    /// Uncapped single-attribute gem inlay panel.
    EquipmentInlay {
        action: crate::equipment_inlay::EquipmentInlayAction,
        stat: Option<crate::equipment_progression::InlayStat>,
    },
    /// Batch equipment recycle panel (法器/宝器/仙器/神器).
    EquipmentRecycle {
        action: crate::equipment_recycle::EquipmentRecycleAction,
        class_mask: u8,
        auto: crate::equipment_recycle::AutoRecycleRequest,
    },
    Login {
        account: String,
        password: String,
        version: u32,
        /// Appended field; absent on older clients (`Unspecified`).
        client_kind: ClientKind,
        /// Appended i18n field; absent on older clients (Chinese). Resolved
        /// at login: an unknown value is refused (`unsupported_locale`).
        locale: crate::i18n::RequestedLocale,
    },
    /// Create a new account (standalone install); see `C2sRegister`.
    Register {
        account: String,
        password: String,
        version: u32,
        /// Appended field; absent on older clients (`Unspecified`).
        client_kind: ClientKind,
        /// Appended i18n field; absent on older clients (Chinese). Resolved
        /// at login: an unknown value is refused (`unsupported_locale`).
        locale: crate::i18n::RequestedLocale,
    },
    SelectChar {
        name: String,
    },
    /// In-game language switch (`C2sSetLocale`), applied by the transport
    /// loop to every later frame of the session. Resolved like the login
    /// locale: an unknown value is refused and the language is kept.
    SetLocale {
        locale: crate::i18n::RequestedLocale,
    },
    /// Read-only map fetch over the authenticated game transport.
    MapRequest {
        request_id: u64,
        map: String,
    },
    /// Authoritative source-coordinate path query. The transport-level ID is
    /// unique per connection and independent from any actor-local walk token.
    PathRequest {
        request_id: u64,
        map: String,
        start_x: u16,
        start_y: u16,
        end_x: u16,
        end_y: u16,
        mounted: bool,
        strict_source: bool,
    },
    /// Windows `NM_SPC_RUN`: begins a server-authorized movement run.
    Run {
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
        speed: u8,
    },
    /// Windows `NM_SPC_POS`: a reached source-path waypoint. The historical
    /// web wire name remains `Move` for backward compatibility.
    Move {
        dest_x: u16,
        dest_y: u16,
    },
    /// Windows `NM_SPC_STAND`: ends the current movement run.
    Stand {
        x: u16,
        y: u16,
        direction: u8,
        appearance_action: u8,
        contact_name: String,
    },
    /// Windows `NM_SPC_SIT`: enter the source meditation state.
    Sit,
    SetMount {
        mounted: bool,
    },
    /// Movement Protocol v2 owning-player prediction command.
    MoveCommand {
        command: MoveCommand,
    },
    /// Windows `SendCommand("复活", method)` plus the source item-script path.
    Revive {
        method: u8,
    },
    Attack {
        target_id: String,
    },
    /// Ctrl+left click on the ground (强制攻击, GameClient GameMain.cpp:736-744):
    /// one swing toward the snapped cell; the server picks any victim.
    /// Encoded as `C2sAttack` with `forced` set.
    ForcedAttack {
        x: u16,
        y: u16,
    },
    DebugActorBars {
        template_id: String,
        pet_combat: bool,
        lethal_preview: bool,
        engage_existing_actor: bool,
        expected_actor_id: String,
        expected_actor_x: u16,
        expected_actor_y: u16,
    },
    DebugSkillFixture {
        skill_id: String,
        level: u8,
        player_dead: bool,
        player_level: u8,
        learned: bool,
    },
    AssistantStart {
        client_request_id: u64,
        expected_runtime_revision: u64,
        expected_config_revision: u64,
    },
    AssistantStop {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
    },
    AssistantUpdateConfig {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
        expected_config_revision: u64,
        config_version: u32,
        config: StoredAssistantConfig,
    },
    AssistantExchange {
        kind: AssistantExchangeKind,
        running: bool,
    },
    UseSkill {
        skill_id: String,
        skill_name: String,
        target_type: u8,
        target_id: String,
        target_x: u16,
        target_y: u16,
        client_action_id: u64,
    },
    SkillCommand {
        kind: SkillCommandKind,
        skill_id: String,
        slot: u8,
    },
    Chat {
        channel: u8,
        text: String,
        to: String,
        /// What the speaker shows with the line (`C2sChat.show`); empty for none.
        show: String,
    },
    Pickup {
        drop_id: String,
    },
    TalkToNpc {
        npc_id: String,
    },
    ResourceAction {
        npc_id: String,
        interaction: EntityInteraction,
    },
    QuestAction {
        npc_id: String,
        quest_name: String,
        action: String,
    },
    DialogueResponse {
        interaction_id: String,
        node_id: String,
        kind: DialogueResponseKind,
        choice_id: String,
        input_value: String,
    },
    /// Capability-bound completion of one private selected-client fade.
    ScreenFadeComplete {
        interaction_id: String,
        fade_id: String,
    },
    TaskCommand {
        task_id: String,
        kind: TaskCommandKind,
        expected_revision: u64,
    },
    /// Deprecated (quiz removed 2026-11-19): answered with a refusal notice.
    QuestionCommand {
        kind: QuestionCommandKind,
        source_index: u32,
        answer: u8,
        invitation_id: String,
    },
    Equip {
        bag_slot: u16,
    },
    Unequip {
        equip_slot: u8,
    },
    UseItem {
        container: ItemContainer,
        slot: u16,
    },
    /// 批量使用: `quantity` (two or more) uses of one stack in one command.
    UseItemMany {
        container: ItemContainer,
        slot: u16,
        quantity: u16,
    },
    MoveItem {
        from_container: ItemContainer,
        from_slot: u16,
        to_container: ItemContainer,
        to_slot: u16,
    },
    SortBag,
    StoreBatch {
        deposit: bool,
        picks: Vec<(u16, u64)>,
    },
    SplitItem {
        from_slot: u16,
        quantity: u16,
        to_slot: u16,
    },
    DropItem {
        discard_guard: u64,
        bag_slot: u16,
        quantity: u16,
    },
    OpenShop {
        shop_id: String,
        /// Runtime NPC entity identity. Empty is valid only for a globally
        /// accessible cash-shop category.
        npc_id: String,
        cash_menu: bool,
    },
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
    TransferStoreGold {
        /// Positive deposits carried gold; negative withdraws stored gold.
        amount: i64,
    },
    DiscardGold {
        amount: u64,
    },
    ItemService {
        service: ItemService,
        container: ItemContainer,
        slot: u16,
        all_items: bool,
        shop_id: String,
        npc_id: String,
    },
    ItemCommand {
        discard_guard: u64,
        command: ItemCommand,
        container: ItemContainer,
        slot: u16,
        value: String,
    },
    VendingCommand {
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
    TradeCommand {
        command: TradeCommand,
        target_id: String,
        partner_name: String,
        bag_slot: u16,
        offer_slot: u8,
        gold: u64,
    },
    Craft {
        discard_guard: u64,
        action: u8,
        recipe: String,
        quantity: u8,
    },
    /// `C2sCraft { prompt: true }`: the 炼化 (14) / 升华 (15) cost confirm of
    /// the first Combined-box item (CheckRefine / CheckSublime). Runs nothing.
    CraftPrompt {
        action: u8,
    },
    AllocStat {
        stat: String,
        points: i32,
    },
    UsePortal {
        portal_id: String,
    },
    TeamInvite {
        target: String,
    },
    TeamAccept {
        leader: String,
    },
    TeamLeave,
    TeamKick {
        target: String,
    },
    SetPortrait {
        portrait: u8,
    },
    TeamControl {
        kind: TeamControlKind,
        target: String,
        mode: u8,
    },
    FriendAdd {
        name: String,
    },
    FriendRemove {
        name: String,
    },
    FriendInspect {
        name: String,
    },
    FriendDecision {
        requester: String,
        accept: bool,
    },
    FriendRelationSet {
        name: String,
        kind: FriendRelationKind,
        present: bool,
    },
    Duel {
        target: String,
    },
    SetPkMode {
        mode: i32,
    },
    // Tier 3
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
    GuildLeave {
        client_request_id: u64,
        expected_revision: u64,
        reason: String,
    },
    GuildKick {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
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
    Marry {
        partner: String,
    },
    MarryAccept {
        partner: String,
    },
    Divorce,
    Ascend {
        path: u8,
    },
    TopTenRequest {
        category: u8,
    },
    Quit,
    /// Request explicit character creation. Gender, portrait, and profession
    /// retain the selected source's WORD width so invalid client input remains
    /// observable to the authoritative validation layer.
    CreateChar {
        name: String,
        gender: u16,
        portrait: u16,
        profession: u16,
    },
    /// 删除角色 from the character lobby: soft-delete the named character of
    /// the authenticated account (source CharSelect.cpp:296-311).
    DeleteChar {
        name: String,
    },
}

impl C2sMsg {
    /// Every command's name, as [`C2sMsg::name`] gives it.
    pub const NAMES: [&'static str; 111] = [
        "AssistantSnapshotRequest",
        "AssistantStatisticsRefresh",
        "AssistantStatisticsClear",
        "AssistantStatisticsImport",
        "CompanionAttack",
        "CompanionMove",
        "CombatObject",
        "Resume",
        "RevokeResume",
        "Ping",
        "PlayerLogRequest",
        "WelfareRequest",
        "MailboxRequest",
        "Feedback",
        "V3Action",
        "AfkRequest",
        "Jump",
        "EquipmentUpgrade",
        "EquipmentRefine",
        "EquipmentInlay",
        "EquipmentRecycle",
        "Login",
        "Register",
        "SelectChar",
        "SetLocale",
        "MapRequest",
        "PathRequest",
        "Run",
        "Move",
        "Stand",
        "Sit",
        "SetMount",
        "MoveCommand",
        "Revive",
        "Attack",
        "ForcedAttack",
        "DebugActorBars",
        "DebugSkillFixture",
        "AssistantStart",
        "AssistantStop",
        "AssistantUpdateConfig",
        "AssistantExchange",
        "UseSkill",
        "SkillCommand",
        "Chat",
        "Pickup",
        "TalkToNpc",
        "ResourceAction",
        "QuestAction",
        "DialogueResponse",
        "ScreenFadeComplete",
        "TaskCommand",
        "QuestionCommand",
        "Equip",
        "Unequip",
        "UseItem",
        "MoveItem",
        "SortBag",
        "StoreBatch",
        "SplitItem",
        "DropItem",
        "OpenShop",
        "BuyItem",
        "SellItem",
        "TransferStoreGold",
        "DiscardGold",
        "ItemService",
        "ItemCommand",
        "VendingCommand",
        "BuyVendingItem",
        "TradeCommand",
        "Craft",
        "CraftPrompt",
        "AllocStat",
        "UsePortal",
        "TeamInvite",
        "TeamAccept",
        "TeamLeave",
        "TeamKick",
        "SetPortrait",
        "TeamControl",
        "FriendAdd",
        "FriendRemove",
        "FriendInspect",
        "FriendDecision",
        "FriendRelationSet",
        "Duel",
        "SetPkMode",
        "GuildInspect",
        "GuildCreate",
        "GuildApply",
        "GuildApplicationDecision",
        "GuildInvite",
        "GuildInvitationDecision",
        "GuildPublishNotice",
        "GuildDeleteNotice",
        "GuildAssignRank",
        "GuildAssignTitle",
        "GuildLeave",
        "GuildKick",
        "GuildTransferMaster",
        "GuildDissolve",
        "GuildDonate",
        "Marry",
        "MarryAccept",
        "Divorce",
        "Ascend",
        "TopTenRequest",
        "Quit",
        "CreateChar",
        "DeleteChar",
    ];

    /// The command's name: its kind, for routing and logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::AssistantSnapshotRequest { .. } => "AssistantSnapshotRequest",
            Self::AssistantStatisticsRefresh { .. } => "AssistantStatisticsRefresh",
            Self::AssistantStatisticsClear { .. } => "AssistantStatisticsClear",
            Self::AssistantStatisticsImport { .. } => "AssistantStatisticsImport",
            Self::CompanionAttack { .. } => "CompanionAttack",
            Self::CompanionMove { .. } => "CompanionMove",
            Self::CombatObject { .. } => "CombatObject",
            Self::Resume { .. } => "Resume",
            Self::RevokeResume { .. } => "RevokeResume",
            Self::Ping { .. } => "Ping",
            Self::PlayerLogRequest { .. } => "PlayerLogRequest",
            Self::WelfareRequest { .. } => "WelfareRequest",
            Self::MailboxRequest { .. } => "MailboxRequest",
            Self::Feedback { .. } => "Feedback",
            Self::V3Action { .. } => "V3Action",
            Self::AfkRequest { .. } => "AfkRequest",
            Self::Jump { .. } => "Jump",
            Self::EquipmentUpgrade { .. } => "EquipmentUpgrade",
            Self::EquipmentRefine { .. } => "EquipmentRefine",
            Self::EquipmentInlay { .. } => "EquipmentInlay",
            Self::EquipmentRecycle { .. } => "EquipmentRecycle",
            Self::Login { .. } => "Login",
            Self::Register { .. } => "Register",
            Self::SelectChar { .. } => "SelectChar",
            Self::SetLocale { .. } => "SetLocale",
            Self::MapRequest { .. } => "MapRequest",
            Self::PathRequest { .. } => "PathRequest",
            Self::Run { .. } => "Run",
            Self::Move { .. } => "Move",
            Self::Stand { .. } => "Stand",
            Self::Sit => "Sit",
            Self::SetMount { .. } => "SetMount",
            Self::MoveCommand { .. } => "MoveCommand",
            Self::Revive { .. } => "Revive",
            Self::Attack { .. } => "Attack",
            Self::ForcedAttack { .. } => "ForcedAttack",
            Self::DebugActorBars { .. } => "DebugActorBars",
            Self::DebugSkillFixture { .. } => "DebugSkillFixture",
            Self::AssistantStart { .. } => "AssistantStart",
            Self::AssistantStop { .. } => "AssistantStop",
            Self::AssistantUpdateConfig { .. } => "AssistantUpdateConfig",
            Self::AssistantExchange { .. } => "AssistantExchange",
            Self::UseSkill { .. } => "UseSkill",
            Self::SkillCommand { .. } => "SkillCommand",
            Self::Chat { .. } => "Chat",
            Self::Pickup { .. } => "Pickup",
            Self::TalkToNpc { .. } => "TalkToNpc",
            Self::ResourceAction { .. } => "ResourceAction",
            Self::QuestAction { .. } => "QuestAction",
            Self::DialogueResponse { .. } => "DialogueResponse",
            Self::ScreenFadeComplete { .. } => "ScreenFadeComplete",
            Self::TaskCommand { .. } => "TaskCommand",
            Self::QuestionCommand { .. } => "QuestionCommand",
            Self::Equip { .. } => "Equip",
            Self::Unequip { .. } => "Unequip",
            Self::UseItem { .. } => "UseItem",
            // One wire command with a quantity: `UseItem` is its registered name.
            Self::UseItemMany { .. } => "UseItem",
            Self::MoveItem { .. } => "MoveItem",
            Self::SortBag => "SortBag",
            Self::StoreBatch { .. } => "StoreBatch",
            Self::SplitItem { .. } => "SplitItem",
            Self::DropItem { .. } => "DropItem",
            Self::OpenShop { .. } => "OpenShop",
            Self::BuyItem { .. } => "BuyItem",
            Self::SellItem { .. } => "SellItem",
            Self::TransferStoreGold { .. } => "TransferStoreGold",
            Self::DiscardGold { .. } => "DiscardGold",
            Self::ItemService { .. } => "ItemService",
            Self::ItemCommand { .. } => "ItemCommand",
            Self::VendingCommand { .. } => "VendingCommand",
            Self::BuyVendingItem { .. } => "BuyVendingItem",
            Self::TradeCommand { .. } => "TradeCommand",
            Self::Craft { .. } => "Craft",
            Self::CraftPrompt { .. } => "CraftPrompt",
            Self::AllocStat { .. } => "AllocStat",
            Self::UsePortal { .. } => "UsePortal",
            Self::TeamInvite { .. } => "TeamInvite",
            Self::TeamAccept { .. } => "TeamAccept",
            Self::TeamLeave => "TeamLeave",
            Self::TeamKick { .. } => "TeamKick",
            Self::SetPortrait { .. } => "SetPortrait",
            Self::TeamControl { .. } => "TeamControl",
            Self::FriendAdd { .. } => "FriendAdd",
            Self::FriendRemove { .. } => "FriendRemove",
            Self::FriendInspect { .. } => "FriendInspect",
            Self::FriendDecision { .. } => "FriendDecision",
            Self::FriendRelationSet { .. } => "FriendRelationSet",
            Self::Duel { .. } => "Duel",
            Self::SetPkMode { .. } => "SetPkMode",
            Self::GuildInspect { .. } => "GuildInspect",
            Self::GuildCreate { .. } => "GuildCreate",
            Self::GuildApply { .. } => "GuildApply",
            Self::GuildApplicationDecision { .. } => "GuildApplicationDecision",
            Self::GuildInvite { .. } => "GuildInvite",
            Self::GuildInvitationDecision { .. } => "GuildInvitationDecision",
            Self::GuildPublishNotice { .. } => "GuildPublishNotice",
            Self::GuildDeleteNotice { .. } => "GuildDeleteNotice",
            Self::GuildAssignRank { .. } => "GuildAssignRank",
            Self::GuildAssignTitle { .. } => "GuildAssignTitle",
            Self::GuildLeave { .. } => "GuildLeave",
            Self::GuildKick { .. } => "GuildKick",
            Self::GuildTransferMaster { .. } => "GuildTransferMaster",
            Self::GuildDissolve { .. } => "GuildDissolve",
            Self::GuildDonate { .. } => "GuildDonate",
            Self::Marry { .. } => "Marry",
            Self::MarryAccept { .. } => "MarryAccept",
            Self::Divorce => "Divorce",
            Self::Ascend { .. } => "Ascend",
            Self::TopTenRequest { .. } => "TopTenRequest",
            Self::Quit => "Quit",
            Self::CreateChar { .. } => "CreateChar",
            Self::DeleteChar { .. } => "DeleteChar",
        }
    }
}

