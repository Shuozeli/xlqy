//! Reducer of the 每日日常 panel.
//!
//! [`reduce_event`] changes only the `UiModel`. [`dispatch`] is the world-aware
//! entry every client uses: it also marks the world so the 活动大使 page the
//! panel asks for is answered silently ([`super::capture`]). Without a world
//! the panel never asks for that page, so no stray choice window can open.

use crate::afk::{AfkAction, AfkRequest};
use crate::event::ServerAction;
use crate::model::{UiModel, WindowId};
use crate::welfare::WelfareAction;
use crate::world::WorldSnapshot;

use super::{CardAction, DailyEvent, DailyTab, TaskCommand};

/// The 活动大使 page that lists today's offers.
const DAILY_PAGE: &str = "daily";

fn raise(model: &mut UiModel) {
    model.z_order.retain(|id| *id != WindowId::DailyPanel);
    if model.is_open(WindowId::DailyPanel) {
        model.z_order.push(WindowId::DailyPanel);
    }
}

fn close(model: &mut UiModel) {
    model.win_mut(WindowId::DailyPanel).set_open(false);
    raise(model);
}

fn refresh() -> Vec<ServerAction> {
    vec![
        ServerAction::Welfare(WelfareAction::Status),
        ServerAction::Afk(AfkRequest::new(AfkAction::Status)),
    ]
}

/// Send one 每日任务 command; its answer is a complete status, and the 福利
/// status brings the new 活跃度. Ignored while another one is under way.
fn command(model: &mut UiModel, command: TaskCommand) -> Vec<ServerAction> {
    let tasks = &mut model.assistant.tasks;
    let daily = tasks.afk.as_ref().and_then(|afk| afk.daily.as_ref());
    let Some(revision) = daily.filter(|_| !tasks.afk_pending).map(|daily| daily.revision) else {
        return Vec::new();
    };
    tasks.afk_pending = true;
    model.daily_panel.hint.clear();
    vec![
        ServerAction::Afk(command.request(revision)),
        ServerAction::Welfare(WelfareAction::Status),
    ]
}

/// Reduce one panel event against the model only.
pub fn reduce_event(model: &mut UiModel, event: DailyEvent) -> Vec<ServerAction> {
    match event {
        DailyEvent::Open(tab) => {
            model.hud_popup = None;
            model.item_menu = None;
            model.daily_panel.tab = tab;
            model.daily_panel.calendar_day = 0;
            model.daily_panel.hint.clear();
            model.assistant.tasks.afk_pending = false;
            model.win_mut(WindowId::DailyPanel).set_open(true);
            raise(model);
            refresh()
        }
        DailyEvent::Close => {
            close(model);
            Vec::new()
        }
        DailyEvent::SelectTab(tab) => {
            model.daily_panel.tab = tab;
            Vec::new()
        }
        DailyEvent::Page(page) => {
            model.daily_panel.page = page;
            Vec::new()
        }
        DailyEvent::SelectDay(day) => {
            model.daily_panel.calendar_day = if (1..=7).contains(&day) { day } else { 0 };
            Vec::new()
        }
        DailyEvent::SelectTopic(topic) => {
            let last = super::topics().len().saturating_sub(1);
            model.daily_panel.topic = topic.min(u8::try_from(last).unwrap_or(u8::MAX));
            Vec::new()
        }
        DailyEvent::Act(action) => match action {
            CardAction::SignIn => vec![ServerAction::Welfare(WelfareAction::SignIn)],
            CardAction::ClaimChest(tier) => vec![ServerAction::Welfare(WelfareAction::ClaimChest(tier))],
            CardAction::Ambassador(page) => vec![ServerAction::Welfare(WelfareAction::OpenAmbassador(page))],
            CardAction::Hub(shortcut) => {
                close(model);
                crate::activity_hub::open_shortcut(model, shortcut)
            }
            CardAction::FindNpc { name, x, y } => {
                close(model);
                vec![ServerAction::NavigateNpc { name, x, y }]
            }
            CardAction::Calendar => {
                model.daily_panel.tab = DailyTab::Calendar;
                model.daily_panel.calendar_day = 0;
                Vec::new()
            }
            CardAction::Tasks => {
                model.daily_panel.tab = DailyTab::Tasks;
                Vec::new()
            }
            CardAction::Travel(map) => {
                let map = crate::i18n::display_name(&map);
                model.daily_panel.hint = crate::tr!("先到{}，再点一次前往。", map);
                Vec::new()
            }
            CardAction::ToggleOffline(on) => vec![ServerAction::Afk(AfkRequest::offline(on))],
            // Accepting needs the world (`dispatch`).
            CardAction::Accept(_) | CardAction::AcceptAll => Vec::new(),
        },
        DailyEvent::AcceptAll => Vec::new(),
        DailyEvent::Task(task) => command(model, task),
        DailyEvent::Sync(missing) => {
            model.daily_panel.synced = Some(missing);
            refresh()
        }
    }
}

/// Reduce one panel event with the world: opening reads today's offers,
/// 接取 / 一键接取 answer the 活动大使 page silently, closing stops that.
pub fn dispatch(model: &mut UiModel, event: DailyEvent, world: &mut WorldSnapshot) -> Vec<ServerAction> {
    let capture = &mut world.daily_offers;
    let ask = || ServerAction::Welfare(WelfareAction::OpenAmbassador(DAILY_PAGE.into()));
    match &event {
        DailyEvent::Open(_) => {
            // A run left over from a panel closed by Esc starts afresh.
            capture.cancel();
            capture.notice.clear();
            capture.request_scan();
            let mut out = reduce_event(model, event);
            out.push(ask());
            out
        }
        DailyEvent::Close => {
            capture.cancel();
            reduce_event(model, event)
        }
        DailyEvent::Act(CardAction::Accept(key)) => {
            capture.notice.clear();
            capture.request_accept(key);
            vec![ask()]
        }
        DailyEvent::Act(CardAction::AcceptAll) | DailyEvent::AcceptAll => {
            capture.notice.clear();
            capture.request_accept_all();
            vec![ask()]
        }
        DailyEvent::Act(CardAction::Hub(_) | CardAction::FindNpc { .. }) => {
            capture.cancel();
            reduce_event(model, event)
        }
        _ => reduce_event(model, event),
    }
}

/// After any other event: a panel closed another way (Esc, 关闭全部) or a
/// status that refused the request (dead, unknown page) ends the wait, so a
/// 今日日常 page the player opens at the NPC later is never swallowed.
pub(crate) fn settle(model: &UiModel, refused: bool, world: &mut WorldSnapshot) {
    if refused || !model.is_open(WindowId::DailyPanel) {
        world.daily_offers.cancel();
    }
}

/// Whether `event` is a 福利 status refusing the last request.
pub(crate) fn is_refusal(event: &crate::UiEvent) -> bool {
    /// `WelfareResult::{Unavailable, UnknownKey}`.
    const REFUSALS: [u8; 2] = [8, 11];
    matches!(
        event,
        crate::UiEvent::ActivityHub(crate::activity_hub::ActivityHubEvent::WelfareStatus(status))
            if REFUSALS.contains(&status.result)
    )
}
