use super::assistant_state::*;
use super::inventory::InventoryPatch;
use super::motion_kinds::*;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::world::*;
use xlqy_core::{MapResource, PathResponse, SkillPresentation};

pub enum S2cKind {
    LoginOk(Vec<LobbyCharacter>),
    LoginFail(String),
    /// `S2cKick`: the server closes this session (e.g. a newer login of the
    /// same account took over). The client must not reconnect automatically.
    Kick(String),
    CreateCharResult {
        ok: bool,
        reason: String,
        character: Option<LobbyCharacter>,
    },
    SelectCharFail(String),
    /// `S2cDeleteCharResult`: the outcome of 删除角色 for `name`.
    DeleteCharResult {
        ok: bool,
        reason: String,
        name: String,
    },
    Catalogue(
        Vec<ItemDef>,
        Vec<SkillDef>,
        std::collections::HashMap<String, Sprite>,
        Vec<QueryRow>,
        Vec<CraftRecipeDef>,
    ),
    World(Box<WorldSnapshot>),
    EnterMap {
        map_id: String,
        x: u16,
        y: u16,
        direction: Option<u8>,
        entities: Vec<Entity>,
        /// Map-exit markers of the new map (empty from legacy servers).
        portals: Vec<Portal>,
        /// Source `KsMap::m_PkMode` of the new map.
        pk_mode: u8,
    },
    /// `NM_MAP_PK_MODE`: a script or GM changed a map's PK mode.
    MapPkMode { map_id: String, pk_mode: u8 },
    Heartbeat {
        server_time_ms: u64,
        sequence: u32,
        session_revision: u64,
    },
    /// `S2cPong` echo of a `C2sPing` nonce (latency probe).
    Pong { nonce: u32 },
    /// `S2cMapPresentation`, decoded by `crate::map_presentation`.
    MapPresentation {
        event_id: String,
        map_id: String,
        kind: xlqy_core::MapPresentationKind,
        definition_id: String,
    },
    LevelUp { level: u8, base_pts: i32 },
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
        dead: bool,
        item_locked: bool,
        asc_class: AscensionClass,
        /// Source Task/仙魔 (`m_Action`) 0/1/2.
        asc_path: u8,
        profession: String,
        on_sale: bool,
        sale_ad: String,
        status_effects: Vec<StatusEffect>,
        /// Source `NM_SPC_STATEEFFECT` 变速/定身/眩晕 seconds.
        control: xlqy_core::ControlTimers,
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
        magic_def: i32,
        accuracy: i32,
        dodge: i32,
        life_max: i32,
        mana_max: i32,
        thew_max: i32,
        fight_pts: i32,
        live_pts: i32,
        numen: i32,
        fame: i32,
        honor: i32,
        rank: i32,
        married: bool,
        rota: String,
        partner: String,
        favor: i32,
        master: String,
        prentice: String,
        attack_wu_xing: u8,
        defend_wu_xing: u8,
        fire_atk: i32,
        lightning_atk: i32,
        ice_atk: i32,
        poison_atk: i32,
        fire_def: i32,
        lightning_def: i32,
        ice_def: i32,
        poison_def: i32,
    },
    MountAppearance(Option<Sprite>),
    InventoryFault,
    Inventory {
        patch: Option<InventoryPatch>,
        bag: Vec<ItemInstance>,
        quick_items: Vec<ItemInstance>,
        equip: Vec<ItemInstance>,
        craft: Vec<ItemInstance>,
        store: Vec<ItemInstance>,
        sale: Vec<ItemInstance>,
        cursor: Option<ItemInstance>,
        gold: u64,
        store_gold: u64,
        item_gold: u64,
        cloth_appearance: u16,
        weapon_appearance: u16,
        cloth_class_override: u8,
        weapon_class_override: u8,
        aura_tint: u8,
    },
    CraftResult(CraftResult),
    GoldUpdate {
        gold: u64,
        store_gold: u64,
    },
    PkUpdate { pk: i32, honor: i32, fame: i32, feud_lock_remaining_ms: u64, is_red: bool },
    SkillList {
        skills: Vec<SkillEntry>,
        quick_skill_ids: [String; 10],
    },
    NpcVisibility(Vec<Entity>),
    NpcChanged(Entity),
    NpcDespawned(String),
    NpcUpdate {
        id: String,
        hp: i32,
    },
    NpcDied {
        id: String,
        /// Source RecvNpcDie `AddHurtEffect(4, m_Life)`: the life held before
        /// the killing blow; 0 when an older server did not send it.
        life_before_death: i32,
    },
    FloorItem {
        entity: Entity,
        appeared: bool,
    },
    PlayerRun {
        id: String,
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
        speed: u8,
    },
    PlayerStand {
        id: String,
        x: u16,
        y: u16,
        direction: u8,
        appearance_action: u8,
        contact_name: String,
    },
    PlayerSit {
        id: String,
    },
    PlayerJump(xlqy_core::jump::PlayerJump),
    DialogueNode(Option<Convo>),
    Chat(ChatLine),
    TaskSnapshot(TaskSnapshotProjection),
    TaskPanel {
        kind: TaskPanelKind,
        value: String,
        npc_id: String,
    },
    RankingFailed {
        category: Option<xlqy_core::ranking::RankingCategory>,
        reason: String,
    },
    RankingList {
        category: xlqy_core::ranking::RankingCategory,
        rows: Vec<xlqy_core::ranking::RankingRow>,
    },
    ShopList(ShopSnap),
    ShopResult(ShopResult),
    VendingView(VendingSnap),
    VendingResult(VendingResult),
    VendingWords(VendingWordsSnap),
    TeamUpdate {
        team: TeamSnap,
        userdata: Option<UserData>,
    },
    TeamInvitation {
        leader: String,
        active: bool,
    },
    TeamApplication {
        applicant: String,
        active: bool,
    },
    FriendList(Vec<FriendRow>),
    FriendProfile(UserData),
    FriendInvitation {
        requester: String,
        active: bool,
    },
    FriendRelations {
        enemies: Vec<FriendRow>,
        blocked: Vec<FriendRow>,
    },
    TradeInvitation(TradeInvitation),
    TradeState(TradeSnap),
    GuildInfo(GuildSnap),
    GuildUpdate {
        name: String,
        level: i64,
        exp: i64,
        fame: i64,
        money: i64,
        member_count: i64,
    },
    GuildMemberDelta {
        guild_name: String,
        revision: u64,
        kind: GuildMemberDeltaKind,
        member: Option<GuildMember>,
        member_name: String,
    },
    GuildNoticeDelta {
        guild_name: String,
        revision: u64,
        kind: GuildNoticeDeltaKind,
        notice: Option<GuildNotice>,
        notice_id: u64,
    },
    GuildInvitation(GuildInvitation),
    GuildApplication(GuildApplication),
    GuildCommandResult(GuildCommandResult),
    MoveAck(MoveAck),
    EntityMovement(EntityMovement),
    ActorMotionPlan(xlqy_core::ActorMotionPlan),
    ActorRunReaffirmed(xlqy_core::ActorRunReaffirmed),
    ActorMotionStopped(xlqy_core::ActorMotionStopped),
    AssistantSnapshot(AssistantServerState),
    AssistantStateChanged(AssistantServerState),
    AssistantControlResult(AssistantControlResult),
    AssistantConfigChanged {
        config_revision: u64,
        config_version: u32,
        validated_config: AssistantConfigState,
    },
    ActionResult(ActionOutcome),
    PlayerHit {
        target: String,
        attacker: String,
        damage: i32,
        is_crit: bool,
    },
    SkillPresentation(SkillPresentation),
    ScreenFade(ScreenFade),
    MoveResult {
        x: u16,
        y: u16,
        accepted: bool,
    },
    MapResource(Box<MapResource>),
    PathResponse(PathResponse),
    CorrelatedPathResponse {
        request_id: u64,
        map: String,
        path: PathResponse,
    },
    ResourceError {
        request_id: u64,
        map: String,
        kind: ResourceErrorKind,
    },
    EquipmentUpgrade(xlqy_core::equipment_upgrade::EquipmentUpgradeReply),
    EquipmentRefine(xlqy_core::equipment_refine::EquipmentRefineSnapshot),
    EquipmentInlay(xlqy_core::equipment_inlay::EquipmentInlaySnapshot),
    EquipmentRecycle(xlqy_core::equipment_recycle::EquipmentRecycleSnapshot),
    Invalid(String),
    Other(u8),
}

impl S2cKind {
    /// Convert transport events needed by the assistant into its wire-agnostic
    /// observation vocabulary. Unsupported messages deliberately return None.
    pub fn assistant_observation(&self) -> Option<xlqy_core::AssistantObservation> {
        use xlqy_core::{
            AssistantActionKind, AssistantActionObservation, AssistantActionResultKind,
            AssistantObservation, AssistantSkillLoadoutObservation,
        };

        match self {
            Self::Catalogue(_, skill_defs, _, _, _) => {
                Some(AssistantObservation::SkillCatalogue(skill_defs.clone()))
            }
            Self::World(world) => Some(AssistantObservation::SkillLoadout(
                AssistantSkillLoadoutObservation {
                    skills: world.skills.clone(),
                    quick_skill_ids: world.quick_skill_ids.clone(),
                },
            )),
            Self::SkillList {
                skills,
                quick_skill_ids,
            } => Some(AssistantObservation::SkillLoadout(
                AssistantSkillLoadoutObservation {
                    skills: skills.clone(),
                    quick_skill_ids: quick_skill_ids.clone(),
                },
            )),
            Self::ActionResult(action) => {
                let kind = match action.kind {
                    value if value == p::ActionKind::BasicAttack.0 => {
                        AssistantActionKind::BasicAttack
                    }
                    value if value == p::ActionKind::Skill.0 => AssistantActionKind::Skill,
                    value if value == p::ActionKind::Pickup.0 => AssistantActionKind::Pickup,
                    value if value == p::ActionKind::ItemUse.0 => AssistantActionKind::UseItem,
                    value if value == p::ActionKind::Death.0 => AssistantActionKind::Death,
                    _ => AssistantActionKind::Unspecified,
                };
                let result = match action.result {
                    value if value == p::ActionResult::Accepted.0 => {
                        AssistantActionResultKind::Accepted
                    }
                    value if value == p::ActionResult::Rejected.0 => {
                        AssistantActionResultKind::Rejected
                    }
                    value if value == p::ActionResult::Hit.0 => AssistantActionResultKind::Hit,
                    value if value == p::ActionResult::Miss.0 => AssistantActionResultKind::Miss,
                    value if value == p::ActionResult::Killed.0 => {
                        AssistantActionResultKind::Killed
                    }
                    _ => AssistantActionResultKind::Unspecified,
                };
                Some(AssistantObservation::Action(AssistantActionObservation {
                    kind,
                    result,
                    actor_id: action.actor_id.clone(),
                    target_id: action.target_id.clone(),
                    skill_id: action.skill_id.clone(),
                    ability: action.ability.clone(),
                    client_action_id: action.client_action_id,
                    target_x: action.target_x,
                    target_y: action.target_y,
                    target_life: action.target_life,
                    target_life_max: action.target_life_max,
                    reason: action.reason.clone(),
                }))
            }
            Self::SkillPresentation(event) => {
                Some(AssistantObservation::SkillPresentation(event.clone()))
            }
            _ => None,
        }
    }
}
