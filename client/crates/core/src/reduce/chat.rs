//! 聊天 input rules of the reducer: channel switching, the Status.cpp
//! send interval and repeat checks, client-side slash commands and the
//! draft/sent history.
use super::*;

/// Source `char *Ch[]` in Status.cpp SetChannel.
pub(super) const SOURCE_CHANNEL_SHORT: [&str; 7] = ["公", "区", "近", "队", "派", "私", "系"];
/// Status.cpp SendChatText `Timer.Passed(2000)`.
pub const CHAT_SEND_INTERVAL_MS: u64 = 2000;
/// Status.cpp CheckText: a similar line within this window is refused.
pub const CHAT_REPEAT_WINDOW_MS: u64 = 60_000;

/// How the last [`UiEvent::ChatSubmit`] ended, for an input box that is not
/// the model's own draft: it keeps the typed text until the line is taken.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatSendOutcome {
    /// Counts the submitted lines.
    pub serial: u64,
    /// Why the line was not sent; `None` when it was.
    pub refusal: Option<String>,
}

pub(super) fn open_chat_channel(model: &mut UiModel, channel: u8) {
    let Some(enabled) = model.chat_channel_enabled.get_mut(usize::from(channel)) else {
        return;
    };
    if !*enabled {
        *enabled = true;
        model.chat_notice = Some(crate::tr!(
            "你打开了{}聊",
            SOURCE_CHANNEL_SHORT[usize::from(channel)]
        ));
    }
}

/// What the Status.cpp SendChatText channel checks read from `GpSpc`.
#[derive(Clone, Copy, Debug)]
pub(super) struct ChatSender {
    level: i64,
    in_team: bool,
    in_guild: bool,
}

impl ChatSender {
    pub(super) fn of(world: &WorldSnapshot) -> Self {
        Self {
            level: world.char.level,
            in_team: !world.team.members.is_empty(),
            in_guild: !world.char.guild_name.trim().is_empty(),
        }
    }
}

/// Status.cpp:592-664 SendChatText. `sender` is `None` when the reducer runs
/// without a world, which skips the level/team/guild checks.
pub(super) fn submit_chat(
    model: &mut UiModel,
    text: String,
    sender: Option<ChatSender>,
    out: &mut Vec<ServerAction>,
) {
    use crate::event::ChatChannel;
    if text.trim().is_empty() {
        return;
    }
    model.chat_send.serial = model.chat_send.serial.wrapping_add(1);
    model.chat_send.refusal = None;
    if chat_client_command(model, &text, out) {
        return;
    }
    let refusal = chat_send_refusal(model, &text)
        .or_else(|| sender.and_then(|sender| channel_refusal(model.chat_channel, sender)))
        .or_else(|| {
            (model.chat_channel == ChatChannel::Private && model.chat_target.trim().is_empty())
                .then(|| crate::tr!("没有私聊对象"))
        });
    if let Some(notice) = refusal {
        model.chat_notice = Some(notice.into());
        model.chat_send.refusal = Some(notice.into());
        return;
    }
    remember_draft_history(model, &text);
    if !model.chat_target.trim().is_empty() {
        let target = model.chat_target.clone();
        remember_chat_history(&mut model.chat_target_history, &target);
    }
    model.chat_draft.clear();
    model.chat_notice = None;
    let shown = model.chat_window.shown.take();
    out.push(ServerAction::Chat {
        channel: model.chat_channel.source_id(),
        show: shown.filter(|(_, tag)| text.contains(tag.as_str())).map_or_else(String::new, |(place, _)| place),
        text,
        to: if model.chat_channel == ChatChannel::Private {
            model.chat_target.clone()
        } else {
            String::new()
        },
    });
}

/// Status.cpp:619-657: the level, team and guild checks, after the repeat
/// check of the same channel.
fn channel_refusal(channel: crate::event::ChatChannel, sender: ChatSender) -> Option<&'static str> {
    use crate::event::ChatChannel;
    match channel {
        ChatChannel::World if sender.level < 20 => Some(crate::tr!("20级以下不能使用世界频道发言")),
        ChatChannel::Map if sender.level < 10 => Some(crate::tr!("10级以下不能使用区域频道发言")),
        ChatChannel::Team if !sender.in_team => Some(crate::tr!("您还没有组队")),
        ChatChannel::Guild if !sender.in_guild => Some(crate::tr!("您还没有帮派")),
        _ => None,
    }
}

/// Client-side send checks from Status.cpp SendChatText, in source order.
/// The interval timer is consulted (and restarted when it passes) before
/// anything else, exactly like `KmTimer::Passed`.
fn chat_send_refusal(model: &mut UiModel, text: &str) -> Option<&'static str> {
    let now = model.clock_ms;
    let interval_passed = model
        .chat_last_send_ms
        .is_none_or(|last| now.saturating_sub(last) >= CHAT_SEND_INTERVAL_MS);
    if interval_passed {
        model.chat_last_send_ms = Some(now);
    }
    if !interval_passed && model.chat_channel != crate::event::ChatChannel::Guild {
        return Some(crate::tr!("发言间隔时间太短"));
    }
    let repeat_checked = matches!(
        model.chat_channel,
        crate::event::ChatChannel::World
            | crate::event::ChatChannel::Map
            | crate::event::ChatChannel::Near
    );
    if repeat_checked && repeats_recent_text(model, text) {
        return Some(crate::tr!("请不要在短时间内说相同的话"));
    }
    None
}

/// The 18-byte reason box of `KmMenpai::Dismiss`.
pub fn open_guild_dissolve(model: &mut UiModel) {
    model.modal_draft.clear();
    model.modal = Some(Modal::Input {
        owner: ModalOwner::Guild,
        prompt: crate::tr!("输入解散原因：").into(),
        verb: "guild-dissolve".into(),
        idx: 0,
    });
}

/// Status.cpp ParseCommand: `/解散帮派` opens the 18-byte reason box of
/// `KmMenpai::Dismiss`, `/删除好友` deletes the NameBox name as a friend. A
/// handled command goes into the chat history and is not sent as chat.
/// Other `/…` lines still go to the server, which owns its own commands and
/// drops the rest without relaying or charging them.
fn chat_client_command(model: &mut UiModel, text: &str, out: &mut Vec<ServerAction>) -> bool {
    let command = match text {
        "/解散帮派" => {
            open_guild_dissolve(model);
            true
        }
        "/删除好友" => {
            let name = model.chat_target.trim().to_string();
            if !name.is_empty() {
                out.push(ServerAction::act("frienddel", &name, 0));
            }
            true
        }
        _ => false,
    };
    if command {
        remember_draft_history(model, text);
        if !model.chat_target.trim().is_empty() {
            let target = model.chat_target.clone();
            remember_chat_history(&mut model.chat_target_history, &target);
        }
        model.chat_draft.clear();
        model.chat_notice = None;
    }
    command
}

/// Status.cpp CheckText: more than half of the new line's GBK bytes appear in
/// a history entry sent less than 60 seconds ago.
pub(super) fn repeats_recent_text(model: &UiModel, text: &str) -> bool {
    let size = crate::source_byte_len(text);
    if size == 0 {
        return false;
    }
    model
        .chat_draft_history
        .iter()
        .zip(&model.chat_draft_history_ms)
        .any(|(entry, sent)| {
            let same: usize = text
                .chars()
                .filter(|character| entry.contains(*character))
                .map(crate::source_char_bytes)
                .sum();
            same * 100 / size > 50 && model.clock_ms.saturating_sub(*sent) < CHAT_REPEAT_WINDOW_MS
        })
}

/// `KmUiEditBox::AddToList` for the chat box: most-recent-first and unique,
/// stamping the entry with the send time used by the repeat check.
fn remember_draft_history(model: &mut UiModel, value: &str) {
    if value.is_empty() {
        return;
    }
    model
        .chat_draft_history_ms
        .resize(model.chat_draft_history.len(), 0);
    if let Some(index) = model
        .chat_draft_history
        .iter()
        .position(|entry| entry == value)
    {
        model.chat_draft_history.remove(index);
        model.chat_draft_history_ms.remove(index);
    }
    model.chat_draft_history.insert(0, value.to_owned());
    model.chat_draft_history_ms.insert(0, model.clock_ms);
    model.chat_draft_history.truncate(1000);
    model.chat_draft_history_ms.truncate(1000);
}

/// `KmUiEditBox::ListUp` moves the newest entry to the tail and shows it;
/// `ListDown` moves the tail back to the head and shows it. The rotation is
/// the source behaviour: repeated Up walks back through every sent line.
pub(super) fn recall_chat_history(
    model: &mut UiModel,
    kind: crate::event::ChatHistoryKind,
    older: bool,
) {
    let (history, stamps) = match kind {
        crate::event::ChatHistoryKind::Target => (&mut model.chat_target_history, None),
        crate::event::ChatHistoryKind::Draft => (
            &mut model.chat_draft_history,
            Some(&mut model.chat_draft_history_ms),
        ),
    };
    if history.is_empty() {
        return;
    }
    let shown = if older {
        history.rotate_left(1);
        history.last()
    } else {
        history.rotate_right(1);
        history.first()
    }
    .cloned()
    .unwrap_or_default();
    if let Some(stamps) = stamps.filter(|stamps| stamps.len() == history.len()) {
        if older {
            stamps.rotate_left(1);
        } else {
            stamps.rotate_right(1);
        }
    }
    match kind {
        crate::event::ChatHistoryKind::Target => model.chat_target = shown,
        crate::event::ChatHistoryKind::Draft => model.chat_draft = shown,
    }
}

fn remember_chat_history(history: &mut Vec<String>, value: &str) {
    if value.is_empty() {
        return;
    }
    history.retain(|entry| entry != value);
    history.insert(0, value.to_owned());
    history.truncate(1000);
}

/// Channel.cpp:49-60: a channel-menu `m_Switch[i]` click only toggles the
/// filter; unlike `SetChannel` it logs nothing.
pub(super) fn switch_channel(model: &mut UiModel, channel: u8) {
    if let Some(enabled) = model.chat_channel_enabled.get_mut(usize::from(channel)) {
        *enabled = !*enabled;
    }
}

/// Opening a tab also picks the channel its lines are sent to; the other tabs
/// give back the channel the player chose himself.
pub(super) fn open_tab(model: &mut UiModel, tab: crate::chat_window::ChatTab) {
    model.chat_window.tab = tab;
    model.chat_window.people_open = false;
    match tab.send_channel() {
        Some(channel) => {
            model.chat_window.chosen_channel.get_or_insert(model.chat_channel);
            model.chat_channel = channel;
        }
        None => {
            if let Some(channel) = model.chat_window.chosen_channel.take() {
                model.chat_channel = channel;
            }
        }
    }
    if tab == crate::chat_window::ChatTab::Private {
        model.chat_target = model.chat_window.partner.clone().unwrap_or_default();
    }
}

/// The private lines with one person; what is typed next goes to them.
pub(super) fn open_partner(model: &mut UiModel, partner: Option<String>) {
    model.chat_window.partner = partner;
    open_tab(model, crate::chat_window::ChatTab::Private);
    if model.chat_window.partner.is_some() {
        write_on(model);
    }
}

/// One line shows one thing: a second one takes the place of the first.
pub(super) fn show(model: &mut UiModel, place: String, name: &str) {
    if let Some((_, old)) = model.chat_window.shown.take() {
        model.chat_draft = model.chat_draft.replace(&old, "");
    }
    let tag = format!("[{name}]");
    insert_text(model, &tag);
    if model.chat_draft.contains(&tag) {
        model.chat_window.shown = Some((place, tag));
    }
}

/// Adds to the line being written, as far as it fits.
pub(super) fn insert_text(model: &mut UiModel, text: &str) {
    write_draft(model, format!("{}{text}", model.chat_draft));
}

/// Speaks to `name`: "@name " at the end of the line being written.
pub(crate) fn mention(model: &mut UiModel, name: &str) {
    write_draft(model, crate::chat_window::with_mention(&model.chat_draft, name));
}

fn write_draft(model: &mut UiModel, joined: String) {
    if crate::source_byte_len(&joined) <= crate::CHAT_DRAFT_MAX_BYTES {
        model.chat_draft = joined;
        model.chat_window.inserted = model.chat_window.inserted.wrapping_add(1);
    } else {
        model.chat_notice = Some(crate::tr!("这句话太长了，放不下").into());
    }
    write_on(model);
}

/// The cursor goes into the line being written: the one of the popup when that
/// was in use, otherwise the one on the bottom bar.
pub(crate) fn write_on(model: &mut UiModel) {
    if model.chat_focus != crate::event::ChatFocus::Popup {
        model.chat_focus = crate::event::ChatFocus::Draft;
    }
}
