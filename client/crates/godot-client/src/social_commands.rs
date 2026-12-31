//! Friends, guild, trade, stalls and chat on the phone: the verbs of those
//! pages push the desktop's `UiEvent`s, so the shared reducer asks, checks and
//! words everything, and the prompt the phone shows is the reducer's own.

use std::hash::{Hash, Hasher};

use serde_json::{json, Value};
use xlqy_core::{
    ChatChannel, ChatPlayerAction, FriendTab, GuildAct, Modal, TradeAct, UiEvent, UiModel,
    WindowId, WorldSnapshot,
};

pub use crate::social_prompts::submit_prompt;
use crate::{ui, Actions};

// ── Friends ────────────────────────────────────────────────────────────────

/// 删除好友: select the row and press 删除, as on the desktop.
pub fn friend_delete(name: &str, world: &WorldSnapshot, ui_events: &mut Vec<UiEvent>) {
    let name = name.trim();
    if let Some(index) = world.friends.iter().position(|friend| friend.name == name) {
        ui_events.push(UiEvent::FriendTab(FriendTab::Friends));
        ui_events.push(UiEvent::SelectFriend(index));
        ui_events.push(UiEvent::FriendDelete);
    }
}

// ── Guild ──────────────────────────────────────────────────────────────────

/// The guild actions that need a text, by the verb of the phone's button.
pub fn guild_action(verb: &str) -> Option<GuildAct> {
    Some(match verb {
        "guild_notice" => GuildAct::PublishNotice,
        "guild_rank" => GuildAct::AssignRank,
        "guild_title" => GuildAct::AssignTitle,
        "guild_kick" => GuildAct::KickMember,
        "guild_transfer" => GuildAct::TransferMaster,
        "guild_leave" => GuildAct::Leave,
        "guild_donate" => GuildAct::Donate,
        _ => return None,
    })
}

fn aims_at_member(act: &GuildAct) -> bool {
    matches!(
        act,
        GuildAct::AssignRank
            | GuildAct::AssignTitle
            | GuildAct::KickMember
            | GuildAct::TransferMaster
    )
}

/// Open the box of a guild action. Its text says which member it is about, and
/// the member's name is kept: the reducer only knows the place in the list.
pub fn guild_prompt(
    act: GuildAct,
    member: &str,
    world: &WorldSnapshot,
    model: &mut UiModel,
    prompt_member: &mut Option<String>,
) {
    *prompt_member = None;
    let member = member.trim();
    if aims_at_member(&act) {
        let Some(index) = member_index(world, member) else {
            return;
        };
        ui::reduce(model, UiEvent::SelectGuildMember(index));
        *prompt_member = Some(member.to_owned());
    }
    ui::reduce(model, UiEvent::GuildAction(act));
    if let (Some(member), Some(Modal::Input { prompt, .. })) = (prompt_member, model.modal.as_mut())
    {
        *prompt = format!("{member} · {prompt}");
    }
}

pub fn member_index(world: &WorldSnapshot, name: &str) -> Option<usize> {
    world
        .guild
        .members
        .iter()
        .position(|member| member.name == name)
}

/// What the player may do in his guild. `recruits` is the server's rule for
/// 邀请, 开除 and 称号: the master or any 帮主 rank such as 副帮主.
pub fn guild_powers(world: &WorldSnapshot) -> (bool, bool) {
    let own = world.char.name.as_str();
    let master = !own.is_empty() && world.guild.master == own;
    let recruits = master
        || member_index(world, own)
            .is_some_and(|index| world.guild.members[index].rank.contains("帮主"));
    (master, recruits)
}

/// 查看帮派 of a player; his name is what 申请 and 邀请 are sent to.
pub fn guild_inspect(name: &str, model: &mut UiModel, ui_events: &mut Vec<UiEvent>) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    model.see_group_player = name.to_owned();
    // The answer card stands above the list; a player card there would hide it.
    ui_events.push(UiEvent::CloseWindow(WindowId::UserData));
    true
}

/// 申请入帮 to the guild being looked at: the player who was looked up when he
/// may take people in, otherwise the master.
pub fn inspected_recruiter(world: &WorldSnapshot, model: &UiModel) -> Option<String> {
    let guild = ui::player_sheet::shown_guild(model, world)?;
    let asked = model.see_group_player.trim();
    let officer = guild
        .members
        .iter()
        .any(|member| member.name == asked && member.rank.contains("帮主"));
    let name = if officer {
        asked
    } else {
        guild.master.as_str()
    };
    (!name.is_empty()).then(|| name.to_owned())
}

/// The `inspectedGuild` section: the whole window of SeeGroup.cpp.
pub fn project_inspected_guild(world: &WorldSnapshot, model: &UiModel) -> Option<Value> {
    let guild = ui::player_sheet::shown_guild(model, world)?;
    Some(json!({
        "name": guild.name,
        "master": guild.master,
        "level": guild.level,
        "exp": [guild.exp, crate::mobile_snapshot_impl::guild_exp_needed(guild.level)],
        "fame": guild.fame,
        "memberCap": guild.level * 10,
        "memberCount": guild.member_count.max(guild.members.len() as i64),
        "recruiter": inspected_recruiter(world, model),
        "members": project_members(&guild.members),
        "notices": guild.notices.iter().map(|notice| json!({
            "author": notice.author,
            "text": notice.text,
        })).collect::<Vec<_>>(),
    }))
}

pub fn project_members(members: &[xlqy_core::GuildMember]) -> Vec<Value> {
    members
        .iter()
        .enumerate()
        .map(|(idx, member)| {
            json!({
                "idx": idx,
                "name": member.name,
                "rank": member.rank,
                "title": member.title,
                "level": member.level,
                "online": member.online,
                "contrib": member.contribution,
            })
        })
        .collect()
}

// ── Trade ──────────────────────────────────────────────────────────────────

/// The trade page was left: Trade.cpp OnCloseClick cancels a running trade.
pub fn trade_leave(world: &WorldSnapshot, model: &UiModel, ui_events: &mut Vec<UiEvent>) {
    if world.trade.partner.is_empty() {
        return;
    }
    ui_events.push(if model.is_open(WindowId::Trade) {
        UiEvent::CloseWindow(WindowId::Trade)
    } else {
        UiEvent::TradeAction(TradeAct::Cancel)
    });
}

/// Why an item did not move: its other side has no free slot.
pub fn no_room(place: &str) -> UiEvent {
    UiEvent::ShowNotice(format!("{place}已满"))
}

/// A trade ended: put its window away without a 取消 for the next one.
pub fn trade_ended(model: &mut UiModel) {
    let _ = ui::reduce(model, UiEvent::CloseWindow(WindowId::Trade));
}

// ── Stalls ─────────────────────────────────────────────────────────────────

/// 购买 in a stall: a stack asks how many, a single piece asks whether.
pub fn stall_buy(slot: i32, world: &WorldSnapshot, ui_events: &mut Vec<UiEvent>) {
    let Some(stall) = world.vending.as_ref() else {
        return;
    };
    if let Some(listing) = stall
        .listings
        .iter()
        .find(|listing| i32::from(listing.slot) == slot)
    {
        ui_events.push(UiEvent::VendingBuyRequested {
            seller_id: stall.seller_id.clone(),
            slot: listing.slot,
            available: u16::try_from(listing.item.qty.max(1)).unwrap_or(u16::MAX),
            expected_unit_price: listing.unit_price,
        });
    }
}

/// Why the last action at this stall was refused, in the player's words.
pub fn stall_notice(stall: &xlqy_core::VendingSnap) -> Option<String> {
    let result = stall.last_result.as_ref()?;
    (!result.reason.is_empty())
        .then(|| xlqy_core::action_feedback::rejection_message(&result.reason))
}

/// 留言: the desktop's box stops at 28 bytes, so the phone's does too.
pub fn stall_word_post(seller_and_word: &str, ui_events: &mut Vec<UiEvent>) {
    if let Some((seller_id, word)) = seller_and_word.split_once(':') {
        ui_events.push(UiEvent::VendingWordDraftChanged(word.trim().to_owned()));
        ui_events.push(UiEvent::VendingWordPostRequested {
            seller_id: seller_id.trim().to_owned(),
        });
    }
}

// ── Chat ───────────────────────────────────────────────────────────────────

/// Open the menu of a name in chat. Nobody whispers to himself.
pub fn chat_menu_open(name: &str, world: &WorldSnapshot, ui_events: &mut Vec<UiEvent>) {
    let name = name.trim();
    if !name.is_empty() && name != world.char.name {
        ui_events.push(UiEvent::ChatPlayerMenuOpened {
            name: name.to_owned(),
            x: 0,
            y: 0,
        });
    }
}

pub fn chat_menu_act(
    index: i32,
    world: &WorldSnapshot,
    actions: &mut Actions,
    ui_events: &mut Vec<UiEvent>,
) {
    let picked = usize::try_from(index)
        .ok()
        .and_then(|index| ChatPlayerAction::ALL.get(index));
    if let Some(action) = picked {
        if *action == ChatPlayerAction::Team {
            crate::player_menu::create_team_first(world, actions);
        }
        ui_events.push(UiEvent::ChatPlayerAction(*action));
    }
}

/// The channel one can speak on, by its number.
pub fn channel_of(id: i32) -> Option<ChatChannel> {
    use ChatChannel::{Guild, Map, Near, Private, Team, World};
    [World, Map, Near, Team, Guild, Private]
        .into_iter()
        .find(|known| i32::from(known.source_id()) == id)
}

/// Give a channel one of the palette colours: the reducer colours the channel
/// one speaks on, so that channel comes first.
pub fn chat_color(channel: i32, color: i32, ui_events: &mut Vec<UiEvent>) {
    if let (Some(channel), Ok(color)) = (channel_of(channel), u8::try_from(color)) {
        ui_events.push(UiEvent::ChatChannel(channel));
        ui_events.push(UiEvent::ChatColorSelected(color));
    }
}

/// Everything [`chat_controls`] shows and the chat lines do not change with.
pub fn hash_chat_controls(model: &UiModel, hasher: &mut impl Hasher) {
    model.chat_player_menu.hash(hasher);
    model.chat_send.serial.hash(hasher);
    model.chat_clear_confirmation.hash(hasher);
    model.system_options.hash(hasher);
    (
        model.chat_draft_history.first(),
        model.chat_target_history.first(),
    )
        .hash(hasher);
}

/// The parts of the `chat` section beside its lines.
pub fn chat_controls(model: &UiModel) -> Value {
    let recent = |history: &[String]| history.iter().take(12).cloned().collect::<Vec<_>>();
    json!({
        "menu": model.chat_player_menu.as_ref().map(|name| json!({
            "name": name,
            "actions": ChatPlayerAction::ALL.iter().map(|action| action.label()).collect::<Vec<_>>(),
        })),
        "sendSerial": model.chat_send.serial,
        "sendRefusal": model.chat_send.refusal,
        "sent": recent(&model.chat_draft_history),
        "targets": recent(&model.chat_target_history),
        "enabled": model.chat_channel_enabled,
        "colors": model.chat_colors,
        "askClear": model.chat_clear_confirmation,
    })
}

/// Every palette colour, in the order `ChatColorSelected` counts them.
pub fn chat_palette() -> Vec<String> {
    (0..28).map(crate::hud_projection::hex).collect()
}

#[cfg(test)]
#[path = "social_commands_tests.rs"]
mod tests;
