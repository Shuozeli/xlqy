//! What players may do and hear when a save counts.
//!
//! The answer to something that matters waits for its save. When a save
//! fails, the server stops: nobody comes in any more, and everybody hears
//! why they have to leave.

use xlqy3_shared::models::{C2sMsg, ItemContainer, PlayerState, S2cMsg, SkillCommandKind};

use super::{answer_in_lobby, lobby_result, AuthenticatedLobbyResult, SessionChannelEvent};
use crate::world::{SavingFailed, SharedWorld, World};

fn reason() -> &'static str {
    SavingFailed::reason()
}

/// The answer to a login after a save has failed.
pub(super) fn login_refusal(world: &SharedWorld, message: &C2sMsg) -> Option<S2cMsg> {
    let logs_in = matches!(
        message,
        C2sMsg::Resume { .. } | C2sMsg::Login { .. } | C2sMsg::Register { .. }
    );
    (logs_in && world.open().saving_has_failed()).then(|| S2cMsg::LoginFail {
        reason: reason().into(),
    })
}

/// The answer to `message` from the character list after a save has failed.
fn lobby_refusal(message: &C2sMsg) -> Option<S2cMsg> {
    let reason = reason().to_owned();
    match message {
        C2sMsg::SelectChar { .. } => Some(S2cMsg::SelectCharFail { reason }),
        C2sMsg::CreateChar { .. } => Some(S2cMsg::CreateCharResult {
            ok: false,
            reason,
            character: None,
        }),
        C2sMsg::DeleteChar { name } => Some(S2cMsg::DeleteCharResult {
            ok: false,
            reason,
            name: name.clone(),
        }),
        _ => None,
    }
}

/// Answer a message from the character list.
pub(crate) async fn handle_authenticated_lobby(
    world: &SharedWorld,
    storage_url: &str,
    account: &str,
    message: C2sMsg,
) -> anyhow::Result<AuthenticatedLobbyResult> {
    let refusal = lobby_refusal(&message);
    let answer = if refusal.is_some() && world.open().saving_has_failed() {
        Err(SavingFailed.into())
    } else {
        answer_in_lobby(world, storage_url, account, message).await
    };
    match (answer, refusal) {
        (Err(error), Some(refusal)) if error.is::<SavingFailed>() => Ok(lobby_result(refusal)),
        (answer, _) => answer,
    }
}

/// Whether the answer to `message` waits for the save of what it did: it
/// spends or hands out something, or settles something for good, and a player
/// who saw the result must not find it undone, or drawn anew, after a crash.
/// A turn that saves nothing answers at once in any case.
///
/// Every command is decided here; there is no "anything else" on purpose.
pub(crate) fn answer_waits(world: &World, player: &PlayerState, message: &C2sMsg) -> bool {
    match message {
        // Boxes and scrolls; a potion does not wait.
        C2sMsg::UseItem { container, slot } => has_script(world, player, *container, *slot),
        // Points spent; the other kinds arrange the skill bar.
        C2sMsg::SkillCommand { kind, .. } => *kind == SkillCommandKind::Upgrade,

        // Money, items and points: spent, received or thrown away.
        C2sMsg::V3Action { .. }
        | C2sMsg::BuyItem { .. }
        | C2sMsg::SellItem { .. }
        | C2sMsg::TransferStoreGold { .. }
        | C2sMsg::DiscardGold { .. }
        | C2sMsg::UseItemMany { .. }
        | C2sMsg::DropItem { .. }
        | C2sMsg::Pickup { .. }
        | C2sMsg::ItemService { .. }
        | C2sMsg::ItemCommand { .. }
        | C2sMsg::Craft { .. }
        | C2sMsg::EquipmentUpgrade { .. }
        | C2sMsg::EquipmentRefine { .. }
        | C2sMsg::EquipmentInlay { .. }
        | C2sMsg::EquipmentRecycle { .. }
        | C2sMsg::WelfareRequest { .. }
        | C2sMsg::MailboxRequest { .. }
        | C2sMsg::AllocStat { .. }
        // Daily quests handed in and materials sold.
        | C2sMsg::AfkRequest { .. }
        // Some portals and world chat cost money, and coming back to life
        // may take an item.
        | C2sMsg::UsePortal { .. }
        | C2sMsg::Chat { .. }
        | C2sMsg::Revive { .. } => true,

        // Quests: a script may pay or take at any step, also after a fade.
        C2sMsg::TalkToNpc { .. }
        | C2sMsg::DialogueResponse { .. }
        | C2sMsg::ScreenFadeComplete { .. }
        | C2sMsg::TaskCommand { .. }
        | C2sMsg::ResourceAction { .. } => true,

        // Between players, and for good. Trades, stalls and friends wait
        // through `World::save_together` as well, for both sides.
        C2sMsg::VendingCommand { .. }
        | C2sMsg::BuyVendingItem { .. }
        | C2sMsg::TradeCommand { .. }
        | C2sMsg::FriendAdd { .. }
        | C2sMsg::FriendRemove { .. }
        | C2sMsg::FriendDecision { .. }
        | C2sMsg::FriendRelationSet { .. }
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
        | C2sMsg::GuildDonate { .. } => true,

        // Walking and fighting: a crash takes back the last moment for
        // everybody alike, and waiting would make every step slower.
        C2sMsg::Run { .. }
        | C2sMsg::Move { .. }
        | C2sMsg::MoveCommand { .. }
        | C2sMsg::Stand { .. }
        | C2sMsg::Sit
        | C2sMsg::Jump { .. }
        | C2sMsg::SetMount { .. }
        | C2sMsg::Attack { .. }
        | C2sMsg::ForcedAttack { .. }
        | C2sMsg::UseSkill { .. }
        | C2sMsg::CombatObject { .. }
        | C2sMsg::CompanionAttack { .. }
        | C2sMsg::CompanionMove { .. } => false,

        // The player still owns the same things, in another place.
        C2sMsg::Equip { .. }
        | C2sMsg::Unequip { .. }
        | C2sMsg::MoveItem { .. }
        | C2sMsg::SortBag
        | C2sMsg::StoreBatch { .. }
        | C2sMsg::SplitItem { .. } => false,

        // Settings, and what ends with the session.
        C2sMsg::SetPortrait { .. }
        | C2sMsg::SetPkMode { .. }
        | C2sMsg::Duel { .. }
        | C2sMsg::TeamInvite { .. }
        | C2sMsg::TeamAccept { .. }
        | C2sMsg::TeamLeave
        | C2sMsg::TeamKick { .. }
        | C2sMsg::TeamControl { .. }
        | C2sMsg::AssistantStart { .. }
        | C2sMsg::AssistantStop { .. }
        | C2sMsg::AssistantUpdateConfig { .. }
        | C2sMsg::AssistantStatisticsClear { .. }
        | C2sMsg::AssistantStatisticsImport { .. }
        // Starts or stops trading by itself; it pays in later steps.
        | C2sMsg::AssistantExchange { .. } => false,

        // Questions: they change nothing.
        C2sMsg::AssistantSnapshotRequest { .. }
        | C2sMsg::AssistantStatisticsRefresh { .. }
        | C2sMsg::OpenShop { .. }
        | C2sMsg::CraftPrompt { .. }
        | C2sMsg::FriendInspect { .. }
        | C2sMsg::GuildInspect { .. }
        | C2sMsg::TopTenRequest { .. } => false,

        // Commands of older clients: always refused, they change nothing.
        C2sMsg::QuestAction { .. }
        | C2sMsg::QuestionCommand { .. }
        | C2sMsg::Marry { .. }
        | C2sMsg::MarryAccept { .. }
        | C2sMsg::Divorce
        | C2sMsg::Ascend { .. } => false,

        // The session ends, and its last save is waited for there.
        C2sMsg::Quit => false,

        // Not commands of a character in the world (`commands.rs`), or only
        // with the debug switch.
        C2sMsg::Ping { .. }
        | C2sMsg::PlayerLogRequest { .. }
        | C2sMsg::MapRequest { .. }
        | C2sMsg::PathRequest { .. }
        | C2sMsg::Feedback { .. }
        | C2sMsg::SetLocale { .. }
        | C2sMsg::Resume { .. }
        | C2sMsg::RevokeResume { .. }
        | C2sMsg::Login { .. }
        | C2sMsg::Register { .. }
        | C2sMsg::SelectChar { .. }
        | C2sMsg::CreateChar { .. }
        | C2sMsg::DeleteChar { .. }
        | C2sMsg::DebugActorBars { .. }
        | C2sMsg::DebugSkillFixture { .. } => false,
    }
}

/// The same for what comes from elsewhere: a cleared floor or trial, reward
/// mail, money from a stall, the rest of something that waited for storage.
/// Fighting does not wait.
pub(crate) fn event_waits(event: &SessionChannelEvent) -> bool {
    match event {
        SessionChannelEvent::RemoteRecall(_)
        | SessionChannelEvent::GoldUpdate(_)
        | SessionChannelEvent::Later(_) => true,
        SessionChannelEvent::NpcHit(_)
        | SessionChannelEvent::CombatReward(_)
        | SessionChannelEvent::FriendList(_)
        | SessionChannelEvent::SessionMessage(_)
        | SessionChannelEvent::MapEvents(_)
        | SessionChannelEvent::Stalled => false,
    }
}

/// The same for what a player has started and a timer ends: crafting, using
/// an item, digging and gathering.
pub(crate) fn timer_waits(player: &PlayerState) -> bool {
    player.pending_craft.is_some()
        || player.pending_item_use.is_some()
        || player.pending_resource_action.is_some()
}

/// Whether using the item runs a script, as with a box or a scroll. A potion
/// has none.
fn has_script(world: &World, player: &PlayerState, container: ItemContainer, slot: u16) -> bool {
    let slots = match container {
        ItemContainer::Bag => &player.inventory.bag,
        ItemContainer::Quick => &player.inventory.quick,
        _ => return false,
    };
    let item = slots.get(usize::from(slot)).and_then(Option::as_ref);
    item.and_then(|item| world.data.items.definition(&item.name))
        .is_some_and(|definition| definition.behavior.script_file.is_some())
}

/// What a player reads who has to leave because of it.
pub(crate) fn farewell() -> S2cMsg {
    S2cMsg::Kick {
        reason: reason().into(),
    }
}
