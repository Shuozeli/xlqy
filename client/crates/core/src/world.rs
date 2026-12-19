//! `WorldSnapshot` — the owned, TYPED authoritative game state the client renders
//! from. It is the decoupling layer for the fbs migration: `build_view` /
//! `item_tooltip` / `FakeBackend` read and mutate this typed model only.
//!
//! It is pure serde-free typed data populated only by the FlatBuffers wire
//! decoder and typed client reducers.
use super::{
    event::{TeamExpMode, TeamItemMode},
    view::Gender,
};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum AscensionClass {
    #[default]
    Unspecified = 0,
    Mortal = 1,
    First = 2,
    Second = 3,
    Third = 4,
    Fourth = 5,
    Fifth = 6,
}

impl AscensionClass {
    pub fn source_level(self) -> u8 {
        match self {
            Self::Unspecified | Self::Mortal => 0,
            Self::First => 1,
            Self::Second => 2,
            Self::Third => 3,
            Self::Fourth => 4,
            Self::Fifth => 5,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum EntityInteraction {
    #[default]
    Unspecified = 0,
    Talk = 1,
    PassiveAttack = 2,
    ActiveAttack = 3,
    Item = 4,
    Dig = 5,
    Gather = 6,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum MonsterGrade {
    #[default]
    Unspecified = 0,
    White = 1,
    Green = 2,
    Blue = 3,
    Purple = 4,
    Gold = 5,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum BossKind {
    #[default]
    Unspecified = 0,
    NotBoss = 1,
    Boss = 2,
}

impl BossKind {
    pub fn is_boss(self) -> bool {
        self == Self::Boss
    }
}

// ── character ──
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CharSnap {
    pub name: String,
    pub prof: String,
    pub level: i64,
    pub title: String,
    /// Owning player's guild identity for the source `m_Spc.DrawMenpai()` label.
    /// This must not be populated from profession/sect (`prof` / `menpai`).
    pub guild_name: String,
    pub guild_title: String,
    /// XLQY 3.0 Title System: worn cosmetic overhead title (`""` = hidden) and tier `0..=4`.
    pub active_title: String,
    pub active_title_tier: u8,
    pub online_client: crate::OnlineClient,
    /// Source Task/仙魔 (`m_Action`): 0 none, 1 仙, 2 魔.
    pub asc_path: u8,
    pub portrait: i64,
    pub gender: Gender,
    pub exp: i64,
    pub numen: i64,
    pub fame: i64,
    pub honor: i64,
    /// Authoritative source PK mode from S2cPkUpdate (0 peace, 1 duel, 2 feud).
    pub pk_mode: u8,
    pub rank: i64,
    pub asc_class: AscensionClass,
    pub married: bool,
    pub rota: String,
    pub partner: String,
    pub favor: i64,
    pub master: String,
    pub prentice: String,
    pub attack_wu_xing: u8,
    pub defend_wu_xing: u8,
    pub str_: i64,
    pub cel: i64,
    pub body: i64,
    pub soul: i64,
    pub base_pts: i64,
    pub accuracy: i64,
    pub dodge: i64,
    pub life: [i64; 2],
    pub thew: [i64; 2],
    pub mana: [i64; 2],
    pub dander: [i64; 2],
    pub phys: [i64; 2],
    pub magic: [i64; 2],
    pub fire: [i64; 2],
    pub thunder: [i64; 2],
    pub ice: [i64; 2],
    pub poison: [i64; 2],
    pub gold: i64,
    pub fight_pts: i64,
    pub live_pts: i64,
    // world-render placement (map tiles arrive via a separate get:map fetch)
    pub x: i64,
    pub y: i64,
    pub map: String,
    /// Authoritative placement only; business snapshots must not turn the walker.
    pub direction: Option<u8>,
    pub dead: bool,
    pub speed: i64,
    pub mount: bool,
    pub sprite: Option<Sprite>,
    pub mount_sprite: Option<Sprite>,
    /// Source `m_ManageTime` from the latest state update; `None` before one.
    pub manage_time_seconds: Option<i32>,
}

// ── sprite atlas descriptor (shared by char / mount / entity) ──
#[derive(Clone, PartialEq, Debug, Default)]
pub struct SpriteAction {
    pub name: String,
    pub frames: i64,
    pub frame_ms: i64,
    /// Action-specific atlas. Empty retains the parent sprite atlas.
    pub frame_base: String,
    pub fw: f32,
    pub fh: f32,
    pub cx: f32,
    pub cy: f32,
    pub dirs: i64,
    /// Source `TmImgFrame::OffsetY` for this action's first frame in each
    /// direction. Player overhead UI uses this instead of the active frame so
    /// it remains stable while an animation advances.
    pub first_frame_offset_y_by_direction: Vec<f32>,
    pub sheet_width: u32,
    pub sheet_height: u32,
    pub cell_width: u32,
    pub cell_height: u32,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Sprite {
    pub frame_base: String,
    pub fw: f32,
    pub fh: f32,
    pub dirs: i64,
    pub frames: i64,
    pub cx: f32,
    pub cy: f32,
    pub frame_ms: i64,
    pub extra: String,
    pub actions: Vec<SpriteAction>,
    /// Source `TmImgFrame::OffsetY` for the first frame of each direction.
    pub first_frame_offset_y_by_direction: Vec<f32>,
    pub sheet_width: u32,
    pub sheet_height: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    /// Source CHR `尸体=0`: a live death fades the held 死亡 frame out.
    pub corpse_fades: bool,
}

pub fn normalized_chr_file(chr_file: &str) -> String {
    chr_file
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_lowercase()
}

pub fn entity_visual_key(kind: &str, chr_file: &str) -> String {
    format!("{kind}:{}", normalized_chr_file(chr_file))
}

// ── a moving world entity (NPC / player / pet / task object) ──
// `rendered_as` is NOT here — the client computes it at draw time.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Entity {
    /// Source ACT_ITEM opening time. Not movement speed or a learned skill.
    pub resource_delay_seconds: u8,
    pub id: String,
    pub name: String,
    pub x: i64,
    pub y: i64,
    pub kind: String,
    pub hp: i64,
    pub hp_max: i64,
    pub profession: String,
    pub school: String,
    /// `KmMpc::DrawMenpai` paints `帮派名[称号]`. `school` above is 门派 and is a
    /// different thing — the original conflated them into one `m_Menpai` field.
    pub guild_name: String,
    pub guild_title: String,
    /// XLQY 3.0 Title System: worn cosmetic overhead title (`""` = hidden) and tier `0..=4`.
    pub active_title: String,
    pub active_title_tier: u8,
    pub page: i64,
    pub level: i64,
    // semantic sprite ref (client resolves the atlas from chr_file + direction/state)
    pub chr_file: String,
    pub direction: i64,
    pub state: i64,
    /// Source `TmNetSpcStand::AppeAct`; 20..=28 select a persistent single
    /// action pose until a later run/stand/sit transition clears it.
    pub appearance_action: u8,
    pub interaction: EntityInteraction,
    pub monster_grade: MonsterGrade,
    pub boss_kind: BossKind,
    pub asc_class: AscensionClass,
    pub honor: i64,
    /// Source `m_Pk` for players: 0 peace, 1 duel (切磋), 2 feud (仇杀).
    pub pk: i64,
    /// Owning character for a pet or summon (`KmObj::m_Owner`); empty otherwise.
    pub owner_name: String,
    /// Source `KmObj::m_WuXing` index: 0 none, 1 金, 2 木, 3 水, 4 火, 5 土.
    pub wu_xing: u8,
    pub on_sale: bool,
    pub sale_ad: String,
    /// Source `m_StateEffect[EFFECT_HIDE] > 0` (or GM HIDE flag).
    pub hidden: bool,
    pub sprite: Option<Sprite>,
    /// Stable item-catalogue identity for a world-space floor item.
    pub item_definition_id: String,
    /// Static item-catalogue visual asset rendered for a world-space floor item.
    pub item_icon: String,
}

// ── items (instance in bag/equip/trade; static def) ──
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ItemInstance {
    pub i: i64,
    pub definition_id: String,
    pub name: String,
    pub icon: String,
    pub qty: i64,
    pub enchant: i64,
    pub wear: i64,
    pub wear_max: i64,
    pub bound: bool,
    pub quality: i64,
    /// Inverted source m_CheckUp so the derived default remains identified.
    pub unidentified: bool,
    pub item_class: i64,
    pub wu_xing: u8,
    pub appearance_flags: u32,
    pub gem_count: i64,
    pub pet_name: String,
    pub pet_level: i64,
    pub pet_exp: i64,
    pub pet_life: i64,
    pub pet_faith: i64,
    pub sale_price: i64,
    pub equippable: bool,
    pub equip_slot: i64,
    pub usable: bool,
    /// Permanent uncapped stackable gem inlays.
    pub inlay_stacks: Vec<crate::equipment_progression::InlayStack>,
    /// Permanent 洗练 lines.
    pub refine_lines: Vec<crate::equipment_progression::RefineLine>,
    /// Source `m_Date` (有效期至): local calendar day the item lasts through, 0 = no expiry.
    pub expires_at_day: i32,
    /// Timed 灵泉 buff of a pet: the local day it lasts through (0 = none),
    /// and the declared heal while it lasts.
    pub pet_spring_expires_day: i32,
    pub pet_spring_heal: i64,
    pub pet_spring_interval_secs: i64,
    /// 宠物资质 level 0–10.
    pub pet_aptitude: i64,
    /// 坐骑升阶 0–10.
    pub mount_tier: i64,
    /// XLQY 3.0 innate affix display lines carried on stalls & trade tooltips.
    pub v3_innate_affixes: Vec<String>,
    /// XLQY 3.0 active 24h enchant display label.
    pub v3_enchant_label: String,
    /// XLQY 3.0 live remaining 24h enchant seconds.
    pub v3_enchant_remaining_secs: u64,
    /// XLQY 3.0 live remaining pet-bound 灵泉 seconds.
    pub v3_pet_spring_remaining_secs: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskPanelKind {
    Shop,
    Store,
    TopTen,
    Equipment,
    Help,
    Revive,
    RevivePet,
    TamePet,
}

mod vending;
pub use vending::*;

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CraftIngredientDef {
    pub item_id: String,
    pub item_name: String,
    pub quantity: u16,
    pub available: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CraftRecipeDef {
    pub action: u8,
    pub operation: String,
    pub recipe: String,
    pub output_item_id: String,
    pub output_item_name: String,
    pub output_quantity: u16,
    pub required_skill: String,
    pub required_skill_level: u8,
    pub ingredients: Vec<CraftIngredientDef>,
    pub available: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CraftPhase {
    #[default]
    Unspecified,
    Pending,
    Completed,
    /// KmCombined::EnhanceItem's confirm (Combined.cpp:1299-1319). Never kept
    /// in `craft_result`: decoding moves it to `enhance_prompt`.
    Confirm,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CraftResult {
    pub phase: CraftPhase,
    pub ok: bool,
    pub action: u8,
    pub operation: String,
    pub recipe: String,
    pub output_item: String,
    pub quantity: u16,
    pub consumed: Vec<String>,
    pub reason: String,
    pub delay_seconds: u8,
    pub gold: u64,
    pub numen: i32,
    pub skill_name: String,
    pub skill_level: u8,
    pub skill_exp: i32,
    pub remaining: u8,
}

/// One catalogue item definition; see [`crate::item_catalogue`].
pub use crate::item_catalogue::{ItemDef, ItemReq, ItemStats};

// ── shops ──
mod shop;
pub use shop::*;

// ── skills ──
mod skill;
pub use skill::*;

// ── quests ──
mod quest;
pub use quest::*;
#[derive(Clone, PartialEq, Debug, Default)]
pub struct QueryRow {
    pub npc: String,
    pub task: String,
    pub level: i64,
    pub taken: bool,
    pub destinations: Vec<QueryDestination>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct QueryDestination {
    pub map: String,
    pub x: i64,
    pub y: i64,
}

mod chat_line;
pub use chat_line::ChatLine;

// ── social ──
#[derive(Clone, PartialEq, Debug, Default)]
pub struct NearbyPlayer {
    pub id: String,
    pub name: String,
    pub level: i64,
    pub prof: String,
}

pub use crate::nearby_roster::nearby_players;
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TeamMember {
    pub name: String,
    pub level: i64,
    pub prof: String,
    pub hp: [i64; 2],
    pub is_leader: bool,
    pub online_client: crate::OnlineClient,
    pub gender: Gender, // KsSpc::m_Sex: team list frame = prof * 2 + sex
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TeamSnap {
    pub leader: String,
    pub is_leader: bool,
    pub exp_mode: TeamExpMode,
    pub item_mode: TeamItemMode,
    pub members: Vec<TeamMember>,
}
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TeamInvitation {
    pub leader: String,
}
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TeamApplication {
    pub applicant: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TradeInvitation {
    pub requester_id: String,
    pub requester_name: String,
}
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FriendInvitation {
    pub requester: String,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct FriendRow {
    pub name: String,
    pub level: i64,
    pub online: bool,
    pub favor: i64,
    pub other_favor: i64,
    pub online_client: crate::OnlineClient,
    /// Source `好友列表/消息` is presentation-local. Network list replacement
    /// preserves it by name instead of resetting the unread colour.
    pub unread: bool,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TradeSideSnap {
    pub gold: i64,
    pub locked: bool,
    pub confirmed: bool,
    pub items: Vec<ItemInstance>,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TradeSnap {
    pub partner: String,
    pub mine: TradeSideSnap,
    pub theirs: TradeSideSnap,
    /// Latest authoritative transition/rejection reason. Terminal messages
    /// keep this even after the active offer state has been cleared.
    pub reason: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct GuildMember {
    pub name: String,
    pub rank: String,
    pub title: String,
    pub level: i64,
    pub online: bool,
    pub contribution: i64,
    pub online_client: crate::OnlineClient,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum GuildViewScope {
    #[default]
    Own,
    Other,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GuildNotice {
    pub id: u64,
    pub author: String,
    pub text: String,
    pub created_at_unix_ms: u64,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GuildInvitation {
    pub request_id: u64,
    pub guild_name: String,
    pub inviter: String,
    pub expires_at_unix_ms: u64,
    pub guild_revision: u64,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GuildApplication {
    pub request_id: u64,
    pub guild_name: String,
    pub applicant: String,
    pub applicant_level: i64,
    pub expires_at_unix_ms: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GuildOperation {
    Inspect,
    Create,
    Apply,
    DecideApplication,
    Invite,
    DecideInvitation,
    PublishNotice,
    DeleteNotice,
    AssignRank,
    AssignTitle,
    Kick,
    Leave,
    TransferMaster,
    Dissolve,
    Donate,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GuildMemberDeltaKind {
    Upsert,
    Remove,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GuildNoticeDeltaKind {
    Upsert,
    Remove,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GuildCommandResult {
    pub client_request_id: u64,
    pub operation: GuildOperation,
    pub ok: bool,
    pub reason: String,
    pub guild_revision: u64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct GuildSnap {
    pub revision: u64,
    pub scope: GuildViewScope,
    pub name: String,
    pub master: String,
    pub level: i64,
    pub exp: i64,
    pub fame: i64,
    pub money: i64,
    pub member_count: i64,
    pub members: Vec<GuildMember>,
    pub notices: Vec<GuildNotice>,
    pub pending_invitation: Option<GuildInvitation>,
    pub pending_applications: Vec<GuildApplication>,
    pub last_command_result: Option<GuildCommandResult>,
}

impl GuildSnap {
    /// Remove process-local Guild capabilities once the authoritative server
    /// deadline has elapsed. A zero deadline is reserved for fixtures that do
    /// not model time; production messages always carry a non-zero deadline.
    pub fn expire_capabilities_at(&mut self, server_now_unix_ms: u64) -> bool {
        let invitation_expired = self.pending_invitation.as_ref().is_some_and(|invitation| {
            invitation.expires_at_unix_ms != 0
                && server_now_unix_ms >= invitation.expires_at_unix_ms
        });
        if invitation_expired {
            self.pending_invitation = None;
        }

        let before = self.pending_applications.len();
        self.pending_applications.retain(|application| {
            application.expires_at_unix_ms == 0
                || server_now_unix_ms < application.expires_at_unix_ms
        });
        invitation_expired || self.pending_applications.len() != before
    }
}
#[derive(Clone, PartialEq, Debug, Default)]
pub enum TeamInspectionKind {
    #[default]
    Unspecified,
    Attributes,
    Coordinates,
    Equipment,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct UserData {
    pub inspection_kind: TeamInspectionKind,
    pub name: String,
    pub favor: i64,
    pub level: i64,
    pub fame: i64,
    pub partner: String,
    pub prof: String,
    pub guild: String,
    pub relation: String,
    pub location: String,
    pub x: i64,
    pub y: i64,
    pub portrait: i64,
    pub gender: Gender,
    pub asc_class: u8,
    pub asc_path: u8,
    pub exp: i64,
    pub numen: i64,
    pub honor: i64,
    pub rank: i64,
    pub flower: String,
    pub married: bool,
    pub master: String,
    pub prentice: String,
    pub details_visible: bool,
    pub strength: i64,
    pub celerity: i64,
    pub body: i64,
    pub soul: i64,
    pub base_pts: i64,
    pub attack_wu_xing: i64,
    pub defend_wu_xing: i64,
    pub phys: [i64; 2],
    pub magic: [i64; 2],
    pub fire: [i64; 2],
    pub thunder: [i64; 2],
    pub ice: [i64; 2],
    pub poison: [i64; 2],
    pub accuracy: i64,
    pub dodge: i64,
    pub life: [i64; 2],
    pub thew: [i64; 2],
    pub mana: [i64; 2],
    pub equip: Vec<ItemInstance>,
    pub bag: Vec<ItemInstance>,
    pub gold: i64,
}

// ── world overlays ──
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Combat {
    pub target_id: String,
    pub name: String,
    pub hp: i64,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Portal {
    pub x: i64,
    pub y: i64,
    pub to: String,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Convo {
    pub interaction_id: String,
    pub node_id: String,
    pub npc_id: String,
    pub kind: crate::DialogueNodeKind,
    pub speaker: String,
    pub portrait: String,
    pub text: String,
    pub choices: Vec<crate::DialogueChoice>,
    pub input_max_bytes: u16,
    pub requires_response: bool,
    pub allow_cancel: bool,
    pub password_input: bool,
    pub presentation: crate::DialoguePresentation,
}

/// Source `KmMenu` status-strip list. The numeric values are the stable
/// FlatBuffers wire values used by `ActiveStatusEffect.kind`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum StatusEffectKind {
    #[default]
    Unspecified = 0,
    SelfSkill = 1,
    ReceivedSkill = 2,
    System = 3,
}

impl StatusEffectKind {
    pub fn from_wire(value: u8) -> Self {
        match value {
            1 => Self::SelfSkill,
            2 => Self::ReceivedSkill,
            3 => Self::System,
            _ => Self::Unspecified,
        }
    }

    pub fn source_name(self) -> &'static str {
        match self {
            Self::Unspecified => "unspecified",
            Self::SelfSkill => "self",
            Self::ReceivedSkill => "received",
            Self::System => "system",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StatusEffect {
    pub kind: StatusEffectKind,
    pub effect_id: String,
    pub level: u8,
    pub remaining_seconds: i32,
    /// Server-resolved `KmSkill::DrawUseHint` lines for the hover panel.
    pub hint: Vec<String>,
}

// ── the whole snapshot ──
#[derive(Clone, PartialEq, Debug, Default)]
pub struct WorldSnapshot {
    /// Received path ordering, owned by this connection's typed world state.
    pub motion_versions: crate::motion_lifecycle::MotionVersions,
    pub char: CharSnap,
    pub entities: Vec<Entity>,
    pub bag: Vec<ItemInstance>,
    pub equip: Vec<ItemInstance>,
    /// Source 1..5 consumable bindings, sparse by `ItemInstance::i`.
    pub quick_items: Vec<ItemInstance>,
    /// Source Combined.cpp m_CombItem, sparse by ItemInstance.i (32 slots).
    pub craft: Vec<ItemInstance>,
    /// Source SaleItem.cpp m_SaleItem, sparse by ItemInstance.i (64 slots).
    pub sale: Vec<ItemInstance>,
    /// Source Store.cpp m_StoreItem, sparse by ItemInstance.i (64 slots).
    pub store: Vec<ItemInstance>,
    /// Gold held by the source warehouse rather than on the character.
    pub store_gold: i64,
    /// Source item-gold currency carried by the authoritative inventory frame.
    pub item_gold: i64,
    /// True once an authoritative frame (inventory, gold update, shop result)
    /// carried `store_gold`. The login snapshot has no warehouse gold, so
    /// `RecvSpcStoreGold`-style 存/取 lines need a real baseline first.
    pub store_gold_known: bool,
    /// Ephemeral authoritative catalogue opened by a source task panel. It is
    /// intentionally absent from periodic snapshots and survives only until
    /// another shop list replaces it or the client closes the screen.
    pub shop: Option<ShopSnap>,
    /// Also retains detached inventory sale rejections when no shop is open.
    pub last_shop_result: Option<ShopResult>,
    /// Last server-issued view of another player's stall.
    pub vending: Option<VendingSnap>,
    /// Source LeaveWordLog rows for the selected stall owner.
    pub vending_words: Option<VendingWordsSnap>,
    /// Authoritative self vending state from S2cStateUpdate/VendingResult.
    pub on_sale: bool,
    pub sale_ad: String,
    /// Source m_PickItem pushed by authoritative inventory snapshots.
    pub cursor: Option<ItemInstance>,
    pub item_defs: std::sync::Arc<Vec<ItemDef>>,
    pub skills: Vec<SkillEntry>,
    /// Source F1..F10 bindings. This must always contain exactly ten entries.
    pub quick_skill_ids: [String; 10],
    pub skill_defs: std::sync::Arc<Vec<SkillDef>>,
    pub craft_recipes: std::sync::Arc<Vec<CraftRecipeDef>>,
    pub craft_result: Option<CraftResult>,
    /// Every accepted `Pending` craft result with a running serial: the
    /// start of a life-skill operation, which plays the Combined `m_Image`
    /// effect once. Kept apart from `craft_result` because an instant 强化's
    /// Completed result can replace its Pending before the next frame.
    pub craft_effect_start: Option<(u32, CraftResult)>,
    /// One-shot 欧冶子 强化 confirmation (`GmFuncEnhanceItem`): the frame loop
    /// takes it, opens the 生活技能 window and, when non-empty, asks it in the
    /// KmMessageBox whose OK sends `Craft { action: ENHANCE_ACTION }`.
    pub enhance_prompt: Option<String>,
    /// The server's 炼化/升华 confirm: (action, ok, sentence or refusal).
    /// Taken once by the frame loop like `enhance_prompt`.
    pub craft_prompt: Option<(u8, bool, String)>,
    /// Static FlatBuffers registry populated once at login. Dynamic NpcView
    /// events use this to hydrate sprites without repeating atlas metadata.
    pub entity_visuals: std::sync::Arc<HashMap<String, Sprite>>,
    pub quests: Vec<Quest>,
    /// Exact source `任务变量` values from the latest typed task snapshot.
    /// These can advance independently of the visible `任务记录` step and are
    /// required to choose the correct source dialogue provider.
    pub task_variables: BTreeMap<String, i32>,
    /// None means no typed task snapshot received; it must not display as zero.
    pub task_completion_counts: Option<BTreeMap<String, u32>>,
    pub task_query: Vec<QueryRow>,
    /// Event-driven source chat log, capped to the original 1000 lines.
    pub chat_log: std::sync::Arc<Vec<ChatLine>>,
    /// Client-side `AutoForm->IsRunning()`, copied from the confirmed
    /// assistant phase by the platform before it applies an action result.
    /// Main.cpp drops `KmSpc::SendSysMsg` lines while it is set.
    pub assistant_running: bool,
    pub nearby: Vec<NearbyPlayer>,
    pub team: TeamSnap,
    pub pending_team_invitation: Option<TeamInvitation>,
    pub pending_team_application: Option<TeamApplication>,
    pub friends: Vec<FriendRow>,
    pub enemies: Vec<FriendRow>,
    pub blocked: Vec<FriendRow>,
    pub pending_friend_invitation: Option<FriendInvitation>,
    pub trade: TradeSnap,
    pub pending_trade_invitation: Option<TradeInvitation>,
    pub guild: GuildSnap,
    pub inspected_guild: Option<GuildSnap>,
    pub userdata: UserData,
    pub portals: Vec<Portal>,
    /// Source `KsMap::m_PkMode` of the current map, from `EnterMap` and
    /// `S2cMapPkMode` (0 town, 1 field, 2 activity, 3/4 arenas).
    pub map_pk_mode: u8,
    pub combat: Option<Combat>,
    pub convo: Option<Convo>,
    /// Complete, ordered replacement projection from `S2cStateUpdate`.
    pub status_effects: Vec<StatusEffect>,
    /// Owner 变速/定身/眩晕 seconds from the latest `S2cStateUpdate`.
    pub control: crate::control_state::ControlTimers,
    /// Source `m_ItemLock` from `S2cStateUpdate`.
    pub item_locked: bool,
    pub autoplay: bool,
    /// 欧冶子 upgrade / workshop / refine / inlay / recycle views.
    pub equipment_upgrade: crate::equipment_upgrade::EquipmentUpgradeState,
    pub equipment_workshop: crate::equipment_workshop::EquipmentWorkshopState,
    pub equipment_refine: crate::equipment_refine::EquipmentRefineState,
    pub equipment_inlay: crate::equipment_inlay::EquipmentInlayState,
    pub equipment_recycle: crate::equipment_recycle::EquipmentRecycleState,
    /// 自动强化 (connection-local, never sent).
    pub auto_enhance: crate::auto_enhance::AutoEnhanceState,
    /// Bumped on every non-confirm craft result, so 自动强化 can tell a new
    /// authoritative reply from the one it already read.
    pub craft_result_serial: u32,
}
