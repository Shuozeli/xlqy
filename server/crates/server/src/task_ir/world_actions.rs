use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGlobalItemGrant {
    pub name: String,
    pub quantity: u16,
    pub bound: bool,
    pub cash_shop: bool,
    pub expires_at_day: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskGlobalItemOwnerScope {
    /// `TMainForm::GiveItemToAll` walks admitted network links.
    AcceptedConnections,
    /// `GmFuncBuyItemForMap` walks the actor's current `KsMap::m_SpcList`.
    MapPlayers { map_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGlobalItemRecipient {
    pub name: String,
    /// The source carry-list gate is evaluated at host-call time. A false
    /// value means the recipient gets only the exact full-list message.
    pub receive: bool,
    /// Whether `m_Link` existed at the same snapshot. Linkless managed
    /// recipients keep granted pickup nodes but lose private messages.
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGlobalItemOperation {
    pub grant: Option<TaskGlobalItemGrant>,
    pub full_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGlobalItemIntent {
    /// Exact source population and traversal order captured when the host
    /// executes. The initiating owner is retained even though its mutation is
    /// staged locally to avoid a self-channel wait.
    pub recipients: Vec<TaskGlobalItemRecipient>,
    pub grant: TaskGlobalItemGrant,
    pub actor_name: String,
    pub actor_audit: Option<TaskAuditIntent>,
    pub owner_scope: TaskGlobalItemOwnerScope,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct TaskTravelProfile {
    pub(super) pending_map: Option<String>,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskDatabaseAction {
    RestoreCharacter { name: String },
    RenamePlayer { new_name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskRemoteRecallPolicy {
    RandomFate {
        actor_gender: xlqy3_shared::models::Gender,
    },
    NamedPlayer,
    NamedRedPlayer,
    TeamMember {
        party_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskRemoteRecallIntent {
    pub target_name: String,
    pub destination_map: String,
    pub destination_x: u16,
    pub destination_y: u16,
    pub interaction_id: String,
    pub unavailable_message: String,
    pub policy: TaskRemoteRecallPolicy,
}

/// One selected-server mutation applied to the exact-two live teammate.
///
/// The initiating VM can identify the target from an immutable snapshot but
/// never mutates another session's `PlayerState` directly. The authenticated
/// target owner revalidates the party/map relationship, applies these in
/// source order, and proposes one atomic multi-player save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskTeammateMutation {
    SetVariable {
        name: String,
        value: i32,
    },
    AddLog {
        name: String,
    },
    SetLog {
        name: String,
        value: i32,
    },
    DeleteLog {
        name: String,
    },
    /// Selected-server `SetPartnerBody`: replace the exact live teammate's
    /// body/clothes word and clear weapon/mount appearance after the target
    /// owner revalidates the directional partner gate.
    SetPartnerBody {
        appearance: u16,
    },
    /// Selected-server `AddPartnerFavor`: add favor using the target
    /// character's own flag state, not the initiating character's flags.
    AddPartnerFavor {
        value: i32,
    },
    /// Selected-server `MakePartner`: after the actor-side source gates, the
    /// exact-two live target owner is assigned back to the actor and both
    /// characters' favor is reset.
    MakePartner,
    /// Selected-server `FreePartner`: clear only an online globally resolved
    /// target that still names the actor. Unlike the team hosts, this has no
    /// party, same-map, sex, death, or leadership requirement.
    FreePartner,
    /// Selected-server `MakeMarry`: after the actor-side exact-two,
    /// opposite-sex, unmarried, and reciprocal-partner gates, mark the
    /// authenticated teammate owner as married in the same atomic save.
    MakeMarry,
    /// Selected-server `FreeMarry`: clear an online globally resolved target
    /// only while it still names the actor. The actor is cleared regardless,
    /// so this remote half is deliberately optional rather than required.
    FreeMarry,
    /// Selected-server `BecomeMaster`: after the actor-side exact-two and
    /// level/relationship gates, assign the authenticated low-level teammate's
    /// master back to the actor in the same required atomic save.
    BecomeMaster,
    /// What an apprentice gets for 出师, once in its life.
    PayApprentice {
        reward: ReleaseReward,
    },
    /// Selected-server `ReleaseMaster`: after the actor-side exact-two,
    /// graduation-level, and reciprocal master/apprentice gates, clear the
    /// authenticated apprentice's master in the same required atomic save.
    ReleaseMaster,
    /// Selected-server `AddTeamExp`: add signed experience to the exact live
    /// teammate through that character's authenticated owner.
    AddExperience {
        value: i32,
    },
    /// Selected-server `AddExpToTeam`: add signed experience to one living
    /// same-map member of an arbitrary-size party through that character's
    /// authenticated owner. The initiating actor is applied locally instead.
    AddPartyExperience {
        value: i32,
    },
    /// Selected-server `GiveTeamGold`: apply the source signed gold clamp to
    /// the exact live teammate through that character's authenticated owner.
    GiveGold {
        value: i32,
    },
    /// Selected-server `AddTeamFame`: apply the source signed nonnegative fame
    /// clamp to the exact live teammate through that character's owner.
    AddFame {
        value: i32,
    },
    /// Selected-server `TakeTeamItem`: consume the exact first qualifying
    /// carry-list node observed by the initiating VM. The target owner must
    /// re-run the ordered/date/quantity search and reject the whole command
    /// if that selected node changed before preparation.
    ConsumeCarryItem {
        expected: crate::world::SourceCarryItemSnapshot,
        quantity: u16,
    },
    /// Selected-server `GiveTeamItem`: adopt one fully materialized ordinary
    /// source item into the exact teammate's authoritative bag.
    GrantSourceItem {
        item: ItemSlot,
    },
    /// Selected-server `GiveTeamTaskItem`: adopt one fully materialized
    /// script-profiled item (including the implicit star zero).
    GrantTaskItem {
        item: ItemSlot,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskRemoteTeammateMutationIntent {
    pub target_name: String,
    pub actor_map: String,
    pub party_id: String,
    pub mutation: TaskTeammateMutation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskRemoteClientTeamVariableIntent {
    pub target_name: String,
    pub actor_map: String,
    pub party_id: String,
    pub name: String,
    pub value: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskAuditIntent {
    pub category: String,
    pub actor: String,
    pub text: String,
}

pub(super) fn source_item_audit_text(
    name: &str,
    quantity: u16,
    audit: &crate::world::SourceItemAuditSnapshot,
) -> String {
    xlqy3_shared::tr!(
        "物品={name},数量={quantity},类别={},品质={},五行={},镶嵌={},属性={},强化={}",
        audit.item_class,
        audit.quality,
        audit.wu_xing as u8,
        audit.gem_count,
        audit.appearance_flags,
        audit.enchant,
    )
}

pub(crate) fn source_item_audit_from_slot(
    operation: &str,
    actor: &str,
    item: &ItemSlot,
) -> Option<TaskAuditIntent> {
    crate::items::source_item_loggable(item).then(|| {
        let audit = crate::world::SourceItemAuditSnapshot::from_item(item);
        TaskAuditIntent {
            category: operation.into(),
            actor: actor.into(),
            text: source_item_audit_text(&item.name, item.quantity, &audit),
        }
    })
}

pub(super) fn source_item_audit_from_carry(
    operation: &str,
    actor: &str,
    item: &crate::world::SourceCarryItemSnapshot,
) -> Option<TaskAuditIntent> {
    item.audit.source_loggable().then(|| TaskAuditIntent {
        category: operation.into(),
        actor: actor.into(),
        text: source_item_audit_text(&item.name, item.quantity, &item.audit),
    })
}

/// One transient source `KmEffect` attached to the authenticated VM actor.
///
/// The same immutable record feeds the actor-private response and the
/// post-commit map publication so both clients construct the identical source
/// effect graph without granting the presentation any combat authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskActorEffectPresentation {
    pub cast_id: String,
    pub actor_name: String,
    pub skill_id: String,
    pub map_id: String,
    pub x: u16,
    pub y: u16,
    pub direction: u8,
}

impl TaskActorEffectPresentation {
    pub(crate) fn message(&self) -> S2cMsg {
        S2cMsg::SkillPresentation {
            kind: xlqy3_shared::models::SkillPresentationKind::ActorEffect,
            cast_id: self.cast_id.clone(),
            geometry_seed: self.cast_id.clone(),
            actor_id: crate::world::player_entity_id(&self.actor_name),
            target_id: String::new(),
            skill_id: self.skill_id.clone(),
            level: 1,
            actor_x: self.x,
            actor_y: self.y,
            target_x: self.x,
            target_y: self.y,
            direction: self.direction,
            geometry_phase: 0,
            retire_x: 0,
            retire_y: 0,
            explode: false,
            map_id: self.map_id.clone(),
            timer_carry: 0,
            duration_ms: 0,
        }
    }
}

/// One typed, ephemeral presentation broadcast to every connected subscriber
/// of the actor's current map after the enclosing transaction commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskMapPresentation {
    pub event_id: String,
    pub map_id: String,
    pub kind: xlqy3_shared::models::MapPresentationKind,
    pub definition_id: String,
}

impl TaskMapPresentation {
    pub(crate) fn message(&self) -> S2cMsg {
        S2cMsg::MapPresentation {
            event_id: self.event_id.clone(),
            map_id: self.map_id.clone(),
            kind: self.kind,
            definition_id: self.definition_id.clone(),
        }
    }
}

/// One private selected-client task-window mutation released only after the
/// enclosing authoritative script transaction commits. The durable source
/// log remains unchanged by this presentation event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskVisibleTaskLogDeletion {
    pub event_id: String,
    pub task_id: String,
}

impl TaskVisibleTaskLogDeletion {
    pub(crate) fn message(&self) -> S2cMsg {
        S2cMsg::VisibleTaskLogDeleted {
            event_id: self.event_id.clone(),
            task_id: self.task_id.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskPresentationEvent {
    SystemMessage(String),
    ActorEffect(TaskActorEffectPresentation),
    VisibleTaskLogDeletion(TaskVisibleTaskLogDeletion),
    Panel {
        kind: xlqy3_shared::models::TaskPanelKind,
        value: String,
        npc_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskWorldAction {
    /// Source `CreateGroup`: install the guild only after the actor save has
    /// crossed the authenticated command's durable boundary.
    GuildCreate {
        name: String,
        master: String,
        level: u8,
    },
    Spawn(crate::death_scripts::SourceSpawnIntent),
    /// Selected-server `Summon(path, level)`: replace the actor's one
    /// connection-transient owned summon only after the enclosing task/item
    /// command crosses its durable boundary.
    ReplaceSummon(crate::summons::SourceSummonIntent),
    DeleteNpcs {
        map_id: String,
        npc_name: String,
    },
    NpcAttackPlayer {
        map_id: String,
        npc_name: String,
        player_name: String,
    },
    HideNpc {
        map_id: String,
        npc_name: String,
        player_name: String,
    },
    RandomizeNearNpc {
        map_id: String,
        npc_name: String,
        player_name: String,
    },
    DropFloorItem {
        map_id: String,
        item: ItemSlot,
        x: u16,
        y: u16,
        owner: String,
    },
    /// Selected-server `SetTeamExp`: replace the volatile process-wide cap
    /// used to multiply the ordinary NPC contribution reward base.
    SetTeamExp {
        value: i32,
    },
    /// Selected-server `FreeNpc` / `LoadNpc`: clear every ordinary NPC on all
    /// source-filename matches, optionally rebuilding the retained catalogue.
    ResetMapNpcs {
        query: String,
        reload: bool,
    },
    SetMapPk {
        map_id: String,
        pk_mode: u8,
    },
    ActorEffect(TaskActorEffectPresentation),
    MapPresentation(TaskMapPresentation),
    WorldMessage {
        text: String,
        kind: xlqy3_shared::models::SystemLineKind,
    },
    /// A line of the system to one other player.
    TellPlayer {
        name: String,
        text: String,
    },
    /// Ordering boundary inside the positive `AddHonor` host. Actions before
    /// this marker publish after the owning save but before the task teleport;
    /// actions after it publish after the move. It must never reach `World`.
    TaskTravelBarrier,
    /// Selected-server `GiveItemToAll`: the actor's copy is staged locally,
    /// while every other accepted-link owner proposes a fresh item instance
    /// for the same atomic authenticated transaction.
    GlobalItem(TaskGlobalItemIntent),
    /// Must be intercepted by the authenticated command transaction before
    /// ordinary world actions publish. The target session owns the mutation
    /// and proposes its relocated state for one atomic multi-player save.
    RemoteRecall(TaskRemoteRecallIntent),
    /// Like `RemoteRecall`, this must be intercepted before ordinary world
    /// publication. The target session owns the durable task-state mutation.
    RemoteTeammateMutation(TaskRemoteTeammateMutationIntent),
    /// Preserve source audit ordering while deferring the decision until the
    /// remote relationship owner has accepted its half. The authenticated
    /// transaction replaces this marker with its audit rows only for an
    /// accepted target; it must never reach `World`.
    RemoteTeammateAudits {
        target_name: String,
        audits: Vec<TaskAuditIntent>,
    },
    /// Selected-client `SetTeamVar` is a `组队变量` command which the server
    /// forwards as one transient `TaskVar` packet. It changes only the exact
    /// live teammate's connection-local client script variables.
    RemoteClientTeamVariable(TaskRemoteClientTeamVariableIntent),
    AuditLog {
        category: String,
        actor: String,
        text: String,
    },
}

impl TaskWorldAction {
    pub fn announcement(text: impl Into<String>) -> Self {
        Self::WorldMessage {
            text: text.into(),
            kind: xlqy3_shared::models::SystemLineKind::Announcement,
        }
    }

    pub fn celebration(text: impl Into<String>) -> Self {
        Self::WorldMessage {
            text: text.into(),
            kind: xlqy3_shared::models::SystemLineKind::Celebration,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskCraftResultEffect {
    pub ok: bool,
    pub operation: String,
    pub output: String,
    pub consumed: Vec<String>,
    pub reason: String,
    pub gold: u64,
    pub numen: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskMutationEffects {
    pub inventory_changed: bool,
    pub gold_changed: bool,
    pub fame_changed: bool,
    pub honor_changed: bool,
    pub state_changed: bool,
    pub appearance_changed: bool,
    pub attributes_changed: bool,
    pub skills_changed: bool,
    pub leveled_up: bool,
    pub travel_changed: bool,
    pub system_messages: Vec<String>,
    pub(crate) presentations: Vec<TaskPresentationEvent>,
    pub craft_results: Vec<TaskCraftResultEffect>,
    /// `OpenEquipmentUpgrade` (欧冶子 我要升级装备) opened the one-step
    /// upgrade preview; the session sends it with the other effects.
    pub equipment_upgrade_opened: bool,
    /// Client `EnhanceItem()` (欧冶子 我想要进行装备强化): open the 生活技能
    /// window and, when non-empty, ask this 确定开始强化吗？ sentence.
    pub enhance_prompt: Option<String>,
    /// Ordered selected-server `NM_TASK_VAR` equivalents. The Windows server
    /// sends these writes to the selected client even when a later
    /// `DelTaskVar` removes the durable value in the same source activation.
    pub(crate) client_task_variable_updates: Vec<(String, i32)>,
}

impl TaskMutationEffects {
    pub(super) fn merge(&mut self, other: Self) {
        self.inventory_changed |= other.inventory_changed;
        self.gold_changed |= other.gold_changed;
        self.fame_changed |= other.fame_changed;
        self.honor_changed |= other.honor_changed;
        self.state_changed |= other.state_changed;
        self.appearance_changed |= other.appearance_changed;
        self.attributes_changed |= other.attributes_changed;
        self.skills_changed |= other.skills_changed;
        self.leveled_up |= other.leveled_up;
        self.travel_changed |= other.travel_changed;
        self.system_messages.extend(other.system_messages);
        self.presentations.extend(other.presentations);
        self.craft_results.extend(other.craft_results);
        self.equipment_upgrade_opened |= other.equipment_upgrade_opened;
        if other.enhance_prompt.is_some() {
            self.enhance_prompt = other.enhance_prompt;
        }
        self.client_task_variable_updates
            .extend(other.client_task_variable_updates);
    }
}

#[derive(Default)]
pub(super) struct TaskRuntime<'a> {
    pub(super) objectives: Option<&'a crate::task_objectives::TaskObjectiveCatalogue>,
    pub(super) items: Option<&'a crate::items::ItemCatalogue>,
    pub(super) crafting: Option<&'a crate::crafting::CraftingCatalogue>,
    pub(super) skills: Option<&'a crate::skills::SkillCatalogue>,
    pub(super) ir: Option<&'a TaskIrCatalogue>,
    pub(super) portals: Option<&'a crate::teleport::SourcePortalCatalogue>,
    pub(super) passability: Option<&'a crate::passability::PassabilityMap>,
    pub(super) online_players: Option<&'a crate::world::SourceConnectionSnapshot>,
    pub(super) maps: Option<&'a HashMap<String, crate::world::MapInstance>>,
    pub(super) drops: Option<&'a mut crate::loot::SourceDropCatalogue>,
    pub(super) flowers: Option<&'a crate::flowers::SourceFlowerCatalogue>,
    pub(super) rewards: Option<&'a mut crate::death_scripts::SourceDeathScriptCatalogue>,
}

