//! Looking at another player: 用户资料 (资料, 属性, 座标, 装备) and 帮派.
//!
//! Every way to another player's data goes through [`dispatch`]: it opens the
//! window at once, remembers who and which page was asked for, and sends the
//! name. The server answers with the data or, when it will not tell, with
//! nothing at all. So the window shows [`notice`] until the page that was
//! asked for is there; data of somebody else is never shown under a new
//! question.

use crate::event::{ServerAction, SocialAct, TeamAct, UiEvent};
use crate::model::{UiModel, WindowId};
use crate::player_menu::{PlayerMenu, PlayerMenuAction, PlayerMenuSource};
use crate::reduce::relayer;
use crate::view::{ItemView, UserDataView};
use crate::world::{GuildSnap, ItemInstance, TeamInspectionKind, UserData, WorldSnapshot};

/// An answer takes one round trip; after this time none is coming.
pub const ANSWER_WAIT_MS: u64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetPage {
    /// 资料: only of a friend who is in the game.
    Profile,
    Attributes,
    /// 座标: only of a team member.
    Coordinates,
    Equipment,
}

impl SheetPage {
    pub const ALL: [Self; 4] = [
        Self::Profile,
        Self::Attributes,
        Self::Coordinates,
        Self::Equipment,
    ];

    pub fn kind(self) -> TeamInspectionKind {
        match self {
            Self::Profile => TeamInspectionKind::Unspecified,
            Self::Attributes => TeamInspectionKind::Attributes,
            Self::Coordinates => TeamInspectionKind::Coordinates,
            Self::Equipment => TeamInspectionKind::Equipment,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Profile => crate::tr!("资料"),
            Self::Attributes => crate::tr!("属性"),
            Self::Coordinates => crate::tr!("座标"),
            Self::Equipment => crate::tr!("装备"),
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Self::Profile => "seefriend",
            Self::Attributes => "teaminspectattributes",
            Self::Coordinates => "teamlocate",
            Self::Equipment => "teaminspectequipment",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetRequest {
    pub name: String,
    pub page: SheetPage,
    asked_ms: u64,
}

/// Who was picked and who is looked at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerSheet {
    pub request: Option<SheetRequest>,
    /// The rows picked in the nearby and team lists, by name: rows move up
    /// when somebody above them leaves.
    picked_nearby: String,
    picked_member: String,
}

/// What a button asks for.
#[derive(Clone, Copy)]
enum Question {
    Sheet(SheetPage),
    Guild,
}

fn question(event: &UiEvent) -> Option<Question> {
    use Question::{Guild, Sheet};
    Some(match event {
        UiEvent::SeePlayer(page, _) => Sheet(*page),
        UiEvent::FriendInspect(_) => Sheet(SheetPage::Profile),
        UiEvent::Social(SocialAct::Profile)
        | UiEvent::PlayerMenuAction(PlayerMenuAction::Profile) => Sheet(SheetPage::Profile),
        UiEvent::Social(SocialAct::Attributes)
        | UiEvent::TeamAction(TeamAct::InspectAttributes)
        | UiEvent::PlayerMenuAction(PlayerMenuAction::Attributes) => Sheet(SheetPage::Attributes),
        UiEvent::Social(SocialAct::Equipment)
        | UiEvent::TeamAction(TeamAct::InspectEquipment)
        | UiEvent::PlayerMenuAction(PlayerMenuAction::Equipment) => Sheet(SheetPage::Equipment),
        UiEvent::TeamAction(TeamAct::Locate) => Sheet(SheetPage::Coordinates),
        UiEvent::Social(SocialAct::Guild) | UiEvent::PlayerMenuAction(PlayerMenuAction::Guild) => {
            Guild
        }
        _ => return None,
    })
}

/// Handles the questions about another player, and keeps the other buttons on
/// the player who was picked. `None` leaves the event to the reducer.
pub(crate) fn dispatch(
    model: &mut UiModel,
    event: &UiEvent,
    world: &mut WorldSnapshot,
) -> Option<Vec<ServerAction>> {
    let asked = question(event);
    let name = match event {
        UiEvent::SelectNearby(row) => {
            model.player_sheet.picked_nearby = nearby(world).nth(*row).unwrap_or_default();
            return None;
        }
        UiEvent::SelectTeamMember(row) => {
            model.player_sheet.picked_member = members(world).nth(*row).unwrap_or_default();
            return None;
        }
        UiEvent::SeePlayer(_, name) => Some(name.clone()),
        UiEvent::FriendInspect(row) => {
            // Friend.cpp: a click on a row picks it; only the 好友 list asks.
            if model
                .win(WindowId::Friend)
                .is_some_and(|window| window.tab != 0)
            {
                return None;
            }
            model.win_mut(WindowId::Friend).selected = *row;
            world.friends.get(*row).map(|friend| friend.name.clone())
        }
        UiEvent::Social(_) => picked(model, world, WindowId::Nearby, asked.is_some())?,
        UiEvent::TeamAction(act) if act.targets_nearby() => {
            picked(model, world, WindowId::Nearby, false)?
        }
        UiEvent::TeamAction(act) if act.needs_target() => {
            picked(model, world, WindowId::Team, asked.is_some())?
        }
        UiEvent::PlayerMenuAction(action) => {
            let menu = model.player_menu.clone()?;
            if asked.is_none() {
                return menu_row(model, *action, &menu, world);
            }
            model.player_menu = None;
            Some(menu.name)
        }
        _ => return None,
    };
    let name = name.map(|name| name.trim().to_owned());
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return Some(Vec::new());
    };
    Some(match asked? {
        Question::Sheet(page) => ask(model, world, page, name),
        Question::Guild => ask_guild(model, world, name),
    })
}

/// Opens 用户资料 and asks for `page` of `name`. What cannot be answered is
/// not asked: the window says why.
fn ask(
    model: &mut UiModel,
    world: &mut WorldSnapshot,
    page: SheetPage,
    name: String,
) -> Vec<ServerAction> {
    model.presentation_revision = model.presentation_revision.wrapping_add(1);
    model.win_mut(WindowId::UserData).set_open(true);
    relayer(model, WindowId::UserData);
    world.userdata = UserData::default();
    let action = ServerAction::act(page.verb(), &name, 0);
    model.player_sheet.request = Some(SheetRequest {
        name,
        page,
        asked_ms: model.clock_ms,
    });
    match state(model, world) {
        SheetState::Oneself | SheetState::NoFriend => Vec::new(),
        _ => vec![action],
    }
}

/// 帮派: the window opens with the answer, and 加入 and 邀请 in it are about
/// this player.
fn ask_guild(model: &mut UiModel, world: &mut WorldSnapshot, name: String) -> Vec<ServerAction> {
    model.presentation_revision = model.presentation_revision.wrapping_add(1);
    world.inspected_guild = None;
    let action = ServerAction::act("inspectguild", &name, 0);
    model.see_group_player = name;
    vec![action]
}

/// The guild to show: an answer about somebody asked for before is not it.
pub fn shown_guild<'a>(model: &UiModel, world: &'a WorldSnapshot) -> Option<&'a GuildSnap> {
    let asked = model.see_group_player.trim();
    world.inspected_guild.as_ref().filter(|guild| {
        asked.is_empty()
            || guild.members.is_empty()
            || guild.members.iter().any(|member| member.name == asked)
    })
}

fn nearby(world: &WorldSnapshot) -> impl Iterator<Item = String> {
    crate::nearby_players(world).into_iter().map(|row| row.name)
}

fn members(world: &WorldSnapshot) -> impl Iterator<Item = String> + '_ {
    world.team.members.iter().map(|row| row.name.clone())
}

/// The picked row of the nearby or team list: the picked player's row now, no
/// row (`usize::MAX`) when he is gone, and the first one before any pick.
pub(crate) fn picked_row(model: &UiModel, world: &WorldSnapshot, window: WindowId) -> usize {
    let (name, row) = match window {
        WindowId::Team => {
            let name = &model.player_sheet.picked_member;
            (name, members(world).position(|row| row == *name))
        }
        _ => {
            let name = &model.player_sheet.picked_nearby;
            (name, nearby(world).position(|row| row == *name))
        }
    };
    if name.is_empty() {
        model.win(window).map_or(0, |window| window.selected)
    } else {
        row.unwrap_or(usize::MAX)
    }
}

/// The picked player. A question goes to him by name also when he has left the
/// list; the commands addressed by row (`by_name == false`) go to the reducer
/// (`None`) with the row brought up to date, or end here with a notice.
fn picked(
    model: &mut UiModel,
    world: &WorldSnapshot,
    window: WindowId,
    by_name: bool,
) -> Option<Option<String>> {
    let row = picked_row(model, world, window);
    let (listed, former) = match window {
        WindowId::Team => (members(world).nth(row), &model.player_sheet.picked_member),
        _ => (nearby(world).nth(row), &model.player_sheet.picked_nearby),
    };
    let former = former.clone();
    if let Some(name) = listed {
        model.win_mut(window).selected = row;
        return by_name.then_some(Some(name));
    }
    if by_name && !former.is_empty() {
        return Some(Some(former));
    }
    model.chat_notice = Some(if former.is_empty() {
        crate::tr!("请先在名单里点一个人").into()
    } else {
        gone(&former)
    });
    Some(None)
}

/// 交易, 踢出 and 移交 of the player menu are addressed by the row of the list,
/// which is looked up again: the menu stays open while players come and go.
fn menu_row(
    model: &mut UiModel,
    action: PlayerMenuAction,
    menu: &PlayerMenu,
    world: &WorldSnapshot,
) -> Option<Vec<ServerAction>> {
    use PlayerMenuAction::{Kick, Trade, Transfer};
    let fresh = match action {
        Trade => menu
            .refreshed(world)
            .filter(|menu| !matches!(menu.source, PlayerMenuSource::World { nearby_index: None })),
        Kick | Transfer => menu.refreshed(world),
        _ => return None,
    };
    if fresh.is_none() {
        model.chat_notice = Some(gone(&menu.name));
        model.player_menu = None;
        return Some(Vec::new());
    }
    model.player_menu = fresh;
    None
}

fn gone(name: &str) -> String {
    crate::tr!(fmt "{name}已经不在这里了")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SheetState {
    Shown,
    Waiting,
    Silent,
    NoFriend,
    Oneself,
}

fn state(model: &UiModel, world: &WorldSnapshot) -> SheetState {
    let Some(asked) = &model.player_sheet.request else {
        return SheetState::Shown;
    };
    let answer = &world.userdata;
    if asked.name == world.char.name {
        SheetState::Oneself
    } else if answer.name == asked.name && answer.inspection_kind == asked.page.kind() {
        SheetState::Shown
    } else if asked.page == SheetPage::Profile
        && !world.friends.iter().any(|friend| friend.name == asked.name)
    {
        SheetState::NoFriend
    } else if model.clock_ms.saturating_sub(asked.asked_ms) >= ANSWER_WAIT_MS {
        SheetState::Silent
    } else {
        SheetState::Waiting
    }
}

/// What the window says instead of the data; `None` when the page that was
/// asked for is there.
pub fn notice(model: &UiModel, world: &WorldSnapshot) -> Option<String> {
    let asked = model.player_sheet.request.as_ref()?;
    let (name, page) = (&asked.name, asked.page.label());
    Some(match state(model, world) {
        SheetState::Shown => return None,
        SheetState::Waiting => crate::tr!(fmt "正在读取{name}的{page}…"),
        SheetState::Silent => {
            crate::tr!(fmt "看不到{name}的{page}：对方不在这张地图，或者已经下线。")
        }
        SheetState::NoFriend => crate::tr!(
            fmt "{name}不是你的好友。资料只有好友之间能看，属性和装备在同一张地图就能看。"
        ),
        SheetState::Oneself => crate::tr!("这是你自己。自己的属性和装备在人物窗口里看。").into(),
    })
}

pub(crate) fn build(model: &UiModel, world: &WorldSnapshot) -> UserDataView {
    let notice = notice(model, world);
    let mut source = world.userdata.clone();
    if let (Some(_), Some(asked)) = (&notice, &model.player_sheet.request) {
        source = UserData {
            inspection_kind: asked.page.kind(),
            ..Default::default()
        };
    }
    let sparse = |items: &[ItemInstance], slots: usize| {
        let mut out = vec![None; slots];
        for item in items {
            if let Some(target) = usize::try_from(item.i)
                .ok()
                .and_then(|index| out.get_mut(index))
            {
                *target = Some(ItemView::from_instance(item, &world.item_defs));
            }
        }
        out
    };
    UserDataView {
        notice,
        equip: sparse(&source.equip, 10),
        bag: sparse(&source.bag, 40),
        inspection_kind: source.inspection_kind.clone(),
        name: source.name.clone(),
        favor: source.favor,
        level: source.level,
        fame: source.fame,
        partner: source.partner.clone(),
        prof: source.prof.clone(),
        guild: source.guild.clone(),
        relation: source.relation.clone(),
        location: source.location.clone(),
        x: source.x,
        y: source.y,
        portrait: source.portrait,
        gender: source.gender,
        source,
    }
}

#[cfg(test)]
#[path = "player_sheet_tests.rs"]
mod tests;
