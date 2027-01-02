use super::{
    ActionKind, ActionResultKind, ActiveStatusEffect, ActorMotionPlan, ActorRunReaffirmed,
    AscClass, AscPath, AssistantControlResultKind, AssistantRuntimePhase,
    AssistantRuntimeStopReason, AssistantStatistics, BossKind, CharBrief, ClientKind,
    ControlTimers, CraftPhase, DialogueChoice, DialogueNodeKind, DialoguePresentation,
    EntityInteraction, EntityKind, EntityMovement, EntityState, Gender, GuildMemberDeltaKind,
    GuildNoticeDeltaKind, GuildOperation, GuildViewScope, Inventory, ItemSlot,
    MapPresentationKind, MonsterGrade, MotionStopReason, MoveAck, MovePoint, Profession,
    ShopCurrency, ShopItemView, ShopKind, SkillEntry, SkillPresentationKind,
    StoredAssistantConfig, TaskLifecycleRecord, TaskObjectiveRecord, TaskPanelKind,
    TaskPresentationTimer, TeamInspectionKind, TradeOfferItem, VendingCommand, VendingListing,
    VendingWord,
};
use crate::wu_xing::WuXing;
use serde::{Deserialize, Serialize};

/// What a system line is about (`SystemKind` on the wire).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemLineKind {
    /// To everybody.
    Announcement,
    /// Why something did not happen.
    Refusal,
    /// Experience, money, materials.
    Gain,
    /// 仙侣助手.
    Assistant,
    /// Friends, partner, team, guild.
    Social,
    /// Non-urgent player celebrations (他人喜报).
    Celebration,
}

/// Server → Client messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum S2cMsg {
    MountAppearance {
        sprite: Option<crate::mount_appearance::MountSpriteDescriptor>,
    },
    EquipmentUpgradePreview(crate::equipment_upgrade::EquipmentUpgradePreview),
    EquipmentUpgradeResult(crate::equipment_upgrade::EquipmentUpgradeResult),
    EquipmentRefineState(crate::equipment_refine::EquipmentRefineState),
    EquipmentInlayState(crate::equipment_inlay::EquipmentInlayState),
    EquipmentRecycleState(crate::equipment_recycle::EquipmentRecycleState),
    LoginOk {
        chars: Vec<CharBrief>,
    },
    LoginFail {
        reason: String,
    },
    EnterMap {
        map_id: String,
        x: u16,
        y: u16,
        direction: Option<u8>,
        npcs: Vec<NpcView>,
        items: Vec<FloorItemView>,
        pk_mode: u8,
        /// Map-exit markers (source transition-trap centres); empty from
        /// legacy senders.
        #[serde(default)]
        portals: Vec<MapPortalView>,
    },
    MapPkMode {
        map_id: String,
        pk_mode: u8,
    },
    StateUpdate {
        life: i32,
        life_max: i32,
        mana: i32,
        mana_max: i32,
        thew: i32,
        thew_max: i32,
        dander: i32,
        dander_max: i32,
        level: u8,
        exp: i64,
        speed: u8,
        mounted: bool,
        mount_id: u8,
        dead: bool,
        item_locked: bool,
        on_sale: bool,
        sale_ad: String,
        asc_class: AscClass,
        asc_path: AscPath,
        profession: Profession,
        recover_life: i32,
        recover_thew: i32,
        recover_mana: i32,
        recover_dander: i32,
        /// Source-ordered `m_UseSkillList`, `m_BeSkillList`, then
        /// `m_SysSkillList` presentation snapshot.
        status_effects: Vec<ActiveStatusEffect>,
        /// 变速/定身/眩晕 countdowns for the top status label and input gate.
        control: ControlTimers,
    },
    MoveResult {
        x: u16,
        y: u16,
        accepted: bool,
    },
    /// Movement Protocol v2 owner-only ack/correction.
    MoveAck {
        ack: MoveAck,
    },
    AttrUpdate {
        strength: i32,
        celerity: i32,
        body: i32,
        soul: i32,
        base_pts: i32,
        phys_atk: i32,
        magic_atk: i32,
        phys_def: i32,
        accuracy: i32,
        dodge: i32,
        life_max: i32,
        mana_max: i32,
        thew_max: i32,
        magic_def: i32,
        fight_pts: i32,
        live_pts: i32,
        numen: i32,
        pk: i32,
        fame: i32,
        honor: i32,
        rank: i32,
        flower: String,
        married: bool,
        partner: String,
        favor: i32,
        master: String,
        prentice: String,
        attack_wu_xing: WuXing,
        defend_wu_xing: WuXing,
        fire_atk: i32,
        lightning_atk: i32,
        ice_atk: i32,
        poison_atk: i32,
        fire_def: i32,
        lightning_def: i32,
        ice_def: i32,
        poison_def: i32,
    },
    NpcUpdate {
        id: String,
        hp: i32,
    },
    NpcDied {
        id: String,
        name: String,
        drops: Vec<String>,
        /// Life before the killing blow, shown by source `RecvNpcDie`.
        life_before_death: i32,
    },
    NpcSpawned {
        npc: NpcView,
    },
    NpcVisibility {
        map_id: String,
        origin_x: u16,
        origin_y: u16,
        npcs: Vec<NpcView>,
        items: Vec<FloorItemView>,
    },
    NpcChanged {
        npc: NpcView,
    },
    NpcDespawned {
        id: String,
    },
    /// Windows `NM_SPC_RUN` broadcast for an already-visible nearby player.
    /// Accepted `Pos` checkpoints remain sender-private.
    PlayerRun {
        id: String,
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
        speed: u8,
    },
    /// 过关特效: a 通天塔 floor, 灵兽谷 wave or 御风台 checkpoint was cleared
    /// (`S2cStageCleared`, `crate::stage_clear`); clients play fireworks.
    StageCleared {
        /// `crate::stage_clear::{TOWER, BEAST_VALLEY, WIND_TERRACE}`.
        activity: u8,
        /// The cleared stage, 1-based (通天塔: the floor).
        stage: u16,
        /// Stages of the run; 0 when open-ended.
        stages: u16,
        /// The whole run was cleared.
        finished: bool,
        title: String,
    },
    /// Windows `NM_SPC_JUMP` rebroadcast: nearby clients play the jump arc
    /// from the server-authoritative start to the requested landing point.
    PlayerJump {
        entity_id: String,
        from_x: u16,
        from_y: u16,
        to_x: u16,
        to_y: u16,
    },
    /// Windows `NM_SPC_STAND` broadcast with the client's raw frame coordinates;
    /// the source server keeps its last accepted Pos independently.
    PlayerStand {
        id: String,
        x: u16,
        y: u16,
        direction: u8,
        appearance_action: u8,
        contact_name: String,
    },
    /// Movement Protocol v2 remote-player/entity replication.
    EntityMovement {
        movement: EntityMovement,
    },
    ActorMotionPlan {
        plan: ActorMotionPlan,
    },
    ActorRunReaffirmed {
        reaffirmed: ActorRunReaffirmed,
    },
    ActorMotionStopped {
        movement_id: u64,
        actor_id: String,
        map_id: String,
        server_time_ms: u64,
        position: MovePoint,
        direction: u8,
        reason: MotionStopReason,
    },
    /// Windows `NM_SPC_SIT` broadcast.
    PlayerSit {
        id: String,
    },
    /// Authoritative presentation outcome. Dedicated state messages retain
    /// ownership of durable HP, inventory, floor-item, and map mutation.
    ActionResult {
        kind: ActionKind,
        result: ActionResultKind,
        actor_id: String,
        target_id: String,
        ability: String,
        actor_x: u16,
        actor_y: u16,
        target_x: u16,
        target_y: u16,
        direction: u8,
        damage: i32,
        target_life: i32,
        target_life_max: i32,
        critical: bool,
        item_name: String,
        quantity: u32,
        map_id: String,
        reason: String,
        skill_id: String,
        client_action_id: u64,
    },
    AssistantSnapshot {
        run_id: u64,
        runtime_revision: u64,
        config_revision: u64,
        phase: AssistantRuntimePhase,
        reason: AssistantRuntimeStopReason,
        target_entity_id: String,
        current_skill_id: String,
        started_at_server_ms: u64,
        config_version: u32,
        validated_config: StoredAssistantConfig,
        statistics: AssistantStatistics,
        run_checkbox_checked: bool,
    },
    AssistantStateChanged {
        run_id: u64,
        runtime_revision: u64,
        config_revision: u64,
        phase: AssistantRuntimePhase,
        reason: AssistantRuntimeStopReason,
        target_entity_id: String,
        current_skill_id: String,
        changed_at_server_ms: u64,
        run_checkbox_checked: bool,
    },
    AssistantControlResult {
        client_request_id: u64,
        run_id: u64,
        runtime_revision: u64,
        config_revision: u64,
        kind: AssistantControlResultKind,
        reason: String,
    },
    AssistantConfigChanged {
        config_revision: u64,
        config_version: u32,
        validated_config: StoredAssistantConfig,
        changed_at_server_ms: u64,
    },
    /// One server-owned source magic release or concrete object retirement.
    ///
    /// Decimal strings preserve the full 64-bit cast/seed identities through
    /// JavaScript without IEEE-754 truncation.
    SkillPresentation {
        kind: SkillPresentationKind,
        cast_id: String,
        geometry_seed: String,
        actor_id: String,
        target_id: String,
        skill_id: String,
        level: u8,
        actor_x: u16,
        actor_y: u16,
        target_x: u16,
        target_y: u16,
        direction: u8,
        geometry_phase: u16,
        retire_x: u16,
        retire_y: u16,
        explode: bool,
        map_id: String,
        timer_carry: u8,
        duration_ms: u32,
    },
    /// One private selected-client canvas-brightness transition.
    ScreenFade {
        interaction_id: String,
        fade_id: String,
        sequence: String,
        from_level: u8,
        target_level: u8,
        step_ms: u16,
        first_step_immediate: bool,
        requires_completion: bool,
    },
    /// One typed map-wide task presentation. Each recipient applies a
    /// self-attached effect or starts one connection-local weather layer.
    MapPresentation {
        event_id: String,
        map_id: String,
        kind: MapPresentationKind,
        definition_id: String,
    },
    /// One private, connection-local removal from the selected-client task
    /// window. This does not mutate the authoritative source task log.
    VisibleTaskLogDeleted {
        event_id: String,
        task_id: String,
    },
    /// One private request to open an already-synchronized source panel.
    TaskPanel {
        kind: TaskPanelKind,
        value: String,
        npc_id: String,
    },
    PlayerHit {
        target: String,
        attacker: String,
        damage: i32,
        element: WuXing,
        is_crit: bool,
        is_miss: bool,
    },
    Chat {
        channel: u8,
        from: String,
        to: String,
        text: String,
    },
    /// A chat line that shows an item, a pet or a mount of the speaker.
    ChatShown {
        channel: u8,
        from: String,
        to: String,
        text: String,
        item: Box<ItemSlot>,
    },
    /// System line for an item that entered the bag (RecvSpcGetItem,
    /// GameClient GameMain.cpp:2347-2352): `S2cChat` on the system channel
    /// with `item_receipt` set, so the client can gate it on 物品提示.
    ItemReceived {
        text: String,
    },
    /// Any other system line that tells what it is about
    /// (`chat_channel::system_line`), so that a player can hide its kind.
    SystemLine {
        kind: SystemLineKind,
        text: String,
    },
    Inventory {
        inv: Inventory,
        gold: u64,
        store_gold: u64,
        item_gold: u64,
        cloth_appearance: u16,
        weapon_appearance: u16,
        /// Wardrobe live class overrides (`0` = derive from equip, `1..=4` = forced, `5` = hidden).
        cloth_class_override: u8,
        weapon_class_override: u8,
        /// Wardrobe aura dye palette id (`0` = original, `1..=13` = dyed).
        aura_tint: u8,
    },
    GoldUpdate {
        gold: u64,
        store_gold: u64,
    },
    SkillList {
        skills: Vec<SkillEntry>,
        quick_skill_ids: Vec<String>,
    },
    QuestResult {
        npc_name: String,
        messages: Vec<String>,
        items: Vec<(String, u16)>,
        exp: i64,
        gold_delta: i64,
        gold: u64,
    },
    DialogueNode {
        interaction_id: String,
        node_id: String,
        npc_id: String,
        kind: DialogueNodeKind,
        speaker: String,
        portrait: String,
        text: String,
        choices: Vec<DialogueChoice>,
        input_max_bytes: u16,
        requires_response: bool,
        allow_cancel: bool,
        password_input: bool,
        presentation: DialoguePresentation,
    },
    /// Private selected `角色改名` / reciprocal `结缘` presentation.
    /// Nearby observers receive an old-player despawn followed by a new-player
    /// spawn instead of this owner-only notification.
    PlayerRenamed {
        old_name: String,
        new_name: String,
        self_renamed: bool,
    },
    TaskSnapshot {
        transition_seq: u64,
        server_time_epoch_seconds: i64,
        records: Vec<TaskLifecycleRecord>,
        objectives: Vec<TaskObjectiveRecord>,
        variables: Vec<(String, i32)>,
        strings: Vec<(String, String)>,
        source_logs: Vec<(String, i32)>,
        source_kill_counts: Vec<(String, u32)>,
        timers: Vec<TaskPresentationTimer>,
        first_inventory_counts: Vec<(String, u32)>,
    },
    ShopList {
        shop_id: String,
        kind: ShopKind,
        npc_id: String,
        npc_name: String,
        items: Vec<ShopItemView>,
    },
    ShopResult {
        ok: bool,
        reason: String,
        shop_id: String,
        item_name: String,
        quantity: u16,
        currency: ShopCurrency,
        unit_price: u64,
        total_price: u64,
        gold: u64,
        store_gold: u64,
        item_gold: u64,
    },
    VendingView {
        seller_id: String,
        seller_name: String,
        advertisement: String,
        listings: Vec<VendingListing>,
    },
    VendingResult {
        command: VendingCommand,
        ok: bool,
        reason: String,
        seller_id: String,
        slot: u8,
        item_name: String,
        quantity: u16,
        unit_price: u64,
        total_price: u64,
        gold: u64,
        on_sale: bool,
        advertisement: String,
        /// Set only on the seller's completed-purchase result.
        buyer_name: String,
    },
    VendingWords {
        seller_id: String,
        seller_name: String,
        words: Vec<VendingWord>,
    },
    TradeInvitation {
        requester_id: String,
        requester_name: String,
    },
    TradeState {
        active: bool,
        completed: bool,
        session_id: String,
        partner_name: String,
        self_items: Vec<TradeOfferItem>,
        partner_items: Vec<TradeOfferItem>,
        self_gold: u64,
        partner_gold: u64,
        self_locked: bool,
        partner_locked: bool,
        self_confirmed: bool,
        partner_confirmed: bool,
        reason: String,
    },
    CraftResult {
        phase: CraftPhase,
        ok: bool,
        action: u8,
        operation: String,
        recipe: String,
        output: String,
        quantity: u16,
        consumed: Vec<String>,
        reason: String,
        delay_seconds: u8,
        gold: u64,
        numen: i32,
        skill_name: String,
        skill_level: u8,
        skill_exp: i32,
        remaining: u8,
    },
    LevelUp {
        level: u8,
        base_pts: i32,
    },
    FloorItem {
        item: FloorItemView,
        appeared: bool,
    },
    TeamUpdate {
        leader: String,
        members: Vec<TeamMember>,
        exp_mode: u8,
        item_mode: u8,
        inspection: Option<Box<TeamInspection>>,
    },
    TeamInvitation {
        leader: String,
        active: bool,
    },
    TeamApplication {
        applicant: String,
        active: bool,
    },
    Kick {
        reason: String,
    },
    PkUpdate {
        pk: i32,
        honor: i32,
        fame: i32,
        feud_lock_remaining_ms: u64,
        is_red: bool,
    },
    FriendList {
        friends: Vec<FriendEntry>,
    },
    FriendProfile {
        name: String,
        favor: i32,
        level: i32,
        fame: i32,
        partner: String,
        profession: String,
        guild: String,
        relation: String,
        location: String,
        portrait: i32,
        gender: Gender,
        married: bool,
    },
    FriendInvitation {
        requester: String,
        active: bool,
    },
    FriendRelations {
        enemies: Vec<String>,
        blocked: Vec<String>,
    },
    DuelResult {
        winner: String,
        loser: String,
    },
    // Tier 3
    GuildInfo {
        revision: u64,
        scope: GuildViewScope,
        name: String,
        master: String,
        level: i32,
        exp: i64,
        fame: i32,
        money: i64,
        members: Vec<GuildMemberView>,
        notices: Vec<GuildNoticeView>,
    },
    GuildUpdate {
        name: String,
        level: i32,
        exp: i64,
        fame: i32,
        money: i64,
        member_count: usize,
    },
    GuildMemberDelta {
        guild_name: String,
        revision: u64,
        kind: GuildMemberDeltaKind,
        member: Option<GuildMemberView>,
        member_name: String,
    },
    GuildNoticeDelta {
        guild_name: String,
        revision: u64,
        kind: GuildNoticeDeltaKind,
        notice: Option<GuildNoticeView>,
        notice_id: u64,
    },
    GuildInvitation {
        request_id: u64,
        guild_name: String,
        inviter: String,
        expires_at_unix_ms: u64,
        guild_revision: u64,
    },
    GuildApplication {
        request_id: u64,
        guild_name: String,
        applicant: String,
        applicant_level: u8,
        expires_at_unix_ms: u64,
    },
    GuildCommandResult {
        client_request_id: u64,
        operation: GuildOperation,
        ok: bool,
        reason: String,
        guild_revision: u64,
    },
    MarryResult {
        ok: bool,
        partner: String,
        reason: String,
    },
    AscendResult {
        ok: bool,
        new_class: AscClass,
        reason: String,
    },
    TopTen {
        category: u8,
        rows: Vec<TopTenRow>,
    },
    CreateCharResult {
        ok: bool,
        reason: String,
        character: Option<CharBrief>,
    },
    SelectCharFail {
        reason: String,
    },
    /// Outcome of `C2sMsg::DeleteChar`; `name` is the character it concerns.
    DeleteCharResult {
        ok: bool,
        reason: String,
        name: String,
    },
    /// 3.0.8 on-demand scrubbed diagnostic log upload request.
    DiagnosticLogRequest {
        request_id: String,
        upload_url: String,
        token: String,
        expires_unix_ms: u64,
        max_bytes: u32,
        include: String,
    },
}

/// NPC as seen by clients.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NpcView {
    /// Runtime entity identity; clients must send this value in entity actions.
    pub id: String,
    /// Stable source-catalogue identity.
    pub template_id: String,
    /// Stable source-placement identity.
    pub spawn_id: String,
    pub entity_kind: EntityKind,
    pub chr_file: String,
    pub direction: u8,
    pub state: EntityState,
    pub interaction: EntityInteraction,
    pub monster_grade: MonsterGrade,
    pub boss_kind: BossKind,
    pub anchor_x: u16,
    pub anchor_y: u16,
    pub has_anchor: bool,
    pub home_x: u16,
    pub home_y: u16,
    pub name: String,
    pub x: u16,
    pub y: u16,
    pub level: u8,
    pub hp: i32,
    pub hp_max: i32,
    pub element: WuXing,
    /// Player-only source appearance/state fields. They are zero/empty for
    /// non-player entities so NpcView remains one shared nearby-entity shape.
    pub profession: u8,
    pub gender: u8,
    pub asc_class: AscClass,
    pub menpai: String,
    /// `KmMpc::DrawMenpai` paints `帮派名[称号]`. The original keeps the guild
    /// name in a field named `m_Menpai`; we split 门派 from 帮派, so these two
    /// carry the label and `menpai` above stays the sect.
    pub guild_name: String,
    pub guild_title: String,
    pub pk: i32,
    pub honor: i32,
    pub mounted: bool,
    pub mount_id: u8,
    pub speed: u8,
    /// Source `.chr` flight capability for enemies, pets, and summons.
    /// Players use `mounted` instead and always publish this as false.
    pub flying: bool,
    /// Owning character for pets and summons; empty for all other entities.
    /// This is runtime replication metadata, never an independent durable
    /// ownership record.
    #[serde(default)]
    pub owner_name: String,
    /// Player-only source stall state; false/empty for NPC-like entities.
    pub on_sale: bool,
    pub sale_ad: String,
    /// Player-only source equipment projection. Clothes uses zero for the
    /// source default-body alias; weapon zero means no weapon layer.
    pub cloth_appearance: u16,
    pub weapon_appearance: u16,
    /// Source `m_ClothClass`/`m_WeaponClass` (KsSpc.h:93-94): the equipped
    /// item class (1 法 .. 4 神) selecting 衣服特效/武器特效; 0 when absent or
    /// hidden. Broadcast to every observer like NM_SPC_CHANGE/NM_MAP_MPC.
    #[serde(default)]
    pub cloth_class: u8,
    #[serde(default)]
    pub weapon_class: u8,
    /// Mounted player composite (mount + rider, with rider label offsets),
    /// the same descriptor a full snapshot carries. `None` unless mounted;
    /// source NM_SPC_CHANGE updates observers' Mpc m_Mount live.
    #[serde(default)]
    pub mount_appearance: Option<crate::mount_appearance::MountSpriteDescriptor>,
    /// Source `m_StateEffect[EFFECT_HIDE] > 0` (or GM `HIDE` flag). Observer
    /// clients fade hidden teammates to 50% and hidden non-teammates to
    /// near-invisible unless `EFFECT_FIND_HIDE` is active.
    #[serde(default)]
    pub hidden: bool,
    /// XLQY 3.0 Title System: worn cosmetic overhead title (`""` = hidden) and tier `0..=4`.
    #[serde(default)]
    pub active_title: String,
    #[serde(default)]
    pub active_title_tier: u8,
    /// XLQY 3.0 Wardrobe aura dye palette id (`0` = original, `1..=13` = dyed).
    #[serde(default)]
    pub aura_tint: u8,
    /// Original pet species name (e.g. `"齐天大圣"`) for `EntityKind::Pet`; empty otherwise.
    #[serde(default)]
    pub pet_species: String,
    /// Active pet transmog appearance name (e.g. `"冬之仙子"`); empty when not transmogged.
    #[serde(default)]
    pub transmog_skin: String,
}

/// One map-exit marker: the centre of a source transition trap and the
/// map it leads to. Presentation only; transitions stay server-authorised.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapPortalView {
    pub x: i32,
    pub y: i32,
    pub to: String,
}

/// Floor item as seen by clients.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloorItemView {
    pub id: String,
    pub name: String,
    pub x: u16,
    pub y: u16,
    pub owner: String,
    /// Complete immutable-on-floor item instance, matching `KsItem::SetNetMsg`.
    pub item: ItemSlot,
}

/// Party member in team roster.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamMember {
    pub name: String,
    pub level: u8,
    pub profession: Profession,
    pub life: i32,
    pub life_max: i32,
    /// Client the member is connected with; `Unspecified` when not connected.
    #[serde(default)]
    pub online_client: ClientKind,
    /// `KsSpc::m_Sex`; the source team list frame is `Profession * 2 + Sex`.
    #[serde(default)]
    pub gender: Gender,
}

/// Private source SeeState/SeeItem response carried by one TeamUpdate.
///
/// Equipment is public to a same-map viewer in the selected server. Detailed
/// attributes, carried items, and gold are filled only for a GM, the target's
/// partner, or a viewer carrying 天眼符.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamInspection {
    pub kind: TeamInspectionKind,
    pub name: String,
    pub map_id: String,
    pub x: u16,
    pub y: u16,
    pub gender: Gender,
    pub portrait: u8,
    pub profession: Profession,
    pub asc_class: u8,
    pub asc_path: u8,
    pub level: u8,
    pub exp: i64,
    pub numen: i32,
    pub fame: i32,
    pub honor: i32,
    pub rank: i32,
    pub flower: String,
    pub married: bool,
    pub partner: String,
    pub favor: i32,
    pub master: String,
    pub prentice: String,
    pub details_visible: bool,
    pub strength: i32,
    pub celerity: i32,
    pub body: i32,
    pub soul: i32,
    pub base_pts: i32,
    pub attack_wu_xing: WuXing,
    pub defend_wu_xing: WuXing,
    pub phys_atk: i32,
    pub phys_def: i32,
    pub magic_atk: i32,
    pub magic_def: i32,
    pub fire_atk: i32,
    pub fire_def: i32,
    pub lightning_atk: i32,
    pub lightning_def: i32,
    pub ice_atk: i32,
    pub ice_def: i32,
    pub poison_atk: i32,
    pub poison_def: i32,
    pub accuracy: i32,
    pub dodge: i32,
    pub life: i32,
    pub life_max: i32,
    pub thew: i32,
    pub thew_max: i32,
    pub mana: i32,
    pub mana_max: i32,
    pub equip: Vec<Option<ItemSlot>>,
    pub bag: Vec<Option<ItemSlot>>,
    pub gold: u64,
}

/// Friend list entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendEntry {
    pub name: String,
    pub online: bool,
    pub map: String,
    pub favor: i32,
    pub other_favor: i32,
    /// Client the friend is connected with; `Unspecified` when offline.
    #[serde(default)]
    pub online_client: ClientKind,
}

/// Guild member as seen in guild info.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuildMemberView {
    pub name: String,
    pub rank: String,  // 职位
    pub title: String, // 称号
    pub level: u8,
    pub online: bool,
    pub contribution: i64,
    /// Client the member is connected with; `Unspecified` when offline.
    #[serde(default)]
    pub online_client: ClientKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuildNoticeView {
    pub id: u64,
    pub author: String,
    pub text: String,
    pub created_at_unix_ms: u64,
}

/// One selected-client `TmNetTopTen` row. The four string cells retain the
/// source packet's presentation boundary instead of exposing ranking internals
/// to the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopTenRow {
    pub item0: String,
    pub item1: String,
    pub item2: String,
    pub item3: String,
}

