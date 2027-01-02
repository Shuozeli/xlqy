//! Why things change in a turn, before anything in it says better
//! ([`xlqy3_shared::item_ledger::now_because`]).

use xlqy3_shared::item_ledger::{Cause, Kind};
use xlqy3_shared::models::C2sMsg;
use xlqy3_shared::v3::codec::V3ActionKind;

use crate::session::SessionChannelEvent;
use crate::world::{CombatSessionEvent, RemoteRecallSessionEvent, World};

/// The cause of what `message` changes.
///
/// Every command is decided here; there is no "anything else" on purpose.
pub(crate) fn of_message(message: &C2sMsg) -> Cause {
    match message {
        C2sMsg::BuyItem {
            shop_id, npc_id, ..
        } => shop(Kind::ShopBuy, shop_id, npc_id),
        C2sMsg::SellItem {
            shop_id, npc_id, ..
        } => shop(Kind::ShopSell, shop_id, npc_id),
        C2sMsg::ItemService { .. } | C2sMsg::ItemCommand { .. } => Kind::ItemService.into(),
        C2sMsg::TransferStoreGold { .. } => Kind::Warehouse.into(),
        C2sMsg::DiscardGold { .. } | C2sMsg::DropItem { .. } => Kind::Discard.into(),
        C2sMsg::UseItem { .. } | C2sMsg::UseItemMany { .. } => Kind::UseItem.into(),
        C2sMsg::Pickup { .. } => Kind::Pickup.into(),
        C2sMsg::Craft { action, .. } if *action == crate::crafting::ENHANCE_ACTION => {
            Kind::Forge.into()
        }
        C2sMsg::Craft { recipe, .. } => Cause::of(Kind::Craft, recipe),
        C2sMsg::EquipmentUpgrade { .. } => Kind::Forge.into(),
        C2sMsg::EquipmentRefine { .. } => Kind::Refine.into(),
        C2sMsg::EquipmentInlay { .. } => Kind::Inlay.into(),
        C2sMsg::EquipmentRecycle { .. } => Kind::Recycle.into(),
        C2sMsg::WelfareRequest { .. } => Kind::Welfare.into(),
        C2sMsg::MailboxRequest { .. } => Kind::Mail.into(),
        C2sMsg::AfkRequest { .. } => Kind::Commission.into(),
        C2sMsg::V3Action { action, .. } => of_v3(*action).into(),
        C2sMsg::AllocStat { .. } => Kind::Points.into(),
        C2sMsg::SkillCommand { .. } => Kind::Skill.into(),
        C2sMsg::UsePortal { portal_id } => Cause::of(Kind::Travel, portal_id),
        C2sMsg::Chat { .. } => Kind::Chat.into(),
        C2sMsg::Revive { .. } => Kind::Revive.into(),

        C2sMsg::TalkToNpc { npc_id }
        | C2sMsg::ResourceAction { npc_id, .. }
        | C2sMsg::QuestAction { npc_id, .. } => Cause::of(Kind::Quest, npc(npc_id)),
        C2sMsg::DialogueResponse { .. }
        | C2sMsg::ScreenFadeComplete { .. }
        | C2sMsg::QuestionCommand { .. } => Kind::Quest.into(),
        C2sMsg::TaskCommand { task_id, .. } => Cause::of(Kind::Quest, task_id),

        C2sMsg::VendingCommand { .. } => Kind::Stall.into(),
        C2sMsg::BuyVendingItem { .. } => Kind::Stall.into(),
        C2sMsg::TradeCommand { partner_name, .. } => Cause::with(Kind::Trade, partner_name),
        C2sMsg::FriendAdd { .. }
        | C2sMsg::FriendRemove { .. }
        | C2sMsg::FriendInspect { .. }
        | C2sMsg::FriendDecision { .. }
        | C2sMsg::FriendRelationSet { .. }
        | C2sMsg::Marry { .. }
        | C2sMsg::MarryAccept { .. }
        | C2sMsg::Divorce => Kind::Social.into(),
        C2sMsg::GuildInspect { .. }
        | C2sMsg::GuildCreate { .. }
        | C2sMsg::GuildApply { .. }
        | C2sMsg::GuildApplicationDecision { .. }
        | C2sMsg::GuildInvite { .. }
        | C2sMsg::GuildInvitationDecision { .. }
        | C2sMsg::GuildPublishNotice { .. }
        | C2sMsg::GuildDeleteNotice { .. }
        | C2sMsg::GuildAssignRank { .. }
        | C2sMsg::GuildAssignTitle { .. }
        | C2sMsg::GuildLeave { .. }
        | C2sMsg::GuildKick { .. }
        | C2sMsg::GuildTransferMaster { .. }
        | C2sMsg::GuildDissolve { .. }
        | C2sMsg::GuildDonate { .. } => Kind::Guild.into(),
        C2sMsg::TeamInvite { .. }
        | C2sMsg::TeamAccept { .. }
        | C2sMsg::TeamLeave
        | C2sMsg::TeamKick { .. }
        | C2sMsg::TeamControl { .. } => Kind::Team.into(),

        C2sMsg::Attack { .. }
        | C2sMsg::ForcedAttack { .. }
        | C2sMsg::UseSkill { .. }
        | C2sMsg::CombatObject { .. }
        | C2sMsg::CompanionAttack { .. }
        | C2sMsg::Duel { .. }
        | C2sMsg::SetPkMode { .. } => Kind::Fight.into(),
        C2sMsg::Run { .. }
        | C2sMsg::Move { .. }
        | C2sMsg::MoveCommand { .. }
        | C2sMsg::Stand { .. }
        | C2sMsg::Sit
        | C2sMsg::Jump { .. }
        | C2sMsg::SetMount { .. }
        | C2sMsg::CompanionMove { .. } => Kind::Travel.into(),
        C2sMsg::Equip { .. }
        | C2sMsg::Unequip { .. }
        | C2sMsg::MoveItem { .. }
        | C2sMsg::SortBag
        | C2sMsg::StoreBatch { .. }
        | C2sMsg::SplitItem { .. } => Kind::Arrange.into(),
        C2sMsg::Ascend { .. } => Kind::Quest.into(),

        C2sMsg::SetPortrait { .. }
        | C2sMsg::SetLocale { .. }
        | C2sMsg::AssistantStart { .. }
        | C2sMsg::AssistantStop { .. }
        | C2sMsg::AssistantUpdateConfig { .. }
        | C2sMsg::AssistantExchange { .. }
        | C2sMsg::AssistantSnapshotRequest { .. }
        | C2sMsg::AssistantStatisticsRefresh { .. }
        | C2sMsg::AssistantStatisticsClear { .. }
        | C2sMsg::AssistantStatisticsImport { .. }
        | C2sMsg::OpenShop { .. }
        | C2sMsg::CraftPrompt { .. }
        | C2sMsg::TopTenRequest { .. }
        | C2sMsg::Feedback { .. }
        | C2sMsg::Ping { .. }
        | C2sMsg::PlayerLogRequest { .. }
        | C2sMsg::MapRequest { .. }
        | C2sMsg::PathRequest { .. }
        | C2sMsg::DebugActorBars { .. }
        | C2sMsg::DebugSkillFixture { .. } => Cause::of(Kind::Settings, message.name()),
        C2sMsg::Resume { .. }
        | C2sMsg::RevokeResume { .. }
        | C2sMsg::Login { .. }
        | C2sMsg::Register { .. }
        | C2sMsg::SelectChar { .. }
        | C2sMsg::CreateChar { .. }
        | C2sMsg::DeleteChar { .. }
        | C2sMsg::Quit => Kind::Login.into(),
    }
}

fn shop(kind: Kind, shop_id: &str, npc_id: &str) -> Cause {
    match npc_id {
        "" => Cause::of(kind, shop_id),
        npc_id => Cause::of(kind, format!("{shop_id} | {}", npc(npc_id))),
    }
}

fn of_v3(action: V3ActionKind) -> Kind {
    match action {
        V3ActionKind::SecretRealmTravel | V3ActionKind::LandScrollTravel => Kind::Travel,
        V3ActionKind::GachaPull | V3ActionKind::GachaPull10 => Kind::Gacha,
        V3ActionKind::OneClickRecycle | V3ActionKind::FilterPurify => Kind::Recycle,
        V3ActionKind::TempEnchant24h => Kind::Enchant,
        V3ActionKind::TowerChallenge => Kind::Tower,
        V3ActionKind::ListEquipToStall | V3ActionKind::ListStackToStall => Kind::Stall,
        V3ActionKind::AlchemyCraft => Kind::Craft,
        V3ActionKind::MaterialRepair => Kind::ItemService,
        V3ActionKind::WearEquipment => Kind::Arrange,
        V3ActionKind::Status
        | V3ActionKind::UpdateEquipFilter
        | V3ActionKind::EquipTitle
        | V3ActionKind::RevertBody
        | V3ActionKind::UnlockCosmetic
        | V3ActionKind::ApplyCosmetic => Kind::Settings,
    }
}

/// The cause of what a session event changes.
pub(crate) fn of_event(event: &SessionChannelEvent) -> Cause {
    match event {
        SessionChannelEvent::NpcHit(_) => Kind::Fight.into(),
        SessionChannelEvent::CombatReward(event) => of_combat(event),
        SessionChannelEvent::GoldUpdate(event) => Cause::of(Kind::Reward, &event.reason),
        SessionChannelEvent::RemoteRecall(event) => of_recall(event).into(),
        SessionChannelEvent::Later(_) => Cause::of(Kind::Settings, "Later"),
        SessionChannelEvent::FriendList(_)
        | SessionChannelEvent::SessionMessage(_)
        | SessionChannelEvent::MapEvents(_)
        | SessionChannelEvent::Stalled => Cause::of(Kind::Settings, "Event"),
    }
}

pub(crate) fn of_combat(event: &CombatSessionEvent) -> Cause {
    match event {
        CombatSessionEvent::Reward(_) => Kind::Kill.into(),
        CombatSessionEvent::PlayerHit(_)
        | CombatSessionEvent::OwnedSummonAttack(_)
        | CombatSessionEvent::PlayerSkillEffect(_) => Kind::Fight.into(),
    }
}

pub(crate) fn of_recall(event: &RemoteRecallSessionEvent) -> Kind {
    match event {
        RemoteRecallSessionEvent::GuildProjection(_) => Kind::Guild,
        RemoteRecallSessionEvent::Dungeon(_) => Kind::Dungeon,
        RemoteRecallSessionEvent::TimedRealmExit(_) => Kind::Travel,
        RemoteRecallSessionEvent::Operations(_) => Kind::Reward,
        RemoteRecallSessionEvent::PvpKill(_) => Kind::Fight,
    }
}

/// `monster@map`: what was killed, and where.
pub(crate) fn kill(world: &World, killer: &str, monster: &str, map: &str) -> Cause {
    Cause {
        assistant: crate::rewards::session::assistant_running(world, killer),
        ..Cause::of(Kind::Kill, format!("{monster}@{map}"))
    }
}

/// The NPC `id` without what every id starts with: its map, name and number.
pub(crate) fn npc(id: &str) -> &str {
    let id = id.strip_prefix("entity/").unwrap_or(id);
    id.strip_prefix("npc-spawn/").unwrap_or(id)
}
